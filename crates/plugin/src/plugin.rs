use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use open_home_plugin::protocol::{Act, Action, Failure, FailureCode, Thing};
use open_home_plugin::{App, Home};
use open_hue_app::{Hue, HueError};
use open_hue_domain::{Change, Link, Target};
use serde_json::Value;
use tokio::sync::broadcast::error::RecvError;

use crate::thing::{RECALL, SCENE, change_of, describe_all};

/// The lights, and what the portal was told about them last.
#[derive(Debug)]
pub struct HuePlugin {
    hue: Arc<Hue>,
}

impl HuePlugin {
    /// Shows everything to the portal and keeps it up to date from here on.
    pub fn start(home: Home, hue: Arc<Hue>) -> Arc<Self> {
        tokio::spawn(keep_telling(home, hue.clone()));
        Arc::new(Self { hue })
    }

    pub fn hue(&self) -> &Arc<Hue> {
        &self.hue
    }

    /// Changes a light or a room, whichever has this id.
    pub async fn change(&self, id: &str, change: Change) -> Result<(), Failure> {
        let is_group = self.hue.home().group(id).is_some();
        let target = if is_group {
            Target::Group(id.to_owned())
        } else {
            Target::Light(id.to_owned())
        };
        let changed = self.hue.change(target, change).await;
        changed.map_err(|error| failure(&error))
    }

    pub async fn recall(&self, scene: &str) -> Result<(), Failure> {
        let recalled = self.hue.recall(scene).await;
        recalled.map_err(|error| failure(&error))
    }
}

/// The failure in the words of the portal.
pub fn failure(error: &HueError) -> Failure {
    let code = match error {
        HueError::Domain(_) | HueError::NotAtHome => FailureCode::Invalid,
        HueError::NotFound(_) => FailureCode::NotFound,
        HueError::Unreachable | HueError::Stranger | HueError::Refused => FailureCode::Unavailable,
        HueError::ButtonNotPressed
        | HueError::TooOld
        | HueError::NotDone(_)
        | HueError::Store(_) => FailureCode::Failed,
    };
    Failure::new(code, error.to_string())
}

/// Tells only what is different. Many changes at once, such as a scene, are told together.
async fn keep_telling(home: Home, hue: Arc<Hue>) {
    let mut changes = hue.changes();
    let mut told = BTreeMap::new();
    loop {
        if let Err(error) = tell(&home, &hue, &mut told).await {
            tracing::warn!(%error, "the home was not told");
            return;
        }
        if changes.recv().await == Err(RecvError::Closed) {
            return;
        }
        while changes.try_recv().is_ok() {}
    }
}

async fn tell(home: &Home, hue: &Hue, told: &mut BTreeMap<String, Thing>) -> Result<(), Failure> {
    let now = hue.home();
    let things: BTreeMap<_, _> = describe_all(&now)
        .into_iter()
        .map(|thing| (thing.id.clone(), thing))
        .collect();
    for (id, thing) in &things {
        if told.get(id) != Some(thing) {
            home.put(thing).await?;
        }
    }
    for id in told.keys().filter(|id| !things.contains_key(*id)) {
        home.remove(id).await?;
    }
    *told = things;
    let lit = now.lights.iter().filter(|light| light.is_on).count();
    let bridges = hue.bridges();
    let connected = bridges.iter().filter(|one| one.link == Link::Connected);
    for (name, count) in [("lights_on", lit), ("bridges_connected", connected.count())] {
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        home.measure(name, count.into()).await?;
    }
    Ok(())
}

#[async_trait]
impl App for HuePlugin {
    async fn act(&self, act: Act) -> Result<Value, Failure> {
        match act.action {
            Action::Write { property, value } => {
                let change = change_of(&property, &value)?;
                self.change(&act.thing, change).await?;
            }
            Action::Call { action, input } if action == RECALL => {
                let scene = input[SCENE].as_str().unwrap_or_default();
                self.recall(scene).await?;
            }
            _ => {
                return Err(Failure::new(
                    FailureCode::NotFound,
                    "a light cannot do that",
                ));
            }
        }
        Ok(Value::Null)
    }

    /// The bridges came from a backup, so all of them are connected again.
    async fn reload(&self) {
        if let Err(error) = self.hue.reload().await {
            tracing::warn!(%error, "the bridges were not read again");
        }
    }

    async fn stop(&self) {
        self.hue.stop();
    }
}
