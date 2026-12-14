use std::collections::{BTreeMap, BTreeSet};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;

use async_trait::async_trait;
use futures::{StreamExt, stream};
use mdns_sd::{ServiceDaemon, ServiceEvent};
use open_hue_app::{DiscoveryPort, Found, HueError};
use open_hue_domain::is_home_address;
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout, timeout_at};

use crate::bridge::meet;
use crate::network::own_networks;

const SERVICE: &str = "_hue._tcp.local.";
const PORT: u16 = 443;
const LISTEN: Duration = Duration::from_secs(3);
const KNOCK: Duration = Duration::from_millis(400);
const MEET: Duration = Duration::from_secs(4);
const AT_ONCE: usize = 256;

/// The networks that home routers come with.
const HOMES: [[u8; 3]; 17] = [
    [192, 168, 0],
    [192, 168, 1],
    [192, 168, 2],
    [192, 168, 3],
    [192, 168, 4],
    [192, 168, 8],
    [192, 168, 10],
    [192, 168, 18],
    [192, 168, 31],
    [192, 168, 50],
    [192, 168, 68],
    [192, 168, 86],
    [192, 168, 88],
    [192, 168, 100],
    [192, 168, 178],
    [10, 0, 0],
    [10, 0, 1],
];

/// Finds bridges without asking anybody outside the home.
///
/// Bridges announce themselves. An announcement does not get into a container, so when none is
/// heard, the neighbours are asked one by one, and then the networks homes usually have.
#[derive(Debug, Clone, Copy, Default)]
pub struct LanDiscovery;

#[async_trait]
impl DiscoveryPort for LanDiscovery {
    async fn find(&self) -> Result<Vec<Found>, HueError> {
        let mut found = meet_all(announced().await).await;
        if found.is_empty() {
            let near = own_networks();
            found = knock(near.iter().flat_map(|one| one.scan_targets())).await;
        }
        if found.is_empty() {
            let usual = HOMES
                .iter()
                .flat_map(|[a, b, c]| (1..=254).map(move |last| Ipv4Addr::new(*a, *b, *c, last)));
            found = knock(usual).await;
        }
        tracing::info!(found = found.len(), "looked for bridges");
        Ok(found)
    }
}

async fn announced() -> BTreeSet<SocketAddrV4> {
    let mut heard = BTreeSet::new();
    let Ok(daemon) = ServiceDaemon::new() else {
        return heard;
    };
    if let Ok(events) = daemon.browse(SERVICE) {
        let until = Instant::now() + LISTEN;
        while let Ok(Ok(event)) = timeout_at(until, events.recv_async()).await {
            if let ServiceEvent::ServiceResolved(service) = event {
                let port = service.get_port();
                let addresses = service.get_addresses_v4().into_iter();
                heard.extend(addresses.map(|address| SocketAddrV4::new(address, port)));
            }
        }
    }
    let _ = daemon.shutdown();
    heard.retain(|address| is_home_address(*address.ip()));
    heard
}

/// Sees which addresses have an open door, and then who is behind it.
async fn knock(addresses: impl Iterator<Item = Ipv4Addr>) -> Vec<Found> {
    let targets: BTreeSet<_> = addresses
        .filter(|address| is_home_address(*address))
        .map(|address| SocketAddrV4::new(address, PORT))
        .collect();
    let open: BTreeSet<_> = stream::iter(targets)
        .map(|target| async move {
            let door = timeout(KNOCK, TcpStream::connect(target)).await;
            door.is_ok_and(|door| door.is_ok()).then_some(target)
        })
        .buffer_unordered(AT_ONCE)
        .filter_map(|target| async move { target })
        .collect()
        .await;
    meet_all(open).await
}

async fn meet_all(addresses: BTreeSet<SocketAddrV4>) -> Vec<Found> {
    let met: BTreeMap<_, _> = stream::iter(addresses)
        .map(|address| async move { timeout(MEET, meet(address)).await.ok().flatten() })
        .buffer_unordered(AT_ONCE)
        .filter_map(|found| async move { found.map(|found| (found.id.clone(), found)) })
        .collect()
        .await;
    met.into_values().collect()
}

#[cfg(test)]
mod tests {
    use open_hue_pretend::Bridge;
    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn only_a_bridge_is_met() {
        let bridge = Bridge::start().await.expect("bridge");
        let other = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let other = other.expect("other").local_addr().expect("address").port();
        let other = SocketAddrV4::new(Ipv4Addr::LOCALHOST, other);
        let met = meet_all([bridge.address(), other].into()).await;
        assert_eq!(met.len(), 1);
        assert_eq!(met[0].address, bridge.address());
        assert_eq!(met[0].name, "Pretend Bridge");
    }

    #[test]
    fn only_homes_are_asked() {
        let usual = HOMES.map(|[a, b, c]| Ipv4Addr::new(a, b, c, 1));
        assert!(usual.iter().all(|address| is_home_address(*address)));
    }
}
