//! Open Hue as a plugin of Open Home.
//!
//! Every light, room and sensor is a thing of the home. The page of the plugin pairs bridges and
//! shows all of them at once, each person only what they may see.
#![cfg(unix)]

mod plugin;
mod rights;
mod thing;
mod view;

pub use plugin::HuePlugin;
pub use view::view;
