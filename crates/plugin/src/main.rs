#[cfg(unix)]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::Path;
    use std::sync::Arc;

    use open_home_plugin::{Home, Settings};
    use open_hue_app::{Hue, Ports};
    use open_hue_infrastructure::{DocumentStore, HttpBridges, LanDiscovery, MODEL};
    use open_hue_plugin::{HuePlugin, view};

    open_home_plugin::start_log();
    let settings = Settings::from_env()?;
    let home = Home::connect(&settings, MODEL.version).await?;
    let documents = home.documents(MODEL).await?;
    let hue = Hue::start(Ports {
        discovery: Arc::new(LanDiscovery),
        bridges: Arc::new(HttpBridges::default()),
        store: Arc::new(DocumentStore::new(documents)),
    })
    .await?;
    let plugin = HuePlugin::start(home.clone(), hue);
    let view = view(plugin.clone(), Path::new("web"));
    Ok(home.serve(&settings, plugin, view).await?)
}

#[cfg(not(unix))]
fn main() {}
