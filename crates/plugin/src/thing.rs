use open_home_plugin::protocol::{
    ActionSpec, Failure, FailureCode, Kind, Property, Schema, Thing, WidgetSize, WidgetSpec,
};
use open_hue_domain::{
    Change, Colour, Group, GroupKind, Home, Light, Paint, Scene, Sensor, WarmthRange,
};
use serde_json::{Value, json};

/// The action that calls back a scene, and the name of the scene in its input.
pub const RECALL: &str = "scene";
pub const SCENE: &str = "scene";

const ON: &str = "on";
const BRIGHTNESS: &str = "brightness";
const WARMTH: &str = "warmth";
const COLOUR: &str = "color";
const EFFECT: &str = "effect";
const NO_EFFECT: &str = "no_effect";
const DIMMEST: f64 = 1.0;

/// Everything in the home that is told to the portal.
pub fn describe_all(home: &Home) -> Vec<Thing> {
    let groups = home.groups.iter().map(|group| describe_group(home, group));
    let lights = home.lights.iter().map(describe_light);
    let sensors = home.sensors.iter().map(describe_sensor);
    groups.chain(lights).chain(sensors).collect()
}

fn describe_light(light: &Light) -> Thing {
    let mut thing = Thing::new(&light.id, &light.name)
        .is(Kind::LIGHT)
        .available(light.is_reachable)
        .view(format!("/?light={}", light.id))
        .property(ON, Property::on_off().writable(), light.is_on);
    if let Some(room) = &light.room {
        thing = thing.area(room);
    }
    thing = with_paint(thing, light.brightness, light.warmth, light.gamut.is_some());
    thing = with_values(thing, light.paint);
    if !light.effects.is_empty() {
        let names = light
            .effects
            .iter()
            .map(|effect| (&**effect, name_of(effect)));
        let choice = Schema::named_choice([(NO_EFFECT, "None")].into_iter().chain(names));
        let property = Property::new(choice).titled("Effect").writable();
        let effect = light.effect.as_deref().unwrap_or(NO_EFFECT);
        thing = thing.property(EFFECT, property, effect);
    }
    thing
}

fn describe_group(home: &Home, group: &Group) -> Thing {
    let lights: Vec<_> = home.lights_of(group).collect();
    let title = match group.kind {
        GroupKind::Home => "All lights",
        GroupKind::Room | GroupKind::Zone => &group.name,
    };
    let mut thing = Thing::new(&group.id, title)
        .is(Kind::LIGHT)
        .available(lights.iter().any(|light| light.is_reachable))
        .view(format!("/?group={}", group.id))
        .property(ON, Property::on_off().writable(), group.is_on)
        .widget("room", room_widget(&group.id));
    if group.kind == GroupKind::Room {
        thing = thing.area(&group.name);
    }
    let range = lights.iter().filter_map(|light| light.warmth).reduce(wider);
    let has_colour = lights.iter().any(|light| light.gamut.is_some());
    thing = with_paint(thing, group.brightness, range, has_colour);
    thing = with_values(thing, open_hue_domain::shared_paint(lights.iter().copied()));
    let scenes: Vec<_> = home
        .scenes
        .iter()
        .filter(|one| one.group == group.id)
        .collect();
    if !scenes.is_empty() {
        thing = thing
            .action(RECALL, recall(&scenes))
            .widget("scenes", scenes_widget(&group.id));
    }
    thing
}

fn describe_sensor(sensor: &Sensor) -> Thing {
    let mut thing = Thing::new(&sensor.id, &sensor.name)
        .is(Kind::SENSOR)
        .available(sensor.is_reachable)
        .view(format!("/?sensor={}", sensor.id));
    if let Some(room) = &sensor.room {
        thing = thing.area(room);
    }
    if let Some(motion) = sensor.motion {
        let property = Property::new(Schema::boolean()).titled("Motion");
        thing = thing.property("motion", property, motion);
    }
    if let Some(is_open) = sensor.is_open {
        let property = Property::new(Schema::boolean()).titled("Open");
        thing = thing.property("open", property, is_open);
    }
    if let Some(temperature) = sensor.temperature {
        let property = Property::new(Schema::number(-60.0, 100.0))
            .titled("Temperature")
            .unit("°C");
        thing = thing.property("temperature", property, round(temperature * 10.0) / 10.0);
    }
    if let Some(lux) = sensor.lux {
        let property = Property::new(Schema::number(0.0, 1_000_000.0))
            .titled("Brightness")
            .unit("lx");
        thing = thing.property("lux", property, round(lux));
    }
    if let Some(battery) = sensor.battery {
        thing = thing.property("battery", Property::battery(), battery);
    }
    thing
}

fn with_paint(
    mut thing: Thing,
    brightness: Option<f64>,
    warmth: Option<WarmthRange>,
    has_colour: bool,
) -> Thing {
    if let Some(brightness) = brightness {
        let property = Property::level(DIMMEST).titled("Brightness").writable();
        let brightness = round(brightness).clamp(DIMMEST, 100.0);
        thing = thing.property(BRIGHTNESS, property, brightness);
    }
    if let Some(WarmthRange { warmest, coolest }) = warmth {
        let (warmest, coolest) = (round(warmest.0), round(coolest.0));
        let property = Property::color_temperature(warmest, coolest)
            .titled("Warmth")
            .writable();
        thing = thing.property(WARMTH, property, Value::Null);
    }
    if has_colour {
        let property = Property::color().titled("Color").writable();
        thing = thing.property(COLOUR, property, Value::Null);
    }
    thing
}

fn with_values(mut thing: Thing, paint: Option<Paint>) -> Thing {
    match paint {
        Some(Paint::White(kelvin)) if thing.values.contains_key(WARMTH) => {
            let property = &thing.properties[WARMTH].schema.0;
            let limit = |name: &str| property.get(name).and_then(Value::as_f64);
            let kelvin = round(kelvin.0)
                .max(limit("minimum").unwrap_or(0.0))
                .min(limit("maximum").unwrap_or(f64::MAX));
            thing.values.insert(WARMTH.to_owned(), json!(kelvin));
        }
        Some(Paint::Colour(colour)) if thing.values.contains_key(COLOUR) => {
            let (hue, saturation) = (round(colour.hue), round(colour.saturation));
            let colour = json!({ "hue": hue, "saturation": saturation });
            thing.values.insert(COLOUR.to_owned(), colour);
        }
        _ => {}
    }
    thing
}

fn recall(scenes: &[&Scene]) -> ActionSpec {
    let choices = scenes.iter().map(|scene| (&*scene.id, &*scene.name));
    let choice = Schema::named_choice(choices).titled("Scene");
    ActionSpec::new("Set a scene").input(Schema::object([(SCENE, choice)], &[SCENE]))
}

fn room_widget(id: &str) -> WidgetSpec {
    let sizes = [WidgetSize::Small, WidgetSize::Wide, WidgetSize::Large];
    WidgetSpec::new("Room", format!("/?group={id}&widget=room"), &sizes)
        .description("The lights of a room, in the colors they have")
        .interactive()
}

fn scenes_widget(id: &str) -> WidgetSpec {
    let view = format!("/?group={id}&widget=scenes");
    WidgetSpec::new("Scenes", view, &[WidgetSize::Wide])
        .description("Scenes of a room, one tap each")
        .interactive()
}

fn wider(one: WarmthRange, other: WarmthRange) -> WarmthRange {
    let warmest = if one.warmest < other.warmest {
        one.warmest
    } else {
        other.warmest
    };
    let coolest = if one.coolest > other.coolest {
        one.coolest
    } else {
        other.coolest
    };
    WarmthRange { warmest, coolest }
}

fn round(value: f64) -> f64 {
    value.round()
}

/// The effects of today's lights by the names of the official app.
fn name_of(effect: &str) -> &str {
    match effect {
        "candle" => "Candle",
        "cosmos" => "Cosmos",
        "enchant" => "Enchant",
        "fire" => "Fireplace",
        "glisten" => "Glisten",
        "opal" => "Opal",
        "prism" => "Prism",
        "sparkle" => "Sparkle",
        "sunbeam" => "Sunbeam",
        "underwater" => "Underwater",
        other => other,
    }
}

/// What a new value of a property means for a light.
pub fn change_of(property: &str, value: &Value) -> Result<Change, Failure> {
    let wrong = || Failure::new(FailureCode::Invalid, "a light cannot take this value");
    let number = || value.as_f64().ok_or_else(wrong);
    match property {
        ON => value.as_bool().map(Change::on).ok_or_else(wrong),
        BRIGHTNESS => number().map(Change::brightness),
        WARMTH => number().map(Change::warmth),
        COLOUR => {
            let part = |name: &str| value[name].as_f64().ok_or_else(wrong);
            Ok(Change::colour(Colour {
                hue: part("hue")?,
                saturation: part("saturation")?,
            }))
        }
        EFFECT => value.as_str().map(Change::effect).ok_or_else(wrong),
        _ => Err(Failure::new(
            FailureCode::NotFound,
            "a light has no such property",
        )),
    }
}

#[cfg(test)]
mod tests {
    use open_home_plugin::testing::check;
    use open_hue_app::testing::home;
    use open_hue_domain::Kelvin;

    use super::*;

    fn thing(id: &str) -> Thing {
        let all = describe_all(&home());
        all.iter().for_each(check);
        all.into_iter().find(|thing| thing.id == id).expect("thing")
    }

    #[test]
    fn a_lamp_has_what_it_can_do_and_a_plug_has_less() {
        let lamp = thing("lamp");
        assert_eq!(lamp.values[BRIGHTNESS], 50.0);
        assert_eq!(lamp.values[WARMTH], 2700.0);
        assert_eq!(lamp.values[COLOUR], Value::Null);
        assert_eq!(lamp.values[EFFECT], NO_EFFECT);
        let plug = thing("plug");
        assert_eq!(plug.properties.keys().collect::<Vec<_>>(), [ON]);
    }

    #[test]
    fn a_room_stands_for_its_lights() {
        let room = thing("room");
        assert_eq!(room.values[WARMTH], 2700.0);
        assert!(room.actions.contains_key(RECALL));
        assert_eq!(room.widgets.keys().collect::<Vec<_>>(), ["room", "scenes"]);
    }

    #[test]
    fn a_white_out_of_reach_is_shown_at_the_edge() {
        let mut home = home();
        home.lights[0].paint = Some(Paint::White(Kelvin(1000.0)));
        let all = describe_all(&home);
        all.iter().for_each(check);
    }

    #[test]
    fn a_sensor_shows_only_what_it_notices() {
        let sensor = thing("sensor");
        assert_eq!(sensor.values["temperature"], 21.5);
        assert_eq!(sensor.values["battery"], 80);
        assert!(!sensor.values.contains_key("open"));
    }

    #[test]
    fn a_value_becomes_a_change() {
        assert_eq!(change_of(ON, &json!(true)), Ok(Change::on(true)));
        let colour = change_of(COLOUR, &json!({ "hue": 10, "saturation": 20 }));
        assert!(matches!(
            colour.expect("colour").paint,
            Some(Paint::Colour(_))
        ));
        for (property, value) in [
            (ON, json!(1)),
            (BRIGHTNESS, json!("a")),
            (COLOUR, json!({ "hue": 1 })),
            (EFFECT, json!(null)),
            ("smell", json!(1)),
        ] {
            assert!(change_of(property, &value).is_err(), "{property}");
        }
    }
}
