//! Lists and files that the app asks for. The counterpart of `recordings` and
//! `mission_folder` in the real server. Files are kept in the browser.

use std::collections::BTreeMap;

use firstbeep_core::language::examples;
use firstbeep_core::mission::{Layout, mission};
use firstbeep_link::web::ToScreen;

use crate::server::{SESSION, Server};

/// Stands between texts, and in none of them.
const RECORD: char = '\u{1e}';
const BENCH: &str = "bench.kdl";
const ALERTS: &str = "alerts.txt";
const RUNSHEETS: &str = "runsheets/";
/// The name of the present recording.
const TITLE: &str = "title";

/// What the server answers, as the codes of HTTP have it.
pub struct Reply {
    pub status: u16,
    pub text: String,
}

const DONE: u16 = 204;
const CONFLICT: u16 = 409;

fn refuse(text: &str) -> Reply {
    Reply { status: CONFLICT, text: text.into() }
}

/// Files next to the mission file, by their names.
pub struct Files {
    all: BTreeMap<String, String>,
    has_changed: bool,
}

impl Files {
    /// Reads what [`Files::take_changes`] gave. The first time, the examples of
    /// the demo mission are there.
    pub fn new(saved: &str) -> Files {
        let read = |file: &str| file.split_once('\n').map(|(name, text)| (name.to_string(), text.to_string()));
        let mut all: BTreeMap<String, String> = saved.split(RECORD).filter_map(read).collect();
        if saved.is_empty() {
            let file = |name: &str| format!("{RUNSHEETS}{}.txt", name.to_lowercase().replace(' ', "-"));
            all.extend(examples().iter().map(|sheet| (file(&sheet.name), sheet.to_text())));
        }
        Files { all, has_changed: false }
    }

    pub fn take_changes(&mut self) -> Option<String> {
        let all = || self.all.iter().map(|(name, text)| format!("{name}\n{text}")).collect::<Vec<_>>();
        // Never empty, or the examples would come back.
        std::mem::take(&mut self.has_changed).then(|| format!("-\n{RECORD}{}", all().join(&RECORD.to_string())))
    }

    fn get(&self, name: &str) -> &str {
        self.all.get(name).map_or("", String::as_str)
    }

    /// Without text, the file is removed.
    fn put(&mut self, name: &str, text: String) {
        self.has_changed = true;
        if text.is_empty() {
            self.all.remove(name);
        } else {
            self.all.insert(name.into(), text);
        }
    }

    pub fn bench(&self) -> &str {
        self.get(BENCH)
    }

    pub fn alerts(&self) -> &str {
        self.get(ALERTS)
    }

    pub fn keep_alerts(&mut self, text: String) {
        self.put(ALERTS, text);
    }

    fn runsheets(&self) -> String {
        let sheets = self.all.iter().filter_map(|(name, text)| Some((name.strip_prefix(RUNSHEETS)?, text)));
        sheets.map(|(name, text)| format!("{name}\n{text}")).collect::<Vec<_>>().join(&RECORD.to_string())
    }

    /// Changes a runsheet, if it still holds what the screen believes.
    fn save_runsheet(&mut self, name: &str, was: Option<&str>, body: &str) -> Reply {
        let Some((before, after)) = body.split_once(RECORD) else { return refuse("The old text is missing") };
        let (file, old) = (format!("{RUNSHEETS}{name}"), format!("{RUNSHEETS}{}", was.unwrap_or(name)));
        let is_same = self.get(&old) == before && (old == file || self.get(&file).is_empty());
        if !is_same {
            return refuse(&format!("{name} has been changed by someone else"));
        }
        if old != file {
            self.put(&old, String::new());
        }
        self.put(&file, after.into());
        Reply { status: DONE, text: String::new() }
    }

    fn delete_runsheet(&mut self, name: &str, before: &str) -> Reply {
        let file = format!("{RUNSHEETS}{name}");
        if self.get(&file) != before {
            return refuse(&format!("{name} has been changed by someone else"));
        }
        self.put(&file, String::new());
        Reply { status: DONE, text: String::new() }
    }
}

impl Server {
    /// Answers a request that is not about live data. `path` is decoded.
    pub fn request(&mut self, method: &str, path: &str, body: &str) -> Reply {
        let (path, was) = path.split_once("?was=").map_or((path, None), |(path, was)| (path, Some(was)));
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        let show = |text: String| Reply { status: 200, text };
        match (method, parts.as_slice()) {
            ("GET", ["sign-in"]) => show("open".into()),
            ("GET", ["tests.txt"]) => show(self.tests.clone()),
            ("GET", ["runsheets.txt"]) => show(self.files.runsheets()),
            ("GET", ["recordings.txt"]) => show(self.list_recordings()),
            ("POST", ["bench"]) => self.change_bench(body),
            ("POST", ["runsheets", name]) => self.sheets_change(|files| files.save_runsheet(name, was, body)),
            ("DELETE", ["runsheets", name]) => self.sheets_change(|files| files.delete_runsheet(name, body)),
            (_, ["recordings", rest @ ..]) => self.change_recordings(method, rest, body),
            _ => Reply { status: 404, text: "There is no such file".into() },
        }
    }

    fn sheets_change(&mut self, change: impl FnOnce(&mut Files) -> Reply) -> Reply {
        let reply = change(&mut self.files);
        if reply.status == DONE {
            self.post_all(&ToScreen::RunsheetsChanged);
        }
        reply
    }

    fn change_bench(&mut self, body: &str) -> Reply {
        let layout = if body.trim().is_empty() { Layout::everything() } else { Layout::read(body) };
        if layout.0.is_empty() {
            return refuse("Nothing of this is in the mission");
        }
        let new = layout.to_file().unwrap_or_default();
        self.files.put(BENCH, new.clone());
        self.post_all(&ToScreen::Bench(new));
        Reply { status: DONE, text: String::new() }
    }

    fn list_recordings(&self) -> String {
        let state = if self.is_stopped { "stopped" } else { "recording" };
        let facts = [
            ("folder", "In the memory of this browser tab"),
            ("usual", "In the memory of this browser tab"),
            ("missing", ""),
            ("free", "64000000000"),
            ("present", SESSION),
            ("state", state),
            ("can-change", "1"),
            ("can-move", "0"),
        ];
        let facts: String = facts.iter().map(|(name, value)| format!("{name}\t{value}\n")).collect();
        let craft = self.craft.lock();
        let title = self.files.get(TITLE);
        let present = format!(
            "{SESSION}\t{}\t{}\t{}\t{}\t0\t1\t{title}\t{}\n",
            craft.first_t,
            craft.now,
            craft.last,
            craft.bytes(),
            mission().name
        );
        let earlier: String = self.shelf.iter().map(|recording| format!("{}\n", recording.line)).collect();
        format!("{facts}\n{present}{earlier}")
    }

    fn change_recordings(&mut self, method: &str, parts: &[&str], body: &str) -> Reply {
        match (method, parts) {
            ("POST", ["stop"]) => self.is_stopped = true,
            ("POST", ["start"]) if self.is_stopped => self.is_stopped = false,
            ("POST", ["start"]) => {
                return refuse("The demo has only one recording. You can stop it, and start it again");
            }
            ("POST", [SESSION, "title"]) => self.files.put(TITLE, body.replace(['\t', '\n'], " ")),
            ("POST", [name, "title"]) => {
                let name = name.to_string();
                for recording in self.shelf.iter_mut().filter(|recording| recording.name() == name) {
                    recording.rename(body);
                }
            }
            ("DELETE", [name]) => {
                let name = name.to_string();
                self.shelf.retain(|recording| recording.name() != name);
            }
            ("POST", ["import"]) => return refuse("The demo cannot bring in recordings. The real FirstBeep can"),
            // Reports and tables of recordings that are over are files of the page.
            ("GET", _) => return refuse("The demo has reports and tables only for its earlier recordings"),
            _ => return refuse("The demo cannot do this. The real FirstBeep can"),
        }
        Reply { status: DONE, text: String::new() }
    }
}
