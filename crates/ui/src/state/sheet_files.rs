//! Keeps runsheets as files in the folder of the mission, through the server.
//!
//! Every screen has a copy to work on. A change is written a moment later, and
//! the server refuses it if the file is not what this screen believes it to be.
//! Then both are kept, so that nobody loses anything.

use std::collections::BTreeMap;
use std::time::Duration;

use firstbeep_core::language::Runsheet;
use leptos::prelude::*;

use super::shared::renew_listeners;
use super::storage::RECORD;
use super::{Ctx, Sheets};
use crate::link::{fetch_text, request};

/// Without changes for this long, they are written.
const PAUSE: Duration = Duration::from_millis(700);
/// Seconds until something that failed is tried again.
const TRY_AGAIN: f64 = 5.0;

/// What a file held when this screen last read or wrote it.
#[derive(Clone, PartialEq, Debug)]
struct Kept {
    file: String,
    text: String,
    /// The same as this screen would write it. People may write it differently.
    own: String,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Saved {
    Yes,
    /// Changes wait to be written.
    NotYet,
    /// Why not.
    No(String),
}

#[derive(Clone, Copy)]
pub struct SheetFiles {
    /// Files by the number of the runsheet.
    kept: StoredValue<BTreeMap<u32, Kept>>,
    pub saved: RwSignal<Saved>,
    /// The files have been read once.
    has_read: StoredValue<bool>,
    is_working: StoredValue<bool>,
    /// Something came up while it was working.
    has_more: StoredValue<bool>,
    /// Numbers the changes, so that a timer from an earlier one does nothing.
    change: StoredValue<u32>,
    failed_at: StoredValue<f64>,
}

impl SheetFiles {
    pub(super) fn new() -> SheetFiles {
        SheetFiles {
            kept: StoredValue::new(BTreeMap::new()),
            saved: RwSignal::new(Saved::Yes),
            has_read: StoredValue::new(false),
            is_working: StoredValue::new(false),
            has_more: StoredValue::new(false),
            change: StoredValue::new(0),
            failed_at: StoredValue::new(0.0),
        }
    }

    pub(super) fn renew_listeners(self) {
        renew_listeners(self.saved);
    }

    /// The last number that belongs to a file.
    pub(super) fn last_id(self) -> u32 {
        self.kept.with_value(|kept| kept.keys().last().copied().unwrap_or(0))
    }

    /// Name of the file of a runsheet, if it has one yet.
    pub fn name(self, id: u32) -> Option<String> {
        self.saved.track();
        self.kept.with_value(|kept| kept.get(&id).map(|kept| kept.file.clone()))
    }

    /// Something was changed here.
    pub(super) fn changed(self, ctx: Ctx) {
        if !self.has_read.get_value() || self.pending(ctx.sheets).is_empty() {
            return;
        }
        self.say(Saved::NotYet);
        self.change.update_value(|change| *change = change.wrapping_add(1));
        let mine = self.change.get_value();
        set_timeout(
            move || {
                if self.change.get_value() == mine {
                    self.sync(ctx);
                }
            },
            PAUSE,
        );
    }

    /// Called once a second.
    pub(super) fn try_again(self, ctx: Ctx, now: f64) {
        let has_failed = self.saved.with_untracked(|saved| matches!(saved, Saved::No(_)));
        if has_failed && now - self.failed_at.get_value() >= TRY_AGAIN {
            self.failed_at.set_value(now);
            self.sync(ctx);
        }
    }

    fn say(self, saved: Saved) {
        if self.saved.with_untracked(|before| *before != saved) {
            self.saved.set(saved);
        }
    }

    /// Reads the files and writes what was changed here.
    pub fn sync(self, ctx: Ctx) {
        if self.is_working.get_value() {
            return self.has_more.set_value(true);
        }
        self.is_working.set_value(true);
        leptos::task::spawn_local(async move {
            loop {
                self.has_more.set_value(false);
                let result = self.work(ctx).await;
                let has_failed = result.is_err();
                match result {
                    Ok(()) if self.pending(ctx.sheets).is_empty() => self.say(Saved::Yes),
                    Ok(()) => self.say(Saved::NotYet),
                    Err(why) => {
                        self.failed_at.set_value(ctx.now.get_untracked());
                        self.say(Saved::No(why));
                    }
                }
                if has_failed || !self.has_more.get_value() {
                    break;
                }
            }
            self.is_working.set_value(false);
        });
    }

    async fn work(self, ctx: Ctx) -> Result<(), String> {
        let list = fetch_text("/runsheets.txt").await.ok_or("There is no connection to the server")?;
        let files = list.split(RECORD).filter_map(|file| file.split_once('\n')).collect::<Vec<_>>();
        let mut kept = self.kept.get_value();
        let running = untrack(|| ctx.runs.active_sheet());
        let running = kept.iter().find(|(_, kept)| Some(&kept.file) == running.as_ref()).map(|(id, _)| *id);
        let mut all = ctx.sheets.all.get_untracked();
        let copies = merge(&mut all, &mut kept, &files, running, ctx.sheets.next_id());
        self.kept.set_value(kept);
        if ctx.sheets.all.with_untracked(|before| *before != all) {
            ctx.sheets.all.set(all);
        }
        for name in copies {
            let text = format!("“{name}” was changed on another screen as well. Yours is kept as a copy.");
            ctx.desk.show_message(text);
        }
        let can_change = ctx.sheets.can_change.get_untracked();
        self.has_read.set_value(true);
        if can_change {
            for change in self.pending(ctx.sheets) {
                self.write(change).await?;
            }
        }
        Ok(())
    }

    /// What has to be written.
    fn pending(self, sheets: Sheets) -> Vec<Change> {
        self.kept.with_value(|kept| sheets.all.with_untracked(|all| changes(all, kept)))
    }

    async fn write(self, change: Change) -> Result<(), String> {
        match change {
            Change::Write { id, file, before, text } => {
                let (was, old) = before.map_or((String::new(), String::new()), |kept| (kept.file, kept.text));
                let was = if was.is_empty() { String::new() } else { format!("?was={}", in_address(&was)) };
                let body = format!("{old}{RECORD}{text}");
                request("POST", &format!("/runsheets/{}{was}", in_address(&file)), Some(body.into())).await?;
                self.kept.update_value(|kept| {
                    kept.insert(id, Kept { file, own: text.clone(), text });
                });
            }
            Change::Delete { id, file, text } => {
                request("DELETE", &format!("/runsheets/{}", in_address(&file)), Some(text.into())).await?;
                self.kept.update_value(|kept| {
                    kept.remove(&id);
                });
            }
        }
        Ok(())
    }
}

fn in_address(name: &str) -> String {
    js_sys::encode_uri_component(name).into()
}

#[derive(Clone, PartialEq, Debug)]
enum Change {
    Write { id: u32, file: String, before: Option<Kept>, text: String },
    Delete { id: u32, file: String, text: String },
}

/// What differs between the runsheets here and their files.
fn changes(all: &[Runsheet], kept: &BTreeMap<u32, Kept>) -> Vec<Change> {
    let mut taken: Vec<String> = kept.values().map(|kept| kept.file.clone()).collect();
    let mut changes = vec![];
    for sheet in all {
        let text = sheet.to_text().replace(RECORD, " ");
        let before = kept.get(&sheet.id).cloned();
        if before.as_ref().is_some_and(|kept| kept.own == text) {
            continue;
        }
        // The file goes by the name of the runsheet. One that people named
        // themselves keeps its name until the runsheet gets another.
        let old_name = before.as_ref().and_then(|kept| Runsheet::from_text(&kept.text, 0, stem(&kept.file)).ok());
        let file = match &before {
            Some(kept) if old_name.is_some_and(|old| old.name == sheet.name) => kept.file.clone(),
            _ => free_name(&sheet.name, &taken),
        };
        taken.push(file.clone());
        changes.push(Change::Write { id: sheet.id, file, before, text });
    }
    let is_gone = |id: &u32| all.iter().all(|sheet| sheet.id != *id);
    let gone = kept.iter().filter(|(id, _)| is_gone(id));
    changes.extend(gone.map(|(id, kept)| Change::Delete { id: *id, file: kept.file.clone(), text: kept.text.clone() }));
    changes
}

fn stem(file: &str) -> &str {
    file.strip_suffix(".txt").unwrap_or(file)
}

/// `Heater check` becomes `heater-check.txt`, or `heater-check-2.txt`.
fn free_name(name: &str, taken: &[String]) -> String {
    let plain: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let words: Vec<String> = plain.split_whitespace().map(str::to_lowercase).collect();
    let base: String = if words.is_empty() { "runsheet".into() } else { words.join("-").chars().take(40).collect() };
    let names = (1..).map(|n| if n == 1 { format!("{base}.txt") } else { format!("{base}-{n}.txt") });
    let is_free = |name: &String| !taken.iter().any(|taken| taken.eq_ignore_ascii_case(name));
    names.into_iter().find(is_free).unwrap_or(base)
}

/// Takes in the files as they are now. Returns the names of runsheets that were
/// changed both here and elsewhere, and are kept twice.
fn merge(
    all: &mut Vec<Runsheet>,
    kept: &mut BTreeMap<u32, Kept>,
    files: &[(&str, &str)],
    running: Option<u32>,
    mut next_id: u32,
) -> Vec<String> {
    let mut copies = vec![];
    let is_changed = |all: &[Runsheet], id: u32, kept: &Kept| {
        all.iter().find(|sheet| sheet.id == id).is_some_and(|sheet| sheet.to_text() != kept.own)
    };
    for (file, text) in files {
        let known = kept.iter().find(|(_, kept)| kept.file == *file).map(|(id, kept)| (*id, kept.clone()));
        if known.as_ref().is_some_and(|(id, kept)| kept.text == *text || running == Some(*id)) {
            continue;
        }
        let Ok(mut sheet) = Runsheet::from_text(text, next_id, stem(file)) else { continue };
        let new = Kept { file: (*file).into(), text: (*text).into(), own: sheet.to_text() };
        match known {
            Some((id, old)) if !is_changed(all, id, &old) => {
                sheet.id = id;
                kept.insert(id, new);
                all.iter_mut().filter(|own| own.id == id).for_each(|own| own.clone_from(&sheet));
                continue;
            }
            // From now on the one from here is a runsheet of its own.
            Some((id, _)) => {
                kept.remove(&id);
                for own in all.iter_mut().filter(|own| own.id == id) {
                    copies.push(own.name.clone());
                    own.name = format!("{} copy", own.name);
                }
            }
            None => {}
        }
        kept.insert(next_id, new);
        all.push(sheet);
        next_id += 1;
    }
    let gone = |kept: &Kept| files.iter().all(|(file, _)| kept.file != *file);
    let gone: Vec<u32> = kept.iter().filter(|(_, kept)| gone(kept)).map(|(id, _)| *id).collect();
    for id in gone {
        if let Some(old) = kept.remove(&id)
            && !is_changed(all, id, &old)
            && running != Some(id)
        {
            all.retain(|sheet| sheet.id != id);
        }
    }
    copies
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: (&str, &str) = ("a.txt", "runsheet: A\nwait 1s\n");
    const B: (&str, &str) = ("by hand.txt", "\nwait 2s\n\n");

    /// A screen that has read these files.
    fn read(files: &[(&str, &str)]) -> (Vec<Runsheet>, BTreeMap<u32, Kept>) {
        let (mut all, mut kept) = (vec![], BTreeMap::new());
        assert!(merge(&mut all, &mut kept, files, None, 1).is_empty());
        (all, kept)
    }

    fn names(all: &[Runsheet]) -> Vec<&str> {
        all.iter().map(|sheet| sheet.name.as_str()).collect()
    }

    #[test]
    fn reading_changes_no_file_however_it_was_written() {
        let (all, kept) = read(&[A, B]);
        assert_eq!(names(&all), ["A", "by hand"]);
        assert_eq!(changes(&all, &kept), []);
    }

    #[test]
    fn changes_here_are_written_with_what_was_there_before() {
        let (mut all, kept) = read(&[A, B]);
        all[1].lines.push("wait 3s".into());
        let [Change::Write { file, before, text, .. }] = &changes(&all, &kept)[..] else { panic!() };
        assert_eq!((file.as_str(), before.as_ref().unwrap().text.as_str()), (B.0, B.1));
        assert_eq!(text, "runsheet: by hand\nwait 2s\nwait 3s\n");
        // Another name gives another file, but never one that is there already.
        all[1].name = "A".into();
        assert!(matches!(&changes(&all, &kept)[..], [Change::Write { file, .. }] if file == "a-2.txt"));
        all.remove(0);
        assert!(matches!(&changes(&all, &kept)[1], Change::Delete { file, .. } if file == "a.txt"));
        assert_eq!(free_name("Heater & XBT: 2 W!", &[]), "heater-xbt-2-w.txt");
        assert_eq!(free_name("…", &[]), "runsheet.txt");
    }

    #[test]
    fn changes_elsewhere_are_taken_over() {
        let (mut all, mut kept) = read(&[A, B]);
        let new = ("a.txt", "runsheet: A\nwait 9s\n");
        assert!(merge(&mut all, &mut kept, &[new, ("c.txt", "wait 3s")], None, 3).is_empty());
        assert_eq!((names(&all), all[0].id, all[0].lines[0].as_str()), (vec!["A", "c"], 1, "wait 9s"));
        assert_eq!(changes(&all, &kept), []);
        // Not while it runs.
        merge(&mut all, &mut kept, &[A, ("c.txt", "wait 3s")], Some(1), 4);
        assert_eq!(all[0].lines[0], "wait 9s");
    }

    #[test]
    fn nothing_is_lost_when_two_people_change_the_same() {
        let (mut all, mut kept) = read(&[A]);
        all[0].lines[0] = "wait 5s".into();
        let copies = merge(&mut all, &mut kept, &[("a.txt", "runsheet: A\nwait 9s\n")], None, 2);
        assert_eq!((copies, names(&all)), (vec!["A".to_string()], vec!["A copy", "A"]));
        assert_eq!((all[0].lines[0].as_str(), all[1].lines[0].as_str()), ("wait 5s", "wait 9s"));
        assert!(
            matches!(&changes(&all, &kept)[..], [Change::Write { file, before: None, .. }] if file == "a-copy.txt")
        );
        // Deleted elsewhere, but changed here.
        let (mut all, mut kept) = read(&[A]);
        all[0].lines[0] = "wait 5s".into();
        merge(&mut all, &mut kept, &[], None, 2);
        assert!(matches!(&changes(&all, &kept)[..], [Change::Write { before: None, .. }]));
    }
}
