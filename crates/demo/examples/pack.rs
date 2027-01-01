//! Packs a recording of the real server, so that visitors of the demo can open it:
//!
//! ```text
//! cargo run -p firstbeep-demo --example pack -- <recording.db> <title> <packed.bin>
//! ```

use std::error::Error;
use std::path::Path;

use firstbeep_core::mission::file;
use firstbeep_link::control::Control;
use firstbeep_link::record::seconds;
use firstbeep_link::web::{ToScreen, VERSION, Welcome};
use firstbeep_link::{Reader, Record};

fn main() -> Result<(), Box<dyn Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [from, title, to] = words.as_slice() else {
        return Err("Usage: pack <recording.db> <title> <packed.bin>".into());
    };
    let reader = Reader::open(Path::new(from))?;
    let (first, last) = reader.bounds()?;
    let records = reader.records(first.saturating_sub(1), (last - first + 1) as usize)?;
    let text = |name| reader.file(name).map(|file| String::from_utf8_lossy(&file.unwrap_or_default()).into_owned());
    let mission = text("mission.kdl")?;
    let name = file::load(&mission).map_err(|problems| format!("{problems:?}"))?.name;
    let [Some(begin), Some(end)] = [records.first(), records.last()].map(|record: Option<&Record>| record.map(|r| r.t))
    else {
        return Err("The recording is empty".into());
    };
    // Where the demo is built, its folder has the name without the end.
    let session = Path::new(to).parent().and_then(Path::file_name).ok_or("It needs a folder")?;
    let session = session.to_string_lossy().into_owned();
    let bytes: usize = records.iter().map(|record| record.bytes.len() + 24).sum();
    let line =
        format!("{session}\t{}\t{}\t{}\t{bytes}\t0\t0\t{title}\t{name}\n", seconds(begin), seconds(end), records.len());
    let welcome = Welcome {
        version: VERSION,
        session,
        mission,
        bench: text("bench.kdl")?,
        shown_after: first - 1,
        pushed_after: last,
        last,
        clock: end,
        can_command: false,
        me: 0,
        can_take: false,
        control: Control::default(),
        user: String::new(),
        role: String::new(),
        is_past: true,
    };
    let parts = [line.into_bytes(), ToScreen::Welcome(welcome).to_bytes(), ToScreen::Records(records).to_bytes()];
    std::fs::write(to, parts.concat())?;
    Ok(())
}
