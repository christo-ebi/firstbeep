//! Values that are worked out from others, such as `BUS_V * BUS_I`.
//!
//! Numbers, parameters, `+ - * /`, brackets, and `abs`, `min` and `max`. Nothing
//! else, so that everybody can read a formula in a mission file.

use super::Param;

/// Brackets in brackets. More would be a mistake, or an attack.
const DEEPEST: usize = 32;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Number(f64),
    Value(Param),
    Add,
    Subtract,
    Multiply,
    Divide,
    Negate,
    Abs,
    Min,
    Max,
}

/// Steps in the order in which they are carried out. Each takes the results it needs
/// from those before it.
#[derive(Clone, PartialEq, Debug)]
pub struct Formula {
    /// As it was written.
    pub text: &'static str,
    steps: Vec<Step>,
}

impl Formula {
    /// `find` knows the parameters. An error says what is wrong, for people.
    pub fn read(text: &'static str, find: impl Fn(&str) -> Result<Param, String>) -> Result<Formula, String> {
        let mut reader = Reader { rest: text, steps: vec![], depth: 0, find };
        reader.sum()?;
        match reader.rest.trim_start() {
            "" => Ok(Formula { text, steps: reader.steps }),
            rest => Err(format!("\"{rest}\" was not expected here")),
        }
    }

    /// Parameters that it needs.
    pub fn params(&self) -> impl Iterator<Item = Param> {
        self.steps.iter().filter_map(|step| match step {
            Step::Value(param) => Some(*param),
            _ => None,
        })
    }

    /// The result, or not a number if any value is missing.
    pub fn result(&self, value: impl Fn(Param) -> f64) -> f64 {
        let mut stack: Vec<f64> = Vec::with_capacity(self.steps.len());
        for step in &self.steps {
            let mut pop = || stack.pop().unwrap_or(f64::NAN);
            let result = match step {
                Step::Number(number) => *number,
                Step::Value(param) => value(*param),
                Step::Negate => -pop(),
                Step::Abs => pop().abs(),
                two => {
                    let (b, a) = (pop(), pop());
                    match two {
                        _ if a.is_nan() || b.is_nan() => f64::NAN,
                        Step::Add => a + b,
                        Step::Subtract => a - b,
                        Step::Multiply => a * b,
                        Step::Divide => a / b,
                        Step::Min => a.min(b),
                        _ => a.max(b),
                    }
                }
            };
            // Divided by zero is no value either, also where the rest would hide it.
            stack.push(if result.is_finite() { result } else { f64::NAN });
        }
        stack.pop().unwrap_or(f64::NAN)
    }
}

struct Reader<F> {
    rest: &'static str,
    steps: Vec<Step>,
    depth: usize,
    find: F,
}

impl<F: Fn(&str) -> Result<Param, String>> Reader<F> {
    /// Takes a sign if it comes next.
    fn take(&mut self, sign: char) -> bool {
        match self.rest.trim_start().strip_prefix(sign) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn need(&mut self, sign: char) -> Result<(), String> {
        if self.take(sign) { Ok(()) } else { Err(format!("A \"{sign}\" is missing in the formula")) }
    }

    fn sum(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err("The formula has too many brackets".into());
        }
        self.product()?;
        loop {
            let step = if self.take('+') {
                Step::Add
            } else if self.take('-') {
                Step::Subtract
            } else {
                self.depth -= 1;
                return Ok(());
            };
            self.product()?;
            self.steps.push(step);
        }
    }

    fn product(&mut self) -> Result<(), String> {
        self.factor()?;
        loop {
            let step = if self.take('*') {
                Step::Multiply
            } else if self.take('/') {
                Step::Divide
            } else {
                return Ok(());
            };
            self.factor()?;
            self.steps.push(step);
        }
    }

    fn factor(&mut self) -> Result<(), String> {
        let mut is_negative = false;
        while self.take('-') {
            is_negative = !is_negative;
        }
        if self.take('(') {
            self.sum()?;
            self.need(')')?;
        } else {
            self.word()?;
        }
        if is_negative {
            self.steps.push(Step::Negate);
        }
        Ok(())
    }

    /// A number, a parameter, or a function with its values.
    fn word(&mut self) -> Result<(), String> {
        let text = self.rest.trim_start();
        let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
        let end = text.find(|c| !is_part(c)).unwrap_or(text.len());
        let (word, rest) = text.split_at_checked(end).unwrap_or((text, ""));
        if word.is_empty() {
            return Err("The formula ends too early, or has a sign too many".into());
        }
        self.rest = rest;
        if word.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            let number = word.parse().map_err(|_| format!("\"{word}\" is not a number"))?;
            self.steps.push(Step::Number(number));
            return Ok(());
        }
        let function = match word {
            "abs" => Some((Step::Abs, 1)),
            "min" => Some((Step::Min, 2)),
            "max" => Some((Step::Max, 2)),
            _ => None,
        };
        let Some((step, count)) = function.filter(|_| self.rest.trim_start().starts_with('(')) else {
            self.steps.push(Step::Value((self.find)(word)?));
            return Ok(());
        };
        self.need('(')?;
        for i in 0..count {
            if i > 0 {
                self.need(',')?;
            }
            self.sum()?;
        }
        self.need(')')?;
        self.steps.push(step);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::demo::params::{BUS_I, BUS_V};

    fn read(text: &'static str) -> Result<Formula, String> {
        Formula::read(text, |name| match name {
            "V" => Ok(BUS_V),
            "EPS.I" => Ok(BUS_I),
            _ => Err(format!("There is no parameter \"{name}\"")),
        })
    }

    fn result(text: &'static str) -> f64 {
        read(text).unwrap().result(|param| if param == BUS_V { 28.0 } else { 2.0 })
    }

    #[test]
    fn works_things_out_in_the_usual_order() {
        assert_eq!(result("V * EPS.I"), 56.0);
        assert_eq!(result("1 + 2 * 3 - 4 / 2"), 5.0);
        assert_eq!(result("(1 + 2) * -3"), -9.0);
        assert_eq!(result("10 - 3 - 2"), 5.0);
        assert_eq!(result("max(abs(-V), 3) - min(1, 0.5)"), 27.5);
        assert_eq!(result("--2"), 2.0);
    }

    #[test]
    fn without_all_values_there_is_no_result() {
        let power = read("V * EPS.I").unwrap();
        assert!(power.result(|param| if param == BUS_V { f64::NAN } else { 2.0 }).is_nan());
        assert!(read("max(V, 3)").unwrap().result(|_| f64::NAN).is_nan());
        assert!(read("1 / (V - V)").unwrap().result(|_| 1.0).is_nan());
        assert_eq!(power.params().collect::<Vec<_>>(), [BUS_V, BUS_I]);
    }

    #[test]
    fn mistakes_are_named() {
        for (text, expected) in [
            ("", "ends too early"),
            ("V *", "ends too early"),
            ("V V", "not expected"),
            ("(V", "\")\" is missing"),
            ("max(V)", "\",\" is missing"),
            ("X + 1", "no parameter \"X\""),
            ("1.2.3", "not a number"),
        ] {
            let found = read(text).unwrap_err();
            assert!(found.contains(expected), "{text}: {found}");
        }
        let deep: &'static str = Box::leak("(".repeat(5000).into_boxed_str());
        assert!(read(deep).unwrap_err().contains("too many brackets"));
    }
}
