//! Recordings that visitors can open. They were made with the real server, and
//! packed by `examples/pack.rs`.

use std::io::{self, BufRead, Read};

use firstbeep_link::Record;
use firstbeep_link::web::{ToScreen, Welcome};

/// A recording that is over.
pub struct Recording {
    /// As the real server would list it, see `sessions::as_text`.
    pub line: String,
    pub welcome: Welcome,
    records: Vec<Record>,
}

impl Recording {
    /// A line for the list, then the greeting and the records as messages.
    pub fn read(mut packed: &[u8]) -> io::Result<Recording> {
        let mut line = String::new();
        packed.read_line(&mut line)?;
        let wrong = || io::Error::other("this is no packed recording");
        let ToScreen::Welcome(welcome) = ToScreen::read_from(&mut packed)? else { return Err(wrong()) };
        let ToScreen::Records(records) = ToScreen::read_from(&mut packed.by_ref())? else { return Err(wrong()) };
        Ok(Recording { line: line.trim_end().into(), welcome, records })
    }

    pub fn name(&self) -> &str {
        &self.welcome.session
    }

    pub fn records(&self, after: u64, until: u64, count: usize) -> Vec<Record> {
        let wanted = self.records.iter().filter(|record| record.id > after && record.id <= until);
        wanted.take(count).cloned().collect()
    }
}

impl Recording {
    /// The name that a person gives it stands before the mission, in the last cell but one.
    pub fn rename(&mut self, title: &str) {
        let mut cells: Vec<String> = self.line.split('\t').map(str::to_string).collect();
        let at = cells.len().saturating_sub(2);
        cells.get_mut(at).into_iter().for_each(|cell| *cell = title.replace(['\t', '\n'], " "));
        self.line = cells.join("\t");
    }
}
