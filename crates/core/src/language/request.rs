use firstbeep_proto::{Ack, Stage};

use super::When;
use crate::mission::Command;

/// A command with everything needed to send it.
#[derive(Clone, PartialEq, Debug)]
pub struct CommandRequest {
    pub command: Command,
    /// One value per argument, in their normal form.
    pub args: Vec<String>,
    pub ack: Ack,
    /// Time tag. None means now.
    pub at: Option<When>,
}

/// Words for the reports a command can ask for, in the order of the stages.
pub const ACK_WORDS: [(Stage, &str); 4] = [
    (Stage::Accepted, "accept"),
    (Stage::Started, "start"),
    (Stage::Progress, "progress"),
    (Stage::Completed, "complete"),
];

pub fn ack_text(ack: Ack) -> String {
    match ack {
        Ack::ALL => "all".into(),
        Ack::NONE => "none".into(),
        some => ACK_WORDS.iter().filter(|(s, _)| some.asks(*s)).map(|(_, w)| *w).collect::<Vec<_>>().join(","),
    }
}

pub fn read_ack(text: &str) -> Option<Ack> {
    match text.to_lowercase().as_str() {
        "all" => Some(Ack::ALL),
        "none" => Some(Ack::NONE),
        list => list.split(',').try_fold(Ack::NONE, |ack, word| {
            ACK_WORDS.iter().find(|(_, w)| *w == word).map(|(stage, _)| ack.with(*stage))
        }),
    }
}

impl CommandRequest {
    pub fn new(command: Command, args: Vec<String>) -> Self {
        CommandRequest { command, args, ack: Ack::ALL, at: None }
    }

    /// Text that reads back as the same request.
    pub fn text(&self) -> String {
        let mut words = vec![self.command.path()];
        words.extend(self.command.args.iter().zip(&self.args).map(|(arg, value)| format!("{}={value}", arg.name)));
        if self.ack != Ack::ALL {
            words.push(format!("ack={}", ack_text(self.ack)));
        }
        words.extend(self.at.map(|when| format!("at={}", when.text())));
        words.join(" ")
    }
}
