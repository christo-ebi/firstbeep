//! Plays a scenario, step by step.

use crate::scenarios::{self, Scenario, Step, Trouble};
use crate::server::Server;

/// Signs the commands of scenarios.
const SCENARIO: &str = "Scenario";

struct Playing {
    scenario: &'static Scenario,
    since: f64,
    /// Steps that are behind it.
    done: usize,
}

#[derive(Default)]
pub struct Stage {
    playing: Option<Playing>,
    /// What is wrong on the ground, and until when.
    trouble: Option<(Trouble, f64)>,
    /// Datagrams that came from other addresses.
    pub strangers: u64,
}

impl Stage {
    /// What is wrong on the ground right now.
    pub fn trouble(&self) -> Option<Trouble> {
        self.trouble.map(|(trouble, _)| trouble)
    }
}

impl Server {
    /// Starts a scenario, in place of the one that is played.
    pub fn play(&mut self, id: &str) -> bool {
        self.stop_playing();
        let Some(scenario) = scenarios::find(id) else { return false };
        self.note(&format!("Scenario: {}", scenario.title));
        self.stage.playing = Some(Playing { scenario, since: self.now, done: 0 });
        true
    }

    /// Everything goes back to normal.
    pub fn stop_playing(&mut self) {
        self.stage.playing = None;
        self.stage.trouble = None;
        let mut craft = self.craft.lock();
        craft.is_cut = false;
        craft.simulator.calm_down(self.now);
    }

    /// The scenario that is played, and the seconds that are left.
    pub fn playing(&self) -> Option<(&'static str, f64)> {
        self.stage.playing.as_ref().map(|p| (p.scenario.id, (p.scenario.seconds - (self.now - p.since)).max(0.0)))
    }

    pub(crate) fn go_on_playing(&mut self) {
        if self.stage.trouble.is_some_and(|(_, until)| self.now >= until) {
            self.stage.trouble = None;
            self.craft.lock().is_cut = false;
        }
        while let Some(playing) = &mut self.stage.playing {
            let time = self.now - playing.since;
            let Some((_, step)) = playing.scenario.steps.get(playing.done).filter(|(at, _)| *at <= time) else {
                if time >= playing.scenario.seconds {
                    self.stage.playing = None;
                }
                return;
            };
            playing.done += 1;
            self.take_step(step);
        }
    }

    fn take_step(&mut self, step: &Step) {
        match step {
            Step::Play(effect) => self.craft.lock().simulator.play(*effect, self.now),
            Step::Send(line) => {
                // While Ben has control, or without a recorder, it is left out.
                let _ = self.craft.lock().command(line, SCENARIO);
            }
            Step::Ground(Trouble::BenAsks) => {
                self.people.ben_comes();
                self.control_changed(None);
            }
            Step::Ground(Trouble::Strangers { count }) => self.stage.strangers += count,
            Step::Ground(trouble) => self.begin(*trouble),
        }
    }

    fn begin(&mut self, trouble: Trouble) {
        let seconds = match trouble {
            Trouble::SlowNetwork { seconds, .. }
            | Trouble::NoConnection { seconds }
            | Trouble::FullDisk { seconds }
            | Trouble::NoRecorder { seconds } => seconds,
            Trouble::Strangers { .. } | Trouble::BenAsks => return,
        };
        if let Trouble::NoConnection { .. } = trouble {
            self.screens.clear();
        }
        self.craft.lock().is_cut = matches!(trouble, Trouble::NoRecorder { .. });
        self.stage.trouble = Some((trouble, self.now + seconds));
    }
}
