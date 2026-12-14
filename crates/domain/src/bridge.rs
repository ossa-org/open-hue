use std::fmt;
use std::net::SocketAddrV4;

use crate::DomainError;

/// The id a bridge was made with, in capital letters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BridgeId(String);

impl BridgeId {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        if is_hexadecimal(text, 16) {
            Ok(Self(text.to_ascii_uppercase()))
        } else {
            Err(DomainError::InvalidBridgeId)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BridgeId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The SHA-256 of the certificate that a bridge shows. Nobody signs for a bridge, so it is known by
/// this, the way SSH knows a host.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fingerprint(String);

impl Fingerprint {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        if is_hexadecimal(text, 64) {
            Ok(Self(text.to_ascii_lowercase()))
        } else {
            Err(DomainError::InvalidFingerprint)
        }
    }

    pub fn of_digest(digest: &[u8]) -> Result<Self, DomainError> {
        let text: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        Self::parse(&text)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What opens a bridge to this app. It is a secret, so it has no text of its own.
#[derive(Clone, PartialEq, Eq)]
pub struct ApplicationKey(String);

impl ApplicationKey {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let is_plain =
            |letter: char| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_';
        if (10..=128).contains(&text.len()) && text.chars().all(is_plain) {
            Ok(Self(text.to_owned()))
        } else {
            Err(DomainError::InvalidKey)
        }
    }

    /// The secret itself, for the bridge and for the store.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApplicationKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ApplicationKey(…)")
    }
}

/// A bridge in the home, and where it was reached last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bridge {
    pub id: BridgeId,
    pub name: String,
    pub model: String,
    pub address: SocketAddrV4,
    pub fingerprint: Fingerprint,
}

/// How the app and a bridge get along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Connecting,
    Connected,
    Unreachable,
    Stranger,
    Refused,
}

impl Link {
    pub fn name(self) -> &'static str {
        match self {
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::Unreachable => "unreachable",
            Self::Stranger => "stranger",
            Self::Refused => "refused",
        }
    }

    /// Whether trying again changes nothing until a person pairs the bridge anew.
    pub fn needs_pairing(self) -> bool {
        matches!(self, Self::Stranger | Self::Refused)
    }
}

fn is_hexadecimal(text: &str, length: usize) -> bool {
    text.len() == length && text.chars().all(|letter| letter.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bridge_has_one_id_however_it_is_written() {
        let one = BridgeId::parse("001788fffeae1b58").expect("id");
        assert_eq!(one, BridgeId::parse("001788FFFEAE1B58").expect("id"));
        assert_eq!(one.to_string(), "001788FFFEAE1B58");
        for wrong in ["", "001788fffeae1b5", "001788fffeae1b5g"] {
            assert_eq!(BridgeId::parse(wrong), Err(DomainError::InvalidBridgeId));
        }
    }

    #[test]
    fn a_fingerprint_is_made_of_a_whole_digest() {
        let one = Fingerprint::of_digest(&[0xAB; 32]).expect("fingerprint");
        assert_eq!(one.as_str(), "ab".repeat(32));
        assert_eq!(
            Fingerprint::of_digest(&[0xAB; 20]),
            Err(DomainError::InvalidFingerprint)
        );
    }

    #[test]
    fn a_key_is_not_written_down_by_accident() {
        let key = ApplicationKey::parse("onlyForTests-0000000000").expect("key");
        assert!(!format!("{key:?}").contains("onlyForTests"));
        assert_eq!(key.expose(), "onlyForTests-0000000000");
        for wrong in ["", "short", "with a space in it", "with\nanother line"] {
            assert_eq!(ApplicationKey::parse(wrong), Err(DomainError::InvalidKey));
        }
    }

    #[test]
    fn only_a_person_mends_a_bridge_that_refuses() {
        assert!(Link::Refused.needs_pairing() && Link::Stranger.needs_pairing());
        assert!(!Link::Unreachable.needs_pairing());
    }
}
