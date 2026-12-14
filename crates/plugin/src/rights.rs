use open_home_plugin::protocol::{Caller, Level};
use open_hue_domain::Home;

/// The highest level a person has on a light, a room or a sensor.
///
/// Whoever may switch a room can switch all its lights anyway, so a right on a room covers them.
pub fn level(caller: &Caller, home: &Home, id: &str) -> Option<Level> {
    let around = home
        .groups
        .iter()
        .filter(|group| group.lights.iter().any(|light| light == id))
        .map(|group| group.id.as_str());
    [id].into_iter()
        .chain(around)
        .filter_map(|id| own_level(caller, id))
        .max()
}

fn own_level(caller: &Caller, id: &str) -> Option<Level> {
    [Level::Manage, Level::Control, Level::View]
        .into_iter()
        .find(|level| caller.may(id, *level))
}

#[cfg(test)]
mod tests {
    use open_hue_app::testing::home;

    use super::*;

    fn person(thing: &str, level: Level) -> Caller {
        Caller {
            person: "Ala".to_owned(),
            all: None,
            things: [(thing.to_owned(), level)].into(),
        }
    }

    #[test]
    fn a_room_opens_its_lights_and_a_light_not_its_room() {
        let home = home();
        let of_room = person("room", Level::Control);
        assert_eq!(level(&of_room, &home, "lamp"), Some(Level::Control));
        assert_eq!(level(&of_room, &home, "sensor"), None);
        let of_lamp = person("lamp", Level::View);
        assert_eq!(level(&of_lamp, &home, "lamp"), Some(Level::View));
        assert_eq!(level(&of_lamp, &home, "room"), None);
        assert_eq!(level(&of_lamp, &home, "plug"), None);
    }
}
