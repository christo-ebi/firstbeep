use crate::mission::{Param, Subsystem};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Comparison {
    Above,
    Below,
    Equal,
}

/// Something that can be true of a parameter: `EPS.BUS_V < 27`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Condition {
    pub param: Param,
    pub comparison: Comparison,
    pub value: f64,
}

impl Condition {
    /// Missing data never satisfies a condition.
    pub fn holds(&self, value: f64) -> bool {
        match self.comparison {
            Comparison::Above => value > self.value,
            Comparison::Below => value < self.value,
            Comparison::Equal => (value - self.value).abs() <= 0.5 * 10f64.powi(-(self.param.decimals as i32)),
        }
    }

    /// In words, for people.
    pub fn text(&self) -> String {
        let comparison = match self.comparison {
            Comparison::Above => "above",
            Comparison::Below => "below",
            Comparison::Equal => "equal to",
        };
        format!("{} {comparison} {}", self.param.name, self.param.text(self.value))
    }

    /// Text that reads back as the same condition.
    pub fn source(&self) -> String {
        let sign = match self.comparison {
            Comparison::Above => ">",
            Comparison::Below => "<",
            Comparison::Equal => "=",
        };
        let state = self.param.states.get(self.value as usize);
        let value = state.map_or_else(|| self.value.to_string(), |s| s.to_string());
        format!("{} {sign} {value}", self.param.path())
    }

    /// Reads `BUS_V < 27` from its three words.
    pub(super) fn read(words: &[String], subsystem: Option<Subsystem>) -> Result<Condition, String> {
        let param = find_param(words.first().ok_or("Name a parameter, such as BUS_V")?, subsystem)?;
        let comparison = match words.get(1).map(String::as_str) {
            Some(">") => Comparison::Above,
            Some("<") => Comparison::Below,
            Some("=") => Comparison::Equal,
            _ => return Err(format!("Add >, < or = after {}", param.id)),
        };
        Condition::new(param, comparison, words.get(2).ok_or("Add a value to compare with")?)
    }

    /// Compares with a number, or with the name of a state.
    pub fn new(param: Param, comparison: Comparison, text: &str) -> Result<Condition, String> {
        let value = if param.is_number() {
            let number = text.parse::<f64>().ok().filter(|v| v.is_finite());
            number.ok_or_else(|| format!("{text} is not a number"))?
        } else if comparison != Comparison::Equal {
            return Err(format!("Use = with {}", param.id));
        } else {
            let state = param.states.iter().position(|s| s.eq_ignore_ascii_case(text));
            state.ok_or_else(|| format!("{} is one of {}", param.id, param.states.join(", ")))? as f64
        };
        Ok(Condition { param, comparison, value })
    }
}

/// Splits a condition into words, with or without spaces around the sign.
pub(super) fn condition_words(text: &str) -> Vec<String> {
    let spaced = ['<', '>', '='].iter().fold(text.to_string(), |t, sign| t.replace(*sign, &format!(" {sign} ")));
    spaced.split_whitespace().map(str::to_string).collect()
}

/// Finds a parameter by `SUBSYSTEM.ID`, `SUBSYSTEM.APP.ID`, or its ID alone. The last is
/// looked for on `subsystem` first and must otherwise be unique.
pub fn find_param(name: &str, subsystem: Option<Subsystem>) -> Result<Param, String> {
    let unknown = || format!("No parameter called {name}");
    if name.contains('.') {
        return Param::by_path(name).ok_or_else(unknown);
    }
    let found: Vec<Param> = Param::all().filter(|p| p.id.eq_ignore_ascii_case(name)).collect();
    if let Some(param) = found.iter().find(|p| Some(p.app.subsystem) == subsystem) {
        return Ok(*param);
    }
    match found.as_slice() {
        [param] => Ok(*param),
        [] => Err(unknown()),
        _ => Err(format!("{name} exists on several subsystems. Write it as SUBSYSTEM.{name}")),
    }
}
