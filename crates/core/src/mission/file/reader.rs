//! Reads nodes of a mission file, and collects what is wrong with them. Nothing
//! stops at the first mistake, so that a file can be corrected in one go.

use std::cell::RefCell;
use std::ops::RangeInclusive;

use kdl::{KdlEntry, KdlNode, KdlValue};

/// A mistake in a mission file, and where it is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Problem {
    pub line: usize,
    pub column: usize,
    pub text: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "line {}, column {}: {}", self.line, self.column, self.text)
    }
}

pub(super) struct Reader<'a> {
    text: &'a str,
    problems: RefCell<Vec<Problem>>,
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Self {
        Reader { text, problems: RefCell::new(vec![]) }
    }

    /// Notes a mistake at a byte of the file.
    pub fn complain(&self, at: usize, text: impl Into<String>) {
        let before = self.text.get(..at).unwrap_or(self.text);
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        let column = before.get(line_start..).map_or(0, |line| line.chars().count()) + 1;
        let line = before.matches('\n').count() + 1;
        self.problems.borrow_mut().push(Problem { line, column, text: text.into() });
    }

    pub fn has_problems(&self) -> bool {
        !self.problems.borrow().is_empty()
    }

    /// All mistakes, from the top of the file to its end.
    pub fn into_problems(self) -> Vec<Problem> {
        let mut problems = self.problems.into_inner();
        problems.sort_by_key(|p| (p.line, p.column));
        problems.dedup();
        problems
    }
}

/// A line of the file, with everything in the braces after it.
#[derive(Clone, Copy)]
pub(super) struct Node<'a> {
    pub reader: &'a Reader<'a>,
    node: &'a KdlNode,
}

impl<'a> Node<'a> {
    pub fn new(reader: &'a Reader<'a>, node: &'a KdlNode) -> Self {
        Node { reader, node }
    }

    pub fn kind(self) -> &'a str {
        self.node.name().value()
    }

    pub fn complain(self, text: impl Into<String>) {
        self.reader.complain(self.node.name().span().offset(), text);
    }

    pub fn children(self) -> impl Iterator<Item = Node<'a>> {
        self.node.iter_children().map(move |node| Node { node, ..self })
    }

    pub fn all(self, kind: &'a str) -> impl Iterator<Item = Node<'a>> {
        self.children().filter(move |child| child.kind() == kind)
    }

    /// The only child of this kind. A second one is a mistake.
    pub fn child(self, kind: &'a str) -> Option<Node<'a>> {
        let mut found = self.all(kind);
        let first = found.next();
        found.for_each(|more| more.complain(format!("There is already a \"{kind}\" here")));
        first
    }

    /// Complains about everything that does not belong here.
    pub fn allow(self, words: usize, properties: &[&str], children: &[&str]) {
        for extra in self.words().skip(words) {
            self.reader.complain(extra.span().offset(), format!("\"{}\" takes no more values", self.kind()));
        }
        for (name, entry) in self.properties() {
            if !properties.contains(&name) {
                self.reader.complain(entry.span().offset(), unknown("property", name, self.kind(), properties));
            }
        }
        for child in self.children().filter(|child| !children.contains(&child.kind())) {
            child.complain(unknown("entry", child.kind(), self.kind(), children));
        }
    }

    pub fn words(self) -> impl Iterator<Item = &'a KdlEntry> {
        self.node.entries().iter().filter(|entry| entry.name().is_none())
    }

    pub fn properties(self) -> impl Iterator<Item = (&'a str, &'a KdlEntry)> {
        self.node.entries().iter().filter_map(|entry| Some((entry.name()?.value(), entry)))
    }

    fn property(self, name: &str) -> Option<&'a KdlEntry> {
        // KDL lets a later property replace an earlier one.
        self.properties().filter(|(n, _)| *n == name).last().map(|(_, entry)| entry)
    }

    fn wrong(self, entry: &KdlEntry, what: &str) {
        self.reader.complain(entry.span().offset(), format!("{what} is expected here"));
    }

    pub fn as_text(self, entry: &'a KdlEntry) -> Option<&'a str> {
        let text = entry.value().as_string();
        if text.is_none() {
            self.wrong(entry, "Text in quotes");
        }
        text
    }

    pub fn as_number(self, entry: &KdlEntry) -> Option<f64> {
        let number = match entry.value() {
            KdlValue::Integer(n) => Some(*n as f64),
            KdlValue::Float(n) => Some(*n),
            _ => None,
        };
        let number = number.filter(|n| n.is_finite());
        if number.is_none() {
            self.wrong(entry, "A number");
        }
        number
    }

    pub fn as_whole(self, entry: &KdlEntry, range: RangeInclusive<i64>) -> Option<i64> {
        let number = entry.value().as_integer().and_then(|n| i64::try_from(n).ok()).filter(|n| range.contains(n));
        if number.is_none() {
            self.wrong(entry, &format!("A whole number from {} to {}", range.start(), range.end()));
        }
        number
    }

    /// The first value after the name, which has to be text.
    pub fn text(self) -> Option<&'a str> {
        match self.words().next() {
            Some(entry) => self.as_text(entry),
            None => {
                self.complain(format!("\"{}\" needs a text in quotes after it", self.kind()));
                None
            }
        }
    }

    pub fn texts(self) -> Vec<&'a str> {
        self.words().filter_map(|entry| self.as_text(entry)).collect()
    }

    pub fn property_text(self, name: &str) -> Option<&'a str> {
        self.as_text(self.property(name)?)
    }

    pub fn property_number(self, name: &str) -> Option<f64> {
        self.as_number(self.property(name)?)
    }

    pub fn property_whole(self, name: &str, range: RangeInclusive<i64>) -> Option<i64> {
        self.as_whole(self.property(name)?, range)
    }

    pub fn is_set(self, name: &str) -> bool {
        let Some(entry) = self.property(name) else { return false };
        let set = entry.value().as_bool();
        if set.is_none() {
            self.wrong(entry, "#true or #false");
        }
        set.unwrap_or(false)
    }

    pub fn has(self, name: &str) -> bool {
        self.property(name).is_some()
    }

    /// Complains if a property is missing.
    pub fn needs(self, name: &str) {
        if !self.has(name) {
            self.complain(format!("\"{}\" needs {name}=…", self.kind()));
        }
    }
}

fn unknown(what: &str, name: &str, owner: &str, known: &[&str]) -> String {
    if known.is_empty() {
        return format!("\"{owner}\" has no {what} \"{name}\"");
    }
    format!("\"{owner}\" has no {what} \"{name}\". Possible: {}", known.join(", "))
}
