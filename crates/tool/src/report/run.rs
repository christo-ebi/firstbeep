//! Something that was carried out, as the report shows it: a test script, a
//! procedure or a runsheet.

/// What a run says about its subject.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Standing {
    /// It ran to its end, and everything was as expected.
    Good,
    /// Something was not as expected.
    Bad,
    /// It says neither.
    Open,
}

/// How a step or a line went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepMark {
    Ok,
    Wrong,
    Skipped,
    /// It was never carried out.
    NotDone,
    /// There was nothing to check.
    Plain,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Step {
    pub t: Option<f64>,
    /// Line of the script or the runsheet, or number of the step.
    pub line: Option<u64>,
    pub mark: StepMark,
    pub text: String,
    pub note: String,
}

/// A command that was sent during a run, by whoever it was.
#[derive(Clone, PartialEq, Debug)]
pub struct Sent {
    pub t: f64,
    /// Number of its record.
    pub record: u64,
    /// Sequence count.
    pub count: Option<u16>,
    pub text: String,
    pub bytes: Vec<u8>,
    pub by: String,
    pub outcome: String,
    /// The spacecraft has said that it was completed.
    pub is_confirmed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Test,
    Procedure,
    Sheet,
}

/// Records around a run that have to be read to know what came of its commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Window {
    /// Read from the record after this one.
    pub before: u64,
    pub to: u64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    /// Number of its first record. It stays the same however often the recording
    /// is copied, so people can refer to it.
    pub number: u64,
    /// Number of the last record that belongs to it.
    pub last: u64,
    pub kind: Kind,
    pub title: String,
    /// Where it is written down: a file and a test, or the ID of a procedure.
    pub place: String,
    pub requirements: Vec<String>,
    /// Who started it. Empty if the recording does not say.
    pub by: String,
    /// How its commands are signed.
    pub sign: String,
    /// Times of its first and its last record, in nanoseconds since 1970.
    pub from: i64,
    pub until: i64,
    pub has_ended: bool,
    pub standing: Standing,
    pub result: String,
    /// Why it ended like this.
    pub why: String,
    pub steps: Vec<Step>,
    pub sent: Vec<Sent>,
    /// What people wrote down meanwhile.
    pub notes: Vec<(f64, String)>,
    /// What weakens the evidence.
    pub remarks: Vec<String>,
    pub window: Window,
}

impl Item {
    /// For one that has begun, and of which nothing more is known yet.
    pub fn begun(kind: Kind, number: u64, t: i64) -> Item {
        Item {
            number,
            last: number,
            kind,
            title: String::new(),
            place: String::new(),
            requirements: vec![],
            by: String::new(),
            sign: String::new(),
            from: t,
            until: t,
            has_ended: false,
            standing: Standing::Open,
            result: "Not finished".into(),
            why: String::new(),
            steps: vec![],
            sent: vec![],
            notes: vec![],
            remarks: vec![],
            window: Window::default(),
        }
    }

    pub fn end(&mut self, standing: Standing, result: impl Into<String>, why: String) {
        (self.has_ended, self.standing, self.result, self.why) = (true, standing, result.into(), why);
    }
}
