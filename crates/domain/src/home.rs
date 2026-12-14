use crate::{Colour, Gamut, Kelvin};

/// What a change is made to. The ids come from the bridge and no two things in a home share one.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Target {
    Light(String),
    Group(String),
}

/// The whites a light can make, from the warmest to the coolest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarmthRange {
    pub warmest: Kelvin,
    pub coolest: Kelvin,
}

/// What a light shows right now: a white or a colour, never both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Paint {
    White(Kelvin),
    Colour(Colour),
}

/// A light. What it cannot do is missing.
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub id: String,
    pub name: String,
    pub room: Option<String>,
    pub is_reachable: bool,
    pub is_on: bool,
    pub brightness: Option<f64>,
    pub paint: Option<Paint>,
    pub warmth: Option<WarmthRange>,
    pub gamut: Option<Gamut>,
    pub effect: Option<String>,
    pub effects: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    Home,
    Room,
    Zone,
}

impl GroupKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Room => "room",
            Self::Zone => "zone",
        }
    }
}

/// Lights that are changed together.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub kind: GroupKind,
    pub lights: Vec<String>,
    pub is_on: bool,
    pub brightness: Option<f64>,
}

/// How a room was arranged once, to be called back.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub id: String,
    pub name: String,
    pub group: String,
    pub is_active: bool,
    pub follows_the_day: bool,
    pub colours: Vec<Paint>,
}

/// Something in the home that notices things. What it does not notice is missing.
#[derive(Debug, Clone, PartialEq)]
pub struct Sensor {
    pub id: String,
    pub name: String,
    pub room: Option<String>,
    pub is_reachable: bool,
    pub motion: Option<bool>,
    pub is_open: Option<bool>,
    pub temperature: Option<f64>,
    pub lux: Option<f64>,
    pub battery: Option<u8>,
}

/// Everything behind one bridge, or behind all of them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Home {
    pub lights: Vec<Light>,
    pub groups: Vec<Group>,
    pub scenes: Vec<Scene>,
    pub sensors: Vec<Sensor>,
}

impl Home {
    pub fn light(&self, id: &str) -> Option<&Light> {
        self.lights.iter().find(|light| light.id == id)
    }

    pub fn group(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|group| group.id == id)
    }

    pub fn lights_of<'a>(&'a self, group: &'a Group) -> impl Iterator<Item = &'a Light> {
        group.lights.iter().filter_map(|id| self.light(id))
    }

    /// Adds what is behind another bridge.
    pub fn join(&mut self, other: Self) {
        self.lights.extend(other.lights);
        self.groups.extend(other.groups);
        self.scenes.extend(other.scenes);
        self.sensors.extend(other.sensors);
    }
}

/// What most of the lit lights show, for a control that stands for all of them.
pub fn shared_paint<'a>(lights: impl IntoIterator<Item = &'a Light>) -> Option<Paint> {
    let lit: Vec<_> = lights
        .into_iter()
        .filter(|light| light.is_on)
        .filter_map(|light| light.paint)
        .collect();
    let is_alike = |one: &Paint, other: &Paint| match (one, other) {
        (Paint::White(one), Paint::White(other)) => one.to_mirek().abs_diff(other.to_mirek()) <= 5,
        (Paint::Colour(one), Paint::Colour(other)) => {
            (one.hue - other.hue).abs() < 5.0 && (one.saturation - other.saturation).abs() < 5.0
        }
        _ => false,
    };
    let votes = |paint: &Paint| lit.iter().filter(|other| is_alike(paint, other)).count();
    lit.iter().rev().max_by_key(|paint| votes(paint)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(is_on: bool, paint: Paint) -> Light {
        Light {
            id: "a".to_owned(),
            name: "Lamp".to_owned(),
            room: None,
            is_reachable: true,
            is_on,
            brightness: Some(50.0),
            paint: Some(paint),
            warmth: None,
            gamut: None,
            effect: None,
            effects: Vec::new(),
        }
    }

    #[test]
    fn a_room_shows_what_most_of_its_lit_lights_show() {
        let white = Paint::White(Kelvin(2700.0));
        let red = Paint::Colour(Colour {
            hue: 0.0,
            saturation: 90.0,
        });
        let lights = [
            light(true, red),
            light(true, white),
            light(true, Paint::White(Kelvin(2710.0))),
            light(false, red),
            light(false, red),
        ];
        assert_eq!(shared_paint(&lights), Some(white));
        assert_eq!(shared_paint(&lights[3..]), None);
    }

    #[test]
    fn a_group_finds_its_lights_and_forgets_those_that_are_gone() {
        let home = Home {
            lights: vec![light(true, Paint::White(Kelvin(2700.0)))],
            groups: vec![Group {
                id: "room".to_owned(),
                name: "Study".to_owned(),
                kind: GroupKind::Room,
                lights: vec!["a".to_owned(), "gone".to_owned()],
                is_on: true,
                brightness: None,
            }],
            ..Home::default()
        };
        let mut both = Home::default();
        both.join(home.clone());
        let group = both.group("room").expect("group");
        assert_eq!(both.lights_of(group).count(), 1);
        assert_eq!(both, home);
    }
}
