//! Who could have control: you, and a colleague who is made up. Ben is only
//! there while a scenario needs him.

use firstbeep_link::control::{Control, Person, Wish};

pub const YOU: u64 = 1;
const BEN: u64 = 2;
/// What Ben does once he has control: seconds after that, and the command.
const WORK: [(f64, &str); 3] = [(3.0, "OBC.PING"), (7.0, "EPS.SET_HK_PERIOD report=2 period=5"), (12.0, "THM.PING")];
const DONE_AFTER: f64 = 20.0;
/// How long he takes to answer, in seconds.
const ANSWERS_AFTER: f64 = 3.0;

#[derive(Default)]
enum Ben {
    #[default]
    Away,
    /// He would like to have control.
    Asks,
    /// He has it, since then, and has done so many things.
    Works { since: f64, done: usize },
    /// He is about to leave, or to hand over.
    Ends { at: f64 },
}

pub struct People {
    name: String,
    holder: u64,
    /// You ask Ben for control.
    asks: bool,
    ben: Ben,
}

/// What came of letting time pass.
#[derive(Default)]
pub struct Happened {
    pub has_changed: bool,
    /// Ben sends this.
    pub command: Option<&'static str>,
    /// Goes into the recording.
    pub note: Option<String>,
}

impl People {
    pub fn new() -> People {
        People { name: "You".into(), holder: YOU, asks: false, ben: Ben::Away }
    }

    pub fn you_have_control(&self) -> bool {
        self.holder == YOU
    }

    pub fn state(&self) -> Control {
        let mut people = vec![Person { id: YOU, name: self.name.clone(), is_there: true, asks: self.asks }];
        if !matches!(self.ben, Ben::Away) {
            people.push(Person { id: BEN, name: "Ben".into(), is_there: true, asks: matches!(self.ben, Ben::Asks) });
        }
        Control { holder: self.holder, people }
    }

    /// Ben opens the page on his phone, and asks.
    pub fn ben_comes(&mut self) {
        if matches!(self.ben, Ben::Away | Ben::Ends { .. }) && self.holder == YOU {
            self.ben = Ben::Asks;
        }
    }

    /// Returns what to write down, if control has moved.
    pub fn carry_out(&mut self, wish: Wish, now: f64) -> Result<Option<String>, String> {
        match wish {
            Wish::CallMe(name) => self.name = name.trim().chars().take(40).collect(),
            Wish::Ask => {
                self.asks = self.holder != YOU;
                self.ben = Ben::Ends { at: now + ANSWERS_AFTER };
            }
            Wish::Withdraw => self.asks = false,
            Wish::Take if self.holder == YOU => {}
            Wish::Take => {
                self.ben = Ben::Ends { at: now + ANSWERS_AFTER };
                return Ok(Some(self.comes_back()));
            }
            Wish::Give(_) | Wish::Refuse(_) if self.holder != YOU => return Err("Ben has control by now".into()),
            Wish::Give(BEN) if !matches!(self.ben, Ben::Away) => {
                self.holder = BEN;
                self.ben = Ben::Works { since: now, done: 0 };
                return Ok(Some(format!("Control went from {} to Ben", self.name)));
            }
            Wish::Give(YOU) => {}
            Wish::Give(_) => return Err("They are not connected any more, so you still have control".into()),
            Wish::Refuse(_) => self.ben = Ben::Ends { at: now + ANSWERS_AFTER },
        }
        Ok(None)
    }

    fn comes_back(&mut self) -> String {
        (self.holder, self.asks) = (YOU, false);
        format!("Control went from Ben to {}", self.name)
    }

    pub fn pass(&mut self, now: f64) -> Happened {
        match &mut self.ben {
            Ben::Works { since, done } => {
                let due = WORK.get(*done).filter(|(after, _)| now - *since >= *after);
                if let Some((_, line)) = due {
                    *done += 1;
                    return Happened { command: Some(line), ..Happened::default() };
                }
                if now - *since < DONE_AFTER {
                    return Happened::default();
                }
                self.ben = Ben::Ends { at: now + ANSWERS_AFTER };
                Happened { has_changed: true, note: Some(self.comes_back()), ..Happened::default() }
            }
            Ben::Ends { at } if now >= *at => {
                let note = (self.holder == BEN).then(|| self.comes_back());
                self.ben = Ben::Away;
                Happened { has_changed: true, note, ..Happened::default() }
            }
            _ => Happened::default(),
        }
    }
}
