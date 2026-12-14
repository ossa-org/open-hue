//! The whole plugin in a browser, with a made-up bridge and no portal.
//!
//! `cargo run -p open-hue-plugin --example workbench` and open the address it prints. With `empty`
//! at the end there is no bridge yet, the way a person sees it first.
#![allow(clippy::print_stdout)]

#[cfg(unix)]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::Path;
    use std::sync::Arc;

    use open_home_plugin::protocol::Caller;
    use open_home_plugin::testing::FakeHome;
    use open_home_plugin::view::axum;
    use open_home_plugin::view::axum::extract::Request;
    use open_home_plugin::view::axum::http::HeaderValue;
    use open_home_plugin::view::axum::middleware::{Next, from_fn};
    use open_hue_app::{BridgePort, Hue, Ports, StorePort};
    use open_hue_infrastructure::{DocumentStore, HttpBridges, LanDiscovery, MODEL};
    use open_hue_plugin::{HuePlugin, view};
    use open_hue_pretend::Bridge;

    const ADDRESS: &str = "127.0.0.1:1440";
    const PERSON: &str = r#"{"person":"Ala","all":"manage"}"#;

    let (_portal, home) = FakeHome::start(MODEL.app).await?;
    let store = DocumentStore::new(home.documents(MODEL).await?);
    let bridge = Bridge::start().await?;
    bridge.press();
    if std::env::args().nth(1).as_deref() != Some("empty") {
        store
            .keep(&HttpBridges::default().pair(bridge.address()).await?)
            .await?;
    }
    let hue = Hue::start(Ports {
        discovery: Arc::new(LanDiscovery),
        bridges: Arc::new(HttpBridges::default()),
        store: Arc::new(store),
    })
    .await?;
    let plugin = HuePlugin::start(home.clone(), hue);
    home.attach(plugin.clone());
    let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web");
    let view = view(plugin, &web).layer(from_fn(|mut request: Request, next: Next| {
        let person = HeaderValue::from_static(PERSON);
        request.headers_mut().insert(Caller::HEADER, person);
        next.run(request)
    }));
    println!("http://{ADDRESS}");
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    Ok(axum::serve(listener, view).await?)
}

#[cfg(not(unix))]
fn main() {}
