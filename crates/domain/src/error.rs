use std::net::Ipv4Addr;

use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error("the id of a bridge has 16 hexadecimal digits")]
    InvalidBridgeId,
    #[error("a certificate is known by 64 hexadecimal digits")]
    InvalidFingerprint,
    #[error("the bridge gave a key that cannot be used")]
    InvalidKey,
    #[error("this light cannot do that")]
    NotPossible,
    #[error("there is nothing to change")]
    NothingToChange,
    #[error("prefix length {0} is not a valid IPv4 prefix")]
    InvalidPrefixLength(u8),
    #[error("netmask {0} is not a contiguous IPv4 netmask")]
    InvalidNetmask(Ipv4Addr),
}
