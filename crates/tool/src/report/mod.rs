//! `firstbeep report`: writes what the tests, procedures and runsheets of a
//! recording showed, as one page that can be printed, mailed and kept.
//!
//! - `scripts`, `runs`: find what was carried out
//! - `replay`: reads the packets around each run
//! - `evidence`: what weakens it
//! - `requirements`: what it shows about each requirement
//! - `page`, `parts`: the page
//!
//! A report must never claim more than was shown. What ended in any other way
//! than well has a name of its own, and what is missing is said.

mod evidence;
mod page;
mod parts;
mod replay;
mod requirements;
mod run;
mod runs;
mod scripts;
#[cfg(test)]
mod tests;

use std::fs::File;
use std::path::Path;

use firstbeep_core::mission::{install, mission, standard};
use firstbeep_core::{format, run as core_run};
use firstbeep_link::folder::name_of;
use firstbeep_link::record::{now, seconds};
use firstbeep_link::{Reader, session};
use sha2::{Digest, Sha256};

use crate::check;
use crate::packet_counts::many;
use evidence::Losses;
use run::{Item, Standing};

/// Records that are read at a time. Fewer than the commands that a ground
/// session remembers, so that none is forgotten before it was looked at.
const PAGE: usize = 1_000;
const _: () = assert!(PAGE < firstbeep_core::limits::COMMANDS);

/// All that the page shows.
struct Report {
    /// What a person called the recording. Can be empty.
    title: String,
    recording: String,
    mission: &'static str,
    standard: &'static str,
    /// First and last moment of the recording.
    period: (f64, f64),
    made: f64,
    mission_sum: String,
    /// The checksum of the recording, or why there is none.
    recording_sum: String,
    items: Vec<Item>,
    /// Runs that could not be read.
    unreadable: usize,
    /// About one run only.
    is_single: bool,
    /// About the recording as a whole.
    remarks: Vec<String>,
}

pub fn run(session: &Path, page: &Path, number: Option<u64>) -> Result<(), String> {
    if page.exists() && page.canonicalize().ok() == session.canonicalize().ok() {
        return Err("The report would replace the recording".into());
    }
    let report = read(session, number)?;
    std::fs::write(page, page::write(&report)).map_err(|e| format!("{}: {e}", page.display()))?;
    println!("{}: {}", page.display(), report.headline());
    Ok(())
}

fn read(path: &Path, number: Option<u64>) -> Result<Report, String> {
    let explain = |e: session::Error| format!("{}: {e}", path.display());
    let recording_sum = checksum_of_file(path)?;
    let reader = Reader::open(path).map_err(explain)?;
    let kept = reader.file("mission.kdl").map_err(explain)?;
    let kept = kept.ok_or("No mission file was kept with this recording, so it cannot be reported on")?;
    install(check::read(&String::from_utf8_lossy(&kept), "the kept mission file")?);

    let mut items = scripts::find(&reader).map_err(explain)?;
    let runs::Found { items: more, unreadable } = runs::find(&reader).map_err(explain)?;
    items.extend(more);
    items.sort_by_key(|item| item.number);
    replay::plan(&reader, &mut items).map_err(explain)?;
    if let Some(number) = number {
        items.retain(|item| (item.number..=item.last).contains(&number));
        if items.is_empty() {
            return Err(format!("There is no test, procedure or runsheet with the number {number} in this recording"));
        }
    }
    replay::replay(&reader, &mut items).map_err(explain)?;
    let losses = Losses::read(&reader).map_err(explain)?;
    for item in &mut items {
        losses.tell(item);
        evidence::weigh_commands(item);
    }

    let mut remarks = reader.damage().map_err(explain)?;
    remarks.iter_mut().for_each(|damage| *damage = format!("The file is damaged: {damage}"));
    if number.is_none() && !unreadable.is_empty() {
        let first = unreadable.first().copied().unwrap_or_default();
        remarks.push(format!(
            "{} cannot be read with the kept mission file, and not shown here. The first is record {first}",
            many(unreadable.len() as u64, "procedure or runsheet")
        ));
    }
    remarks.extend(mission_changes(&reader, &items).map_err(explain)?);
    remarks.extend(losses.remarks());
    if losses.is_open() {
        remarks.push("The recording was not closed when this was written. It may still go on".into());
    }
    remarks.extend(evidence::limits());

    let title = reader.file("title").map_err(explain)?.unwrap_or_default();
    let (first, last) = reader.bounds().map_err(explain)?;
    let at =
        |before: u64| reader.records(before, 1).map(|records| records.first().map_or(0.0, |record| seconds(record.t)));
    Ok(Report {
        title: String::from_utf8_lossy(&title).trim().into(),
        recording: name_of(path),
        mission: mission().name,
        standard: standard().label(),
        period: (at(first.saturating_sub(1)).map_err(explain)?, at(last.saturating_sub(1)).map_err(explain)?),
        made: seconds(now()),
        mission_sum: hex(&Sha256::digest(&kept)),
        recording_sum,
        items,
        unreadable: if number.is_none() { unreadable.len() } else { 0 },
        is_single: number.is_some(),
        remarks,
    })
}

/// The recording has only the last mission file. Runs from before it may have
/// used another.
fn mission_changes(reader: &Reader, items: &[Item]) -> session::Result<Option<String>> {
    let kept = reader.kept_at("mission.kdl")?.unwrap_or_default();
    let before = items.iter().filter(|item| item.from < kept).count() as u64;
    Ok((before > 0).then(|| {
        format!(
            "The mission file was kept again at {} UTC, after {} had begun. If it was changed then, what is said \
             about packets, commands and procedures from before may not be right",
            format::stamp(seconds(kept)).replace('T', " "),
            many(before, "run")
        )
    }))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Has to be read before the database is opened, which can leave files beside it.
fn checksum_of_file(path: &Path) -> Result<String, String> {
    let explain = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut journal = path.as_os_str().to_owned();
    journal.push("-wal");
    if std::fs::metadata(journal).is_ok_and(|journal| journal.len() > 0) {
        return Ok("none, because the recording is still in use".into());
    }
    let mut sum = Sha256::new();
    std::io::copy(&mut File::open(path).map_err(explain)?, &mut sum).map_err(explain)?;
    Ok(hex(&sum.finalize()))
}

impl Report {
    /// How many runs went well, went wrong, and neither.
    fn counts(&self) -> (usize, usize, usize) {
        let count = |standing| self.items.iter().filter(|item| item.standing == standing).count();
        (count(Standing::Good), count(Standing::Bad), count(Standing::Open) + self.unreadable)
    }

    fn standing(&self) -> Standing {
        match self.counts() {
            (_, 1.., _) => Standing::Bad,
            (1.., 0, 0) => Standing::Good,
            _ => Standing::Open,
        }
    }

    /// The overall result in a few words.
    fn headline(&self) -> String {
        if let ([item], 0) = (&self.items[..], self.unreadable) {
            return item.result.clone();
        }
        let (good, bad, open) = self.counts();
        let all = good + bad + open;
        match (good, bad, open) {
            (0, 0, 0) => "Nothing was run".into(),
            (_, 0, 0) => format!("All {all} passed"),
            (_, bad, 0) => format!("{good} of {all} passed, {bad} failed"),
            (_, 0, open) => format!("{good} of {all} passed, {open} not concluded"),
            _ => format!("{good} of {all} passed, {bad} failed, {open} not concluded"),
        }
    }
}

/// Whether passing means that commands were completed.
fn proves_completion() -> bool {
    core_run::Procedure::proves_completion()
}
