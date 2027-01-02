//! Where packets come from and commands go to.

/// Something that crossed the link.
#[derive(Clone, PartialEq, Debug)]
pub struct Received {
    /// When it did, in seconds since 1970, UTC.
    pub t: f64,
    pub what: Crossing,
    /// One packet. For a note its text, see [`note_bytes`].
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Crossing {
    Telemetry,
    /// A command that somebody sent, here or elsewhere.
    Command,
    /// Something a person wrote down.
    Note,
    /// A line about a test, see [`crate::run::TestLine`].
    Test,
    /// How a run is going, or an alert, see [`crate::run::Run`].
    Run,
    /// Who sends the next command.
    By,
}

/// What a server is asked to do.
#[derive(Clone, PartialEq, Debug)]
pub enum Order {
    /// A command line. The server builds the packet and gives it its number.
    Command(String),
    /// A packet, exactly as it is.
    Raw(Vec<u8>),
    Note(Vec<u8>),
}

/// What became of an order: the packet that is being sent, or why it is not.
#[derive(Clone, PartialEq, Debug)]
pub struct Answer {
    /// The number the order was given with.
    pub id: u32,
    pub result: Result<Vec<u8>, String>,
}

/// A note as bytes: the subsystem it was written for, if any, then the text.
pub fn note_bytes(subsystem: Option<&str>, text: &str) -> Vec<u8> {
    format!("{}\n{text}", subsystem.unwrap_or_default()).into_bytes()
}

/// A link to a spacecraft, real or simulated. It only exchanges bytes: what
/// they mean is worked out in [`crate::ground`], the same way for every source.
pub trait DataSource: Send + Sync {
    /// Hands a packet to the link. Must return at once.
    fn send(&mut self, packet: &[u8], now: f64);

    /// Everything that crossed the link up to `now`, oldest first.
    fn receive(&mut self, now: f64) -> Vec<Received>;

    /// Passes an order to a server, where commands are sent for everyone. Returns
    /// false if there is none, so that the packet has to be built and sent here.
    ///
    /// What the server sends comes back through [`receive`](Self::receive), like
    /// the commands of others.
    fn order(&mut self, _id: u32, _order: Order) -> bool {
        false
    }

    fn answers(&mut self) -> Vec<Answer> {
        vec![]
    }

    /// How often the connection to the server has been made. What was ordered on an earlier
    /// one gets no answer any more.
    fn connections(&self) -> u32 {
        0
    }
}
