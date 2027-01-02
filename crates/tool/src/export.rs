//! `firstbeep export`: writes a recording as tables, for spreadsheets and scripts.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use firstbeep_core::format;
use firstbeep_core::mission::messages::{app_of, profile};
use firstbeep_core::mission::{install, packets};
use firstbeep_core::proto::Integrity;
use firstbeep_core::proto::packet::split;
use firstbeep_core::run::TestLine;
use firstbeep_core::wire;
use firstbeep_link::record::seconds;
use firstbeep_link::{Reader, Record, RecordKind};

use crate::check;

const PAGE: usize = 10_000;

pub fn run(session: &Path, folder: &Path, mission: Option<PathBuf>) -> Result<(), String> {
    let explain = |e: firstbeep_link::session::Error| format!("{}: {e}", session.display());
    let reader = Reader::open(session).map_err(explain)?;
    install(match mission {
        Some(path) => check::load(&path)?,
        None => {
            let kept = reader.file("mission.kdl").map_err(explain)?;
            let kept = kept.ok_or("No mission file was kept with this recording. Give one with --mission")?;
            check::read(&String::from_utf8_lossy(&kept), "the kept mission file")?
        }
    });
    if reader.is_cut().map_err(explain)? {
        eprintln!("The end of the recording is missing, so the last records are not in the tables");
    }
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut tables = Tables::create(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut after = 0;
    loop {
        let page = reader.records(after, PAGE).map_err(explain)?;
        let Some(last) = page.last() else { break };
        after = last.id;
        page.iter().try_for_each(|record| tables.add(record)).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    let [values, events, commands, tests] = tables.finish().map_err(|e| format!("{}: {e}", folder.display()))?;
    let place = folder.display();
    println!("{values} values, {events} events, {commands} commands and {tests} lines about tests in {place}");
    Ok(())
}

struct Table {
    file: BufWriter<File>,
    rows: u64,
}

impl Table {
    fn create(folder: &Path, name: &str, head: &str) -> std::io::Result<Table> {
        let mut file = BufWriter::new(File::create(folder.join(name))?);
        writeln!(file, "{head}")?;
        Ok(Table { file, rows: 0 })
    }

    fn row(&mut self, cells: &[&str]) -> std::io::Result<()> {
        self.rows += 1;
        let cells: Vec<String> = cells.iter().map(|cell| quoted(cell)).collect();
        writeln!(self.file, "{}", cells.join(","))
    }
}

/// A cell in the form that spreadsheets expect.
fn quoted(cell: &str) -> String {
    if cell.contains([',', '"', '\n', '\r']) { format!("\"{}\"", cell.replace('"', "\"\"")) } else { cell.into() }
}

struct Tables {
    values: Table,
    events: Table,
    commands: Table,
    tests: Table,
    /// The test that lines belong to.
    test: String,
    /// Who sends the next command.
    by: String,
}

impl Tables {
    fn create(folder: &Path) -> std::io::Result<Tables> {
        Ok(Tables {
            values: Table::create(folder, "values.csv", "received_utc,record,parameter,value,unit")?,
            events: Table::create(folder, "events.csv", "received_utc,record,app,severity,text")?,
            commands: Table::create(folder, "commands.csv", "sent_utc,record,command,bytes,sent_by")?,
            tests: Table::create(folder, "tests.csv", "time_utc,record,test,line,result,text,note")?,
            test: String::new(),
            by: String::new(),
        })
    }

    fn add(&mut self, record: &Record) -> std::io::Result<()> {
        let t = seconds(record.t);
        let day = format::stamp(t);
        let time = format!("{}T{}Z", day.split('T').next().unwrap_or_default(), format::clock_ms(t));
        let id = record.id.to_string();
        match record.kind {
            RecordKind::Telemetry => split(&record.bytes).try_for_each(|packet| self.add_packet(&time, &id, packet)),
            RecordKind::Command => {
                let request = wire::decode_command(&record.bytes);
                let request = request.map_or("not in the mission file".into(), |r| r.text());
                let by = std::mem::take(&mut self.by);
                self.commands.row(&[&time, &id, &request, &format::hex(&record.bytes), &by])
            }
            RecordKind::Test => {
                TestLine::read(&record.bytes).map_or(Ok(()), |line| self.add_test_line(&time, &id, line))
            }
            RecordKind::By => {
                self.by = String::from_utf8_lossy(&record.bytes).into_owned();
                Ok(())
            }
            RecordKind::Note => {
                // It has been signed too.
                self.by.clear();
                Ok(())
            }
            RecordKind::Run => Ok(()),
        }
    }

    fn add_test_line(&mut self, time: &str, id: &str, line: TestLine) -> std::io::Result<()> {
        let (line, result, text, note) = match line {
            TestLine::Started { file, name, about, .. } => {
                self.test = format!("{file}:{name}");
                (0, "started", about, String::new())
            }
            TestLine::Step { mark, line, text, note } => {
                (line, mark.map_or("", |ok| if ok { "ok" } else { "wrong" }), text, note)
            }
            TestLine::Asked(question) => (0, "asked", question, String::new()),
            TestLine::Answered(yes) => (0, "answered", if yes { "yes" } else { "no" }.into(), String::new()),
            TestLine::Ended { verdict, note } => (0, verdict.label(), "End".into(), note),
        };
        self.tests.row(&[time, id, &self.test, &line.to_string(), result, &text, &note])
    }

    fn add_packet(&mut self, time: &str, id: &str, packet: &[u8]) -> std::io::Result<()> {
        // Nothing in a damaged packet is believed.
        let reading = packets().read(packet).ok().filter(|r| r.integrity != Integrity::Wrong);
        let Some(reading) = reading else { return Ok(()) };
        for value in wire::report_values(packet, &reading) {
            let (param, shown) = (value.param, value.param.number(value.value));
            // Numbers in full, states by their name.
            let shown = match value.whole {
                Some(whole) if param.is_number() => whole.to_string(),
                None if param.is_number() => value.value.to_string(),
                // A state without a name, with all digits of its number.
                Some(whole) if shown.starts_with('?') => format!("? ({whole})"),
                _ => shown,
            };
            self.values.row(&[time, id, &param.path(), &shown, param.eng])?;
        }
        if let Some(event) = wire::read_event(packet, &reading) {
            let source = profile().event_source(&event, app_of(&reading.key));
            let app = source.app.map_or("unknown".into(), |app| app.label());
            self.events.row(&[time, id, &app, source.label, &event.text])?;
        }
        Ok(())
    }

    fn finish(mut self) -> std::io::Result<[u64; 4]> {
        for table in [&mut self.values, &mut self.events, &mut self.commands, &mut self.tests] {
            table.file.flush()?;
        }
        Ok([self.values.rows, self.events.rows, self.commands.rows, self.tests.rows])
    }
}
