//! Takes datagrams from the system, as fast as they come, and queues them.
//! Nothing here waits for the disk or for anyone else.

use std::io::{self, IoSliceMut};
use std::net::{IpAddr, UdpSocket};
use std::os::fd::AsRawFd;
use std::sync::Arc;
use std::thread::Thread;

use firstbeep_link::record::now;
use nix::errno::Errno;
use nix::sys::socket::{ControlMessageOwned, MsgFlags, SockaddrStorage, recvmsg, setsockopt, sockopt};
use rtrb::{Consumer, Producer};

use crate::counters::Counters;

/// Bytes that the system may hold for us, while the recorder is busy or
/// restarts. Linux keeps about 8,700 datagrams in it.
const HELD: usize = 4 * 1024 * 1024;
/// Longest datagram there can be.
const LARGEST: usize = 65_535;

/// A datagram and when it arrived.
pub struct Arrival {
    pub t: i64,
    pub bytes: Vec<u8>,
}

/// Where datagrams go.
pub struct Out {
    pub arrivals: Producer<Arrival>,
    /// Buffers that the store has finished with.
    pub spare: Consumer<Vec<u8>>,
    pub store: Thread,
    pub counters: Arc<Counters>,
    /// Losses of the system that the session already knows of.
    pub already_dropped: u64,
}

pub fn prepare(socket: &UdpSocket) -> io::Result<()> {
    // If the system allows less, it gives what it can.
    setsockopt(socket, sockopt::RcvBuf, &HELD)?;
    // The system notes when a datagram arrives, so waiting here does not count.
    setsockopt(socket, sockopt::ReceiveTimestampns, &true)?;
    setsockopt(socket, sockopt::RxqOvfl, &1)?;
    Ok(())
}

pub fn run(socket: &UdpSocket, spacecraft: IpAddr, mut out: Out) -> Result<(), String> {
    let mut buffer = vec![0; LARGEST];
    let mut control = nix::cmsg_space!(nix::sys::time::TimeSpec, u32);
    let mut dropped = Dropped { noted: out.already_dropped, seen: None };
    loop {
        let mut parts = [IoSliceMut::new(&mut buffer)];
        let message =
            match recvmsg::<SockaddrStorage>(socket.as_raw_fd(), &mut parts, Some(&mut control), MsgFlags::empty()) {
                Ok(message) => message,
                // A signal arrived. That is no reason to stop.
                Err(Errno::EINTR) => continue,
                Err(problem) => return Err(problem.to_string()),
            };
        let (length, from) = (message.bytes, message.address.and_then(ip_of));
        let mut t = None;
        for extra in message.cmsgs().map_err(|e| e.to_string())? {
            match extra {
                ControlMessageOwned::ScmTimestampns(time) => t = Some(time.tv_sec() * 1_000_000_000 + time.tv_nsec()),
                ControlMessageOwned::RxqOvfl(total) => out.counters.dropped_by_system.add(dropped.more(total)),
                _ => {}
            }
        }
        if from != Some(spacecraft) {
            out.counters.strangers.add(1);
            continue;
        }
        out.counters.received.add(1);
        let mut bytes = out.spare.pop().unwrap_or_default();
        bytes.clear();
        bytes.extend_from_slice(buffer.get(..length).unwrap_or_default());
        if out.arrivals.push(Arrival { t: t.unwrap_or_else(now), bytes }).is_err() {
            out.counters.dropped_by_queue.add(1);
        }
        out.store.unpark();
    }
}

fn ip_of(address: SockaddrStorage) -> Option<IpAddr> {
    let v4 = address.as_sockaddr_in().map(|a| IpAddr::V4(a.ip()));
    v4.or_else(|| address.as_sockaddr_in6().map(|a| a.ip().to_canonical()))
}

/// The system counts what it dropped since the port was opened. The port can be
/// older than this program.
struct Dropped {
    /// Losses that are in the session already.
    noted: u64,
    seen: Option<u32>,
}

impl Dropped {
    fn more(&mut self, total: u32) -> u64 {
        let more = match self.seen {
            Some(before) => u64::from(total.wrapping_sub(before)),
            // A smaller count than noted belongs to a port that was opened anew.
            None => u64::from(total).checked_sub(self.noted).unwrap_or(total.into()),
        };
        self.seen = Some(total);
        more
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn losses_are_counted_once_even_after_a_restart() {
        let mut dropped = Dropped { noted: 0, seen: None };
        assert_eq!([0, 5, 5, 9].map(|total| dropped.more(total)), [0, 5, 0, 4]);
        // The port was kept open, and lost 3 more while nobody read.
        assert_eq!(Dropped { noted: 9, seen: None }.more(12), 3);
        // A new port starts at 0.
        assert_eq!(Dropped { noted: 9, seen: None }.more(2), 2);
        // The count goes round after four thousand million.
        assert_eq!(Dropped { noted: 0, seen: Some(u32::MAX) }.more(1), 2);
    }
}
