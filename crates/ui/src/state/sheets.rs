use firstbeep_core::language::Runsheet;
use firstbeep_core::limits::RUNSHEET_LINES;
use firstbeep_core::mission::Param;
use leptos::prelude::*;

use super::Ctx;
use super::shared::renew_listeners;
use super::sheet_files::SheetFiles;

/// The saved runsheets.
#[derive(Clone, Copy)]
pub struct Sheets {
    pub all: RwSignal<Vec<Runsheet>>,
    /// The one that is open. If it does not exist, the first one is.
    selected: RwSignal<u32>,
    /// This device may change them. Set by [`Ctx`].
    pub can_change: RwSignal<bool>,
    /// Where they are kept.
    pub files: SheetFiles,
    /// State before the last deletion.
    before: RwSignal<Option<Vec<Runsheet>>>,
}

impl Sheets {
    pub(super) fn renew_listeners(self) {
        renew_listeners(self.all);
        renew_listeners(self.selected);
        renew_listeners(self.before);
        renew_listeners(self.can_change);
        self.files.renew_listeners();
    }

    pub(super) fn load() -> Sheets {
        Sheets {
            // The files arrive a little later.
            all: RwSignal::new(vec![]),
            selected: RwSignal::new(0),
            can_change: RwSignal::new(false),
            files: SheetFiles::new(),
            before: RwSignal::new(None),
        }
    }

    /// Keeps every change in files.
    pub(super) fn keep(self, ctx: Ctx) {
        Effect::new(move |_| {
            self.all.track();
            self.files.changed(ctx);
        });
    }

    pub fn open(self) -> Option<u32> {
        let selected = self.selected.get();
        self.all.with(|all| all.iter().find(|s| s.id == selected).or(all.first()).map(|s| s.id))
    }

    /// Where a runsheet is kept: its file, or its name before it has one. Runs
    /// refer to this.
    pub fn key(self, id: u32) -> String {
        let name = || self.get(id).map(|sheet| sheet.name).unwrap_or_default();
        self.files.name(id).unwrap_or_else(name)
    }

    pub fn select_key(self, key: &str) {
        let ids: Vec<u32> = self.all.with_untracked(|all| all.iter().map(|sheet| sheet.id).collect());
        if let Some(id) = untrack(|| ids.into_iter().find(|id| self.key(*id) == key)) {
            self.selected.set(id);
        }
    }

    pub fn select(self, id: u32) {
        self.selected.set(id);
    }

    pub fn get(self, id: u32) -> Option<Runsheet> {
        self.all.with(|all| all.iter().find(|s| s.id == id).cloned())
    }

    pub fn add(self, name: String, lines: Vec<String>, watch: Vec<Param>) {
        if !self.can_change.get_untracked() {
            return;
        }
        let id = self.next_id();
        self.before.set(None);
        self.all.update(|all| all.insert(0, Runsheet { id, name, lines, watch }));
        self.selected.set(id);
    }

    /// Numbers are not used twice, as records of a run refer to them.
    pub(super) fn next_id(self) -> u32 {
        let last = self.all.with_untracked(|all| all.iter().map(|s| s.id).max().unwrap_or(0));
        1 + last.max(self.selected.get_untracked()).max(self.files.last_id())
    }

    /// Changes a runsheet. Withdraws the undo, which would discard the change.
    pub fn edit(self, id: u32, change: impl FnOnce(&mut Runsheet)) {
        self.before.set(None);
        self.all.update(|all| {
            if let Some(sheet) = all.iter_mut().find(|s| s.id == id) {
                change(sheet);
            }
        });
    }

    pub fn delete_line(self, id: u32, line: usize) {
        let before = self.all.get_untracked();
        self.edit(id, |sheet| {
            if line < sheet.lines.len() {
                sheet.lines.remove(line);
            }
        });
        self.before.set(Some(before));
    }

    pub fn delete(self, id: u32) {
        self.before.set(Some(self.all.get_untracked()));
        self.all.update(|all| all.retain(|s| s.id != id));
    }

    pub fn can_undo(self) -> bool {
        self.before.with(Option::is_some)
    }

    pub fn undo(self) {
        if let Some(before) = self.before.get_untracked() {
            self.all.set(before);
            self.before.set(None);
        }
    }

    /// Adds a line to the open runsheet, and says where it went. `running` is
    /// the runsheet that must not change now.
    pub fn append(self, line: String, running: Option<String>) -> String {
        if !self.can_change.get_untracked() {
            return "Runsheets are changed on the computer that runs the server.".into();
        }
        let Some(open) = untrack(|| self.open()) else {
            self.add("New runsheet".into(), vec![line], vec![]);
            return "Added to “New runsheet”, line 1".into();
        };
        if running.is_some_and(|key| untrack(|| self.key(open)) == key) {
            return "That runsheet is running. Add it afterwards.".into();
        }
        let mut place = String::new();
        self.edit(open, |sheet| {
            if sheet.lines.len() < RUNSHEET_LINES {
                sheet.lines.push(line);
                place = format!("Added to “{}”, line {}", sheet.name, sheet.lines.len());
            } else {
                place = format!("“{}” is full", sheet.name);
            }
        });
        place
    }
}
