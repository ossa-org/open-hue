//! Bridges that exist only in tests.

use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use futures::{StreamExt, channel::mpsc, stream};
use open_hue_domain::{
    ApplicationKey, Bridge, BridgeId, Change, Fingerprint, Gamut, Group, GroupKind, Home, Kelvin,
    Light, Paint, Scene, Sensor, Target, WarmthRange,
};

use crate::{
    BridgePort, DiscoveryPort, Found, HueError, Line, Order, Paired, Ports, StorePort, Wire,
};

/// An address in the home that ends with this number.
pub fn address(last: u8) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, last), 443)
}

/// The one bridge of these tests.
pub fn paired() -> Paired {
    Paired {
        bridge: Bridge {
            id: BridgeId::parse("001788FFFE000001").expect("id"),
            name: "Hue Bridge".to_owned(),
            model: "BSB002".to_owned(),
            address: address(2),
            fingerprint: Fingerprint::parse(&"ab".repeat(32)).expect("fingerprint"),
        },
        key: ApplicationKey::parse("onlyForTests-0000000000").expect("key"),
    }
}

/// A room with two lights, a scene and a sensor.
pub fn home() -> Home {
    let lamp = Light {
        id: "lamp".to_owned(),
        name: "Lamp".to_owned(),
        room: Some("Study".to_owned()),
        is_reachable: true,
        is_on: true,
        brightness: Some(50.0),
        paint: Some(Paint::White(Kelvin(2700.0))),
        warmth: Some(WarmthRange {
            warmest: Kelvin(2000.0),
            coolest: Kelvin(6500.0),
        }),
        gamut: Some(Gamut::WIDE),
        effect: None,
        effects: vec!["candle".to_owned()],
    };
    let plug = Light {
        id: "plug".to_owned(),
        name: "Plug".to_owned(),
        is_on: false,
        brightness: None,
        paint: None,
        warmth: None,
        gamut: None,
        effects: Vec::new(),
        ..lamp.clone()
    };
    Home {
        lights: vec![lamp, plug],
        groups: vec![Group {
            id: "room".to_owned(),
            name: "Study".to_owned(),
            kind: GroupKind::Room,
            lights: vec!["lamp".to_owned(), "plug".to_owned()],
            is_on: true,
            brightness: Some(50.0),
        }],
        scenes: vec![Scene {
            id: "evening".to_owned(),
            name: "Evening".to_owned(),
            group: "room".to_owned(),
            is_active: false,
            follows_the_day: false,
            colours: Vec::new(),
        }],
        sensors: vec![Sensor {
            id: "sensor".to_owned(),
            name: "Window".to_owned(),
            room: Some("Study".to_owned()),
            is_reachable: true,
            motion: Some(false),
            is_open: None,
            temperature: Some(21.5),
            lux: Some(120.0),
            battery: Some(80),
        }],
    }
}

/// Remembers what it was asked to send.
#[derive(Debug, Default)]
pub struct FakeWire {
    orders: Mutex<Vec<Order>>,
    failure: Mutex<Option<HueError>>,
}

impl FakeWire {
    pub fn orders(&self) -> Vec<Order> {
        lock(&self.orders).clone()
    }

    pub fn changes(&self) -> Vec<(Target, Change)> {
        let change = |order| match order {
            Order::Change(target, change) => Some((target, change)),
            Order::Recall(_) => None,
        };
        self.orders().into_iter().filter_map(change).collect()
    }

    /// Fails the next order.
    pub fn fail(&self, error: HueError) {
        *lock(&self.failure) = Some(error);
    }
}

#[async_trait]
impl Wire for FakeWire {
    async fn send(&self, order: &Order) -> Result<(), HueError> {
        if let Some(error) = lock(&self.failure).take() {
            return Err(error);
        }
        lock(&self.orders).push(order.clone());
        Ok(())
    }
}

#[derive(Debug, Default)]
struct Inside {
    stored: Vec<Paired>,
    moved: Option<SocketAddrV4>,
    pairings: VecDeque<Result<(), HueError>>,
    openings: VecDeque<Result<(), HueError>>,
    line: Option<mpsc::UnboundedSender<Result<Home, HueError>>>,
}

/// All ports at once, with one bridge behind them. It does what a test tells it to.
#[derive(Debug, Clone, Default)]
pub struct FakeHue {
    inside: Arc<Mutex<Inside>>,
    wire: Arc<FakeWire>,
}

impl FakeHue {
    pub fn ports(&self) -> Ports {
        let all = Arc::new(self.clone());
        Ports {
            discovery: all.clone(),
            bridges: all.clone(),
            store: all,
        }
    }

    pub fn wire(&self) -> &FakeWire {
        &self.wire
    }

    pub fn store(&self, paired: Paired) {
        lock(&self.inside).stored.push(paired);
    }

    pub fn stored(&self) -> Vec<Paired> {
        lock(&self.inside).stored.clone()
    }

    pub fn next_pairing(&self, answer: Result<(), HueError>) {
        lock(&self.inside).pairings.push_back(answer);
    }

    pub fn next_opening(&self, answer: Result<(), HueError>) {
        lock(&self.inside).openings.push_back(answer);
    }

    pub fn move_to(&self, address: SocketAddrV4) {
        lock(&self.inside).moved = Some(address);
    }

    /// Reports another state of the home.
    pub fn report(&self, home: Home) {
        if let Some(line) = &lock(&self.inside).line {
            let _ = line.unbounded_send(Ok(home));
        }
    }

    /// Breaks the connection.
    pub fn cut(&self, error: HueError) {
        if let Some(line) = lock(&self.inside).line.take() {
            let _ = line.unbounded_send(Err(error));
        }
    }

    fn address(&self) -> SocketAddrV4 {
        lock(&self.inside).moved.unwrap_or(address(2))
    }
}

#[async_trait]
impl DiscoveryPort for FakeHue {
    async fn find(&self) -> Result<Vec<Found>, HueError> {
        let Bridge {
            id, name, model, ..
        } = paired().bridge;
        Ok(vec![Found {
            id,
            name,
            model,
            address: self.address(),
        }])
    }
}

#[async_trait]
impl BridgePort for FakeHue {
    async fn pair(&self, _: SocketAddrV4) -> Result<Paired, HueError> {
        let answer = lock(&self.inside).pairings.pop_front();
        answer.unwrap_or(Ok(())).map(|()| paired())
    }

    async fn open(&self, paired: &Paired) -> Result<Line, HueError> {
        if let Some(answer) = lock(&self.inside).openings.pop_front() {
            answer?;
        }
        if paired.bridge.address != self.address() {
            return Err(HueError::Unreachable);
        }
        let (line, more) = mpsc::unbounded();
        lock(&self.inside).line = Some(line);
        let first = stream::once(async { Ok(home()) });
        Ok(Line {
            homes: first.chain(more).boxed(),
            wire: self.wire.clone(),
        })
    }
}

#[async_trait]
impl StorePort for FakeHue {
    async fn all(&self) -> Result<Vec<Paired>, HueError> {
        Ok(self.stored())
    }

    async fn keep(&self, paired: &Paired) -> Result<(), HueError> {
        self.forget(&paired.bridge.id).await?;
        self.store(paired.clone());
        Ok(())
    }

    async fn forget(&self, id: &BridgeId) -> Result<(), HueError> {
        let mut inside = lock(&self.inside);
        inside.stored.retain(|paired| paired.bridge.id != *id);
        Ok(())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
