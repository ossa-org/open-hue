use if_addrs::{IfAddr, Ifv4Addr};
use open_hue_domain::Subnet;

/// The networks this computer is in.
pub fn own_networks() -> Vec<Subnet> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    interfaces
        .into_iter()
        .filter(|interface| !interface.is_loopback())
        .filter_map(|interface| match interface.addr {
            IfAddr::V4(Ifv4Addr { ip, netmask, .. }) => Subnet::from_netmask(ip, netmask).ok(),
            IfAddr::V6(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_computer_itself_is_not_a_network() {
        for network in own_networks() {
            assert!(!network.address().is_loopback());
        }
    }
}
