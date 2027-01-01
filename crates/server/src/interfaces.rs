//! Which networks of this computer the links use. The recorder says what it
//! listens on; that it does not know its networks keeps it small.

use std::net::{IpAddr, UdpSocket};

use firstbeep_core::mission::LinkDef;
use firstbeep_link::interface::{Network, Setup};
use nix::ifaddrs::getifaddrs;
use nix::net::if_::InterfaceFlags;

/// The networks that something can arrive from, which change as cables do.
pub fn networks(setup: &Setup) -> Vec<Network> {
    let Setup::Udp { spacecraft, tc_port, .. } = setup;
    let own = own_address(spacecraft, *tc_port);
    let all = getifaddrs().into_iter().flatten().filter(|one| one.flags.contains(InterfaceFlags::IFF_UP));
    // The recorder listens with the older kind of addresses only.
    let addresses = all.filter_map(|one| Some((one.interface_name, one.address?.as_sockaddr_in()?.ip())));
    addresses
        .map(|(name, address)| Network {
            name,
            address: address.to_string(),
            leads_there: own == Some(IpAddr::V4(address)),
        })
        .collect()
}

/// The address from which this computer would send there. None if there is no
/// way. Nothing is sent to find out.
fn own_address(to: &str, port: u16) -> Option<IpAddr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect((to, port)).ok()?;
    socket.local_addr().ok().map(|address| address.ip())
}

/// What the mission file says, if the recorder was started with something else.
pub fn wanted(setup: &Setup, link: Option<&LinkDef>) -> Option<Setup> {
    let link = link?;
    let wanted = Setup::Udp { spacecraft: link.ip.to_string(), tm_port: link.tm_port, tc_port: link.tc_port };
    (wanted != *setup).then_some(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_to_this_computer_is_its_loopback() {
        let to = |spacecraft: &str| Setup::Udp { spacecraft: spacecraft.into(), tm_port: 1, tc_port: 2 };
        let networks = networks(&to("127.0.0.1"));
        let leading: Vec<_> = networks.iter().filter(|network| network.leads_there).collect();
        assert_eq!(leading.len(), 1, "{networks:?}");
        assert_eq!(leading[0].address, "127.0.0.1");
        assert!(super::networks(&to("nonsense")).iter().all(|network| !network.leads_there));
    }

    #[test]
    fn another_setting_in_the_mission_file_is_noticed() {
        let link =
            |tm_port| LinkDef { ip: [127, 0, 0, 1].into(), tm_port, tc_port: 2, on_start: vec![], starts_again: true };
        let used = Setup::Udp { spacecraft: "127.0.0.1".into(), tm_port: 1, tc_port: 2 };
        assert_eq!(wanted(&used, Some(&link(1))), None);
        assert!(matches!(wanted(&used, Some(&link(9))), Some(Setup::Udp { tm_port: 9, .. })));
        assert_eq!(wanted(&used, None), None);
    }
}
