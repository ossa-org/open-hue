use std::collections::BTreeMap;
use std::net::SocketAddrV4;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures::StreamExt;
use open_hue_domain::{Bridge, BridgeId, Change, Home, Link, Target, is_home_address};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::pace::Pace;
use crate::{Found, HueError, Line, Order, Paired, Ports, Wire};

const SHORTEST_REST: Duration = Duration::from_secs(1);
const LONGEST_REST: Duration = Duration::from_secs(60);
const CHANGES_KEPT: usize = 16;

/// A paired bridge and how it is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeState {
    pub bridge: Bridge,
    pub link: Link,
}

struct Kept {
    paired: Paired,
    link: Link,
    home: Home,
    wire: Option<Arc<dyn Wire>>,
    pace: Arc<Pace>,
    keeper: Option<JoinHandle<()>>,
}

/// All the bridges of a home. It stays connected to them and brings a lost one back.
pub struct Hue {
    ports: Ports,
    kept: Mutex<BTreeMap<BridgeId, Kept>>,
    changes: broadcast::Sender<()>,
}

impl std::fmt::Debug for Hue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Hue").finish_non_exhaustive()
    }
}

impl Hue {
    /// Connects to every bridge that was paired before.
    pub async fn start(ports: Ports) -> Result<Arc<Self>, HueError> {
        let hue = Arc::new(Self {
            ports,
            kept: Mutex::default(),
            changes: broadcast::channel(CHANGES_KEPT).0,
        });
        hue.reload().await?;
        Ok(hue)
    }

    /// Reads the bridges again, after a backup was brought back.
    pub async fn reload(self: &Arc<Self>) -> Result<(), HueError> {
        let all = self.ports.store.all().await?;
        self.stop();
        for paired in all {
            self.keep(paired);
        }
        self.tell();
        Ok(())
    }

    /// Lets go of every bridge.
    pub fn stop(&self) {
        let kept = std::mem::take(&mut *self.kept());
        for (_, one) in kept {
            one.let_go();
        }
    }

    /// Says when something is different. What it is has to be asked for.
    pub fn changes(&self) -> broadcast::Receiver<()> {
        self.changes.subscribe()
    }

    pub fn bridges(&self) -> Vec<BridgeState> {
        let state = |one: &Kept| BridgeState {
            bridge: one.paired.bridge.clone(),
            link: one.link,
        };
        self.kept().values().map(state).collect()
    }

    /// Everything behind all the bridges. What a lost bridge had is there, but out of reach.
    pub fn home(&self) -> Home {
        let mut all = Home::default();
        for one in self.kept().values() {
            let mut home = one.home.clone();
            one.pace.show_on(&mut home);
            if one.link != Link::Connected {
                home.lights
                    .iter_mut()
                    .for_each(|light| light.is_reachable = false);
                home.sensors
                    .iter_mut()
                    .for_each(|sensor| sensor.is_reachable = false);
            }
            all.join(home);
        }
        all
    }

    /// The bridges in the home that are not paired yet.
    pub async fn find(&self) -> Result<Vec<Found>, HueError> {
        let mut found = self.ports.discovery.find().await?;
        let kept = self.kept();
        found.retain(|one| !kept.contains_key(&one.id));
        Ok(found)
    }

    /// Asks a bridge once to let this app in. The button on it has to be pressed just before.
    ///
    /// Besides the home network this takes the own machine, where a simulated bridge can run.
    pub async fn pair(self: &Arc<Self>, address: SocketAddrV4) -> Result<Bridge, HueError> {
        if !is_home_address(*address.ip()) && !address.ip().is_loopback() {
            return Err(HueError::NotAtHome);
        }
        let paired = self.ports.bridges.pair(address).await?;
        self.ports.store.keep(&paired).await?;
        let bridge = paired.bridge.clone();
        tracing::info!(bridge = %bridge.id, "bridge paired");
        self.keep(paired);
        self.tell();
        Ok(bridge)
    }

    pub async fn forget(&self, id: &BridgeId) -> Result<(), HueError> {
        self.ports.store.forget(id).await?;
        let kept = self.kept().remove(id);
        kept.ok_or(HueError::NotFound("bridge"))?.let_go();
        self.tell();
        Ok(())
    }

    /// Changes a light or a group, and waits until the bridge has done it.
    pub async fn change(&self, target: Target, change: Change) -> Result<(), HueError> {
        let (pace, change) = {
            let kept = self.kept();
            let one = kept.values().find(|one| match &target {
                Target::Light(id) => one.home.light(id).is_some(),
                Target::Group(id) => one.home.group(id).is_some(),
            });
            let what = match &target {
                Target::Light(_) => "light",
                Target::Group(_) => "room",
            };
            let one = one.ok_or(HueError::NotFound(what))?;
            if one.link != Link::Connected {
                return Err(HueError::Unreachable);
            }
            let mut home = one.home.clone();
            one.pace.show_on(&mut home);
            (one.pace.clone(), change.fit(&home, &target)?)
        };
        let asked = pace.ask(target, change);
        self.tell();
        asked.await
    }

    /// Turns on everything in a room the way a scene remembers it.
    pub async fn recall(&self, scene: &str) -> Result<(), HueError> {
        let (wire, pace) = {
            let kept = self.kept();
            let has = |one: &&Kept| one.home.scenes.iter().any(|known| known.id == scene);
            let one = kept.values().find(has).ok_or(HueError::NotFound("scene"))?;
            let wire = one.wire.clone().ok_or(HueError::Unreachable)?;
            (wire, one.pace.clone())
        };
        wire.send(&Order::Recall(scene.to_owned())).await?;
        pace.trust_the_bridge();
        self.tell();
        Ok(())
    }

    fn keep(self: &Arc<Self>, paired: Paired) {
        let id = paired.bridge.id.clone();
        let mut kept = self.kept();
        let before = kept.insert(
            id.clone(),
            Kept {
                paired,
                link: Link::Connecting,
                home: Home::default(),
                wire: None,
                pace: Arc::default(),
                keeper: None,
            },
        );
        if let Some(before) = before {
            before.let_go();
        }
        let keeper = tokio::spawn(stay(Arc::downgrade(self), self.ports.clone(), id.clone()));
        if let Some(one) = kept.get_mut(&id) {
            one.keeper = Some(keeper);
        }
    }

    fn with<T>(&self, id: &BridgeId, change: impl FnOnce(&mut Kept) -> T) -> Option<T> {
        self.kept().get_mut(id).map(change)
    }

    fn tell(&self) {
        let _ = self.changes.send(());
    }

    fn kept(&self) -> MutexGuard<'_, BTreeMap<BridgeId, Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Hue {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Kept {
    fn let_go(self) {
        self.pace.clear();
        if let Some(keeper) = self.keeper {
            keeper.abort();
        }
    }
}

type Weak = std::sync::Weak<Hue>;

/// Keeps one bridge connected until it is forgotten.
async fn stay(hue: Weak, ports: Ports, id: BridgeId) {
    let mut rest = SHORTEST_REST;
    loop {
        let Some(paired) = known(&hue, &id) else {
            return;
        };
        let error = match ports.bridges.open(&paired).await {
            Ok(line) => {
                let (error, was_connected) = follow(&hue, &id, line).await;
                if was_connected {
                    rest = SHORTEST_REST;
                }
                error
            }
            Err(error) => error,
        };
        let link = match error {
            HueError::Stranger => Link::Stranger,
            HueError::Refused => Link::Refused,
            _ => Link::Unreachable,
        };
        tracing::warn!(bridge = %id, %error, "bridge lost");
        if !lose(&hue, &id, link) {
            return;
        }
        tokio::time::sleep(rest).await;
        rest = (rest * 2).min(LONGEST_REST);
        if link != Link::Refused {
            look_for(&hue, &ports, &paired).await;
        }
    }
}

fn known(hue: &Weak, id: &BridgeId) -> Option<Paired> {
    hue.upgrade()?.with(id, |one| one.paired.clone())
}

/// Takes in what the bridge reports until the line breaks.
async fn follow(hue: &Weak, id: &BridgeId, line: Line) -> (HueError, bool) {
    let Line { mut homes, wire } = line;
    let pace = hue
        .upgrade()
        .and_then(|hue| hue.with(id, |one| one.pace.clone()))
        .unwrap_or_default();
    let told = hue.clone();
    let sending = pace.run(wire.clone(), move || {
        if let Some(hue) = told.upgrade() {
            hue.tell();
        }
    });
    tokio::pin!(sending);
    let mut was_connected = false;
    loop {
        let next = tokio::select! {
            next = homes.next() => next,
            () = &mut sending => None,
        };
        let home = match next {
            Some(Ok(home)) => home,
            Some(Err(error)) => return (error, was_connected),
            None => return (HueError::Unreachable, was_connected),
        };
        let Some(hue) = hue.upgrade() else {
            return (HueError::Unreachable, was_connected);
        };
        was_connected = true;
        hue.with(id, |one| {
            one.home = home;
            one.link = Link::Connected;
            one.wire = Some(wire.clone());
        });
        hue.tell();
    }
}

fn lose(hue: &Weak, id: &BridgeId, link: Link) -> bool {
    let Some(hue) = hue.upgrade() else {
        return false;
    };
    let is_known = hue.with(id, |one| {
        one.link = link;
        one.wire = None;
        one.pace.clear();
    });
    hue.tell();
    is_known.is_some()
}

/// A router can give a bridge another address. The bridge is the same when its id is, and the
/// certificate is checked before the key is sent there.
async fn look_for(hue: &Weak, ports: &Ports, paired: &Paired) {
    let found = ports.discovery.find().await.unwrap_or_default();
    let moved = found
        .into_iter()
        .find(|one| one.id == paired.bridge.id && one.address != paired.bridge.address);
    let (Some(moved), Some(hue)) = (moved, hue.upgrade()) else {
        return;
    };
    let mut paired = paired.clone();
    paired.bridge.address = moved.address;
    if let Err(error) = ports.store.keep(&paired).await {
        tracing::warn!(%error, "the new address of a bridge was not kept");
    }
    hue.with(&paired.bridge.id.clone(), |one| one.paired = paired);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeHue, address, home, paired};

    async fn until(hue: &Arc<Hue>, is_done: impl Fn(&Hue) -> bool) {
        let mut changes = hue.changes();
        while !is_done(hue) {
            let _ = changes.recv().await;
        }
    }

    fn link(hue: &Hue) -> Option<Link> {
        hue.bridges().first().map(|one| one.link)
    }

    fn lamp() -> Target {
        Target::Light("lamp".to_owned())
    }

    async fn connected() -> (FakeHue, Arc<Hue>) {
        let fake = FakeHue::default();
        fake.store(paired());
        let hue = Hue::start(fake.ports()).await.expect("start");
        until(&hue, |hue| link(hue) == Some(Link::Connected)).await;
        (fake, hue)
    }

    #[tokio::test(start_paused = true)]
    async fn a_bridge_is_paired_once_its_button_was_pressed() {
        let fake = FakeHue::default();
        let hue = Hue::start(fake.ports()).await.expect("start");
        assert_eq!(hue.find().await.expect("found").len(), 1);
        fake.next_pairing(Err(HueError::ButtonNotPressed));
        let early = hue.pair(address(2)).await;
        assert_eq!(early, Err(HueError::ButtonNotPressed));
        assert!(hue.bridges().is_empty());

        hue.pair(address(2)).await.expect("paired");
        until(&hue, |hue| link(hue) == Some(Link::Connected)).await;
        assert_eq!(hue.home(), home());
        assert!(hue.find().await.expect("found").is_empty());
        assert_eq!(fake.stored().len(), 1);
    }

    #[tokio::test]
    async fn nothing_outside_the_home_is_asked_for_a_key() {
        let fake = FakeHue::default();
        let hue = Hue::start(fake.ports()).await.expect("start");
        let far = "8.8.8.8:443".parse().expect("address");
        assert_eq!(hue.pair(far).await, Err(HueError::NotAtHome));
    }

    #[tokio::test(start_paused = true)]
    async fn a_light_is_changed_and_shown_at_once() {
        let (fake, hue) = connected().await;
        hue.change(lamp(), Change::brightness(30.0))
            .await
            .expect("change");
        assert_eq!(hue.home().lights[0].brightness, Some(30.0));
        assert_eq!(fake.wire().changes().len(), 1);
        let gone = Target::Light("gone".to_owned());
        let answer = hue.change(gone, Change::on(true)).await;
        assert_eq!(answer, Err(HueError::NotFound("light")));
    }

    #[tokio::test(start_paused = true)]
    async fn a_scene_is_called_back_by_its_id() {
        let (fake, hue) = connected().await;
        hue.recall("evening").await.expect("scene");
        assert_eq!(fake.wire().orders(), [Order::Recall("evening".to_owned())]);
        let answer = hue.recall("gone").await;
        assert_eq!(answer, Err(HueError::NotFound("scene")));
    }

    #[tokio::test(start_paused = true)]
    async fn a_scene_replaces_what_was_asked_just_before() {
        let (_fake, hue) = connected().await;
        let before = hue.home();
        let dim = Change::brightness(3.0);
        hue.change(lamp(), dim).await.expect("change");
        assert_ne!(hue.home(), before);
        hue.recall("evening").await.expect("scene");
        assert_eq!(hue.home(), before);
    }

    #[tokio::test(start_paused = true)]
    async fn a_bridge_with_a_new_address_is_found_again() {
        let (fake, hue) = connected().await;
        fake.move_to(address(9));
        fake.cut(HueError::Unreachable);
        until(&hue, |hue| link(hue) == Some(Link::Unreachable)).await;
        assert!(!hue.home().lights[0].is_reachable);
        let answer = hue.change(lamp(), Change::on(true)).await;
        assert_eq!(answer, Err(HueError::Unreachable));

        until(&hue, |hue| link(hue) == Some(Link::Connected)).await;
        assert_eq!(hue.bridges()[0].bridge.address, address(9));
        assert_eq!(fake.stored()[0].bridge.address, address(9));
    }

    #[tokio::test(start_paused = true)]
    async fn a_bridge_that_forgot_the_app_says_so() {
        let (fake, hue) = connected().await;
        fake.next_opening(Err(HueError::Refused));
        fake.cut(HueError::Refused);
        until(&hue, |hue| link(hue) == Some(Link::Refused)).await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_forgotten_bridge_is_gone_with_its_lights() {
        let (fake, hue) = connected().await;
        let id = paired().bridge.id;
        hue.forget(&id).await.expect("forget");
        assert!(hue.bridges().is_empty() && hue.home().lights.is_empty());
        assert!(fake.stored().is_empty());
        let answer = hue.forget(&id).await;
        assert_eq!(answer, Err(HueError::NotFound("bridge")));
    }
}
