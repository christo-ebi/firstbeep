//! What a script knows of the spacecraft, and how it waits.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use anyhow::anyhow;
use firstbeep_core::ground::Ground;
use firstbeep_core::run::{TestLine, Verdict};

/// What a test needs from the program it runs in.
pub trait Host {
    /// Seconds since 1970.
    fn now(&self) -> f64;
    /// Lets a moment pass, some hundredths of a second.
    fn pause(&self);
    fn tell(&self, line: TestLine);
    /// Whether a person has pressed Stop since this was last asked.
    fn take_stop(&self) -> bool;
    /// What a person has said since a question was asked.
    fn answer(&self) -> Option<bool>;
    /// Why the test cannot go on, such as a lost connection.
    fn problem(&self) -> Option<String>;
}

// A test has a thread of its own. Starlark could carry the bench along itself,
// but only with `unsafe` code.
thread_local! {
    static BENCH: RefCell<Option<Rc<Bench>>> = const { RefCell::new(None) };
}

pub(crate) struct Bench {
    ground: RefCell<Ground>,
    host: Box<dyn Host>,
    /// Values and events count only if they arrived after this: when the last
    /// command was sent, or the test began.
    since: Cell<f64>,
    is_stopped: Cell<bool>,
    /// Lines written so far.
    told: Cell<u32>,
    /// Why the test ended, if a step ended it. Otherwise it was a mistake in
    /// the script.
    end: RefCell<Option<(Verdict, String)>>,
}

impl Bench {
    /// Makes the bench that the functions of this thread work on.
    pub fn install(ground: Ground, host: Box<dyn Host>) -> Rc<Bench> {
        let since = Cell::new(host.now());
        let bench = Rc::new(Bench {
            ground: RefCell::new(ground),
            host,
            since,
            is_stopped: Cell::new(false),
            told: Cell::new(0),
            end: RefCell::new(None),
        });
        BENCH.set(Some(bench.clone()));
        bench
    }

    pub fn current() -> anyhow::Result<Rc<Bench>> {
        BENCH.with_borrow(Clone::clone).ok_or_else(|| anyhow!("this function only works in a test"))
    }

    pub fn now(&self) -> f64 {
        self.host.now()
    }

    pub fn since(&self) -> f64 {
        self.since.get()
    }

    pub fn count_from(&self, t: f64) {
        self.since.set(t);
    }

    pub fn answer(&self) -> Option<bool> {
        self.host.answer()
    }

    pub fn tell(&self, line: TestLine) {
        self.told.set(self.told.get() + 1);
        self.host.tell(line);
    }

    /// Something a script writes down. Everything of it is recorded and sent to all
    /// screens, so a loop that writes without an end has to slow down. Then it can also be
    /// stopped.
    pub fn log(&self, line: TestLine) -> anyhow::Result<()> {
        const AT_ONCE: u32 = 200;
        self.check()?;
        if self.told.get() > AT_ONCE {
            self.host.pause();
        }
        self.tell(line);
        Ok(())
    }

    /// Looks at the spacecraft, or does something with it.
    pub fn with<T>(&self, work: impl FnOnce(&mut Ground) -> T) -> anyhow::Result<T> {
        let mut ground = self.ground.try_borrow_mut().map_err(|_| anyhow!("the bench is in use"))?;
        ground.poll(self.now());
        Ok(work(&mut ground))
    }

    /// Waits until `look` finds something. None if it takes longer than `within`.
    pub fn until<T>(&self, within: f64, mut look: impl FnMut(&mut Ground) -> Option<T>) -> anyhow::Result<Option<T>> {
        let begin = self.now();
        loop {
            self.check()?;
            if let Some(found) = self.with(&mut look)? {
                return Ok(Some(found));
            }
            if self.now() - begin > within {
                return Ok(None);
            }
            self.host.pause();
        }
    }

    /// Fails if the test has to end.
    fn check(&self) -> anyhow::Result<()> {
        if self.is_stopped() {
            return Err(self.finish(Verdict::Stopped, "Stopped by a person".into()));
        }
        match self.host.problem() {
            Some(problem) => Err(self.finish(Verdict::Interrupted, problem)),
            None => Ok(()),
        }
    }

    /// Ends the test. The error stops the script.
    pub fn finish(&self, verdict: Verdict, note: String) -> anyhow::Error {
        let error = anyhow!("{note}");
        // The first reason counts.
        self.end.borrow_mut().get_or_insert((verdict, note));
        error
    }

    pub fn is_stopped(&self) -> bool {
        if self.host.take_stop() {
            self.is_stopped.set(true);
        }
        self.is_stopped.get()
    }

    /// Tidying up goes on after a stop, until a person stops that as well.
    pub fn begin_tidying(&self) {
        self.is_stopped.set(false);
    }

    /// Why the test ended. Afterwards the bench can be used again, to tidy up.
    pub fn take_end(&self) -> Option<(Verdict, String)> {
        self.end.borrow_mut().take()
    }
}
