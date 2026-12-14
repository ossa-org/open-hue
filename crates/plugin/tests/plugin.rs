//! The plugin between a portal and a bridge that only exist in this test.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use http_body_util::BodyExt;
use open_home_plugin::documents::Archive;
use open_home_plugin::protocol::{Act, Caller, Manifest, Thing};
use open_home_plugin::testing::FakeHome;
use open_home_plugin::view::axum::Router;
use open_home_plugin::view::axum::body::Body;
use open_home_plugin::view::axum::http::{Method, Request, StatusCode};
use open_hue_app::testing::{FakeHue, paired};
use open_hue_app::{BridgePort, Hue, HueError, Ports, StorePort};
use open_hue_infrastructure::{DocumentStore, HttpBridges, MODEL};
use open_hue_plugin::{HuePlugin, view};
use open_hue_pretend::Bridge;
use serde_json::{Value, json};
use tower::ServiceExt;

const ALA: &str = r#"{"person":"Ala","all":"manage"}"#;
const PATIENCE: Duration = Duration::from_secs(5);

struct Stage {
    portal: FakeHome,
    bridge: Bridge,
    view: Router,
}

async fn start(has_bridge: bool) -> Stage {
    let (portal, home) = FakeHome::start(MODEL.app).await.expect("portal");
    let documents = home.documents(MODEL).await.expect("documents");
    let store = DocumentStore::new(documents);
    let bridge = Bridge::start().await.expect("bridge");
    bridge.press();
    if has_bridge {
        let paired = HttpBridges::default()
            .pair(bridge.address())
            .await
            .expect("pair");
        store.keep(&paired).await.expect("keep");
    }
    let hue = Hue::start(Ports {
        discovery: Arc::new(FakeHue::default()),
        bridges: Arc::new(HttpBridges::default()),
        store: Arc::new(store),
    });
    let plugin = HuePlugin::start(home.clone(), hue.await.expect("hue"));
    home.attach(plugin.clone());
    let view = view(plugin, Path::new("../../web"));
    Stage {
        portal,
        bridge,
        view,
    }
}

impl Stage {
    async fn thing(&self, title: &str, is_so: impl Fn(&Thing) -> bool) -> Thing {
        let look = async {
            loop {
                let things = self.portal.things();
                let found = things.into_iter().find(|thing| thing.title == title);
                if let Some(thing) = found.filter(|thing| is_so(thing)) {
                    return thing;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(PATIENCE, look).await.expect("in time")
    }

    async fn ask(
        &self,
        caller: &str,
        method: Method,
        path: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        ask(&self.view, caller, method, path, body).await
    }
}

async fn ask(
    view: &Router,
    caller: &str,
    method: Method,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(Caller::HEADER, caller)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()));
    let answer = view.clone().oneshot(request.expect("request")).await;
    let answer = answer.expect("answer");
    let status = answer.status();
    let body = answer.into_body().collect().await.expect("body").to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or_default())
}

fn person(thing: &str, level: &str) -> String {
    json!({ "person": "Jan", "things": { thing: level } }).to_string()
}

#[test]
fn the_manifest_names_this_version() {
    let manifest = Manifest::parse(include_str!("../../../open-home.json")).expect("manifest");
    assert_eq!(manifest.id.to_string(), MODEL.app);
    assert_eq!(manifest.version, MODEL.version);
}

#[test]
fn every_language_has_the_same_words() {
    let read = |path: &Path| {
        let text = std::fs::read_to_string(path).expect("file");
        let words: BTreeMap<String, String> = serde_json::from_str(&text).expect("words");
        assert!(words.values().all(|word| !word.is_empty()), "{path:?}");
        words.into_keys().collect::<Vec<_>>()
    };
    let folder = Path::new("../../web/languages");
    let polish = read(&folder.join("pl.json"));
    for file in std::fs::read_dir(folder).expect("languages") {
        let path = file.expect("file").path();
        assert_eq!(read(&path), polish, "{path:?}");
    }
    for script in ["page", "controls", "widgets", "bridges"] {
        let text = std::fs::read_to_string(format!("../../web/{script}.js")).expect("script");
        for word in text
            .split("say(\"")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
        {
            assert!(polish.iter().any(|known| known == word), "{word}");
        }
    }
}

#[tokio::test]
async fn the_portal_changes_a_light_and_hears_what_became_of_it() {
    let stage = start(true).await;
    let sofa = stage.thing("Sofa", |thing| thing.available).await;
    assert_eq!(sofa.area.as_deref(), Some("Living room"));
    let dim = Act::write(&sofa.id, "brightness", 20.0);
    stage.portal.act(&dim).await.expect("act");
    stage
        .thing("Sofa", |thing| thing.values["brightness"] == 20.0)
        .await;

    let color = json!({ "hue": 240.0, "saturation": 100.0 });
    let blue = Act::write(&sofa.id, "color", color);
    stage.portal.act(&blue).await.expect("act");
    let sofa = stage
        .thing("Sofa", |thing| !thing.values["color"].is_null())
        .await;
    assert_eq!(sofa.values["warmth"], Value::Null);
    assert!(
        stage
            .portal
            .act(&Act::write(&sofa.id, "smell", 1))
            .await
            .is_err()
    );
    assert!(
        stage
            .portal
            .act(&Act::call(&sofa.id, "dance", ()))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn the_portal_calls_back_a_scene_and_switches_a_room() {
    let stage = start(true).await;
    let room = stage
        .thing("Bedroom", |thing| thing.values["on"] == false)
        .await;
    let choices = &room.actions["scene"].input.as_ref().expect("input").0;
    assert!(choices["properties"]["scene"].to_string().contains("Night"));
    let (_, home) = stage.ask(ALA, Method::GET, "/api/home", Value::Null).await;
    let scenes = home["scenes"].as_array().expect("scenes");
    let night = scenes
        .iter()
        .find(|one| one["name"] == "Night" && one["group"] == room.id.as_str());
    let night = night.expect("night")["id"].clone();
    let recall = Act::call(&room.id, "scene", json!({ "scene": night }));
    stage.portal.act(&recall).await.expect("act");
    stage
        .thing("Bedroom", |thing| thing.values["on"] == true)
        .await;
    stage
        .portal
        .act(&Act::write(&room.id, "on", false))
        .await
        .expect("act");
    stage
        .thing("Bedroom", |thing| thing.values["on"] == false)
        .await;
}

#[tokio::test]
async fn a_lost_bridge_takes_its_lights_out_of_reach() {
    let stage = start(true).await;
    let sofa = stage.thing("Sofa", |thing| thing.available).await;
    stage.bridge.forget_apps();
    stage.thing("Sofa", |thing| !thing.available).await;
    let answer = stage.portal.act(&Act::write(&sofa.id, "on", true)).await;
    assert!(answer.is_err());
    let (_, home) = stage.ask(ALA, Method::GET, "/api/home", Value::Null).await;
    assert_ne!(home["bridges"][0]["link"], "connected");
}

#[tokio::test]
async fn everybody_sees_and_changes_only_what_they_may() {
    let stage = start(true).await;
    let room = stage.thing("Living room", |_| true).await.id;
    let sofa = stage.thing("Sofa", |_| true).await.id;
    let kitchen = stage.thing("Counter", |_| true).await.id;

    let viewer = person(&room, "view");
    let (_, seen) = stage
        .ask(&viewer, Method::GET, "/api/home", Value::Null)
        .await;
    assert_eq!(seen["groups"].as_array().expect("groups").len(), 1);
    assert_eq!(seen["lights"].as_array().expect("lights").len(), 4);
    assert_eq!(seen["lights"][0]["mayChange"], false);
    assert_eq!(seen["bridges"], json!([]));
    let path = format!("/api/things/{sofa}");
    let on = json!({ "on": true });
    let (status, _) = stage.ask(&viewer, Method::POST, &path, on.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let guest = person(&room, "control");
    let (status, _) = stage.ask(&guest, Method::POST, &path, on.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let path = format!("/api/things/{kitchen}");
    let (status, _) = stage.ask(&guest, Method::POST, &path, on).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for scene in seen["scenes"].as_array().expect("scenes").iter().take(1) {
        let path = format!("/api/scenes/{}", scene["id"].as_str().expect("id"));
        let (status, _) = stage.ask(&viewer, Method::POST, &path, Value::Null).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = stage.ask(&guest, Method::POST, &path, Value::Null).await;
        assert_eq!(status, StatusCode::OK);
    }
    for (method, path) in [
        (Method::GET, "/api/bridges"),
        (Method::POST, "/api/bridges"),
        (Method::DELETE, "/api/bridges/001788FFFE000001"),
    ] {
        let body = json!({ "address": "192.168.1.2" });
        let (status, _) = stage.ask(&guest, method, path, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
}

#[tokio::test]
async fn a_bridge_is_found_paired_and_forgotten_on_the_page() {
    let (_portal, home) = FakeHome::start(MODEL.app).await.expect("portal");
    let fake = FakeHue::default();
    fake.next_pairing(Err(HueError::ButtonNotPressed));
    let hue = Hue::start(fake.ports()).await.expect("hue");
    let view = view(HuePlugin::start(home, hue), Path::new("../../web"));
    let (_, shown) = ask(&view, ALA, Method::GET, "/api/home", Value::Null).await;
    assert_eq!(shown["isPaired"], false);
    let (_, found) = ask(&view, ALA, Method::GET, "/api/bridges", Value::Null).await;
    let address = json!({ "address": found[0]["address"] });
    let (status, early) = ask(&view, ALA, Method::POST, "/api/bridges", address.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(early["code"], "button-not-pressed");
    let (status, _) = ask(&view, ALA, Method::POST, "/api/bridges", address).await;
    assert_eq!(status, StatusCode::OK);
    let far = json!({ "address": "8.8.8.8" });
    let (status, _) = ask(&view, ALA, Method::POST, "/api/bridges", far).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let path = format!("/api/bridges/{}", paired().bridge.id);
    let (status, _) = ask(&view, ALA, Method::DELETE, &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = ask(&view, ALA, Method::DELETE, &path, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_backup_brings_the_bridges_back() {
    let stage = start(true).await;
    let backup = Archive::make(stage.portal.documents(), MODEL.app, MODEL.version).await;
    let fresh = start(false).await;
    assert!(fresh.portal.things().is_empty());
    fresh
        .portal
        .import(&backup.expect("backup"))
        .await
        .expect("import");
    fresh.thing("Sofa", |thing| thing.available).await;
    fresh.portal.stop().await.expect("stop");
}
