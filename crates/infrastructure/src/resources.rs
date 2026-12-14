use std::collections::HashMap;

use open_hue_domain::{
    Change, Colour, Gamut, Group, GroupKind, Home, Kelvin, Light, Paint, Scene, Sensor, Target,
    WarmthRange, Xy,
};
use serde_json::{Map, Value, json};

const NO_EFFECT: &str = "no_effect";

/// All that a bridge has told, in its own words.
///
/// An event holds only what is different, so it is merged into what is known. The home is then read
/// from the whole. Words that nobody here understands stay where they are and do no harm.
#[derive(Debug, Default)]
pub struct Resources(HashMap<String, Value>);

impl Resources {
    pub fn replace(&mut self, all: Vec<Value>) {
        self.0 = all.into_iter().filter_map(with_id).collect();
    }

    /// Takes in one message of the event stream. Says whether anything is different.
    pub fn take(&mut self, events: &Value) -> bool {
        let mut is_different = false;
        for event in list(events) {
            for data in list(&event["data"]) {
                is_different |= self.take_one(text(&event["type"]), data);
            }
        }
        is_different
    }

    fn take_one(&mut self, kind: &str, data: &Value) -> bool {
        let id = text(&data["id"]);
        match kind {
            "add" => {
                let Some((id, data)) = with_id(data.clone()) else {
                    return false;
                };
                self.0.insert(id, data);
                true
            }
            "delete" => self.0.remove(id).is_some(),
            "update" => self.0.get_mut(id).is_some_and(|known| merge(known, data)),
            _ => false,
        }
    }

    pub fn home(&self) -> Home {
        let mut home = Home {
            lights: self.of("light").filter_map(|one| self.light(one)).collect(),
            groups: ["bridge_home", "room", "zone"]
                .into_iter()
                .flat_map(|kind| self.of(kind))
                .filter_map(|one| self.group(one))
                .collect(),
            scenes: self.scenes(),
            sensors: self
                .of("device")
                .filter_map(|one| self.sensor(one))
                .collect(),
        };
        home.lights
            .sort_by_cached_key(|one| order(&one.name, &one.id));
        home.groups
            .sort_by_cached_key(|one| (one.kind as u8, order(&one.name, &one.id)));
        home.scenes
            .sort_by_cached_key(|one| order(&one.name, &one.id));
        home.sensors
            .sort_by_cached_key(|one| order(&one.name, &one.id));
        home
    }

    /// Where a change goes and what it says there.
    pub fn request(&self, target: &Target, change: &Change) -> Option<(String, Value)> {
        match target {
            Target::Light(id) => {
                let light = self.light(self.0.get(id)?)?;
                let has_v2 = self.0[id].get("effects_v2").is_some();
                let body = words(change, light.gamut, has_v2);
                Some((format!("light/{id}"), body))
            }
            Target::Group(id) => {
                let grouped = service(self.0.get(id)?, "grouped_light")?;
                Some((
                    format!("grouped_light/{grouped}"),
                    words(change, None, false),
                ))
            }
        }
    }

    /// Where a scene is called back and with which words.
    pub fn recall(&self, id: &str) -> Option<(String, Value)> {
        let (kind, action) = match text(&self.0.get(id)?["type"]) {
            "smart_scene" => ("smart_scene", "activate"),
            "scene" => ("scene", "active"),
            _ => return None,
        };
        Some((
            format!("{kind}/{id}"),
            json!({ "recall": { "action": action } }),
        ))
    }

    fn of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Value> {
        self.0.values().filter(move |one| one["type"] == kind)
    }

    fn light(&self, light: &Value) -> Option<Light> {
        let id = text(&light["id"]);
        if id.is_empty() {
            return None;
        }
        let device = self.0.get(text(&light["owner"]["rid"]));
        let is_alone = device.is_none_or(|device| {
            let lights = list(&device["services"]).filter(|one| one["rtype"] == "light");
            lights.count() < 2
        });
        let name = device
            .filter(|_| is_alone)
            .map_or("", |device| text(&device["metadata"]["name"]));
        let name = if name.is_empty() {
            text(&light["metadata"]["name"])
        } else {
            name
        };
        let warmth = warmth(&light["color_temperature"]);
        let gamut = light.get("color").map(|color| gamut(&color["gamut"]));
        let effects = match light.get("effects_v2") {
            Some(effects) => (
                &effects["status"]["effect"],
                &effects["action"]["effect_values"],
            ),
            None => (
                &light["effects"]["status"],
                &light["effects"]["effect_values"],
            ),
        };
        let is_effect = |effect: &&str| !effect.is_empty() && *effect != NO_EFFECT;
        Some(Light {
            id: id.to_owned(),
            name: name.to_owned(),
            room: device.and_then(|device| self.room_of(device)),
            is_reachable: device.is_none_or(|device| self.is_reachable(device)),
            is_on: light["on"]["on"] == true,
            brightness: light["dimming"]["brightness"].as_f64(),
            paint: paint(light),
            warmth,
            gamut,
            effect: Some(text(effects.0)).filter(is_effect).map(str::to_owned),
            effects: list(effects.1)
                .map(text)
                .filter(is_effect)
                .map(str::to_owned)
                .collect(),
        })
    }

    fn room_of(&self, device: &Value) -> Option<String> {
        self.of("room")
            .find(|room| list(&room["children"]).any(|child| child["rid"] == device["id"]))
            .map(|room| text(&room["metadata"]["name"]).to_owned())
    }

    fn is_reachable(&self, device: &Value) -> bool {
        let radio = service(device, "zigbee_connectivity").and_then(|id| self.0.get(id));
        radio.is_none_or(|radio| {
            !matches!(
                text(&radio["status"]),
                "disconnected" | "connectivity_issue"
            )
        })
    }

    fn group(&self, group: &Value) -> Option<Group> {
        let grouped = self.0.get(service(group, "grouped_light")?)?;
        let kind = match text(&group["type"]) {
            "bridge_home" => GroupKind::Home,
            "zone" => GroupKind::Zone,
            _ => GroupKind::Room,
        };
        let mut lights = Vec::new();
        if kind == GroupKind::Home {
            lights.extend(self.of("light").map(|light| text(&light["id"]).to_owned()));
        } else {
            for child in list(&group["children"]) {
                self.collect_lights(child, &mut lights);
            }
        }
        lights.retain(|light| self.0.contains_key(light));
        lights.sort();
        lights.dedup();
        let can_dim = lights.iter().any(|id| self.0[id].get("dimming").is_some());
        (!lights.is_empty()).then(|| Group {
            id: text(&group["id"]).to_owned(),
            name: text(&group["metadata"]["name"]).to_owned(),
            kind,
            lights,
            is_on: grouped["on"]["on"] == true,
            brightness: grouped["dimming"]["brightness"]
                .as_f64()
                .filter(|_| can_dim),
        })
    }

    fn collect_lights(&self, child: &Value, lights: &mut Vec<String>) {
        let id = text(&child["rid"]);
        match text(&child["rtype"]) {
            "light" => lights.push(id.to_owned()),
            "device" => {
                let services = self.0.get(id).map(|device| &device["services"]);
                for one in services.into_iter().flat_map(list) {
                    if one["rtype"] == "light" {
                        lights.push(text(&one["rid"]).to_owned());
                    }
                }
            }
            _ => {}
        }
    }

    fn scenes(&self) -> Vec<Scene> {
        let scene = |one: &Value, is_active, follows_the_day| Scene {
            id: text(&one["id"]).to_owned(),
            name: text(&one["metadata"]["name"]).to_owned(),
            group: text(&one["group"]["rid"]).to_owned(),
            is_active,
            follows_the_day,
            colours: palette(one),
        };
        let plain = self.of("scene").map(|one| {
            let state = text(&one["status"]["active"]);
            scene(one, !matches!(state, "" | "inactive"), false)
        });
        let smart = self
            .of("smart_scene")
            .map(|one| scene(one, one["state"] == "active", true));
        plain.chain(smart).collect()
    }

    /// A device that notices something. A switch on the wall only has a battery, so it is none.
    fn sensor(&self, device: &Value) -> Option<Sensor> {
        let of = |kind| service(device, kind).and_then(|id| self.0.get(id));
        let motion = of("motion").or_else(|| of("camera_motion"));
        let contact = of("contact");
        let temperature = of("temperature").map(|one| &one["temperature"]);
        let level = of("light_level").map(|one| &one["light"]);
        if motion.is_none() && contact.is_none() && temperature.is_none() && level.is_none() {
            return None;
        }
        let level = level.and_then(|one| {
            let report = one["light_level_report"]["light_level"].as_f64();
            report.or_else(|| one["light_level"].as_f64())
        });
        Some(Sensor {
            id: text(&device["id"]).to_owned(),
            name: text(&device["metadata"]["name"]).to_owned(),
            room: self.room_of(device),
            is_reachable: self.is_reachable(device),
            motion: motion.map(|one| &one["motion"]).and_then(|one| {
                let report = one["motion_report"]["motion"].as_bool();
                report.or_else(|| one["motion"].as_bool())
            }),
            is_open: contact
                .and_then(|one| one["contact_report"]["state"].as_str())
                .map(|state| state == "no_contact"),
            temperature: temperature.and_then(|one| {
                let report = one["temperature_report"]["temperature"].as_f64();
                report.or_else(|| one["temperature"].as_f64())
            }),
            lux: level.map(|level| 10_f64.powf((level - 1.0) / 10_000.0)),
            battery: of("device_power")
                .and_then(|one| one["power_state"]["battery_level"].as_u64())
                .and_then(|level| u8::try_from(level).ok()),
        })
    }
}

/// The words of a change for the bridge.
fn words(change: &Change, gamut: Option<Gamut>, has_v2: bool) -> Value {
    let mut body = Map::new();
    if let Some(is_on) = change.is_on {
        body.insert("on".to_owned(), json!({ "on": is_on }));
    }
    if let Some(brightness) = change.brightness {
        body.insert("dimming".to_owned(), json!({ "brightness": brightness }));
    }
    match change.paint {
        Some(Paint::White(kelvin)) => {
            let mirek = json!({ "mirek": kelvin.to_mirek() });
            body.insert("color_temperature".to_owned(), mirek);
        }
        Some(Paint::Colour(colour)) => {
            let xy = colour.to_xy();
            let Xy { x, y } = gamut.map_or(xy, |gamut| gamut.fit(xy));
            let round = |part: f64| (part * 10_000.0).round() / 10_000.0;
            let xy = json!({ "xy": { "x": round(x), "y": round(y) } });
            body.insert("color".to_owned(), xy);
        }
        None => {}
    }
    if let Some(effect) = &change.effect {
        let (field, value) = if has_v2 {
            ("effects_v2", json!({ "action": { "effect": effect } }))
        } else {
            ("effects", json!({ "effect": effect }))
        };
        body.insert(field.to_owned(), value);
    }
    Value::Object(body)
}

fn paint(light: &Value) -> Option<Paint> {
    let white = &light["color_temperature"];
    let mirek = white["mirek"]
        .as_u64()
        .filter(|_| white["mirek_valid"] != false);
    if let Some(mirek) = mirek.and_then(|mirek| u32::try_from(mirek).ok()) {
        return Some(Paint::White(Kelvin::from_mirek(mirek)));
    }
    point(&light["color"]["xy"]).map(|xy| Paint::Colour(Colour::from_xy(xy)))
}

fn warmth(white: &Value) -> Option<WarmthRange> {
    let limit = |name, otherwise: u32| {
        let given = white["mirek_schema"][name].as_u64();
        let given = given.and_then(|mirek| u32::try_from(mirek).ok());
        Kelvin::from_mirek(given.unwrap_or(otherwise))
    };
    white.is_object().then(|| WarmthRange {
        warmest: limit("mirek_maximum", 500),
        coolest: limit("mirek_minimum", 153),
    })
}

fn gamut(gamut: &Value) -> Gamut {
    let corners = ["red", "green", "blue"].map(|name| point(&gamut[name]));
    match corners {
        [Some(red), Some(green), Some(blue)] => Gamut { red, green, blue },
        _ => Gamut::WIDE,
    }
}

/// The colours a scene paints with, to show it as a picture.
fn palette(scene: &Value) -> Vec<Paint> {
    let actions = list(&scene["actions"]).map(|one| &one["action"]);
    let mut colours = Vec::new();
    for paint in actions.filter_map(paint) {
        if !colours.contains(&paint) {
            colours.push(paint);
        }
    }
    colours.truncate(3);
    colours
}

fn point(xy: &Value) -> Option<Xy> {
    Some(Xy {
        x: xy["x"].as_f64()?,
        y: xy["y"].as_f64()?,
    })
}

fn service<'a>(owner: &'a Value, kind: &str) -> Option<&'a str> {
    let found = list(&owner["services"]).find(|one| one["rtype"] == kind);
    found.and_then(|one| one["rid"].as_str())
}

fn with_id(resource: Value) -> Option<(String, Value)> {
    let id = resource["id"].as_str()?.to_owned();
    Some((id, resource))
}

/// People count lamps, so `Lamp 2` comes before `Lamp 10`.
fn order(name: &str, id: &str) -> (Vec<(String, u64)>, String) {
    let mut parts = vec![(String::new(), 0_u64)];
    let mut was_digit = false;
    for letter in name.to_lowercase().chars() {
        let digit = letter.to_digit(10);
        if was_digit && digit.is_none() {
            parts.push((String::new(), 0));
        }
        was_digit = digit.is_some();
        if let Some(last) = parts.last_mut() {
            match digit {
                Some(digit) => last.1 = last.1.saturating_mul(10).saturating_add(digit.into()),
                None => last.0.push(letter),
            }
        }
    }
    (parts, id.to_owned())
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// Puts the new over the old and says whether that made a difference.
fn merge(old: &mut Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            let mut is_different = false;
            for (name, value) in new {
                let known = old.entry(name.clone()).or_insert(Value::Null);
                is_different |= merge(known, value);
            }
            is_different
        }
        (old, new) if old != new => {
            *old = new.clone();
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp() -> Vec<Value> {
        vec![
            json!({ "type": "device", "id": "d", "metadata": { "name": "Desk" }, "services": [
                { "rid": "l", "rtype": "light" }, { "rid": "z", "rtype": "zigbee_connectivity" },
            ]}),
            json!({ "type": "zigbee_connectivity", "id": "z", "status": "connected" }),
            json!({ "type": "room", "id": "r", "metadata": { "name": "Study" },
                "children": [{ "rid": "d", "rtype": "device" }],
                "services": [{ "rid": "g", "rtype": "grouped_light" }] }),
            json!({ "type": "grouped_light", "id": "g", "on": { "on": true },
                "dimming": { "brightness": 40.0 } }),
            json!({ "type": "light", "id": "l", "owner": { "rid": "d", "rtype": "device" },
                "metadata": { "name": "Old name" }, "on": { "on": true },
                "dimming": { "brightness": 40.0 },
                "color_temperature": { "mirek": 370, "mirek_valid": true,
                    "mirek_schema": { "mirek_minimum": 153, "mirek_maximum": 454 } },
                "color": { "xy": { "x": 0.46, "y": 0.41 } },
                "effects_v2": { "action": { "effect_values": ["no_effect", "candle"] },
                    "status": { "effect": "candle" } } }),
        ]
    }

    fn known() -> Resources {
        let mut resources = Resources::default();
        resources.replace(lamp());
        resources
    }

    #[test]
    fn a_light_has_the_name_of_its_device_and_the_room_it_is_in() {
        let home = known().home();
        let light = &home.lights[0];
        assert_eq!(
            (&*light.name, light.room.as_deref()),
            ("Desk", Some("Study"))
        );
        assert_eq!(light.paint, Some(Paint::White(Kelvin::from_mirek(370))));
        assert_eq!(light.effect.as_deref(), Some("candle"));
        assert_eq!(light.effects, ["candle"]);
        assert_eq!(home.groups[0].lights, ["l"]);
        assert_eq!(home.groups[0].brightness, Some(40.0));
    }

    #[test]
    fn two_lights_in_one_device_keep_their_own_names() {
        let mut all = lamp();
        let services = all[0]["services"].as_array_mut().expect("services");
        services.push(json!({ "rid": "l2", "rtype": "light" }));
        let mut resources = Resources::default();
        resources.replace(all);
        assert_eq!(resources.home().lights[0].name, "Old name");
    }

    #[test]
    fn an_event_changes_only_what_it_names() {
        let mut resources = known();
        let event = json!([{ "type": "update", "data": [
            { "id": "l", "type": "light", "on": { "on": false } },
            { "id": "z", "status": "connectivity_issue" },
            { "id": "nobody", "on": { "on": true } },
        ]}]);
        assert!(resources.take(&event));
        assert!(!resources.take(&event));
        let light = &resources.home().lights[0];
        assert!(!light.is_on && !light.is_reachable);
        assert_eq!(light.brightness, Some(40.0));
    }

    #[test]
    fn a_colour_takes_the_place_of_a_white() {
        let mut resources = known();
        resources.take(&json!([{ "type": "update", "data": [{ "id": "l",
            "color": { "xy": { "x": 0.64, "y": 0.33 } },
            "color_temperature": { "mirek": null, "mirek_valid": false },
        }]}]));
        let Some(Paint::Colour(colour)) = resources.home().lights[0].paint else {
            panic!("no colour");
        };
        assert!(colour.hue < 1.0 && colour.saturation > 99.0);
    }

    #[test]
    fn lights_come_and_go() {
        let mut resources = known();
        assert!(resources.take(&json!([{ "type": "delete", "data": [{ "id": "l" }] }])));
        let home = resources.home();
        assert!(home.lights.is_empty() && home.groups.is_empty());
        let light = lamp().pop().expect("light");
        assert!(resources.take(&json!([{ "type": "add", "data": [light] }])));
        assert_eq!(resources.home().lights.len(), 1);
        assert!(!resources.take(&json!([{ "type": "error", "data": [{}] }])));
    }

    #[test]
    fn a_change_is_written_in_the_words_of_the_bridge() {
        let resources = known();
        let light = Target::Light("l".to_owned());
        let mut change = Change::on(true);
        change.then(Change::brightness(30.0));
        change.then(Change::warmth(2700.0));
        let (path, body) = resources.request(&light, &change).expect("request");
        assert_eq!(path, "light/l");
        assert_eq!(
            body,
            json!({ "on": { "on": true }, "dimming": { "brightness": 30.0 },
                "color_temperature": { "mirek": 370 } })
        );
        let (_, body) = resources
            .request(&light, &Change::effect("candle"))
            .expect("request");
        assert_eq!(
            body,
            json!({ "effects_v2": { "action": { "effect": "candle" } } })
        );
        let red = Change::colour(Colour {
            hue: 0.0,
            saturation: 100.0,
        });
        let room = Target::Group("r".to_owned());
        let (path, body) = resources.request(&room, &red).expect("request");
        assert_eq!(path, "grouped_light/g");
        assert_eq!(body, json!({ "color": { "xy": { "x": 0.64, "y": 0.33 } } }));
    }

    #[test]
    fn a_sensor_tells_what_it_reported_last() {
        let mut resources = Resources::default();
        let service = |rid, rtype| json!({ "rid": rid, "rtype": rtype });
        resources.replace(vec![
            json!({ "type": "device", "id": "d", "metadata": { "name": "Door" }, "services": [
                service("c", "contact"), service("t", "temperature"), service("v", "light_level"),
                service("p", "device_power"), service("m", "motion"),
            ]}),
            json!({ "type": "contact", "id": "c", "contact_report": { "state": "no_contact" } }),
            json!({ "type": "temperature", "id": "t", "temperature": { "temperature": 19.5 } }),
            json!({ "type": "light_level", "id": "v", "light": { "light_level": 20001 } }),
            json!({ "type": "motion", "id": "m", "motion": { "motion": false,
                "motion_report": { "motion": true } } }),
            json!({ "type": "device_power", "id": "p", "power_state": { "battery_level": 42 } }),
            json!({ "type": "device", "id": "switch", "services": [service("p", "device_power")] }),
        ]);
        let sensors = resources.home().sensors;
        assert_eq!(sensors.len(), 1);
        let door = &sensors[0];
        assert_eq!((door.is_open, door.motion), (Some(true), Some(true)));
        assert_eq!((door.temperature, door.battery), (Some(19.5), Some(42)));
        assert!((door.lux.expect("lux") - 100.0).abs() < 0.01);
    }

    #[test]
    fn lamps_are_counted_the_way_people_do() {
        let mut names = ["Lamp 10", "lamp 2", "Hall", "Lamp"];
        names.sort_by_cached_key(|name| order(name, ""));
        assert_eq!(names, ["Hall", "Lamp", "lamp 2", "Lamp 10"]);
    }
}
