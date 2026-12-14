//! A Hue bridge that exists only here. It speaks the same language as a real one, over the same
//! TLS, so everything above the network can be tried without lights.

mod rooms;

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use futures::StreamExt;
use hyper_util::rt::TokioIo;
use hyper_util::service::TowerToHyperService;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, watch};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::crypto::{CryptoProvider, ring};
use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

/// What it gives to whoever pressed its button.
pub const KEY: &str = "pretend-key-0000000000000000000000000000";
pub const ID: &str = "001788FFFE000001";

struct Inside {
    resources: Vec<Value>,
    is_pressed: bool,
    keys: Vec<String>,
    model: &'static str,
    failures: HashMap<String, StatusCode>,
    asked: Vec<(String, Value)>,
}

struct Shared {
    inside: Mutex<Inside>,
    events: broadcast::Sender<String>,
    gone: watch::Sender<u64>,
    is_frozen: AtomicBool,
}

/// A running bridge. It ends when the last copy is dropped with the runtime.
#[derive(Clone)]
pub struct Bridge {
    shared: Arc<Shared>,
    address: SocketAddrV4,
}

impl std::fmt::Debug for Bridge {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = formatter.debug_struct("Bridge");
        shown
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl Bridge {
    /// Starts on a free port of this computer.
    pub async fn start() -> std::io::Result<Self> {
        Self::start_at(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).await
    }

    /// Starts with a certificate of its own, so two of them are two strangers.
    pub async fn start_at(address: SocketAddrV4) -> std::io::Result<Self> {
        let listener = TcpListener::bind(address).await?;
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Shared {
            inside: Mutex::new(Inside {
                resources: rooms::resources(),
                is_pressed: false,
                keys: Vec::new(),
                model: "BSB002",
                failures: HashMap::new(),
                asked: Vec::new(),
            }),
            events: broadcast::channel(64).0,
            gone: watch::channel(0).0,
            is_frozen: AtomicBool::new(false),
        });
        let acceptor = TlsAcceptor::from(Arc::new(certificate()?));
        tokio::spawn(serve(listener, acceptor, shared.clone()));
        Ok(Self {
            shared,
            address: SocketAddrV4::new(*address.ip(), port),
        })
    }

    pub fn address(&self) -> SocketAddrV4 {
        self.address
    }

    /// Presses the round button.
    pub fn press(&self) {
        self.inside().is_pressed = true;
    }

    /// Forgets every app that was let in.
    pub fn forget_apps(&self) {
        self.inside().keys.clear();
        self.hang_up();
    }

    /// Becomes the first bridge Philips made, which is square and too old.
    pub fn grow_old(&self) {
        self.inside().model = "BSB001";
    }

    /// Breaks every connection.
    pub fn hang_up(&self) {
        self.shared.gone.send_modify(|times| *times += 1);
    }

    /// Hangs: it keeps its connections and answers nothing more.
    pub fn freeze(&self) {
        self.shared.is_frozen.store(true, Ordering::Relaxed);
    }

    /// Answers the next change of a resource with this status.
    pub fn fail(&self, id: &str, status: StatusCode) {
        self.inside().failures.insert(id.to_owned(), status);
    }

    /// What it was asked to change, with the path.
    pub fn asked(&self) -> Vec<(String, Value)> {
        self.inside().asked.clone()
    }

    /// Changes a resource, as a switch on the wall or another app would.
    pub fn change(&self, kind: &str, id: &str, change: Value) {
        self.shared.change(kind, id, &change);
    }

    /// Adds a resource, as if somebody brought a new lamp.
    pub fn add(&self, resource: Value) {
        self.inside().resources.push(resource.clone());
        self.shared.tell("add", &[resource]);
    }

    pub fn remove(&self, id: &str) {
        self.inside().resources.retain(|one| one["id"] != id);
        self.shared.tell("delete", &[json!({ "id": id })]);
    }

    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.shared.inside()
    }
}

impl Shared {
    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, kind: &str, data: &[Value]) {
        let event = json!([{ "type": kind, "data": data }]);
        let _ = self.events.send(format!("id: 1:0\ndata: {event}\n\n"));
    }

    fn change(&self, kind: &str, id: &str, change: &Value) -> bool {
        let change = &settle(change);
        let mut inside = self.inside();
        let found = inside
            .resources
            .iter_mut()
            .find(|one| one["type"] == kind && one["id"] == id);
        let Some(found) = found else {
            return false;
        };
        merge(found, change);
        let mut told = change.clone();
        told["id"] = id.into();
        told["type"] = kind.into();
        drop(inside);
        self.tell("update", &[told]);
        true
    }
}

/// What a light reports after a change. A colour ends a white, and the other way round.
fn settle(change: &Value) -> Value {
    let mut change = change.clone();
    if change["color"].is_object() {
        change["color_temperature"] = json!({ "mirek": null, "mirek_valid": false });
    } else if change["color_temperature"]["mirek"].is_u64() {
        change["color_temperature"]["mirek_valid"] = true.into();
    }
    if let Some(effect) = change["effects"]["effect"].as_str() {
        change["effects"] = json!({ "status": effect });
    }
    if let Some(fields) = change.as_object_mut() {
        fields.retain(|_, value| !value.is_null());
    }
    change
}

fn merge(old: &mut Value, new: &Value) {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            for (name, value) in new {
                merge(old.entry(name.clone()).or_insert(Value::Null), value);
            }
        }
        (old, new) => *old = new.clone(),
    }
}

/// A bridge in a home does not know the newest key exchange, so nothing is lost with this one.
#[expect(
    deprecated,
    reason = "the other provider needs a C compiler for every target"
)]
fn provider() -> CryptoProvider {
    ring::default_provider()
}

fn certificate() -> std::io::Result<ServerConfig> {
    let key = rcgen::KeyPair::generate().map_err(std::io::Error::other)?;
    let certificate = rcgen::CertificateParams::new(vec![ID.to_ascii_lowercase()])
        .and_then(|params| params.self_signed(&key))
        .map_err(std::io::Error::other)?;
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(key.serialize_der()));
    ServerConfig::builder_with_provider(Arc::new(provider()))
        .with_safe_default_protocol_versions()
        .map_err(std::io::Error::other)?
        .with_no_client_auth()
        .with_single_cert(vec![certificate.der().clone()], key)
        .map_err(std::io::Error::other)
}

async fn serve(listener: TcpListener, acceptor: TlsAcceptor, shared: Arc<Shared>) {
    let router = Router::new()
        .route("/api/config", get(config))
        .route("/api", post(pair))
        .route("/clip/v2/resource", get(resources))
        .route("/clip/v2/resource/{kind}/{id}", put(change))
        .route("/eventstream/clip/v2", get(events))
        .layer(from_fn_with_state(shared.clone(), answer))
        .with_state(shared.clone());
    while let Ok((stream, _)) = listener.accept().await {
        let (acceptor, router) = (acceptor.clone(), router.clone());
        let mut gone = shared.gone.subscribe();
        tokio::spawn(async move {
            let Ok(stream) = acceptor.accept(stream).await else {
                return;
            };
            let connection = hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(stream), TowerToHyperService::new(router));
            tokio::select! {
                _ = connection => {}
                _ = gone.changed() => {}
            }
        });
    }
}

async fn answer(State(shared): State<Arc<Shared>>, request: Request, next: Next) -> Response {
    if shared.is_frozen.load(Ordering::Relaxed) {
        std::future::pending::<()>().await;
    }
    next.run(request).await
}

async fn config(State(shared): State<Arc<Shared>>) -> Json<Value> {
    let model = shared.inside().model;
    Json(json!({
        "name": "Pretend Bridge",
        "bridgeid": ID,
        "modelid": model,
        "swversion": "1978067000",
        "apiversion": "1.78.0",
    }))
}

async fn pair(State(shared): State<Arc<Shared>>, Json(asked): Json<Value>) -> Json<Value> {
    let mut inside = shared.inside();
    if asked["devicetype"].as_str().is_none_or(str::is_empty) {
        return Json(json!([{ "error": { "type": 6, "description": "parameter not available" } }]));
    }
    if !inside.is_pressed {
        let error = json!({ "type": 101, "address": "", "description": "link button not pressed" });
        return Json(json!([{ "error": error }]));
    }
    inside.keys.push(KEY.to_owned());
    Json(json!([{ "success": { "username": KEY, "clientkey": "00" } }]))
}

impl Inside {
    fn knows(&self, headers: &HeaderMap) -> bool {
        let key = headers.get("hue-application-key");
        let key = key.and_then(|key| key.to_str().ok());
        key.is_some_and(|key| self.keys.iter().any(|known| known == key))
    }
}

fn refused() -> Response {
    let body = json!({ "errors": [{ "description": "unauthorized" }], "data": [] });
    (StatusCode::FORBIDDEN, Json(body)).into_response()
}

async fn resources(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    let inside = shared.inside();
    if !inside.knows(&headers) {
        return refused();
    }
    Json(json!({ "errors": [], "data": inside.resources })).into_response()
}

async fn change(
    State(shared): State<Arc<Shared>>,
    Path((kind, id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(change): Json<Value>,
) -> Response {
    {
        let mut inside = shared.inside();
        if !inside.knows(&headers) {
            return refused();
        }
        inside.asked.push((format!("{kind}/{id}"), change.clone()));
        if let Some(status) = inside.failures.remove(&id) {
            let body = json!({ "errors": [{ "description": "made to fail" }], "data": [] });
            return (status, Json(body)).into_response();
        }
    }
    let is_done = match kind.as_str() {
        "grouped_light" => rooms::change_group(&shared, &id, &change),
        "scene" | "smart_scene" => rooms::recall(&shared, &kind, &id),
        _ => shared.change(&kind, &id, &change),
    };
    if is_done {
        Json(json!({ "errors": [], "data": [{ "rid": id, "rtype": kind }] })).into_response()
    } else {
        let body = json!({ "errors": [{ "description": "Not Found" }], "data": [] });
        (StatusCode::NOT_FOUND, Json(body)).into_response()
    }
}

async fn events(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !shared.inside().knows(&headers) {
        return refused();
    }
    let hi = futures::stream::once(async { Ok::<_, std::io::Error>(": hi\n\n".to_owned()) });
    let more = futures::stream::unfold(shared.events.subscribe(), |mut events| async move {
        let event = events.recv().await.ok()?;
        Some((Ok(event), events))
    });
    let body = Body::from_stream(hi.chain(more));
    ([("content-type", "text/event-stream")], body).into_response()
}
