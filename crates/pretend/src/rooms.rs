//! A home with four rooms. Names and states are made up, the shapes are those of a real bridge.

use serde_json::{Value, json};

use crate::Shared;

struct Lamp {
    name: &'static str,
    kind: Kind,
    is_on: bool,
    brightness: f64,
    mirek: u32,
    xy: Option<(f64, f64)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Colour,
    White,
    Plug,
}

const fn lamp(name: &'static str, kind: Kind, is_on: bool, brightness: f64, mirek: u32) -> Lamp {
    Lamp {
        name,
        kind,
        is_on,
        brightness,
        mirek,
        xy: None,
    }
}

const fn painted(mut lamp: Lamp, x: f64, y: f64) -> Lamp {
    lamp.xy = Some((x, y));
    lamp
}

const LIVING: [Lamp; 4] = [
    lamp("Sofa", Kind::Colour, true, 70.0, 400),
    lamp("Table", Kind::Colour, true, 80.0, 366),
    painted(
        lamp("Television", Kind::Colour, true, 40.0, 366),
        0.5614,
        0.3436,
    ),
    lamp("Window", Kind::White, false, 60.0, 300),
];
const KITCHEN: [Lamp; 2] = [
    lamp("Counter", Kind::White, true, 100.0, 250),
    lamp("Ceiling", Kind::White, true, 90.0, 250),
];
const BEDROOM: [Lamp; 2] = [
    lamp("Left", Kind::Colour, false, 30.0, 454),
    lamp("Right", Kind::Colour, false, 30.0, 454),
];
const HALL: [Lamp; 1] = [lamp("Christmas tree", Kind::Plug, true, 100.0, 366)];

const SCENES: [&str; 4] = ["Evening", "Reading", "Northern lights", "Night"];

/// An id like the bridge makes them, and the same every time.
fn id(kind: u16, number: usize) -> String {
    format!("{kind:08x}-0000-4000-8000-{number:012x}")
}

const DEVICE: u16 = 1;
const LIGHT: u16 = 2;
const RADIO: u16 = 3;
const ROOM: u16 = 4;
const GROUPED: u16 = 5;
const SCENE: u16 = 6;
const SENSOR: u16 = 7;
const HOME: u16 = 8;
const ZONE: u16 = 9;

fn device(number: usize, name: &str, services: &[(String, &str)]) -> Value {
    let service = |(rid, rtype): &(String, &str)| json!({ "rid": rid, "rtype": rtype });
    json!({
        "type": "device",
        "id": id(DEVICE, number),
        "metadata": { "name": name, "archetype": "sultan_bulb" },
        "product_data": { "model_id": "LCA001", "product_name": "Hue lamp" },
        "services": services.iter().map(service).collect::<Vec<_>>(),
    })
}

fn radio(number: usize) -> Value {
    json!({
        "type": "zigbee_connectivity",
        "id": id(RADIO, number),
        "owner": { "rid": id(DEVICE, number), "rtype": "device" },
        "status": "connected",
    })
}

fn light(number: usize, lamp: &Lamp) -> Value {
    let mut light = json!({
        "type": "light",
        "id": id(LIGHT, number),
        "owner": { "rid": id(DEVICE, number), "rtype": "device" },
        "metadata": { "name": lamp.name, "archetype": "sultan_bulb" },
        "on": { "on": lamp.is_on },
        "mode": "normal",
    });
    if lamp.kind != Kind::Plug {
        light["dimming"] = json!({ "brightness": lamp.brightness, "min_dim_level": 0.2 });
        light["color_temperature"] = json!({
            "mirek": if lamp.xy.is_some() { Value::Null } else { lamp.mirek.into() },
            "mirek_valid": lamp.xy.is_none(),
            "mirek_schema": { "mirek_minimum": 153, "mirek_maximum": 500 },
        });
        light["effects"] = json!({
            "status": "no_effect",
            "effect_values": ["no_effect", "candle", "fire"],
            "status_values": ["no_effect", "candle", "fire"],
        });
    }
    if lamp.kind == Kind::Colour {
        let (x, y) = lamp.xy.unwrap_or((0.4573, 0.41));
        light["color"] = json!({
            "xy": { "x": x, "y": y },
            "gamut": {
                "red": { "x": 0.6915, "y": 0.3083 },
                "green": { "x": 0.17, "y": 0.7 },
                "blue": { "x": 0.1532, "y": 0.0475 },
            },
            "gamut_type": "C",
        });
    }
    light
}

fn group(kind: &str, own: String, number: usize, name: &str, children: Vec<Value>) -> Vec<Value> {
    vec![
        json!({
            "type": kind,
            "id": own,
            "metadata": { "name": name, "archetype": "living_room" },
            "children": children,
            "services": [{ "rid": id(GROUPED, number), "rtype": "grouped_light" }],
        }),
        json!({
            "type": "grouped_light",
            "id": id(GROUPED, number),
            "owner": { "rid": own, "rtype": kind },
            "on": { "on": true },
            "dimming": { "brightness": 70.0 },
        }),
    ]
}

fn scenes(room: usize) -> impl Iterator<Item = Value> {
    SCENES.iter().enumerate().map(move |(index, name)| {
        let is_active = room == 0 && index == 0;
        json!({
            "type": "scene",
            "id": id(SCENE, room * SCENES.len() + index),
            "metadata": { "name": name },
            "group": { "rid": id(ROOM, room), "rtype": "room" },
            "status": { "active": if is_active { "static" } else { "inactive" } },
            "actions": palette(index),
        })
    })
}

fn palette(index: usize) -> Value {
    let points: &[(f64, f64)] = match index {
        0 => &[(0.5019, 0.4152), (0.5614, 0.3436), (0.5, 0.29)],
        1 => &[(0.4448, 0.4066), (0.4573, 0.41), (0.43, 0.4)],
        2 => &[(0.2, 0.45), (0.17, 0.2), (0.2, 0.1)],
        _ => &[(0.5752, 0.385), (0.56, 0.4), (0.58, 0.38)],
    };
    let action = |(x, y): &(f64, f64)| {
        json!({ "action": {
            "on": { "on": true },
            "dimming": { "brightness": 60.0 },
            "color": { "xy": { "x": x, "y": y } },
        }})
    };
    points.iter().map(action).collect()
}

fn sensors(number: usize) -> Vec<Value> {
    let owner = json!({ "rid": id(DEVICE, number), "rtype": "device" });
    let services = [
        (id(SENSOR, 0), "motion"),
        (id(SENSOR, 1), "temperature"),
        (id(SENSOR, 2), "light_level"),
        (id(SENSOR, 3), "device_power"),
        (id(RADIO, number), "zigbee_connectivity"),
    ];
    let updated = "2026-12-14T18:00:00.000Z";
    vec![
        device(number, "Hall sensor", &services),
        radio(number),
        json!({
            "type": "motion", "id": id(SENSOR, 0), "owner": owner, "enabled": true,
            "motion": { "motion_valid": true, "motion": false,
                "motion_report": { "changed": updated, "motion": false } },
        }),
        json!({
            "type": "temperature", "id": id(SENSOR, 1), "owner": owner, "enabled": true,
            "temperature": { "temperature_valid": true, "temperature": 20.4,
                "temperature_report": { "changed": updated, "temperature": 20.4 } },
        }),
        json!({
            "type": "light_level", "id": id(SENSOR, 2), "owner": owner, "enabled": true,
            "light": { "light_level_valid": true, "light_level": 20001,
                "light_level_report": { "changed": updated, "light_level": 20001 } },
        }),
        json!({
            "type": "device_power", "id": id(SENSOR, 3), "owner": owner,
            "power_state": { "battery_state": "normal", "battery_level": 86 },
        }),
    ]
}

pub fn resources() -> Vec<Value> {
    let mut all = Vec::new();
    let mut number = 0;
    let rooms: [(&str, &[Lamp]); 4] = [
        ("Living room", &LIVING),
        ("Kitchen", &KITCHEN),
        ("Bedroom", &BEDROOM),
        ("Hall", &HALL),
    ];
    let as_child = |kind, number, rtype| json!({ "rid": id(kind, number), "rtype": rtype });
    for (room, (name, lamps)) in rooms.into_iter().enumerate() {
        let mut children = Vec::new();
        for lamp in lamps {
            let services = [
                (id(LIGHT, number), "light"),
                (id(RADIO, number), "zigbee_connectivity"),
            ];
            all.push(device(number, lamp.name, &services));
            all.push(radio(number));
            all.push(light(number, lamp));
            children.push(as_child(DEVICE, number, "device"));
            number += 1;
        }
        if room == 3 {
            children.push(as_child(DEVICE, 100, "device"));
        }
        all.extend(group("room", id(ROOM, room), room, name, children));
        if room != 3 {
            all.extend(scenes(room));
        }
    }
    let downstairs = [0, 1, 4].map(|number| as_child(LIGHT, number, "light"));
    all.extend(group("zone", id(ZONE, 0), 8, "Dinner", downstairs.to_vec()));
    let rooms = (0..4).map(|number| as_child(ROOM, number, "room"));
    all.extend(group("bridge_home", id(HOME, 0), 9, "", rooms.collect()));
    all.extend(sensors(100));
    all.push(json!({
        "type": "smart_scene",
        "id": id(SCENE, 99),
        "metadata": { "name": "Natural light" },
        "group": { "rid": id(ROOM, 0), "rtype": "room" },
        "state": "inactive",
    }));
    for number in (0..4).chain([8, 9]) {
        sum_up(&mut all, &id(GROUPED, number));
    }
    all
}

/// The lights of whatever owns a grouped light.
fn members(all: &[Value], grouped: &str) -> Vec<String> {
    let find = |wanted: &Value| all.iter().find(|one| one["id"] == *wanted);
    let Some(owner) = find(&grouped.into()).and_then(|one| find(&one["owner"]["rid"])) else {
        return Vec::new();
    };
    let mut open = vec![owner];
    let mut lights = Vec::new();
    while let Some(one) = open.pop() {
        if one["type"] == "light" {
            lights.push(one["id"].as_str().unwrap_or_default().to_owned());
            continue;
        }
        let inside = match one["type"].as_str() {
            Some("device") => &one["services"],
            _ => &one["children"],
        };
        let inside = inside.as_array().into_iter().flatten();
        let wanted =
            inside.filter(|one| matches!(one["rtype"].as_str(), Some("light" | "device" | "room")));
        open.extend(wanted.filter_map(|one| find(&one["rid"])));
    }
    lights
}

/// A bridge reports a group as on when one light in it is, with the average brightness.
fn sum_up(all: &mut [Value], grouped: &str) -> Value {
    let members = members(all, grouped);
    let lit: Vec<_> = all
        .iter()
        .filter(|one| one["on"]["on"] == true && members.iter().any(|member| one["id"] == *member))
        .map(|one| one["dimming"]["brightness"].as_f64().unwrap_or(100.0))
        .collect();
    let count = u32::try_from(lit.len()).unwrap_or(1).max(1);
    let brightness = lit.iter().sum::<f64>() / f64::from(count);
    let change = json!({
        "on": { "on": !lit.is_empty() },
        "dimming": { "brightness": brightness },
    });
    if let Some(group) = all.iter_mut().find(|one| one["id"] == *grouped) {
        crate::merge(group, &change);
    }
    change
}

pub fn change_group(shared: &Shared, id: &str, change: &Value) -> bool {
    let members = members(&shared.inside().resources, id);
    if members.is_empty() {
        return false;
    }
    for light in members {
        let can = |field: &str| {
            let inside = shared.inside();
            let light = inside.resources.iter().find(|one| one["id"] == *light);
            light.is_some_and(|light| light.get(field).is_some())
        };
        let mut own = json!({});
        for field in ["on", "dimming", "color", "color_temperature"] {
            if let Some(value) = change.get(field)
                && can(field)
            {
                own[field] = value.clone();
            }
        }
        shared.change("light", &light, &own);
    }
    let told = sum_up(&mut shared.inside().resources, id);
    shared.change("grouped_light", id, &told)
}

pub fn recall(shared: &Shared, kind: &str, id: &str) -> bool {
    let all = shared.inside().resources.clone();
    let Some(scene) = all.iter().find(|one| one["id"] == *id) else {
        return false;
    };
    let group = &scene["group"]["rid"];
    for other in all.iter().filter(|one| one["group"]["rid"] == *group) {
        let is_active = other["id"] == *id;
        let other_id = other["id"].as_str().unwrap_or_default();
        if other["type"] == "scene" {
            let state = if is_active { "static" } else { "inactive" };
            let change = json!({ "status": { "active": state } });
            shared.change("scene", other_id, &change);
        } else {
            let state = if is_active { "active" } else { "inactive" };
            shared.change("smart_scene", other_id, &json!({ "state": state }));
        }
    }
    let mut groups = all.iter().filter(|one| one["type"] == "grouped_light");
    let Some(grouped) = groups.find(|one| one["owner"]["rid"] == *group) else {
        return false;
    };
    let grouped = grouped["id"].as_str().unwrap_or_default();
    let actions = match scene["actions"].as_array() {
        Some(actions) if kind == "scene" => actions.clone(),
        _ => vec![json!({ "action": {
            "on": { "on": true },
            "dimming": { "brightness": 80.0 },
            "color_temperature": { "mirek": 370 },
        }})],
    };
    let lights = members(&all, grouped);
    for (light, action) in lights.iter().zip(actions.iter().cycle()) {
        paint(shared, &all, light, &action["action"]);
    }
    let told = sum_up(&mut shared.inside().resources, grouped);
    shared.change("grouped_light", grouped, &told)
}

/// Gives a light the part of a change that it is able to show.
fn paint(shared: &Shared, all: &[Value], light: &str, change: &Value) {
    let mut own = change.clone();
    if let (Some(own), Some(known)) = (
        own.as_object_mut(),
        all.iter().find(|one| one["id"] == *light),
    ) {
        own.retain(|field, _| known.get(field).is_some());
    }
    shared.change("light", light, &own);
}
