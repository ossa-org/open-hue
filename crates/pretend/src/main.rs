//! A bridge with made-up rooms, for a look at the interface without one.
//!
//! The button counts as pressed from the start. Takes the address to listen on.

use std::net::SocketAddrV4;

use open_hue_pretend::Bridge;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let address = std::env::args().nth(1);
    let address = address.as_deref().unwrap_or("127.0.0.1:8443");
    let address: SocketAddrV4 = address.parse().map_err(std::io::Error::other)?;
    let bridge = Bridge::start_at(address).await?;
    bridge.press();
    std::future::pending().await
}
