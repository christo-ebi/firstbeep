//! A bench with a simulated spacecraft and an hour of history.
#![allow(dead_code, clippy::unwrap_used, reason = "not every test file uses every helper, and a test may stop")]

use std::sync::{Arc, Mutex};

use firstbeep_core::ground::{Ground, SentCommand};
use firstbeep_core::language::parse;
use firstbeep_core::mission::{Param, use_standard};
use firstbeep_core::proto::Standard;
use firstbeep_core::source::{DataSource, Received};
use firstbeep_sim::{Effect, Simulator, history};

pub const START: f64 = 1_798_621_200.0;

/// The simulator, which the ground has as its link and a test can still reach.
#[derive(Clone)]
struct Craft(Arc<Mutex<Simulator>>);

impl DataSource for Craft {
    fn send(&mut self, packet: &[u8], now: f64) {
        self.0.lock().unwrap().send(packet, now);
    }

    fn receive(&mut self, now: f64) -> Vec<Received> {
        self.0.lock().unwrap().receive(now)
    }
}

pub struct Bench {
    pub ground: Ground,
    craft: Craft,
    pub now: f64,
}

impl Bench {
    pub fn new() -> Bench {
        let craft = Craft(Arc::new(Mutex::new(history::spacecraft(START))));
        let begin = START - history::SECONDS;
        let mut ground = Ground::new(Box::new(craft.clone()), begin);
        let mut commands = history::commands(START).peekable();
        for step in 0..=(history::SECONDS as u32 * 4) {
            let now = begin + f64::from(step) / 4.0;
            while let Some((t, request)) = commands.next_if(|(t, _)| *t <= now) {
                ground.send(request, t);
            }
            ground.poll(now);
        }
        Bench { ground, craft, now: START }
    }

    pub fn with(standard: Standard) -> Bench {
        use_standard(standard);
        Bench::new()
    }

    pub fn run(&mut self, seconds: u32) {
        self.run_with(seconds, |_, _| {});
    }

    /// Lets time pass, and calls `each` as often as the app would.
    pub fn run_with(&mut self, seconds: u32, mut each: impl FnMut(&mut Ground, f64)) {
        for _ in 0..seconds * 4 {
            self.now += 0.25;
            self.ground.poll(self.now);
            each(&mut self.ground, self.now);
        }
    }

    pub fn play(&mut self, effect: Effect) {
        self.craft.0.lock().unwrap().play(effect, self.now);
    }

    pub fn send(&mut self, line: &str) -> u32 {
        self.ground.send(parse(line).unwrap(), self.now)
    }

    pub fn sent(&self, id: u32) -> SentCommand {
        self.ground.commands.get(id).unwrap().clone()
    }

    pub fn last(&self) -> SentCommand {
        self.ground.commands.iter().next_back().unwrap().clone()
    }

    pub fn latest(&self, param: Param) -> f64 {
        self.ground.history.latest(param)
    }

    pub fn count(&self, text: &str) -> usize {
        self.ground.commands.iter().filter(|c| c.text.contains(text)).count()
    }
}
