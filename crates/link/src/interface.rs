//! What FirstBeep listens on, and where commands go. A list everywhere, although
//! the recorder has only one link so far: see docs/INTERFACES.md.

use std::io;

use crate::protocol::{Body, Parts, confused};

/// How a link is set up, as the recorder really uses it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Setup {
    Udp {
        /// Address of the spacecraft. Only from there telemetry is taken.
        spacecraft: String,
        /// Telemetry arrives here, from every network of the computer.
        tm_port: u16,
        /// Commands go to this port of the spacecraft.
        tc_port: u16,
    },
}

/// A link, and how it is doing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Interface {
    pub setup: Setup,
    /// The networks of this computer that it listens on. For UDP only.
    pub networks: Vec<Network>,
    /// Counts are since the recorder started.
    pub received: u64,
    pub lost: u64,
    /// From other addresses, and ignored.
    pub strangers: u64,
    /// When something last arrived, in nanoseconds since 1970. 0 if nothing has
    /// since the server started.
    pub heard: i64,
    /// What the mission file says instead, if that is something else.
    pub wanted: Option<Setup>,
}

/// A network interface of the computer, such as a cable or Wi-Fi.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Network {
    pub name: String,
    pub address: String,
    /// The spacecraft is reached through this one.
    pub leads_there: bool,
}

impl Setup {
    pub(crate) fn write(&self, body: &mut Body) {
        let Setup::Udp { spacecraft, tm_port, tc_port } = self;
        body.number(0);
        body.bytes(spacecraft.as_bytes());
        body.number((*tm_port).into());
        body.number((*tc_port).into());
    }

    pub(crate) fn read(parts: &mut Parts) -> io::Result<Setup> {
        let kind = parts.number()?;
        let spacecraft = parts.text()?;
        let mut port = || u16::try_from(parts.number()?).map_err(|_| confused());
        match kind {
            0 => Ok(Setup::Udp { spacecraft, tm_port: port()?, tc_port: port()? }),
            _ => Err(confused()),
        }
    }
}

impl Interface {
    pub(crate) fn write(&self, body: &mut Body) {
        self.setup.write(body);
        write_list(body, &self.networks, |body, network| {
            body.bytes(network.name.as_bytes());
            body.bytes(network.address.as_bytes());
            body.number(network.leads_there.into());
        });
        [self.received, self.lost, self.strangers, self.heard as u64].iter().for_each(|n| body.number(*n));
        write_list(body, self.wanted.as_slice(), |body, wanted| wanted.write(body));
    }

    pub(crate) fn read(parts: &mut Parts) -> io::Result<Interface> {
        let network = |parts: &mut Parts| {
            Ok(Network { name: parts.text()?, address: parts.text()?, leads_there: parts.number()? == 1 })
        };
        Ok(Interface {
            setup: Setup::read(parts)?,
            networks: read_list(parts, network)?,
            received: parts.number()?,
            lost: parts.number()?,
            strangers: parts.number()?,
            heard: parts.number()? as i64,
            wanted: read_list(parts, Setup::read)?.pop(),
        })
    }
}

pub(crate) fn write_list<T>(body: &mut Body, list: &[T], write: impl Fn(&mut Body, &T)) {
    body.number(list.len() as u64);
    list.iter().for_each(|one| write(body, one));
}

pub(crate) fn read_list<T>(parts: &mut Parts, read: impl Fn(&mut Parts) -> io::Result<T>) -> io::Result<Vec<T>> {
    // Ends at the first that is missing, whatever the count claims.
    (0..parts.number()?).map(|_| read(parts)).collect()
}
