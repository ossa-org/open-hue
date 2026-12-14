//! What a person can do with the lights of a home. Bridges, the network and the store are behind
//! ports, so nothing here knows how they work.

mod error;
mod hue;
mod pace;
mod ports;
#[cfg(feature = "testing")]
pub mod testing;

pub use error::HueError;
pub use hue::{BridgeState, Hue};
pub use ports::{
    BridgePort, DiscoveryPort, Found, Homes, Line, Order, Paired, Ports, StorePort, Wire,
};
