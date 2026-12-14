use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use open_hue_domain::{Change, Home, Target};
use tokio::sync::{Notify, oneshot};
use tokio::time::{Instant, sleep_until};

use crate::{HueError, Order, Wire};

/// A bridge takes about ten changes of lights in a second, and one of a group.
const BETWEEN_LIGHTS: Duration = Duration::from_millis(100);
const BETWEEN_GROUPS: Duration = Duration::from_secs(1);
/// For this long a bridge can still report how it was before a change.
const ECHO: Duration = Duration::from_millis(1500);

type Answer = Result<(), HueError>;

struct Waiting {
    change: Change,
    since: u64,
    people: Vec<oneshot::Sender<Answer>>,
}

#[derive(Default)]
struct Queue {
    waiting: BTreeMap<Target, Waiting>,
    shown: Vec<(Target, Change, Option<Instant>)>,
    next_light: Option<Instant>,
    next_group: Option<Instant>,
    asked: u64,
}

/// Sends changes no faster than a bridge can take them.
///
/// A hand on a slider makes more changes than that. What waits for the same light becomes one
/// change, so the last position always arrives. Until the bridge reports the result, the lights are
/// shown the way they were asked to be.
#[derive(Default)]
pub struct Pace {
    queue: Mutex<Queue>,
    more: Notify,
}

impl Pace {
    /// Waits until the change, or a later one that took its place, was done.
    pub async fn ask(&self, target: Target, change: Change) -> Answer {
        let (person, answer) = oneshot::channel();
        {
            let mut queue = self.queue();
            queue.asked += 1;
            let since = queue.asked;
            queue.show(target.clone(), change.clone());
            let waiting = queue.waiting.entry(target).or_insert_with(|| Waiting {
                change: Change::default(),
                since,
                people: Vec::new(),
            });
            waiting.change.then(change);
            waiting.people.push(person);
        }
        self.more.notify_one();
        answer.await.unwrap_or(Err(HueError::Unreachable))
    }

    /// Shows a home the way it was asked to be.
    pub fn show_on(&self, home: &mut Home) {
        let now = Instant::now();
        for (target, change, until) in &self.queue().shown {
            if until.is_none_or(|until| until > now) {
                show(home, target, change);
            }
        }
    }

    /// Shows what the bridge reports again, because a scene has replaced what was asked before.
    pub fn trust_the_bridge(&self) {
        self.queue().shown.retain(|(.., until)| until.is_none());
    }

    /// Sends what waits, for as long as it is polled. Calls `changed` when a home is no longer
    /// shown the way it was asked to be.
    pub async fn run(self: Arc<Self>, wire: Arc<dyn Wire>, changed: impl Fn() + Send) {
        loop {
            if self.queue().expire() {
                changed();
            }
            let (next, expiry) = {
                let queue = self.queue();
                (queue.next(), queue.expiry())
            };
            let Some((target, at)) = next else {
                tokio::select! {
                    () = sleep_until(expiry.unwrap_or_else(Instant::now)), if expiry.is_some() => {}
                    () = self.more.notified() => {}
                }
                continue;
            };
            if at > Instant::now() {
                tokio::select! {
                    () = sleep_until(at) => {}
                    () = self.more.notified() => {}
                }
                continue;
            }
            let Some(waiting) = self.queue().take(&target) else {
                continue;
            };
            let order = Order::Change(target.clone(), waiting.change);
            let answer = wire.send(&order).await;
            self.queue().sent(&target, answer.is_ok());
            if answer.is_err() {
                changed();
            }
            for person in waiting.people {
                let _ = person.send(answer.clone());
            }
        }
    }

    /// Gives up on everything that waits.
    pub fn clear(&self) {
        let mut queue = self.queue();
        queue.waiting.clear();
        queue.shown.clear();
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Queue {
    fn show(&mut self, target: Target, change: Change) {
        let known = self.shown.iter().position(|(shown, ..)| *shown == target);
        let mut all = known.map_or_else(Change::default, |index| self.shown.remove(index).1);
        all.then(change);
        self.shown.push((target, all, None));
    }

    /// Drops what the bridge had the time to report, and says whether there was any.
    fn expire(&mut self) -> bool {
        let (now, before) = (Instant::now(), self.shown.len());
        self.shown
            .retain(|(.., until)| until.is_none_or(|until| until > now));
        self.shown.len() < before
    }

    fn expiry(&self) -> Option<Instant> {
        self.shown.iter().filter_map(|(.., until)| *until).min()
    }

    /// The target whose turn is first, and when that is.
    fn next(&self) -> Option<(Target, Instant)> {
        let now = Instant::now();
        let turn = |target: &Target| match target {
            Target::Light(_) => self.next_light.unwrap_or(now).max(now),
            Target::Group(_) => self.next_group.unwrap_or(now).max(now),
        };
        self.waiting
            .iter()
            .map(|(target, waiting)| (turn(target), waiting.since, target))
            .min_by_key(|(at, since, _)| (*at, *since))
            .map(|(at, _, target)| (target.clone(), at))
    }

    fn take(&mut self, target: &Target) -> Option<Waiting> {
        let now = Instant::now();
        match target {
            Target::Light(_) => self.next_light = Some(now + BETWEEN_LIGHTS),
            Target::Group(_) => self.next_group = Some(now + BETWEEN_GROUPS),
        }
        self.waiting.remove(target)
    }

    fn sent(&mut self, target: &Target, is_done: bool) {
        if self.waiting.contains_key(target) {
            return;
        }
        if is_done {
            let until = Instant::now() + ECHO;
            for (shown, _, end) in &mut self.shown {
                if shown == target {
                    *end = Some(until);
                }
            }
        } else {
            self.shown.retain(|(shown, ..)| shown != target);
        }
    }
}

fn show(home: &mut Home, target: &Target, change: &Change) {
    match target {
        Target::Light(id) => {
            let light = home.lights.iter_mut().find(|light| light.id == *id);
            if let Some(light) = light {
                change.show_on(light);
            }
            for group in &mut home.groups {
                if change.is_on == Some(true) && group.lights.contains(id) {
                    group.is_on = true;
                }
            }
        }
        Target::Group(id) => {
            let Some(index) = home.groups.iter().position(|group| group.id == *id) else {
                return;
            };
            let members = home.groups[index].lights.clone();
            for light in &mut home.lights {
                if members.contains(&light.id) {
                    change.show_on(light);
                }
            }
            let group = &mut home.groups[index];
            group.is_on = change.is_on.unwrap_or(group.is_on);
            if group.brightness.is_some() {
                group.brightness = change.brightness.or(group.brightness);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeWire, home};

    fn room() -> Target {
        Target::Group("room".to_owned())
    }

    fn lamp() -> Target {
        Target::Light("lamp".to_owned())
    }

    fn start() -> (Arc<Pace>, Arc<FakeWire>) {
        let (pace, wire) = (Arc::new(Pace::default()), Arc::new(FakeWire::default()));
        tokio::spawn(pace.clone().run(wire.clone(), || ()));
        (pace, wire)
    }

    #[tokio::test(start_paused = true)]
    async fn a_hand_on_a_slider_sends_the_first_and_the_last_position() {
        let (pace, wire) = start();
        pace.ask(room(), Change::brightness(1.0))
            .await
            .expect("first");
        let asked = (2..=50).map(|level| pace.ask(room(), Change::brightness(f64::from(level))));
        for answer in futures::future::join_all(asked).await {
            answer.expect("all are answered");
        }
        let levels: Vec<_> = wire
            .changes()
            .iter()
            .map(|(_, one)| one.brightness)
            .collect();
        assert_eq!(levels, [Some(1.0), Some(50.0)]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_light_does_not_wait_for_a_room() {
        let (pace, wire) = start();
        let start = Instant::now();
        pace.ask(room(), Change::on(true)).await.expect("room");
        let (again, light) = tokio::join!(pace.ask(room(), Change::on(false)), async {
            let answer = pace.ask(lamp(), Change::on(true)).await;
            assert!(start.elapsed() < BETWEEN_GROUPS);
            answer
        });
        again.and(light).expect("both");
        assert!(start.elapsed() >= BETWEEN_GROUPS);
        let targets: Vec<_> = wire
            .changes()
            .into_iter()
            .map(|(target, _)| target)
            .collect();
        assert_eq!(targets, [room(), lamp(), room()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_home_is_shown_as_asked_until_the_bridge_has_caught_up() {
        let (pace, _) = start();
        let shown = || {
            let mut home = home();
            pace.show_on(&mut home);
            home
        };
        pace.ask(room(), Change::brightness(80.0))
            .await
            .expect("ask");
        assert_eq!(shown().groups[0].brightness, Some(80.0));
        assert_eq!(shown().lights[0].brightness, Some(80.0));
        tokio::time::advance(ECHO).await;
        assert_eq!(shown(), home());
    }

    #[tokio::test(start_paused = true)]
    async fn it_is_said_when_the_bridge_is_shown_again() {
        let pace = Arc::new(Pace::default());
        let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
        let wire = Arc::new(FakeWire::default());
        tokio::spawn(pace.clone().run(wire, move || tell.send(()).expect("told")));
        pace.ask(lamp(), Change::on(true)).await.expect("ask");
        assert!(told.try_recv().is_err());
        let start = Instant::now();
        told.recv().await.expect("told");
        assert!(start.elapsed() >= ECHO);
    }

    #[tokio::test(start_paused = true)]
    async fn what_a_bridge_refused_is_not_shown() {
        let (pace, wire) = start();
        wire.fail(HueError::NotDone("busy".to_owned()));
        let answer = pace.ask(lamp(), Change::on(true)).await;
        assert_eq!(answer, Err(HueError::NotDone("busy".to_owned())));
        let mut shown = home();
        pace.show_on(&mut shown);
        assert_eq!(shown, home());
    }

    #[tokio::test(start_paused = true)]
    async fn nobody_waits_for_a_bridge_that_is_gone() {
        let pace = Arc::new(Pace::default());
        let asked = tokio::spawn({
            let pace = pace.clone();
            async move { pace.ask(lamp(), Change::on(true)).await }
        });
        tokio::task::yield_now().await;
        pace.clear();
        assert_eq!(asked.await.expect("task"), Err(HueError::Unreachable));
    }
}
