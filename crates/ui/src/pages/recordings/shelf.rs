//! What the server says about recordings.

use firstbeep_core::format;
use firstbeep_core::traffic::size_text;
use leptos::prelude::*;

use crate::link::fetch_text;
use crate::state::use_ctx;

/// Longest part that is shown at once, in seconds.
const PART: u64 = 4 * 3600;
/// How often the list is asked for, in seconds.
const EVERY: f64 = 5.0;
const DAY: f64 = 86_400.0;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Recording {
    pub name: String,
    pub from: f64,
    pub to: f64,
    pub records: u64,
    pub bytes: u64,
    /// Records and datagrams that are known to be missing.
    pub lost: u64,
    /// It was never closed.
    pub is_open: bool,
    pub title: String,
    pub mission: String,
}

impl Recording {
    /// Reads a line of the server's list.
    fn read(line: &str) -> Option<Recording> {
        let mut cells = line.split('\t');
        let name = cells.next()?.to_string();
        let mut number = || cells.next()?.parse::<f64>().ok();
        Some(Recording {
            name,
            from: number()?,
            to: number()?,
            records: number()? as u64,
            bytes: number()? as u64,
            lost: number()? as u64,
            is_open: number()? == 1.0,
            title: cells.next()?.into(),
            mission: cells.next()?.into(),
        })
    }

    pub fn length(&self) -> f64 {
        (self.to - self.from).max(0.0)
    }

    /// Where each part starts, in seconds after the beginning.
    pub fn parts(&self) -> impl Iterator<Item = u64> + use<> {
        (0..=self.length() as u64 / PART).map(|part| part * PART)
    }

    /// When it began, down to the minute.
    pub fn begin(&self) -> String {
        minute(self.from)
    }

    /// What a person called it, otherwise when it began.
    pub fn label(&self) -> String {
        if self.title.is_empty() { self.begin() } else { self.title.clone() }
    }

    pub fn is_imported(&self) -> bool {
        self.name.contains("-imported")
    }
}

/// Such as `2026-12-31 03:58 UTC`.
pub fn minute(t: f64) -> String {
    let stamp = format::stamp(t).replace('T', " ");
    format!("{} UTC", stamp.rsplit_once(':').map_or(stamp.as_str(), |(minute, _)| minute))
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Recorder {
    Recording,
    /// By a person.
    Stopped,
    /// It runs, but cannot store anything.
    Failing,
    #[default]
    Gone,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Shelf {
    pub folder: String,
    /// Where recordings go unless a person chose another folder.
    pub usual: String,
    /// The folder that was chosen, if it cannot be used.
    pub missing: String,
    /// Bytes left on the disk.
    pub free: u64,
    pub recorder: Recorder,
    /// This device may start, stop, name and delete.
    pub can_change: bool,
    /// This device may choose the folder too.
    pub can_move: bool,
    /// The one being recorded, or the last one.
    pub present: Option<Recording>,
    pub earlier: Vec<Recording>,
}

impl Shelf {
    fn read(text: &str) -> Shelf {
        let (facts, list) = text.split_once("\n\n").unwrap_or((text, ""));
        let fact = |name: &str| {
            let value = facts.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix('\t'));
            value.unwrap_or_default().to_string()
        };
        let name = fact("present");
        let (present, earlier): (Vec<_>, Vec<_>) =
            list.lines().filter_map(Recording::read).partition(|recording| recording.name == name);
        Shelf {
            folder: fact("folder"),
            usual: fact("usual"),
            missing: fact("missing"),
            free: fact("free").parse().unwrap_or_default(),
            recorder: match fact("state").as_str() {
                "recording" => Recorder::Recording,
                "stopped" => Recorder::Stopped,
                "failing" => Recorder::Failing,
                _ => Recorder::Gone,
            },
            can_change: fact("can-change") == "1",
            can_move: fact("can-move") == "1",
            present: present.into_iter().next(),
            earlier,
        }
    }

    /// The space that is left, and how long it lasts at the present rate.
    pub fn room(&self) -> String {
        let free = format!("{} free", size_text(self.free as f64));
        let Some(present) = self.present.as_ref().filter(|r| r.length() > 60.0 && r.bytes > 0) else { return free };
        let days = self.free as f64 / (present.bytes as f64 / present.length()) / DAY;
        let lasts = match days {
            d if d > 365.0 => "more than a year".to_string(),
            d if d >= 2.0 => format!("about {d:.0} days"),
            d => format!("about {:.0} hours", d * 24.0),
        };
        format!("{free}, enough for {lasts} at this rate")
    }

    /// The disk will be full before long.
    pub fn is_nearly_full(&self) -> bool {
        self.free < 2_000_000_000
    }
}

/// What the page knows, and the way to ask again.
#[derive(Clone, Copy)]
pub struct ShelfState {
    /// None until the server has answered.
    pub shelf: RwSignal<Option<Shelf>>,
    pub is_missing: RwSignal<bool>,
    is_asking: StoredValue<bool>,
    asked_at: StoredValue<f64>,
}

impl ShelfState {
    pub fn new() -> ShelfState {
        let ctx = use_ctx();
        let state = ShelfState {
            shelf: RwSignal::new(None),
            is_missing: RwSignal::new(false),
            is_asking: StoredValue::new(false),
            asked_at: StoredValue::new(f64::NEG_INFINITY),
        };
        // At once if the recording has started or stopped somewhere else.
        let recorder = Memo::new(move |_| ctx.link.with(|link| (link.is_recording, link.is_stopped)));
        Effect::new(move |before: Option<(bool, bool)>| {
            ctx.now.track();
            let now = recorder.get();
            let is_due = crate::browser::own_clock() - state.asked_at.get_value() >= EVERY;
            if is_due || before != Some(now) {
                state.ask();
            }
            now
        });
        state
    }

    pub fn ask(self) {
        if self.is_asking.get_value() {
            return;
        }
        self.is_asking.set_value(true);
        self.asked_at.set_value(crate::browser::own_clock());
        leptos::task::spawn_local(async move {
            let text = fetch_text("/recordings.txt").await;
            // The page may be gone by now.
            let _ = self.is_asking.try_set_value(false);
            let new = text.map(|text| Shelf::read(&text));
            let Some(is_known) = self.shelf.try_with_untracked(Option::is_some) else { return };
            self.is_missing.set(new.is_none() && !is_known);
            if new.is_some() && self.shelf.with_untracked(|old| *old != new) {
                self.shelf.set(new);
            }
        });
    }

    /// One part of it, which changes only when that part does.
    pub fn part<T: PartialEq + Clone + Send + Sync + 'static>(self, of: fn(&Shelf) -> T) -> Memo<Option<T>> {
        Memo::new(move |_| self.shelf.with(|shelf| shelf.as_ref().map(of)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "folder\t/a b\nusual\t/u\nmissing\t\nfree\t86400000000\npresent\tb.db\nstate\tstopped\n\
                        can-change\t1\ncan-move\t0\n\nb.db\t0\t86400\t7\t1000000000\t0\t1\t\tFlatSat\n\
                        a-imported.db\t1000.5\t30000\t77\t5\t3\t0\tRun 1\t\nnonsense\t1\n";

    #[test]
    fn the_list_is_read_and_long_recordings_have_parts() {
        let shelf = Shelf::read(TEXT);
        assert_eq!((shelf.folder.as_str(), shelf.recorder, shelf.can_move), ("/a b", Recorder::Stopped, false));
        assert_eq!(shelf.present.as_ref().unwrap().label(), "1970-01-01 00:00 UTC");
        let [earlier] = &shelf.earlier[..] else { panic!() };
        assert_eq!((earlier.label().as_str(), earlier.lost, earlier.is_imported()), ("Run 1", 3, true));
        assert_eq!(earlier.parts().collect::<Vec<_>>(), [0, 14_400, 28_800]);
        assert_eq!(Shelf::read(""), Shelf::default());
    }

    #[test]
    fn the_space_left_is_told_as_time() {
        let mut shelf = Shelf::read(TEXT);
        // One gigabyte a day.
        assert!(shelf.room().ends_with("about 86 days at this rate"), "{}", shelf.room());
        shelf.free = 1_000_000_000;
        assert!(shelf.room().contains("about 24 hours") && shelf.is_nearly_full());
        shelf.present = None;
        assert!(shelf.room().ends_with("free"));
    }
}
