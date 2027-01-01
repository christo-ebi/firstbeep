//! The way to one screen, and how much is on it.
//!
//! What is handed to the network is out of our hands: over a slow connection, half
//! a minute of telemetry can queue up in it, and the screen would show the past.
//! So the screen tells what has arrived, and nothing more is handed over while the
//! last part is still on its way. What waits here meanwhile goes out compressed.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket};
use firstbeep_link::web::pack;
use futures_util::SinkExt;
use futures_util::stream::SplitSink;

use crate::hub;

/// The connection has ended, which is nothing unusual.
pub struct Gone;

/// Something may be on its way for so long before the rest waits, on top of what
/// it takes at best. The screen answers once a second, so a good connection never
/// gets near.
const HOLD: Duration = Duration::from_secs(2);
/// What is sent within this time counts as one part.
const PART: Duration = Duration::from_millis(100);
/// Parts that are remembered to know how long it takes at best.
const REMEMBERED: usize = 200;
/// Fewer messages than this are not worth packing.
const FEW: usize = 8;

/// What is on its way: the bytes sent up to a moment, and that moment.
#[derive(Default)]
struct OnItsWay {
    parts: VecDeque<(u64, Instant)>,
    sent: u64,
    /// How long the last parts took. At best, that is the way there and back.
    took: VecDeque<Duration>,
    /// The screen tells what arrives. Programs on this computer do not.
    is_told: bool,
}

impl OnItsWay {
    fn add(&mut self, bytes: usize, now: Instant) {
        self.sent += bytes as u64;
        if !self.is_told {
            return;
        }
        match self.parts.back_mut() {
            Some((sent, since)) if now - *since < PART => *sent = self.sent,
            _ => self.parts.push_back((self.sent, now)),
        }
    }

    fn arrived(&mut self, taken: u64, now: Instant) {
        self.is_told = true;
        while let Some((_, since)) = self.parts.front().filter(|(sent, _)| *sent <= taken) {
            self.took.push_back(now - *since);
            self.parts.pop_front();
        }
        let extra = self.took.len().saturating_sub(REMEMBERED);
        self.took.drain(..extra);
    }

    fn is_full(&self, now: Instant) -> bool {
        let best = self.took.iter().min().copied().unwrap_or_default();
        self.parts.front().is_some_and(|(_, since)| now - *since > HOLD + best)
    }
}

pub struct Pipe {
    sink: SplitSink<WebSocket, Message>,
    on_its_way: OnItsWay,
}

impl Pipe {
    pub fn new(sink: SplitSink<WebSocket, Message>) -> Pipe {
        Pipe { sink, on_its_way: OnItsWay::default() }
    }

    pub async fn send(&mut self, message: hub::Message) -> Result<(), Gone> {
        self.on_its_way.add(message.len(), Instant::now());
        self.sink.send(Message::Binary(message)).await.map_err(|_| Gone)
    }

    /// Sends messages that have waited together.
    pub async fn send_all(&mut self, messages: Vec<hub::Message>) -> Result<(), Gone> {
        if messages.len() >= FEW
            && let Ok(packed) = pack(messages.iter().map(|message| &**message))
        {
            return self.send(packed.into()).await;
        }
        for message in messages {
            self.send(message).await?;
        }
        Ok(())
    }

    /// The screen has got this many bytes.
    pub fn arrived(&mut self, taken: u64) {
        self.on_its_way.arrived(taken, Instant::now());
    }

    /// The connection cannot carry more at present.
    pub fn is_full(&self) -> bool {
        self.on_its_way.is_full(Instant::now())
    }

    pub async fn close(mut self) {
        let _ = self.sink.close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_is_full_while_old_parts_have_not_arrived() {
        let (start, mut way) = (Instant::now(), OnItsWay::default());
        let at = |seconds: f32| start + Duration::from_secs_f32(seconds);
        // Without a word from the other side, nothing is held back.
        way.add(100, at(0.0));
        assert!(!way.is_full(at(60.0)));
        way.arrived(0, at(1.0));
        way.add(10, at(1.0));
        way.add(10, at(1.05));
        way.add(10, at(2.0));
        assert_eq!(way.parts.len(), 2);
        assert!(!way.is_full(at(2.9)) && way.is_full(at(3.1)));
        way.arrived(110, at(3.1));
        assert!(way.is_full(at(3.1)));
        // The way there and back takes 2 s at best, so there is more patience.
        way.arrived(120, at(3.1));
        assert!(!way.is_full(at(5.9)) && way.is_full(at(6.3)));
        way.arrived(130, at(6.4));
        assert!(!way.is_full(at(60.0)));
    }
}
