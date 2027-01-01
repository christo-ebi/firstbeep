//! Lines of a mission file.

#[derive(Default)]
pub struct Kdl {
    pub text: String,
    depth: usize,
}

impl Kdl {
    pub fn line(&mut self, line: &str) {
        if !line.is_empty() {
            self.text += &"    ".repeat(self.depth);
            self.text += line;
        }
        self.text.push('\n');
    }

    /// What the dictionary says about the next line.
    pub fn note(&mut self, text: &str) {
        text.lines().filter(|line| !line.trim().is_empty()).for_each(|line| self.line(&format!("// {}", line.trim())));
    }

    pub fn open(&mut self, head: &str) {
        self.line(&format!("{head} {{"));
        self.depth += 1;
    }

    pub fn close(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        self.line("}");
    }

    /// A line with others in braces below it, if there are any.
    pub fn block(&mut self, head: &str, inside: &[String]) {
        if inside.is_empty() {
            return self.line(head);
        }
        self.open(head);
        inside.iter().for_each(|line| self.line(line));
        self.close();
    }
}

pub fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => quoted += "\\\"",
            '\\' => quoted += "\\\\",
            '\n' | '\r' | '\t' => quoted.push(' '),
            c if c.is_control() => {}
            c => quoted.push(c),
        }
    }
    quoted + "\""
}

/// `OFF=0 ON=1`
pub fn choices(states: &[(String, i64)]) -> String {
    states.iter().map(|(name, number)| format!("{name}={number}")).collect::<Vec<_>>().join(" ")
}
