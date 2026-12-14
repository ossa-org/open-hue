//! How a bridge is found, trusted and talked to, and where the paired ones are kept.

mod bridge;
mod discovery;
mod network;
mod resources;
mod store;
mod tls;

pub use bridge::HttpBridges;
pub use discovery::LanDiscovery;
pub use store::{DocumentStore, MODEL};
