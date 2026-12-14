use crate::{Colour, DomainError, Home, Kelvin, Light, Paint, Target};

/// The dimmest a light can be asked to be. Below that it is off.
const DIMMEST: f64 = 1.0;

/// What should be different about a light or a group. The rest stays as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Change {
    pub is_on: Option<bool>,
    pub brightness: Option<f64>,
    pub paint: Option<Paint>,
    pub effect: Option<String>,
}

impl Change {
    pub fn on(is_on: bool) -> Self {
        Self {
            is_on: Some(is_on),
            ..Self::default()
        }
    }

    pub fn brightness(brightness: f64) -> Self {
        Self {
            brightness: Some(brightness),
            ..Self::default()
        }
    }

    pub fn warmth(kelvin: f64) -> Self {
        Self {
            paint: Some(Paint::White(Kelvin(kelvin))),
            ..Self::default()
        }
    }

    pub fn colour(colour: Colour) -> Self {
        Self {
            paint: Some(Paint::Colour(colour)),
            ..Self::default()
        }
    }

    pub fn effect(effect: &str) -> Self {
        Self {
            effect: Some(effect.to_owned()),
            ..Self::default()
        }
    }

    /// Refuses what the target cannot do, and brings numbers into range.
    ///
    /// A light that is off takes a brightness or a colour only once it is on, so it is turned on
    /// with it.
    pub fn fit(mut self, home: &Home, target: &Target) -> Result<Self, DomainError> {
        let lights: Vec<&Light> = match target {
            Target::Light(id) => home.light(id).into_iter().collect(),
            Target::Group(id) => {
                let group = home.group(id);
                group.map_or_else(Vec::new, |group| home.lights_of(group).collect())
            }
        };
        let any = |can: &dyn Fn(&Light) -> bool| lights.iter().any(|light| can(light));
        if self == Self::default() {
            return Err(DomainError::NothingToChange);
        }
        let is_possible = self
            .brightness
            .is_none_or(|level| level.is_finite() && any(&|light| light.brightness.is_some()))
            && match self.paint {
                None => true,
                Some(Paint::White(kelvin)) => {
                    kelvin.0.is_finite() && any(&|light| light.warmth.is_some())
                }
                Some(Paint::Colour(Colour { hue, saturation })) => {
                    hue.is_finite() && saturation.is_finite() && any(&|light| light.gamut.is_some())
                }
            }
            && self.effect.as_ref().is_none_or(|effect| {
                matches!(target, Target::Light(_)) && any(&|light| light.effects.contains(effect))
            });
        if !is_possible {
            return Err(DomainError::NotPossible);
        }
        self.brightness = self.brightness.map(|level| level.clamp(DIMMEST, 100.0));
        let is_dark = !any(&|light| light.is_on);
        if is_dark && self.is_on.is_none() {
            self.is_on = Some(true);
        }
        Ok(self)
    }

    /// Puts a later change on top of this one, so both can be sent as one.
    pub fn then(&mut self, later: Self) {
        self.is_on = later.is_on.or(self.is_on);
        self.brightness = later.brightness.or(self.brightness);
        if later.paint.is_some() {
            self.effect = None;
        }
        if later.effect.is_some() {
            self.paint = None;
        }
        self.paint = later.paint.or(self.paint);
        self.effect = later.effect.or(self.effect.take());
    }

    /// Shows a light the way it will look once the change is done.
    pub fn show_on(&self, light: &mut Light) {
        light.is_on = self.is_on.unwrap_or(light.is_on);
        if light.brightness.is_some() {
            light.brightness = self.brightness.or(light.brightness);
        }
        let can_show = match self.paint {
            Some(Paint::White(_)) => light.warmth.is_some(),
            Some(Paint::Colour(_)) => light.gamut.is_some(),
            None => false,
        };
        if can_show {
            light.paint = self.paint;
            light.effect = None;
        }
        if self
            .effect
            .as_ref()
            .is_some_and(|effect| light.effects.contains(effect))
        {
            light.effect.clone_from(&self.effect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Gamut, Group, GroupKind, WarmthRange};

    const RED: Colour = Colour {
        hue: 0.0,
        saturation: 100.0,
    };

    fn home(is_on: bool) -> Home {
        let white = Light {
            id: "white".to_owned(),
            name: "White".to_owned(),
            room: None,
            is_reachable: true,
            is_on,
            brightness: Some(50.0),
            paint: None,
            warmth: Some(WarmthRange {
                warmest: Kelvin(2200.0),
                coolest: Kelvin(6500.0),
            }),
            gamut: None,
            effect: None,
            effects: vec!["candle".to_owned()],
        };
        let colourful = Light {
            id: "colour".to_owned(),
            gamut: Some(Gamut::WIDE),
            ..white.clone()
        };
        Home {
            lights: vec![white, colourful],
            groups: vec![Group {
                id: "room".to_owned(),
                name: "Study".to_owned(),
                kind: GroupKind::Room,
                lights: vec!["white".to_owned(), "colour".to_owned()],
                is_on,
                brightness: Some(50.0),
            }],
            ..Home::default()
        }
    }

    fn light(id: &str) -> Target {
        Target::Light(id.to_owned())
    }

    #[test]
    fn a_light_is_asked_only_for_what_it_can_do() {
        let home = home(true);
        let room = Target::Group("room".to_owned());
        let refused = Err(DomainError::NotPossible);
        assert_eq!(Change::colour(RED).fit(&home, &light("white")), refused);
        assert!(Change::colour(RED).fit(&home, &light("colour")).is_ok());
        assert!(Change::colour(RED).fit(&home, &room).is_ok());
        assert!(Change::effect("candle").fit(&home, &light("white")).is_ok());
        assert_eq!(Change::effect("fire").fit(&home, &light("white")), refused);
        assert_eq!(Change::effect("candle").fit(&home, &room), refused);
        assert_eq!(Change::brightness(f64::NAN).fit(&home, &room), refused);
        let nothing = Change::default().fit(&home, &room);
        assert_eq!(nothing, Err(DomainError::NothingToChange));
    }

    #[test]
    fn a_dark_light_is_turned_on_by_what_would_not_be_seen_otherwise() {
        let asked = Change::brightness(250.0).fit(&home(false), &light("white"));
        let asked = asked.expect("change");
        assert_eq!((asked.is_on, asked.brightness), (Some(true), Some(100.0)));
        let asked = Change::brightness(0.0).fit(&home(true), &light("white"));
        let asked = asked.expect("change");
        assert_eq!((asked.is_on, asked.brightness), (None, Some(1.0)));
    }

    #[test]
    fn two_changes_become_one_and_the_later_wins() {
        let mut change = Change::brightness(20.0);
        change.then(Change::brightness(40.0));
        change.then(Change::warmth(2700.0));
        change.then(Change::effect("candle"));
        assert_eq!(change.brightness, Some(40.0));
        assert_eq!(
            (change.paint, change.effect.as_deref()),
            (None, Some("candle"))
        );
        change.then(Change::colour(RED));
        assert_eq!(
            (change.paint, change.effect),
            (Some(Paint::Colour(RED)), None)
        );
    }

    #[test]
    fn each_light_of_a_room_shows_only_what_it_can() {
        let mut home = home(false);
        let mut change = Change::colour(RED);
        change.then(Change::on(true));
        home.lights
            .iter_mut()
            .for_each(|light| change.show_on(light));
        assert!(home.lights.iter().all(|light| light.is_on));
        assert_eq!(home.lights[0].paint, None);
        assert_eq!(home.lights[1].paint, Some(Paint::Colour(RED)));
        Change::effect("candle").show_on(&mut home.lights[1]);
        assert_eq!(home.lights[1].effect.as_deref(), Some("candle"));
    }
}
