//! Two screens that share one server: commands are sent once, seen by both, and
//! told apart from those of others.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop at the first surprise")]

use std::sync::{Arc, Mutex};

use firstbeep_core::ground::{Ground, Kind, Outcome};
use firstbeep_core::language::parse;
use firstbeep_core::mission::Subsystem;
use firstbeep_core::source::{Answer, Crossing, DataSource, Order, Received};
use firstbeep_core::wire::{self, RawPacket};

const NOW: f64 = 1_798_621_200.0;

/// What a server would do, without a network.
#[derive(Default)]
struct Server {
    count: u16,
    records: Vec<Received>,
    refuses: Option<String>,
    /// Answers only come after the packet.
    is_late: bool,
}

struct Screen {
    server: Arc<Mutex<Server>>,
    seen: usize,
    answers: Vec<Answer>,
}

impl DataSource for Screen {
    fn send(&mut self, _: &[u8], _: f64) {
        panic!("the server sends");
    }

    fn receive(&mut self, now: f64) -> Vec<Received> {
        let server = self.server.lock().unwrap();
        let new: Vec<_> = server.records.iter().skip(self.seen).filter(|r| r.t <= now).cloned().collect();
        self.seen += new.len();
        new
    }

    fn order(&mut self, id: u32, order: Order) -> bool {
        let mut server = self.server.lock().unwrap();
        if let Some(reason) = server.refuses.clone() {
            self.answers.push(Answer { id, result: Err(reason) });
            return true;
        }
        let (what, bytes) = match order {
            Order::Command(line) => {
                server.count += 2;
                (Crossing::Command, wire::encode_for_link(&parse(&line).unwrap(), server.count, NOW).unwrap())
            }
            Order::Raw(bytes) => (Crossing::Command, bytes),
            Order::Note(bytes) => (Crossing::Note, bytes),
        };
        if what == Crossing::Command {
            self.answers.push(Answer { id, result: Ok(bytes.clone()) });
        }
        server.records.push(Received { t: NOW + 1.0, what, bytes });
        true
    }

    fn answers(&mut self) -> Vec<Answer> {
        let is_late = self.server.lock().unwrap().is_late;
        if is_late && self.seen == 0 { vec![] } else { std::mem::take(&mut self.answers) }
    }
}

fn two_screens() -> (Arc<Mutex<Server>>, [Ground; 2]) {
    let server = Arc::new(Mutex::new(Server::default()));
    let screen = || Ground::new(Box::new(Screen { server: server.clone(), seen: 0, answers: vec![] }), NOW);
    let screens = [screen(), screen()];
    (server, screens)
}

#[test]
fn a_command_is_shown_once_on_every_screen() {
    let (_, [mut mine, mut other]) = two_screens();
    let id = mine.send(parse("EPS.SET_HEATER state=ON").unwrap(), NOW);
    assert_eq!(mine.commands.get(id).unwrap().summary(), "Sending");
    [&mut mine, &mut other].iter_mut().for_each(|ground| ground.poll(NOW + 2.0));
    let sent = mine.commands.get(id).unwrap();
    assert_eq!((sent.outcome, sent.count, sent.t), (Outcome::Running, 2, NOW + 1.0));
    for ground in [&mine, &other] {
        assert_eq!(ground.commands.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["EPS.SET_HEATER state=ON"]);
        assert_eq!(ground.packets.len(), 1);
    }
    // Nobody reports back.
    mine.poll(NOW + 20.0);
    assert_eq!(mine.commands.get(id).unwrap().summary(), "No answer after 10 s");
}

#[test]
fn time_tagged_and_raw_commands_are_recognised_by_everyone() {
    let (_, [mut mine, mut other]) = two_screens();
    let tagged = mine.send(parse("EPS.PING at=+10m").unwrap(), NOW);
    let raw = RawPacket::from_bytes(wire::encode_command(&parse("OBC.PING").unwrap(), 77).unwrap()).unwrap();
    let raw = mine.send_raw(raw, NOW).unwrap();
    [&mut mine, &mut other].iter_mut().for_each(|ground| ground.poll(NOW + 2.0));
    assert!(matches!(mine.commands.get(tagged).unwrap().kind, Kind::Schedule(_)));
    assert_eq!(mine.commands.get(raw).unwrap().path(), "OBC.PING");
    assert_eq!((mine.schedule.iter().count(), other.schedule.iter().count()), (1, 1));
    assert_eq!(other.commands.iter().count(), 2);
}

#[test]
fn a_refusal_and_silence_are_not_taken_for_success() {
    let (server, [mut mine, mut other]) = two_screens();
    server.lock().unwrap().refuses = Some("This device may only look".into());
    let id = mine.send(parse("EPS.PING").unwrap(), NOW);
    mine.poll(NOW + 1.0);
    let sent = mine.commands.get(id).unwrap();
    assert_eq!((sent.outcome, sent.left_the_ground()), (Outcome::Failed, false));
    assert_eq!(sent.summary(), "Not sent. This device may only look");
    other.poll(NOW + 1.0);
    assert_eq!(other.commands.iter().count(), 0);
}

#[test]
fn notes_are_shared() {
    let (_, [mut mine, mut other]) = two_screens();
    let eps = Subsystem::by_key("EPS");
    mine.note("Swapped\nharness".into(), eps, NOW);
    assert_eq!(mine.notes.iter().count(), 0);
    [&mut mine, &mut other].iter_mut().for_each(|ground| ground.poll(NOW + 2.0));
    for ground in [&mine, &other] {
        let note = ground.notes.iter().next().unwrap();
        assert_eq!((note.text.as_str(), note.subsystem), ("Swapped\nharness", eps));
    }
}

#[test]
fn an_answer_that_comes_after_its_packet_does_not_double_the_command() {
    let (server, [mut mine, _]) = two_screens();
    server.lock().unwrap().is_late = true;
    let id = mine.send(parse("EPS.SET_HEATER state=ON").unwrap(), NOW);
    mine.poll(NOW + 2.0);
    assert_eq!(mine.commands.iter().count(), 2);
    mine.poll(NOW + 2.1);
    let ids: Vec<_> = mine.commands.iter().map(|c| (c.id, c.summary())).collect();
    assert_eq!(ids, [(id, "Waiting for the first report".to_string())]);
}
