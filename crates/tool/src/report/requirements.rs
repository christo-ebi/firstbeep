//! Which requirements the runs are about, and what is shown about each.

use super::run::{Item, Standing};

/// The requirements that the title of a test names, such as `EPS-REQ-0121: the
/// heater draws current`.
pub fn in_title(title: &str) -> Vec<String> {
    let is_part = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    let first = title.split(':').next().filter(|first| first.len() < title.len()).unwrap_or_default().trim();
    let mut found: Vec<String> = vec![];
    for word in title.split(|c| !is_part(c)).map(|word| word.trim_matches(['.', '-', '_'])) {
        // Elsewhere, something like `X-57` may be the name of a part.
        let is_named = word.split('-').any(|part| part == "REQ") || word == first;
        if is_named && is_number(word) && !found.iter().any(|known| known == word) {
            found.push(word.into());
        }
    }
    found
}

/// Whether a word looks like the number of a requirement: capitals first, a
/// digit last, and a dash in between.
fn is_number(word: &str) -> bool {
    let is_plain = word.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "-_.".contains(c));
    is_plain
        && word.contains('-')
        && word.starts_with(|c: char| c.is_ascii_uppercase())
        && word.ends_with(|c: char| c.is_ascii_digit())
}

/// The requirements of a procedure. Several have commas between them.
pub fn listed(text: &str) -> Vec<String> {
    text.split([',', ';']).map(|word| word.trim().to_string()).filter(|word| !word.is_empty()).collect()
}

pub struct Requirement<'a> {
    pub name: &'a str,
    pub standing: Standing,
    /// All runs about it, oldest first.
    pub runs: Vec<&'a Item>,
}

impl Requirement<'_> {
    pub fn label(&self) -> &'static str {
        match self.standing {
            Standing::Good => "Verified",
            Standing::Bad => "Failed",
            Standing::Open => "Not concluded",
        }
    }

    /// Some runs did not pass, although later ones did.
    pub fn has_history(&self) -> bool {
        self.standing == Standing::Good && self.runs.iter().any(|run| run.standing != Standing::Good)
    }
}

/// What the runs show about each requirement. The last run of each test counts,
/// and all tests of a requirement have to pass.
pub fn judge(items: &[Item]) -> Vec<Requirement<'_>> {
    let mut names: Vec<&str> = items.iter().flat_map(|item| &item.requirements).map(String::as_str).collect();
    names.sort_unstable();
    names.dedup();
    let judged = names.into_iter().map(|name| {
        let runs: Vec<&Item> = items.iter().filter(|item| item.requirements.iter().any(|r| r == name)).collect();
        let is_last = |run: &&Item| {
            let same = |other: &&&Item| (other.kind, &other.place) == (run.kind, &run.place);
            runs.iter().rfind(same).is_some_and(|last| last.number == run.number)
        };
        let last: Vec<Standing> = runs.iter().copied().filter(is_last).map(|run| run.standing).collect();
        let standing = if last.contains(&Standing::Bad) {
            Standing::Bad
        } else if last.contains(&Standing::Open) {
            Standing::Open
        } else {
            Standing::Good
        };
        Requirement { name, standing, runs }
    });
    judged.collect()
}
