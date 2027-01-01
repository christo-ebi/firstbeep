//! Talks to the server over a socket on this computer. Only programs of the
//! same user are let in, because whoever is let in can command the spacecraft.

use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, SyncSender, sync_channel};
use std::thread::{self, Thread};
use std::time::Duration;

use firstbeep_link::RecordKind;
use firstbeep_link::protocol::{Request, VERSION};
use nix::sys::socket::{getsockopt, sockopt};

use crate::say::say;
use crate::store::Order;

/// Messages that may wait for a slow server. It is dropped if there are more.
const WAITING: usize = 4_096;

/// A server that is connected.
pub struct Listener {
    pub id: u64,
    queue: SyncSender<Arc<[u8]>>,
    stream: UnixStream,
}

impl Listener {
    /// Passes on a message without waiting. Returns false if the server is gone
    /// or too slow, which ends the connection.
    pub fn tell(&self, message: Arc<[u8]>) -> bool {
        let was_queued = self.queue.try_send(message).is_ok();
        if !was_queued {
            let _ = self.stream.shutdown(std::net::Shutdown::Both);
        }
        was_queued
    }
}

pub fn open(path: &Path) -> Result<UnixListener, String> {
    let explain = |e: io::Error| format!("{}: {e}", path.display());
    if let Some(folder) = path.parent().filter(|folder| !folder.exists()) {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder).map_err(explain)?;
    }
    if UnixStream::connect(path).is_ok() {
        return Err(format!("another recorder is running at {}", path.display()));
    }
    // Left behind by a recorder that was killed.
    let _ = std::fs::remove_file(path);
    let door = UnixListener::bind(path).map_err(explain)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).map_err(explain)?;
    Ok(door)
}

pub fn run(door: &UnixListener, orders: &Sender<Order>, store: &Thread) -> Result<(), String> {
    for id in 0..u64::MAX {
        let stream = match door.accept() {
            Ok((stream, _)) => stream,
            Err(problem) => {
                // Too many open files, for example. Recording does not suffer.
                say!("A connection failed: {problem}");
                thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        if !is_own_user(&stream) {
            say!("A program of another user was turned away");
            continue;
        }
        let (orders, store) = (orders.clone(), store.clone());
        let talk = move || {
            // The end of a connection is nothing unusual.
            let _ = listen(id, stream, &orders, &store);
        };
        if let Err(problem) = thread::Builder::new().name("listen".into()).spawn(talk) {
            say!("A connection failed: {problem}");
        }
    }
    Ok(())
}

fn is_own_user(stream: &UnixStream) -> bool {
    getsockopt(stream, sockopt::PeerCredentials).is_ok_and(|peer| peer.uid() == nix::unistd::getuid().as_raw())
}

/// Reads what one server asks for.
fn listen(id: u64, mut stream: UnixStream, orders: &Sender<Order>, store: &Thread) -> io::Result<()> {
    let Request::Hello { version: VERSION } = Request::read(&mut stream)? else {
        say!("A server of another version was turned away. Update both programs");
        return Ok(());
    };
    let (queue, messages) = sync_channel(WAITING);
    let out = stream.try_clone()?;
    thread::Builder::new().name("tell".into()).spawn(move || {
        let _ = tell(out, &messages);
    })?;
    let ask = |order: Order| {
        let was_taken = orders.send(order).is_ok();
        store.unpark();
        was_taken
    };
    ask(Order::Join(Listener { id, queue, stream: stream.try_clone()? }));
    loop {
        let order = match Request::read(&mut stream)? {
            Request::Hello { .. } => continue,
            Request::Send { tag, bytes } => Order::Send { listener: id, tag, bytes },
            Request::Keep { name, bytes } => Order::Keep { name, bytes },
            // Only the link itself makes these.
            Request::Write { kind: RecordKind::Telemetry | RecordKind::Command, .. } => continue,
            Request::Write { kind, bytes } => Order::Write { kind, bytes },
            Request::StartNew { tag, folder } => Order::StartNew { listener: id, tag, folder },
            Request::StopRecording { tag } => Order::StopRecording { listener: id, tag },
        };
        if !ask(order) {
            return Ok(());
        }
    }
}

/// Writes messages to one server, for as long as there are any.
fn tell(mut stream: UnixStream, messages: &Receiver<Arc<[u8]>>) -> io::Result<()> {
    while let Ok(message) = messages.recv() {
        stream.write_all(&message)?;
    }
    stream.shutdown(std::net::Shutdown::Both)
}
