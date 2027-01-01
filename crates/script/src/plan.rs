//! What a test will do, told before it runs. Read from the script itself, so it
//! cannot say anything else than what the script does.

use starlark::syntax::AstModule;
use starlark_syntax::codemap::CodeMap;
use starlark_syntax::syntax::ast::{
    ArgumentP, AssignTargetP, AstExpr, AstLiteral, AstNoPayload, AstStmt, BinOp, CallArgsP, DefP, ExprP, StmtP,
};
use starlark_syntax::syntax::module::AstModuleFields;

/// Functions of the script that call each other are followed so far.
const DEEPEST: usize = 6;
/// Longer pieces of the script are cut, because the script can be read as well.
const LONGEST: usize = 90;
/// What says how a command has to end, and is no argument of it.
const WISHES: [&str; 4] = ["critical", "refused", "fails", "within"];

#[derive(Clone, PartialEq, Debug)]
pub struct Planned {
    /// Steps within a loop, a condition or a function are one deeper.
    pub depth: usize,
    /// Line of the script. 0 if it is not known.
    pub line: usize,
    /// The function that is called, or `if`, `for` and `do`.
    pub kind: &'static str,
    pub text: String,
    /// What it depends on, such as how long it may take.
    pub note: String,
}

pub(crate) struct Reader<'a> {
    code: &'a CodeMap,
    functions: Vec<&'a DefP<AstNoPayload>>,
    /// Names and what they stand for in the whole script.
    constants: Vec<(&'a str, &'a AstExpr)>,
}

impl<'a> Reader<'a> {
    pub fn new(script: &'a AstModule) -> Reader<'a> {
        let mut reader = Reader { code: script.codemap(), functions: vec![], constants: vec![] };
        reader.collect(script.statement());
        reader
    }

    fn collect(&mut self, statement: &'a AstStmt) {
        match &statement.node {
            StmtP::Statements(all) => all.iter().for_each(|one| self.collect(one)),
            StmtP::Def(function) => self.functions.push(function),
            StmtP::Assign(assign) => {
                if let AssignTargetP::Identifier(name) = &assign.lhs.node {
                    self.constants.push((&name.node.ident, &assign.rhs));
                }
            }
            _ => {}
        }
    }

    fn function(&self, name: &str) -> Option<&'a DefP<AstNoPayload>> {
        self.functions.iter().rev().find(|function| function.name.node.ident == name).copied()
    }

    /// The steps of a function. None if there is no such function.
    pub fn steps(&self, name: &str) -> Option<Vec<Planned>> {
        let mut steps = vec![];
        self.follow(&self.function(name)?.body, 0, &mut vec![name], &mut steps);
        Some(steps)
    }

    /// The lines of a function, and the number of the first.
    pub fn lines(&self, name: &str) -> Option<(usize, &'a str)> {
        let function = self.function(name)?;
        let span = function.name.span.merge(function.body.span);
        let first = self.code.find_line(span.begin());
        let text = self.code.source_span(self.code.line_span(first).merge(span));
        Some((first + 1, text.trim_end()))
    }

    fn line(&self, statement: &AstStmt) -> usize {
        self.code.find_line(statement.span.begin()) + 1
    }

    /// `within` holds the functions that led here, so that one that calls itself
    /// does not go on for ever.
    fn follow(&self, statement: &'a AstStmt, depth: usize, within: &mut Vec<&'a str>, steps: &mut Vec<Planned>) {
        let line = self.line(statement);
        let mut say = |kind, text, note| steps.push(Planned { depth, line, kind, text, note });
        match &statement.node {
            StmtP::Statements(all) => all.iter().for_each(|one| self.follow(one, depth, within, steps)),
            StmtP::Expression(expression) => self.explain(expression, None, line, depth, within, steps),
            StmtP::Assign(assign) => {
                let name = short(self.code.source_span(assign.lhs.span));
                self.explain(&assign.rhs, Some(name), line, depth, within, steps);
            }
            StmtP::If(condition, then) => {
                say("if", format!("If {}", self.words(condition)), String::new());
                self.follow(then, depth + 1, within, steps);
            }
            StmtP::IfElse(condition, both) => {
                say("if", format!("If {}", self.words(condition)), String::new());
                self.follow(&both.0, depth + 1, within, steps);
                steps.push(Planned { depth, line: 0, kind: "if", text: "Otherwise".into(), note: String::new() });
                self.follow(&both.1, depth + 1, within, steps);
            }
            StmtP::For(each) => {
                let name = short(self.code.source_span(each.var.span));
                say("for", format!("For each {name} of {}", self.words(self.meaning(&each.over))), String::new());
                self.follow(&each.body, depth + 1, within, steps);
            }
            _ => {}
        }
    }

    /// What a name stands for, if it is one of the whole script.
    fn meaning(&self, expression: &'a AstExpr) -> &'a AstExpr {
        let ExprP::Identifier(name) = &expression.node else { return expression };
        self.constants.iter().rev().find(|(known, _)| *known == name.node.ident).map_or(expression, |(_, value)| value)
    }

    /// Something that is carried out. `kept_as` is the name that its result gets.
    fn explain(
        &self,
        expression: &'a AstExpr,
        kept_as: Option<String>,
        line: usize,
        depth: usize,
        within: &mut Vec<&'a str>,
        steps: &mut Vec<Planned>,
    ) {
        let ExprP::Call(called, args) = &expression.node else {
            // A text on its own says what a function is about.
            if let Some(name) = kept_as {
                let text = format!("{name} is {}", self.words(expression));
                steps.push(Planned { depth, line, kind: "let", text, note: String::new() });
            }
            return;
        };
        let ExprP::Identifier(name) = &called.node else { return };
        let name = name.node.ident.as_str();
        let kept = kept_as.map(|name| format!("kept as {name}"));
        if let Some((kind, text, note)) = self.step(name, args) {
            let note = [note, kept.unwrap_or_default()].into_iter().filter(|part| !part.is_empty());
            steps.push(Planned { depth, line, kind, text, note: note.collect::<Vec<_>>().join(", ") });
        } else if let Some(function) = self.function(name)
            && within.len() < DEEPEST
            && !within.contains(&name)
        {
            let given: Vec<String> = args.args.iter().map(|arg| self.words(arg.expr())).collect();
            let text = about(&function.body).unwrap_or_else(|| name.replace('_', " "));
            steps.push(Planned { depth, line, kind: "do", text, note: given.join(", ") });
            within.push(name);
            self.follow(&function.body, depth + 1, within, steps);
            within.pop();
        }
    }

    /// A call of one of the functions that scripts are given.
    fn step(&self, name: &str, args: &CallArgsP<AstNoPayload>) -> Option<(&'static str, String, String)> {
        let first = args.args.iter().find(|arg| matches!(arg.node, ArgumentP::Positional(_)));
        let first = first.map(|arg| self.words(arg.expr())).unwrap_or_default();
        let named = |wanted: &str| args.args.iter().find(|arg| arg.name() == Some(wanted)).map(|arg| arg.expr());
        let is_set = |wanted| named(wanted).is_some_and(|value| self.words(value) == "True");
        let mut notes: Vec<String> = vec![];
        let within = named("within").map(|value| format!("within {} s", self.words(value)));
        let step = match name {
            "send" => {
                let all = args.args.iter().filter_map(|arg| Some((arg.name()?, arg.expr())));
                let own = all.filter(|(name, _)| !WISHES.contains(name));
                let own: String = own.map(|(name, value)| format!(" {name}={}", self.value(value))).collect();
                notes.extend(is_set("refused").then(|| "must be refused".into()));
                notes.extend(is_set("fails").then(|| "must fail".into()));
                notes.extend(is_set("critical").then(|| "critical".into()));
                ("send", format!("Send {first}{own}"))
            }
            "expect" => {
                let wishes = [("above", "above"), ("below", "below"), ("equals", "equal to")];
                let wishes = wishes.iter().filter_map(|(name, words)| Some((words, named(name)?)));
                let wishes: Vec<String> =
                    wishes.map(|(words, value)| format!("{words} {}", self.words(value))).collect();
                ("expect", format!("Expect {first} {}", wishes.join(" and ")))
            }
            "event" => {
                let from =
                    named("subsystem").map(|subsystem| format!(" from {}", self.words(subsystem))).unwrap_or_default();
                ("event", format!("Expect the event \"{first}\"{from}"))
            }
            "tm" => ("tm", format!("Read {first}")),
            "wait" => ("wait", format!("Wait {first} s")),
            "ask" => ("ask", format!("Ask a person: {first}")),
            "log" => ("log", first),
            "fail" => ("fail", format!("Fail: {first}")),
            _ => return None,
        };
        notes.extend(within);
        Some((step.0, step.1, notes.join(", ")))
    }

    /// The value of an argument. Braces mark a name of the script, which stands
    /// for something else each time.
    fn value(&self, expression: &AstExpr) -> String {
        let words = self.words(expression);
        let is_name = matches!(expression.node, ExprP::Identifier(_)) && words != "True" && words != "False";
        if is_name { format!("{{{words}}}") } else { words }
    }

    /// A piece of the script in words, as far as that is possible.
    fn words(&self, expression: &AstExpr) -> String {
        match &expression.node {
            ExprP::Literal(AstLiteral::String(text)) => short(&text.node),
            ExprP::Call(called, args) if matches!(&called.node, ExprP::Identifier(name) if name.node.ident == "tm") => {
                args.args.first().map(|arg| self.words(arg.expr())).unwrap_or_default()
            }
            ExprP::Call(called, args) => {
                let given: Vec<String> = args.args.iter().map(|arg| self.words(arg.expr())).collect();
                short(&format!("{}({})", self.words(called), given.join(", ")))
            }
            ExprP::Not(inner) => format!("not {}", self.words(inner)),
            ExprP::Tuple(all) => {
                format!("({})", all.iter().map(|one| self.words(one)).collect::<Vec<_>>().join(", "))
            }
            ExprP::List(all) => short(&all.iter().map(|one| self.words(one)).collect::<Vec<_>>().join(", ")),
            // A text that is put together, such as the name of a command.
            ExprP::Op(left, BinOp::Add, right) if is_text(left) || is_text(right) => {
                let part = |one| if is_text(one) { self.words(one) } else { format!("{{{}}}", self.words(one)) };
                part(left) + &part(right)
            }
            ExprP::Op(left, sign, right) => {
                let sign = match sign {
                    BinOp::Equal => " is ".into(),
                    BinOp::NotEqual => " is not ".into(),
                    other => other.to_string(),
                };
                format!("{}{sign}{}", self.words(left), self.words(right))
            }
            _ => short(self.code.source_span(expression.span)),
        }
    }
}

/// The text at the beginning of a function.
fn about(body: &AstStmt) -> Option<String> {
    let first = match &body.node {
        StmtP::Statements(all) => all.first()?,
        _ => body,
    };
    match &first.node {
        StmtP::Expression(expression) => match &expression.node {
            ExprP::Literal(AstLiteral::String(text)) => Some(short(&text.node)),
            _ => None,
        },
        _ => None,
    }
}

/// Whether it certainly is a text. A sum is one if a part of it is.
fn is_text(expression: &AstExpr) -> bool {
    match &expression.node {
        ExprP::Literal(AstLiteral::String(_)) => true,
        ExprP::Op(left, BinOp::Add, right) => is_text(left) || is_text(right),
        _ => false,
    }
}

/// On one line, and not too long.
fn short(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= LONGEST { text } else { text.chars().take(LONGEST).chain(['…']).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::parse;

    fn plan(text: &str) -> Vec<String> {
        let script = parse("a.star", text).unwrap();
        let steps = Reader::new(&script).steps("test_a").unwrap();
        let show = |s: &Planned| format!("{}{} {} [{}] ({})", ">".repeat(s.depth), s.line, s.text, s.note, s.kind);
        steps.iter().map(show).collect()
    }

    #[test]
    fn every_step_is_told_in_words() {
        let text = r#"
APPS = ["EPS", "OBC"]

def warm(line):
    "The heater is on"
    if tm("EPS.HEATER") != "ON" and not tm("OBC.MODE") == "SAFE":
        send("EPS.SET_HEATER", state="ON", within=5)
    else:
        log("It is on")

def test_a():
    "Title"
    before = tm("EPS.BUS_I")
    for app in APPS:
        send(app + ".PING", to=app, n=abs(tm("EPS.BUS_I")))
    warm("XBT")
    expect("EPS.BUS_I", above=before + 0.2, below=3, within=20)
    send("OBC.SET_MODE", mode="SAFE", critical=True, refused=True)
    event("Mode is", subsystem="OBC")
    if ask("Is it warm?"):
        wait(2)
"#;
        assert_eq!(
            plan(text),
            [
                "13 Read EPS.BUS_I [kept as before] (tm)",
                "14 For each app of EPS, OBC [] (for)",
                ">15 Send {app}.PING to={app} n=abs(EPS.BUS_I) [] (send)",
                "16 The heater is on [XBT] (do)",
                ">6 If EPS.HEATER is not ON and not OBC.MODE is SAFE [] (if)",
                ">>7 Send EPS.SET_HEATER state=ON [within 5 s] (send)",
                ">0 Otherwise [] (if)",
                ">>9 It is on [] (log)",
                "17 Expect EPS.BUS_I above before + 0.2 and below 3 [within 20 s] (expect)",
                "18 Send OBC.SET_MODE mode=SAFE [must be refused, critical] (send)",
                "19 Expect the event \"Mode is\" from OBC [] (event)",
                "20 If ask(Is it warm?) [] (if)",
                ">21 Wait 2 s [] (wait)",
            ]
        );
    }

    #[test]
    fn functions_that_call_each_other_come_to_an_end() {
        let steps =
            plan("def b():\n    c()\ndef c():\n    b()\n    log(\"c\")\ndef test_a():\n    b()\n    test_a()\n");
        assert_eq!(steps, ["7 b [] (do)", ">2 c [] (do)", ">>5 c [] (log)"]);
    }

    #[test]
    fn the_lines_of_a_test_can_be_read() {
        let script =
            parse("a.star", "X = 1\n\ndef test_a():\n    log(\"é\")\n    wait(1)\n\ndef b():\n    pass\n").unwrap();
        let reader = Reader::new(&script);
        assert_eq!(reader.lines("test_a").unwrap(), (3, "def test_a():\n    log(\"é\")\n    wait(1)"));
        assert!(reader.lines("none").is_none() && reader.steps("none").is_none());
    }
}
