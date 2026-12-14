use std::net::SocketAddrV4;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use futures::stream::BoxStream;
use futures::{StreamExt, stream};
use open_hue_app::{BridgePort, Found, HueError, Line, Order, Paired, Wire};
use open_hue_domain::{ApplicationKey, Bridge, BridgeId};
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode};
use serde_json::{Value, json};
use tokio::time::{Instant, Interval, MissedTickBehavior, interval_at};

use crate::resources::Resources;
use crate::tls::Pin;

const CONNECT: Duration = Duration::from_secs(5);
const ANSWER: Duration = Duration::from_secs(10);
/// A bridge says nothing on a quiet evening, so a dead connection looks the same as silence. The
/// system asks whether the other side is still there, which finds one without power. One that hangs
/// still holds its connection, so it is also asked for its name. Now and then everything is read again.
const STILL_THERE: Duration = Duration::from_secs(15);
const KNOCK: Duration = Duration::from_secs(60);
const READ_AGAIN: Duration = Duration::from_secs(600);
const KEY_HEADER: &str = "hue-application-key";
const DEVICE_TYPE: &str = "open_hue#home";
const NOT_PRESSED: i64 = 101;
const SQUARE: &str = "BSB001";
/// The first software that speaks version 2 of the interface.
const OLDEST: u64 = 1_948_086_000;

/// Talks to bridges over HTTPS in the home.
#[derive(Debug, Clone, Copy)]
pub struct HttpBridges {
    knock: Duration,
}

impl Default for HttpBridges {
    fn default() -> Self {
        Self::knocking_every(KNOCK)
    }
}

impl HttpBridges {
    /// How long a bridge can be silent before it has to say that it is there.
    pub const fn knocking_every(knock: Duration) -> Self {
        Self { knock }
    }
}

#[async_trait]
impl BridgePort for HttpBridges {
    async fn pair(&self, address: SocketAddrV4) -> Result<Paired, HueError> {
        let pin = Pin::new(None);
        let http = client(&pin)?;
        let (found, is_too_old) = introduce(&http, address).await?;
        if is_too_old {
            return Err(HueError::TooOld);
        }
        let asked = json!({ "devicetype": DEVICE_TYPE, "generateclientkey": true });
        let request = http.post(format!("https://{address}/api")).json(&asked);
        let answer: Value = read(send(request, &pin).await?).await?;
        let error = &answer[0]["error"];
        if error["type"] == NOT_PRESSED {
            return Err(HueError::ButtonNotPressed);
        }
        let key = answer[0]["success"]["username"].as_str();
        let key = key.ok_or_else(|| HueError::NotDone(said(error)))?;
        let fingerprint = pin.seen().cloned().ok_or(HueError::Unreachable)?;
        Ok(Paired {
            key: ApplicationKey::parse(key)?,
            bridge: Bridge {
                id: found.id,
                name: found.name,
                model: found.model,
                address,
                fingerprint,
            },
        })
    }

    async fn open(&self, paired: &Paired) -> Result<Line, HueError> {
        let pin = Pin::new(Some(paired.bridge.fingerprint.clone()));
        let wire = Arc::new(HttpWire {
            http: client(&pin)?,
            pin,
            address: paired.bridge.address,
            key: paired.key.clone(),
            resources: Mutex::default(),
        });
        let events = wire.events().await?;
        wire.read_all().await?;
        let first = wire.resources().home();
        let follower = Follower {
            wire: wire.clone(),
            events,
            knock: timer(self.knock),
            reading: timer(READ_AGAIN),
            rest: Vec::new(),
        };
        let more = stream::try_unfold(follower, |mut follower| async move {
            follower.next().await?;
            let home = follower.wire.resources().home();
            Ok(Some((home, follower)))
        });
        let first = stream::once(async { Ok(first) });
        Ok(Line {
            homes: first.chain(more).boxed(),
            wire,
        })
    }
}

fn timer(period: Duration) -> Interval {
    let mut timer = interval_at(Instant::now() + period, period);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    timer
}

/// Who answers at an address, when it is a bridge, and whether it is too old.
pub async fn meet(address: SocketAddrV4) -> Option<Found> {
    let http = client(&Pin::new(None)).ok()?;
    let (found, _) = introduce(&http, address).await.ok()?;
    Some(found)
}

async fn introduce(http: &Client, address: SocketAddrV4) -> Result<(Found, bool), HueError> {
    let request = http.get(format!("https://{address}/api/config"));
    let answer = request.send().await.map_err(|_| HueError::Unreachable)?;
    let config: Value = read(answer).await?;
    let text = |name: &str| config[name].as_str().unwrap_or_default().to_owned();
    let found = Found {
        id: BridgeId::parse(&text("bridgeid"))?,
        name: text("name"),
        model: text("modelid"),
        address,
    };
    let version = text("swversion").parse::<u64>().unwrap_or(OLDEST);
    let is_too_old = found.model == SQUARE || version < OLDEST;
    Ok((found, is_too_old))
}

fn client(pin: &Arc<Pin>) -> Result<Client, HueError> {
    let failed = |error: String| HueError::NotDone(error);
    let tls = pin.config().map_err(|error| failed(error.to_string()))?;
    Client::builder()
        .tls_backend_preconfigured(tls)
        .https_only(true)
        .http1_only()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT)
        .tcp_keepalive(STILL_THERE)
        .tcp_keepalive_interval(STILL_THERE)
        .tcp_keepalive_retries(3)
        .build()
        .map_err(|error| failed(error.to_string()))
}

/// Sends a request and turns a refusal into words.
async fn send(request: RequestBuilder, pin: &Pin) -> Result<Response, HueError> {
    let answer = request.send().await.map_err(|_| {
        if pin.met_a_stranger() {
            HueError::Stranger
        } else {
            HueError::Unreachable
        }
    })?;
    match answer.status() {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(HueError::Refused),
        status if status.is_success() => Ok(answer),
        status => {
            let body: Value = answer.json().await.unwrap_or_default();
            let why = said(&body["errors"][0]);
            Err(HueError::NotDone(format!("{why} ({})", status.as_u16())))
        }
    }
}

async fn read<T: serde::de::DeserializeOwned>(answer: Response) -> Result<T, HueError> {
    let answer = tokio::time::timeout(ANSWER, answer.json()).await;
    let answer = answer.map_err(|_| HueError::Unreachable)?;
    answer.map_err(|_| HueError::NotDone("the answer was not understood".to_owned()))
}

fn said(error: &Value) -> String {
    let words = error["description"].as_str();
    words.unwrap_or("no reason given").to_owned()
}

#[derive(Debug)]
struct HttpWire {
    http: Client,
    pin: Arc<Pin>,
    address: SocketAddrV4,
    key: ApplicationKey,
    resources: Mutex<Resources>,
}

impl HttpWire {
    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("https://{}/{path}", self.address))
            .header(KEY_HEADER, self.key.expose())
    }

    async fn events(&self) -> Result<BoxStream<'static, Result<Vec<u8>, HueError>>, HueError> {
        let request = self
            .request(Method::GET, "eventstream/clip/v2")
            .header("accept", "text/event-stream");
        let bytes = send(request, &self.pin).await?.bytes_stream();
        let bytes = bytes.map(|part| match part {
            Ok(part) => Ok(part.to_vec()),
            Err(_) => Err(HueError::Unreachable),
        });
        Ok(bytes.boxed())
    }

    /// Whether the bridge still answers. It costs the bridge next to nothing.
    async fn knock(&self) -> Result<(), HueError> {
        let request = self.request(Method::GET, "api/config");
        send(request.timeout(ANSWER), &self.pin).await.map(drop)
    }

    async fn read_all(&self) -> Result<(), HueError> {
        let request = self.request(Method::GET, "clip/v2/resource");
        let answer: Value = read(send(request.timeout(ANSWER), &self.pin).await?).await?;
        let all = answer["data"].as_array().cloned().unwrap_or_default();
        self.resources().replace(all);
        Ok(())
    }

    fn resources(&self) -> MutexGuard<'_, Resources> {
        self.resources
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl Wire for HttpWire {
    async fn send(&self, order: &Order) -> Result<(), HueError> {
        let request = match order {
            Order::Change(target, change) => self.resources().request(target, change),
            Order::Recall(scene) => self.resources().recall(scene),
        };
        let (path, body) = request.ok_or(HueError::NotFound("light"))?;
        let request = self.request(Method::PUT, &format!("clip/v2/resource/{path}"));
        send(request.timeout(ANSWER).json(&body), &self.pin)
            .await
            .map(drop)
    }
}

struct Follower {
    wire: Arc<HttpWire>,
    events: BoxStream<'static, Result<Vec<u8>, HueError>>,
    knock: Interval,
    reading: Interval,
    rest: Vec<u8>,
}

impl Follower {
    /// Waits until something is different.
    async fn next(&mut self) -> Result<(), HueError> {
        loop {
            tokio::select! {
                part = self.events.next() => {
                    let part = part.ok_or(HueError::Unreachable)??;
                    self.knock.reset();
                    self.rest.extend(part);
                    if self.take_lines() {
                        return Ok(());
                    }
                }
                _ = self.knock.tick() => self.wire.knock().await?,
                _ = self.reading.tick() => {
                    self.wire.read_all().await?;
                    return Ok(());
                }
            }
        }
    }

    /// Takes the whole lines. An event can arrive in pieces, so the last one may wait for more.
    fn take_lines(&mut self) -> bool {
        let Some(end) = self.rest.iter().rposition(|byte| *byte == b'\n') else {
            return false;
        };
        let lines: Vec<u8> = self.rest.drain(..=end).collect();
        let mut is_different = false;
        for line in lines.split(|byte| *byte == b'\n') {
            let events = line
                .strip_prefix(b"data:")
                .and_then(|data| serde_json::from_slice::<Value>(data).ok());
            if let Some(events) = events {
                is_different |= self.wire.resources().take(&events);
            }
        }
        is_different
    }
}
