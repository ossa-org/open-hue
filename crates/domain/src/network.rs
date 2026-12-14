use std::net::Ipv4Addr;

use crate::DomainError;

const MAX_SCAN_PREFIX_LENGTH: u8 = 24;

/// A part of the network, as seen from one address in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subnet {
    address: Ipv4Addr,
    prefix_length: u8,
}

impl Subnet {
    pub fn new(address: Ipv4Addr, prefix_length: u8) -> Result<Self, DomainError> {
        if prefix_length > 32 {
            return Err(DomainError::InvalidPrefixLength(prefix_length));
        }
        Ok(Self {
            address,
            prefix_length,
        })
    }

    pub fn from_netmask(address: Ipv4Addr, netmask: Ipv4Addr) -> Result<Self, DomainError> {
        let mask_bits = u32::from(netmask);
        let prefix_length = mask_bits.leading_ones();
        if prefix_length + mask_bits.trailing_zeros() != 32 {
            return Err(DomainError::InvalidNetmask(netmask));
        }
        let prefix_length =
            u8::try_from(prefix_length).map_err(|_| DomainError::InvalidNetmask(netmask))?;
        Self::new(address, prefix_length)
    }

    pub fn address(self) -> Ipv4Addr {
        self.address
    }

    /// The neighbours of the address. A bigger network is only looked at close by.
    pub fn scan_targets(self) -> Vec<Ipv4Addr> {
        let scan_prefix = self.prefix_length.max(MAX_SCAN_PREFIX_LENGTH);
        let mask = prefix_mask(scan_prefix);
        let network = u32::from(self.address) & mask;
        let broadcast = network | !mask;
        let first_host = network.saturating_add(1);
        let last_host = broadcast.saturating_sub(1);

        (first_host..=last_host)
            .map(Ipv4Addr::from)
            .filter(|candidate| *candidate != self.address)
            .collect()
    }
}

fn prefix_mask(prefix_length: u8) -> u32 {
    if prefix_length == 0 {
        0
    } else {
        u32::MAX << (32 - u32::from(prefix_length))
    }
}

/// Whether a bridge in a home can have this address. Nothing else is ever asked.
pub fn is_home_address(address: Ipv4Addr) -> bool {
    address.is_private() || address.is_link_local()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netmask_converts_to_prefix_length() {
        let subnet = Subnet::from_netmask(
            Ipv4Addr::new(192, 168, 1, 20),
            Ipv4Addr::new(255, 255, 255, 0),
        )
        .expect("contiguous mask");
        assert_eq!(subnet.prefix_length, 24);
    }

    #[test]
    fn non_contiguous_netmask_is_rejected() {
        let result =
            Subnet::from_netmask(Ipv4Addr::new(10, 0, 0, 1), Ipv4Addr::new(255, 0, 255, 0));
        assert_eq!(
            result,
            Err(DomainError::InvalidNetmask(Ipv4Addr::new(255, 0, 255, 0)))
        );
    }

    #[test]
    fn scan_targets_exclude_network_broadcast_and_own_address() {
        let subnet = Subnet::new(Ipv4Addr::new(192, 168, 1, 20), 24).expect("valid prefix");
        let targets = subnet.scan_targets();
        assert_eq!(targets.len(), 253);
        assert_eq!(targets.first(), Some(&Ipv4Addr::new(192, 168, 1, 1)));
        assert_eq!(targets.last(), Some(&Ipv4Addr::new(192, 168, 1, 254)));
        assert!(!targets.contains(&Ipv4Addr::new(192, 168, 1, 20)));
    }

    #[test]
    fn wide_subnet_scan_is_limited_to_surrounding_slash_24() {
        let subnet = Subnet::new(Ipv4Addr::new(10, 20, 30, 40), 16).expect("valid prefix");
        let targets = subnet.scan_targets();
        assert_eq!(targets.len(), 253);
        assert!(targets.iter().all(|ip| ip.octets()[..3] == [10, 20, 30]));
    }

    #[test]
    fn nothing_outside_the_home_is_an_address_of_a_bridge() {
        assert!(is_home_address(Ipv4Addr::new(192, 168, 1, 2)));
        assert!(is_home_address(Ipv4Addr::new(169, 254, 1, 2)));
        assert!(!is_home_address(Ipv4Addr::new(8, 8, 8, 8)));
        assert!(!is_home_address(Ipv4Addr::LOCALHOST));
    }

    #[test]
    fn invalid_prefix_is_rejected() {
        assert_eq!(
            Subnet::new(Ipv4Addr::LOCALHOST, 33),
            Err(DomainError::InvalidPrefixLength(33))
        );
    }
}
