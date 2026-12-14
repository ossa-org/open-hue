//! The whole way to a bridge and back, over TLS, with a bridge that exists only here.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use open_hue_app::{BridgePort, Homes, HueError, Line, Order, Paired};
use open_hue_domain::{Change, Colour, Home, Paint, Target};
use open_hue_infrastructure::HttpBridges;
use open_hue_pretend::Bridge;
use serde_json::json;
use tokio::time::timeout;

async fn paired() -> (Bridge, Paired) {
    let bridge = Bridge::start().await.expect("bridge");
    bridge.press();
    let paired = HttpBridges::default()
        .pair(bridge.address())
        .await
        .expect("pair");
    (bridge, paired)
}

async fn next(homes: &mut Homes) -> Result<Home, HueError> {
    let next = timeout(Duration::from_secs(5), homes.next()).await;
    next.expect("in time").expect("an answer")
}

async fn until(homes: &mut Homes, is_so: impl Fn(&Home) -> bool) -> Home {
    loop {
        let home = next(homes).await.expect("home");
        if is_so(&home) {
            return home;
        }
    }
}

fn named<'a>(home: &'a Home, name: &str) -> &'a open_hue_domain::Light {
    let light = home.lights.iter().find(|light| light.name == name);
    light.expect("light")
}

#[tokio::test]
async fn nobody_gets_in_before_the_button_is_pressed() {
    let bridge = Bridge::start().await.expect("bridge");
    let early = HttpBridges::default().pair(bridge.address()).await;
    assert_eq!(early, Err(HueError::ButtonNotPressed));
    bridge.press();
    let paired = HttpBridges::default()
        .pair(bridge.address())
        .await
        .expect("pair");
    assert_eq!(paired.bridge.name, "Pretend Bridge");
    bridge.grow_old();
    let old = HttpBridges::default().pair(bridge.address()).await;
    assert_eq!(old, Err(HueError::TooOld));
}

#[tokio::test]
async fn a_home_is_read_and_changed() {
    let (bridge, paired) = paired().await;
    let Line { mut homes, wire } = HttpBridges::default().open(&paired).await.expect("open");
    let home = next(&mut homes).await.expect("home");
    let groups: Vec<_> = home.groups.iter().map(|group| &*group.name).collect();
    assert_eq!(
        groups,
        ["", "Bedroom", "Hall", "Kitchen", "Living room", "Dinner"]
    );
    assert_eq!(home.groups[0].lights.len(), home.lights.len());
    assert_eq!(home.sensors[0].temperature, Some(20.4));
    assert!(home.scenes.iter().any(|scene| scene.is_active));

    let sofa = Target::Light(named(&home, "Sofa").id.clone());
    let red = Change::colour(Colour {
        hue: 0.0,
        saturation: 100.0,
    });
    let order = Order::Change(sofa, red);
    wire.send(&order).await.expect("change");
    until(&mut homes, |home| {
        matches!(named(home, "Sofa").paint, Some(Paint::Colour(colour)) if colour.saturation > 95.0)
    })
    .await;

    let room = Target::Group(home.groups[4].id.clone());
    let order = Order::Change(room, Change::on(false));
    wire.send(&order).await.expect("change");
    until(&mut homes, |home| !home.groups[4].is_on).await;
    let (path, body) = bridge.asked().pop().expect("asked");
    assert!(path.starts_with("grouped_light/"));
    assert_eq!(body, json!({ "on": { "on": false } }));
}

#[tokio::test]
async fn what_happens_elsewhere_is_seen() {
    let (bridge, paired) = paired().await;
    let mut homes = HttpBridges::default()
        .open(&paired)
        .await
        .expect("open")
        .homes;
    let home = next(&mut homes).await.expect("home");
    let window = named(&home, "Window").id.clone();
    bridge.change("light", &window, json!({ "on": { "on": true } }));
    until(&mut homes, |home| named(home, "Window").is_on).await;
    bridge.remove(&window);
    let count = home.lights.len();
    until(&mut homes, |home| home.lights.len() == count - 1).await;
    bridge.add(json!({ "type": "light", "id": "new", "metadata": { "name": "New" } }));
    until(&mut homes, |home| home.lights.len() == count).await;
}

#[tokio::test]
async fn scenes_of_both_kinds_are_called_back() {
    let (bridge, paired) = paired().await;
    let Line { mut homes, wire } = HttpBridges::default().open(&paired).await.expect("open");
    let home = next(&mut homes).await.expect("home");
    for (name, action) in [("Night", "active"), ("Natural light", "activate")] {
        let scene = home.scenes.iter().find(|scene| scene.name == name);
        let scene = scene.expect("scene").id.clone();
        wire.send(&Order::Recall(scene.clone()))
            .await
            .expect("recall");
        let asked = bridge.asked().pop().expect("asked").1;
        assert_eq!(asked, json!({ "recall": { "action": action } }));
        until(&mut homes, |home| {
            home.scenes
                .iter()
                .any(|one| one.id == scene && one.is_active)
        })
        .await;
    }
    let gone = wire.send(&Order::Recall("gone".to_owned())).await;
    assert!(matches!(gone, Err(HueError::NotFound(_))));
}

#[tokio::test]
async fn a_refusal_is_told_in_the_words_of_the_bridge() {
    let (bridge, paired) = paired().await;
    let Line { mut homes, wire } = HttpBridges::default().open(&paired).await.expect("open");
    let home = next(&mut homes).await.expect("home");
    let sofa = named(&home, "Sofa").id.clone();
    bridge.fail(&sofa, axum::http::StatusCode::SERVICE_UNAVAILABLE);
    let order = Order::Change(Target::Light(sofa), Change::on(true));
    let answer = wire.send(&order).await;
    assert_eq!(
        answer,
        Err(HueError::NotDone("made to fail (503)".to_owned()))
    );
}

#[tokio::test]
async fn a_lost_bridge_ends_the_line() {
    let (bridge, paired) = paired().await;
    let mut homes = HttpBridges::default()
        .open(&paired)
        .await
        .expect("open")
        .homes;
    next(&mut homes).await.expect("home");
    bridge.hang_up();
    assert_eq!(next(&mut homes).await, Err(HueError::Unreachable));
    bridge.forget_apps();
    let refused = HttpBridges::default().open(&paired).await;
    assert_eq!(refused.err(), Some(HueError::Refused));
}

#[tokio::test]
async fn a_bridge_that_hangs_is_lost_though_it_holds_the_line() {
    let (bridge, paired) = paired().await;
    let often = HttpBridges::knocking_every(Duration::from_millis(50));
    let mut homes = often.open(&paired).await.expect("open").homes;
    next(&mut homes).await.expect("home");
    let quiet = timeout(Duration::from_millis(300), homes.next()).await;
    assert!(quiet.is_err(), "a quiet bridge is not lost");
    bridge.freeze();
    let lost = timeout(Duration::from_secs(15), homes.next()).await;
    assert_eq!(lost.expect("in time"), Some(Err(HueError::Unreachable)));
}

#[tokio::test]
async fn the_key_is_never_shown_to_a_stranger() {
    let (_bridge, mut paired) = paired().await;
    let stranger = Bridge::start().await.expect("stranger");
    stranger.press();
    paired.bridge.address = stranger.address();
    let answer = HttpBridges::default().open(&paired).await;
    assert_eq!(answer.err(), Some(HueError::Stranger));
    let nobody = Arc::new(tokio::net::TcpListener::bind("127.0.0.1:0").await);
    let port = nobody
        .as_ref()
        .as_ref()
        .expect("port")
        .local_addr()
        .expect("address")
        .port();
    drop(nobody);
    paired.bridge.address.set_port(port);
    let answer = HttpBridges::default().open(&paired).await;
    assert_eq!(answer.err(), Some(HueError::Unreachable));
}
