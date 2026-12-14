use std::fmt;
use std::net::SocketAddrV4;
use std::sync::Arc;

use async_trait::async_trait;
use futures::stream::BoxStream;
use open_hue_domain::{ApplicationKey, Bridge, BridgeId, Change, Home, Target};

use crate::HueError;

/// A bridge that answered, before anybody paired it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub id: BridgeId,
    pub name: String,
    pub model: String,
    pub address: SocketAddrV4,
}

/// A bridge together with the key that opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paired {
    pub bridge: Bridge,
    pub key: ApplicationKey,
}

/// What a bridge is asked to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    Change(Target, Change),
    Recall(String),
}

/// Everything behind a bridge, again each time something is different. It ends with an error.
pub type Homes = BoxStream<'static, Result<Home, HueError>>;

/// An open connection to a bridge.
pub struct Line {
    pub homes: Homes,
    pub wire: Arc<dyn Wire>,
}

impl fmt::Debug for Line {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Line").finish_non_exhaustive()
    }
}

/// Finds bridges in the home.
#[async_trait]
pub trait DiscoveryPort: Send + Sync {
    async fn find(&self) -> Result<Vec<Found>, HueError>;
}

/// Talks to a bridge.
#[async_trait]
pub trait BridgePort: Send + Sync {
    /// Asks once for a key. Without a press of the button it is [`HueError::ButtonNotPressed`].
    async fn pair(&self, address: SocketAddrV4) -> Result<Paired, HueError>;
    /// Opens a connection. The key is sent only to a device with the certificate of the bridge.
    async fn open(&self, paired: &Paired) -> Result<Line, HueError>;
}

/// Sends orders over an open connection.
#[async_trait]
pub trait Wire: Send + Sync {
    async fn send(&self, order: &Order) -> Result<(), HueError>;
}

/// Keeps the paired bridges.
#[async_trait]
pub trait StorePort: Send + Sync {
    async fn all(&self) -> Result<Vec<Paired>, HueError>;
    async fn keep(&self, paired: &Paired) -> Result<(), HueError>;
    async fn forget(&self, id: &BridgeId) -> Result<(), HueError>;
}

/// All that the app needs from outside.
#[derive(Clone)]
pub struct Ports {
    pub discovery: Arc<dyn DiscoveryPort>,
    pub bridges: Arc<dyn BridgePort>,
    pub store: Arc<dyn StorePort>,
}

impl fmt::Debug for Ports {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Ports").finish_non_exhaustive()
    }
}
