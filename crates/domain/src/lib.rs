//! Lights, rooms and bridges, and the rules about them. Nothing here knows how a bridge is reached.

mod bridge;
mod change;
mod colour;
mod error;
mod home;
mod network;

pub use bridge::{ApplicationKey, Bridge, BridgeId, Fingerprint, Link};
pub use change::Change;
pub use colour::{Colour, Gamut, Kelvin, Xy};
pub use error::DomainError;
pub use home::{
    Group, GroupKind, Home, Light, Paint, Scene, Sensor, Target, WarmthRange, shared_paint,
};
pub use network::{Subnet, is_home_address};
