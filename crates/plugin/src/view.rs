use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::Path;
use std::sync::Arc;

use futures::Stream;
use open_home_plugin::protocol::{Caller, Failure, FailureCode, Level};
use open_home_plugin::view::axum::extract::{Path as Segment, State};
use open_home_plugin::view::axum::http::StatusCode;
use open_home_plugin::view::axum::response::sse::{Event, KeepAlive, Sse};
use open_home_plugin::view::axum::response::{IntoResponse, Response};
use open_home_plugin::view::axum::routing::{delete, get, post};
use open_home_plugin::view::axum::{Json, Router};
use open_home_plugin::view::{Person, Problem, files};
use open_hue_app::HueError;
use open_hue_domain::{BridgeId, Home, Paint};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::sync::broadcast::error::RecvError;

use crate::HuePlugin;
use crate::plugin::failure;
use crate::rights::level;
use crate::thing::change_of;

const PORT: u16 = 443;

type Plugin = State<Arc<HuePlugin>>;

/// The page of the plugin and what it asks. `web` is the folder of the page.
pub fn view(plugin: Arc<HuePlugin>, web: &Path) -> Router {
    Router::new()
        .route("/api/home", get(show))
        .route("/api/changes", get(changes))
        .route("/api/things/{id}", post(change))
        .route("/api/scenes/{id}", post(recall))
        .route("/api/bridges", get(find).post(pair))
        .route("/api/bridges/{id}", delete(forget))
        .with_state(plugin)
        .merge(files(web))
}

/// A failure with the code of the app, so the page can tell a missing press from a lost bridge.
struct Trouble(HueError);

impl IntoResponse for Trouble {
    fn into_response(self) -> Response {
        let code = self.0.code();
        let status = Problem(failure(&self.0)).into_response().status();
        let status = if code == "button-not-pressed" {
            StatusCode::CONFLICT
        } else {
            status
        };
        let body = json!({ "code": code, "message": self.0.to_string() });
        (status, Json(body)).into_response()
    }
}

fn refused() -> Problem {
    Failure::new(FailureCode::Refused, "you may not do this here").into()
}

/// Only what this person may see, each with whether they may change it.
async fn show(State(plugin): Plugin, Person(caller): Person) -> Json<Value> {
    let home = plugin.hue().home();
    let may_manage = caller.may_all(Level::Manage);
    let bridges = plugin.hue().bridges();
    let bridges = bridges.iter().filter(|_| may_manage).map(|one| {
        json!({
            "id": one.bridge.id.as_str(),
            "name": one.bridge.name,
            "model": one.bridge.model,
            "address": one.bridge.address.ip().to_string(),
            "link": one.link.name(),
        })
    });
    let bridges: Vec<_> = bridges.collect();
    let mut shown = seen(&home, &caller);
    shown["bridges"] = bridges.into();
    shown["mayManage"] = may_manage.into();
    shown["isPaired"] = (!plugin.hue().bridges().is_empty()).into();
    Json(shown)
}

fn seen(home: &Home, caller: &Caller) -> Value {
    let may_change = |id: &str| level(caller, home, id).map(|level| level >= Level::Control);
    let lights = home.lights.iter().filter_map(|light| {
        Some(json!({
            "id": light.id,
            "name": light.name,
            "room": light.room,
            "isReachable": light.is_reachable,
            "isOn": light.is_on,
            "brightness": light.brightness,
            "paint": light.paint.map(paint),
            "warmth": light.warmth.map(|range| [range.warmest.0, range.coolest.0]),
            "hasColor": light.gamut.is_some(),
            "effect": light.effect,
            "effects": light.effects,
            "mayChange": may_change(&light.id)?,
        }))
    });
    let groups = home.groups.iter().filter_map(|group| {
        Some(json!({
            "id": group.id,
            "name": group.name,
            "kind": group.kind.name(),
            "lights": group.lights,
            "isOn": group.is_on,
            "brightness": group.brightness,
            "mayChange": may_change(&group.id)?,
        }))
    });
    let scenes = home.scenes.iter().filter_map(|scene| {
        may_change(&scene.group)?;
        Some(json!({
            "id": scene.id,
            "name": scene.name,
            "group": scene.group,
            "isActive": scene.is_active,
            "followsTheDay": scene.follows_the_day,
            "colors": scene.colours.iter().copied().map(paint).collect::<Vec<_>>(),
        }))
    });
    let sensors = home.sensors.iter().filter_map(|sensor| {
        may_change(&sensor.id)?;
        Some(json!({
            "id": sensor.id,
            "name": sensor.name,
            "room": sensor.room,
            "isReachable": sensor.is_reachable,
            "motion": sensor.motion,
            "isOpen": sensor.is_open,
            "temperature": sensor.temperature,
            "lux": sensor.lux,
            "battery": sensor.battery,
        }))
    });
    json!({
        "lights": lights.collect::<Vec<_>>(),
        "groups": groups.collect::<Vec<_>>(),
        "scenes": scenes.collect::<Vec<_>>(),
        "sensors": sensors.collect::<Vec<_>>(),
    })
}

fn paint(paint: Paint) -> Value {
    match paint {
        Paint::White(kelvin) => json!({ "kelvin": kelvin.0 }),
        Paint::Colour(colour) => json!({ "hue": colour.hue, "saturation": colour.saturation }),
    }
}

/// Changes one or more properties at once, by the names the portal knows them by.
async fn change(
    State(plugin): Plugin,
    Person(caller): Person,
    Segment(id): Segment<String>,
    Json(values): Json<Map<String, Value>>,
) -> Result<(), Problem> {
    if level(&caller, &plugin.hue().home(), &id) < Some(Level::Control) {
        return Err(refused());
    }
    let mut all = open_hue_domain::Change::default();
    for (property, value) in &values {
        all.then(change_of(property, value)?);
    }
    Ok(plugin.change(&id, all).await?)
}

async fn recall(
    State(plugin): Plugin,
    Person(caller): Person,
    Segment(id): Segment<String>,
) -> Result<(), Problem> {
    let home = plugin.hue().home();
    let scene = home.scenes.iter().find(|scene| scene.id == id);
    let group = scene.map_or("", |scene| &scene.group);
    if level(&caller, &home, group) < Some(Level::Control) {
        return Err(refused());
    }
    Ok(plugin.recall(&id).await?)
}

async fn find(State(plugin): Plugin, Person(caller): Person) -> Result<Json<Value>, Response> {
    manage(&caller)?;
    let found = plugin.hue().find().await.map_err(trouble)?;
    let found = found.iter().map(|one| {
        json!({
            "id": one.id.as_str(),
            "name": one.name,
            "model": one.model,
            "address": one.address.to_string(),
        })
    });
    Ok(Json(found.collect()))
}

#[derive(Deserialize)]
struct Where {
    address: String,
}

async fn pair(
    State(plugin): Plugin,
    Person(caller): Person,
    Json(Where { address }): Json<Where>,
) -> Result<(), Response> {
    manage(&caller)?;
    let address = read_address(&address).ok_or_else(|| trouble(HueError::NotAtHome))?;
    plugin.hue().pair(address).await.map_err(trouble)?;
    Ok(())
}

async fn forget(
    State(plugin): Plugin,
    Person(caller): Person,
    Segment(id): Segment<String>,
) -> Result<(), Response> {
    manage(&caller)?;
    let id = BridgeId::parse(&id).map_err(|error| trouble(error.into()))?;
    plugin.hue().forget(&id).await.map_err(trouble)
}

fn manage(caller: &Caller) -> Result<(), Response> {
    if caller.may_all(Level::Manage) {
        Ok(())
    } else {
        Err(refused().into_response())
    }
}

fn trouble(error: HueError) -> Response {
    Trouble(error).into_response()
}

/// An address the way people write it. The port is only there when a bridge is behind another.
fn read_address(text: &str) -> Option<SocketAddrV4> {
    let text = text.trim();
    let alone = text.parse::<Ipv4Addr>().ok();
    let alone = alone.map(|address| SocketAddrV4::new(address, PORT));
    alone.or_else(|| text.parse().ok())
}

/// Says when something is different. The page then asks for what it may see.
async fn changes(
    State(plugin): Plugin,
    Person(_): Person,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let events = futures::stream::unfold(plugin.hue().changes(), |mut changes| async move {
        if changes.recv().await == Err(RecvError::Closed) {
            return None;
        }
        while changes.try_recv().is_ok() {}
        Some((Ok(Event::default().data("home")), changes))
    });
    Sse::new(events).keep_alive(KeepAlive::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_may_come_without_a_port() {
        let plain = read_address(" 192.168.1.2 ").expect("address");
        assert_eq!(plain.port(), PORT);
        let other = read_address("192.168.1.2:8443").expect("address");
        assert_eq!(other.port(), 8443);
        assert_eq!(read_address("bridge.example.com"), None);
    }
}
