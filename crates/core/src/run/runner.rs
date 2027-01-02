//! Carries out what people ask for, one thing at a time. The server has one for
//! everyone. In the demonstration it is part of the page.

use super::{Action, Alert, ProcedureRun, QueueRun, Raised, Run, RunsheetRun, Task, procedures};
use crate::ground::Ground;
use crate::language::{Condition, Entry, Runsheet, read_entry, send_steps};
use crate::limits::ALERTS;
use crate::mission::Subsystem;

#[derive(Default)]
pub struct Runner {
    active: Option<Run>,
    pub alerts: Vec<Alert>,
    /// The second that alerts have looked at last.
    seen: f64,
}

/// Something that everyone has to know.
#[derive(Clone, PartialEq, Debug)]
pub enum News {
    Run(Box<Run>),
    Raised(Raised),
    /// The list of alerts, or whether they are active.
    Alerts,
}

impl Runner {
    /// What is being carried out.
    pub fn active(&self) -> Option<&Run> {
        self.active.as_ref()
    }

    /// Does what is asked. An error says why not.
    pub fn act(&mut self, action: Action, by: &str, now: f64) -> Result<News, String> {
        match action {
            Action::StartQueue { text, subsystem } => {
                let subsystem = Subsystem::by_key(&subsystem);
                let steps = match read_entry(&text, subsystem)? {
                    Entry::Queue(steps) => steps,
                    Entry::Command(request) => send_steps(request),
                    _ => return Err("This is no queue".into()),
                };
                let mut run = QueueRun::new(text, steps, now);
                run.subsystem = subsystem;
                self.start(by, Task::Queue(run))
            }
            Action::StartProcedure(id) => {
                let index = procedures().iter().position(|procedure| procedure.id == id);
                self.start(by, Task::Procedure(ProcedureRun::new(index.ok_or("There is no such procedure")?, now)?))
            }
            Action::StartSheet { key, lines, is_single, text } => {
                let sheet = Runsheet::from_text(&text, 0, "Runsheet")?;
                self.start(by, Task::Sheet(RunsheetRun::new(key, &sheet, &lines, is_single, now)?))
            }
            Action::Stop => {
                let mut run = self.active.take().ok_or("Nothing is running")?;
                run.stop(now);
                if !by.is_empty() && by != run.by {
                    run.note = format!("Stopped by {by}");
                }
                Ok(News::Run(run.into()))
            }
            Action::Pause => self.steer(RunsheetRun::pause),
            Action::GoOn { is_single } => self.steer(|run| run.resume(is_single, now)),
            Action::Skip => self.steer(|run| run.skip(now)),
            Action::AddAlert(text) => {
                let condition = read_condition(&text)?;
                if self.alerts.len() >= ALERTS {
                    return Err(format!("There can be {ALERTS} alerts"));
                }
                if self.alerts.iter().all(|alert| alert.condition != condition) {
                    self.alerts.push(Alert::new(condition));
                }
                Ok(News::Alerts)
            }
            Action::RemoveAlert(text) => {
                let condition = read_condition(&text)?;
                self.alerts.retain(|alert| alert.condition != condition);
                Ok(News::Alerts)
            }
        }
    }

    fn start(&mut self, by: &str, what: Task) -> Result<News, String> {
        if let Some(run) = &self.active {
            return Err(format!("The {} is running. Stop it first, or wait", run.title()));
        }
        let run = Run::new(by.into(), what);
        self.active = Some(run.clone());
        Ok(News::Run(run.into()))
    }

    fn steer(&mut self, change: impl FnOnce(&mut RunsheetRun)) -> Result<News, String> {
        match self.active.as_mut() {
            Some(run) => {
                let Task::Sheet(sheet) = &mut run.what else { return Err("Only a runsheet can be paused".into()) };
                change(sheet);
                let news = run.clone();
                self.active.take_if(|run| run.is_over());
                Ok(News::Run(news.into()))
            }
            None => Err("Nothing is running".into()),
        }
    }

    /// Goes on with what is running, and looks at the alerts. Called many times a
    /// second.
    pub fn poll(&mut self, ground: &mut Ground, now: f64) -> Vec<News> {
        let mut news = vec![];
        if let Some(run) = &mut self.active {
            let has_changed = match &mut run.what {
                Task::Queue(queue) => queue.poll(ground, now),
                Task::Procedure(run) => run.queue.poll(ground, now),
                Task::Sheet(sheet) => sheet.poll(ground, now),
            };
            if has_changed {
                news.push(News::Run(run.clone().into()));
            }
            self.active.take_if(|run| run.is_over());
        }
        let second = ground.history.last_t();
        /// Seconds. After a longer pause, only the newest values are looked at.
        const MOST_AT_ONCE: f64 = 5.0;
        let before = std::mem::replace(&mut self.seen, second);
        if before != second {
            let mut has_changed = false;
            for alert in &mut self.alerts {
                // Several values can have come since. One that holds is enough.
                let (param, latest) = (alert.condition.param, ground.history.latest(alert.condition.param));
                let since = ground.history.range(param, before.max(second - MOST_AT_ONCE), second);
                let went = since.map_or([f64::NAN; 2], |(low, high)| [low, high]);
                let value = went.into_iter().find(|value| alert.condition.holds(*value)).unwrap_or(latest);
                let was_active = alert.is_active;
                if alert.feed(value, now) {
                    news.push(News::Raised(Raised { condition: alert.condition, value }));
                }
                has_changed |= alert.is_active != was_active;
            }
            if has_changed {
                news.push(News::Alerts);
            }
        }
        news
    }
}

fn read_condition(text: &str) -> Result<Condition, String> {
    match read_entry(&format!("alert {text}"), None)? {
        Entry::Alert(condition) => Ok(condition),
        _ => Err("This is no alert".into()),
    }
}
