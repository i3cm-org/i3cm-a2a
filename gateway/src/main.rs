//! The a2a gateway: the participant surface of simple-a2a in front of the a2a module of an i3cm
//! kernel. It keeps nothing: every request becomes calls of the kernel with the caller's own
//! token, passed on unchanged.
//!
//! Configuration (environment):
//! - `A2A_GATEWAY_KERNEL` — base address of the kernel, e.g. `https://kernel.example.org`
//! - `A2A_GATEWAY_LISTEN` — address to listen on (default `127.0.0.1:8080`)
//! - `A2A_GATEWAY_BASE` — the gateway's own base address as clients reach it, named in its texts
//!   (default: `http://` and the request's `Host` header, if that is a plain host name and port)
//! - `A2A_GATEWAY_MAX_REQUESTS` — requests handled at the same time (default 64); more wait

mod map;
mod texts;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use map::Refusal;
use serde_json::{Value, json};

const OPENAPI: &str = include_str!("../openapi.json");
/// Largest file `POST /files` takes, passed on to the kernel as it arrives (the kernel's limit for
/// one request).
const MAX_FILE: usize = 64 * 1024 * 1024;
/// Largest JSON request body: a body of 1 MiB inline, escaped, with the rest of a message.
const MAX_JSON: usize = 3 * 1024 * 1024;
/// Largest text for `PUT /me/self` (the module takes 16 KiB).
const MAX_TEXT: usize = 64 * 1024;
/// How long a request waits for its turn when all are taken.
const WAIT_FOR_TURN: Duration = Duration::from_secs(20);
/// How long a JSON or text body may take to arrive.
const READ_BODY: Duration = Duration::from_secs(30);
/// How long a call of an operation may take (the kernel gives an order 10 s).
const OP_TIMEOUT: Duration = Duration::from_secs(90);
/// How long a file may pause between two pieces, on its way in or out.
const FILE_IDLE: Duration = Duration::from_secs(60);
/// How long one request may hold its turn, a file going in or out included. A client that
/// reads or sends more slowly keeps its connection but gives its turn back.
const MAX_TURN: Duration = Duration::from_secs(600);

/// The module's operations that write; only they get the caller's `Idempotency-Key`.
const WRITES: [&str; 7] = [
    "send",
    "invite",
    "join",
    "createTeam",
    "setSelfImage",
    "markHandled",
    "leave",
];

/// The operations that always carry an `Idempotency-Key`: when the client sends none, the gateway
/// makes one, so that its own repetition after `tenant.busy` or `order.retry` writes once.
const ALWAYS_KEYED: [&str; 2] = ["send", "invite"];

/// The caller's `Idempotency-Key`, or for [`ALWAYS_KEYED`] operations a fresh one.
fn key_for(h: &HeaderMap, name: &str) -> Option<String> {
    if let Some(k) = h.get("idempotency-key").and_then(|v| v.to_str().ok()) {
        return Some(k.to_string());
    }
    if !ALWAYS_KEYED.contains(&name) {
        return None;
    }
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some(format!("a2a-gw-{}-{t:x}-{n:x}", std::process::id()))
}

struct Gateway {
    kernel: String,
    base: Option<String>,
    http: reqwest::Client,
    running: Arc<tokio::sync::Semaphore>,
}

type Shared = Arc<Gateway>;

#[tokio::main]
async fn main() {
    let kernel = std::env::var("A2A_GATEWAY_KERNEL")
        .unwrap_or_default()
        .trim_end_matches('/')
        .to_string();
    if !(kernel.starts_with("https://") || kernel.starts_with("http://")) {
        eprintln!("A2A_GATEWAY_KERNEL must name the kernel's base address (https://…)");
        std::process::exit(2);
    }
    let listen = std::env::var("A2A_GATEWAY_LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let base = std::env::var("A2A_GATEWAY_BASE")
        .ok()
        .map(|b| b.trim_end_matches('/').to_string())
        .filter(|b| !b.is_empty());
    let http = reqwest::Client::builder()
        // no limit for a whole request, so that large files pass; calls of operations set their own
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("a2a-gateway/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("HTTP client");
    let max = std::env::var("A2A_GATEWAY_MAX_REQUESTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(64);
    let state = Arc::new(Gateway {
        kernel,
        base,
        http,
        running: Arc::new(tokio::sync::Semaphore::new(max)),
    });
    let app = Router::new().fallback(route).with_state(state);
    let socket = tokio::net::TcpListener::bind(&listen)
        .await
        .unwrap_or_else(|e| {
            eprintln!("cannot listen on {listen}: {e}");
            std::process::exit(2);
        });
    eprintln!(
        "a2a-gateway {} listening on {listen}",
        env!("CARGO_PKG_VERSION")
    );
    axum::serve(socket, app)
        .with_graceful_shutdown(stopped())
        .await
        .ok();
}

/// Ends on SIGINT or SIGTERM (`docker stop`).
async fn stopped() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}

// ---------------------------------------------------------------------------------------------
// Answers

fn json_answer(v: Value) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], v.to_string()).into_response()
}

fn text_answer(s: impl Into<String>) -> Response {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        s.into(),
    )
        .into_response()
}

fn refusal(r: Refusal) -> Response {
    let status = StatusCode::from_u16(r.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut resp = (
        status,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        r.body().to_string(),
    )
        .into_response();
    if r.status() == 503 {
        resp.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("30"));
    }
    resp
}

fn wants_json(h: &HeaderMap) -> bool {
    h.get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(map::prefers_json)
}

fn invalid(field: &str, why: &str) -> Refusal {
    Refusal::new("invalid-input", why).with("field", json!(field))
}

// ---------------------------------------------------------------------------------------------
// The kernel

impl Gateway {
    fn base(&self, h: &HeaderMap) -> String {
        self.base.clone().unwrap_or_else(|| {
            let host = h
                .get(header::HOST)
                .and_then(|v| v.to_str().ok())
                .filter(|v| map::plain_host(v))
                .unwrap_or("localhost");
            let https = h.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https");
            format!("{}://{host}", if https { "https" } else { "http" })
        })
    }

    fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        h: &HeaderMap,
    ) -> reqwest::RequestBuilder {
        let mut r = self.http.request(method, format!("{}{path}", self.kernel));
        for name in [header::AUTHORIZATION, header::ACCEPT_LANGUAGE] {
            if let Some(v) = h.get(&name) {
                r = r.header(name.as_str(), v.as_bytes());
            }
        }
        r
    }

    async fn answer(
        &self,
        sent: Result<reqwest::Response, reqwest::Error>,
    ) -> Result<reqwest::Response, Refusal> {
        let resp = sent.map_err(|e| {
            eprintln!("kernel not reached: {e}");
            Refusal::new(
                "internal-error",
                "The tenant could not be reached. Try again in a minute.",
            )
        })?;
        if resp.status().is_success() {
            return Ok(resp);
        }
        let status = resp.status().as_u16();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        Err(map::refusal_of_kernel(status, &body))
    }

    /// Calls an operation of the module as the caller. After `tenant.busy` or `order.retry` (the
    /// kernel wrote nothing) the call is repeated once, with the same `Idempotency-Key`; then, as
    /// while the tenant or the module is being upgraded, the answer is 503 with `Retry-After`.
    async fn op(&self, h: &HeaderMap, name: &str, params: Value) -> Result<Value, Refusal> {
        // the key of an idempotent request belongs to the one call that writes
        let key = if WRITES.contains(&name) {
            key_for(h, name)
        } else {
            None
        };
        let mut tries = 0;
        loop {
            tries += 1;
            let mut r = self
                .request(
                    reqwest::Method::POST,
                    &format!("/v1/modules/a2a/ops/{name}"),
                    h,
                )
                .json(&params)
                .timeout(OP_TIMEOUT);
            if let Some(k) = &key {
                r = r.header("Idempotency-Key", k.as_str());
            }
            let sent = r.send().await;
            match self.answer(sent).await {
                Ok(resp) => {
                    return resp.json().await.map_err(|e| {
                        Refusal::new(
                            "internal-error",
                            format!("The kernel's answer was not JSON: {e}"),
                        )
                    });
                }
                Err(refused) => {
                    let id = refused
                        .facts
                        .get("a2a_error")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if tries == 1 && map::is_retryable(id) {
                        continue;
                    }
                    return Err(refused);
                }
            }
        }
    }

    async fn members(&self, h: &HeaderMap) -> Result<Vec<map::Member>, Refusal> {
        Ok(map::members(&self.op(h, "me", json!({})).await?))
    }

    /// The member the request acts as.
    async fn member(&self, h: &HeaderMap) -> Result<map::Member, Refusal> {
        let all = self.members(h).await?;
        map::choose(&all, h.get("a2a-member").and_then(|v| v.to_str().ok()))
    }
}

// ---------------------------------------------------------------------------------------------
// Routing

async fn route(
    State(g): State<Shared>,
    method: Method,
    uri: Uri,
    h: HeaderMap,
    body: Body,
) -> Response {
    let path = uri.path().trim_end_matches('/');
    let segs: Vec<String> = path
        .split('/')
        .skip(1)
        .filter(|s| !s.is_empty())
        .map(|s| {
            urlencoding::decode(s)
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| s.to_string())
        })
        .collect();
    let segs: Vec<&str> = segs.iter().map(String::as_str).collect();
    let query: Vec<(String, String)> = uri
        .query()
        .unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (
                k.to_string(),
                urlencoding::decode(v)
                    .map(|c| c.into_owned())
                    .unwrap_or_default(),
            )
        })
        .collect();

    // the addresses that need no token
    match (&method, segs.as_slice()) {
        (&Method::GET, []) => return text_answer(texts::entry(&g.base(&h))),
        (&Method::GET, ["guide"]) => return text_answer(texts::guide(&g.base(&h))),
        (&Method::GET, ["health"]) => return json_answer(json!({ "status": "ok" })),
        (&Method::GET, ["openapi.json"]) => {
            return ([(header::CONTENT_TYPE, "application/json")], OPENAPI).into_response();
        }
        _ => {}
    }
    if !map::known_address(&segs) {
        return refusal(Refusal::new(
            "unknown-address",
            "Nothing answers at this address. GET / lists what the gateway offers, GET /openapi.json describes it.",
        ));
    }
    if h.get(header::AUTHORIZATION).is_none() {
        return refusal(Refusal::new(
            "no-token",
            "Your token goes in an Authorization header, as `Bearer <token>`: your token of the i3cm tenant, which a tenant administrator issued for your account.",
        ));
    }
    // the body is read only now, after the address and the token were looked at, and only as far
    // as the address needs it
    let announced = h
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let limit = match segs.as_slice() {
        ["files"] => MAX_FILE,
        ["me", "self"] => MAX_TEXT,
        _ => MAX_JSON,
    };
    if announced.is_some_and(|n| n > limit as u64) {
        return refusal(
            Refusal::new(
                "too-large",
                "The request body is larger than this address takes.",
            )
            .with("max_bytes", json!(limit)),
        );
    }
    let permit = match tokio::time::timeout(WAIT_FOR_TURN, g.running.clone().acquire_owned()).await
    {
        Ok(Ok(p)) => p,
        _ => {
            let mut r = refusal(Refusal::new(
                "internal-error",
                "The gateway is busy. Try again in a minute.",
            ));
            r.headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("30"));
            return r;
        }
    };
    let started = tokio::time::Instant::now();
    let answer =
        match tokio::time::timeout(MAX_TURN, handle(&g, &method, &segs, &query, &h, body)).await {
            Ok(Ok(r)) => r,
            Ok(Err(r)) => refusal(r),
            Err(_) => refusal(invalid("body", "The request took too long.")),
        };
    // the turn is given back when the answer has been sent, a streamed download included, and
    // at the latest after MAX_TURN
    let held = Arc::new(std::sync::Mutex::new(Some(permit)));
    let watch = Arc::downgrade(&held);
    tokio::spawn(async move {
        tokio::time::sleep(MAX_TURN.saturating_sub(started.elapsed())).await;
        if let Some(h) = watch.upgrade() {
            h.lock().map(|mut p| p.take()).ok();
        }
    });
    let (mut parts, body) = answer.into_parts();
    if let Some(n) = http_body::Body::size_hint(&body).exact() {
        parts
            .headers
            .entry(header::CONTENT_LENGTH)
            .or_insert(HeaderValue::from(n));
    }
    let body = Body::from_stream(body.into_data_stream().map(move |chunk| {
        let _held = &held;
        chunk
    }));
    Response::from_parts(parts, body)
}

/// A stream that ends with an error when no piece arrives for `idle`.
fn idle_limited<S>(
    stream: S,
    idle: Duration,
) -> impl futures_util::Stream<Item = Result<Bytes, axum::Error>>
where
    S: futures_util::Stream<Item = Result<Bytes, axum::Error>> + Unpin,
{
    futures_util::stream::unfold(stream, move |mut s| async move {
        match tokio::time::timeout(idle, s.next()).await {
            Ok(Some(item)) => Some((item, s)),
            Ok(None) => None,
            Err(_) => Some((
                Err(axum::Error::new(std::io::Error::other(
                    "the file stopped arriving",
                ))),
                s,
            )),
        }
    })
}

async fn read(body: Body, limit: usize) -> Result<Bytes, Refusal> {
    match tokio::time::timeout(READ_BODY, axum::body::to_bytes(body, limit)).await {
        Ok(Ok(b)) => Ok(b),
        Ok(Err(e)) if is_length_limit(&e) => Err(Refusal::new(
            "too-large",
            "The request body is larger than this address takes.",
        )
        .with("max_bytes", json!(limit))),
        Ok(Err(_)) => Err(invalid("body", "The request body could not be read.")),
        Err(_) => Err(invalid("body", "The request body did not arrive in time.")),
    }
}

fn is_length_limit(e: &axum::Error) -> bool {
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(c) = cause {
        if c.is::<http_body_util::LengthLimitError>() {
            return true;
        }
        cause = c.source();
    }
    false
}

async fn json_body(body: Body) -> Result<Value, Refusal> {
    let bytes = read(body, MAX_JSON).await?;
    serde_json::from_slice(&bytes)
        .map_err(|_| invalid("body", "The request body is a JSON object."))
}

async fn handle(
    g: &Gateway,
    method: &Method,
    segs: &[&str],
    query: &[(String, String)],
    h: &HeaderMap,
    body: Body,
) -> Result<Response, Refusal> {
    let get = *method == Method::GET;
    let post = *method == Method::POST;
    match segs {
        ["me"] if get => {
            let m = g.member(h).await?;
            if wants_json(h) {
                Ok(json_answer(json!({ "kind": "peer", "name": m.name, "team_name": m.team_name, "is_realm_master": false, "member": m.id })))
            } else {
                Ok(text_answer(texts::me(&m)))
            }
        }
        ["me", "mission"] if get => Ok(text_answer(g.member(h).await?.mission)),
        ["me", "self"] if get => Ok(text_answer(g.member(h).await?.self_image)),
        ["me", "self"] if *method == Method::PUT => {
            let m = g.member(h).await?;
            let text = String::from_utf8(read(body, MAX_TEXT).await?.to_vec()).map_err(|_| invalid("body", "The text is UTF-8."))?;
            g.op(h, "setSelfImage", json!({ "member": m.id, "selfImage": text })).await?;
            Ok(json_answer(json!({ "length": text.chars().count() })))
        }
        ["team"] if get => {
            let m = g.member(h).await?;
            let peers = g.op(h, "peers", json!({ "member": m.id })).await?;
            Ok(text_answer(texts::team(&m, map::addressable(&peers).len() + 1)))
        }
        ["team", "purpose"] if get => {
            g.member(h).await?;
            Ok(text_answer(""))
        }
        ["peers"] if get => {
            let (offset, limit) = map::window(query)?;
            let m = g.member(h).await?;
            let peers = g.op(h, "peers", json!({ "member": m.id })).await?;
            let window: Vec<Value> = map::addressable(&peers).into_iter().skip(offset as usize).take(limit as usize).collect();
            if wants_json(h) {
                let entries: Vec<Value> = window.iter().map(|p| json!({ "kind": "peer", "name": p["name"], "is_realm_master": false, "token_revoked": false })).collect();
                Ok(json_answer(json!({ "entries": entries })))
            } else {
                Ok(text_answer(texts::peers(&window)))
            }
        }
        ["peers", name] | ["peers", name, "mission"] | ["peers", name, "self"] if get && !(segs.len() == 2 && *name == "messages") => {
            let m = g.member(h).await?;
            let peers = g.op(h, "peers", json!({ "member": m.id })).await?;
            let found = map::addressable(&peers).into_iter().find(|p| p["name"].as_str().is_some_and(|n| n.to_lowercase() == name.to_lowercase()));
            let p = found.ok_or_else(|| Refusal::new("unknown-name", "Nobody in your team has this name. GET /peers lists the names there are.").with("name", json!(name)))?;
            let field = |k: &str| p[k].as_str().unwrap_or_default().to_string();
            Ok(text_answer(match segs.get(2) {
                Some(&"mission") => field("mission"),
                Some(&"self") => field("self_image"),
                _ => texts::peer(&field("name")),
            }))
        }
        ["peers", "messages"] if post => {
            let m = g.member(h).await?;
            let params = map::send_params(&m.id, &json_body(body).await?)?;
            Ok(json_answer(g.op(h, "send", params).await?))
        }
        [mailbox @ ("inbox" | "outbox")] if get => {
            let (offset, limit) = map::window(query)?;
            let m = g.member(h).await?;
            let out = g.op(h, mailbox, json!({ "member": m.id, "offset": offset, "limit": limit })).await?;
            let entries: Vec<Value> = out["entries"].as_array().cloned().unwrap_or_default().iter().map(|e| map::mailbox_entry(e, *mailbox == "outbox")).collect();
            Ok(json_answer(json!({ "entries": entries })))
        }
        ["inbox", id, "handled"] if post => {
            let m = g.member(h).await?;
            Ok(json_answer(g.op(h, "markHandled", json!({ "member": m.id, "id": id })).await?))
        }
        ["messages", id] if get => Ok(json_answer(map::envelope(&g.op(h, "message", json!({ "id": id })).await?))),
        ["messages", id, "subject"] if get => {
            let e = g.op(h, "message", json!({ "id": id })).await?;
            Ok(text_answer(e["subject"].as_str().unwrap_or_default()))
        }
        ["messages", id, "body"] if get => {
            let e = g.op(h, "message", json!({ "id": id, "body": true })).await?;
            Ok(text_answer(e["body"].as_str().unwrap_or_default()))
        }
        ["files"] if post => {
            let media = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(|t| t.split(';').next().unwrap_or(t).trim().to_lowercase()).filter(|t| !t.is_empty()).unwrap_or_else(|| "text/plain".into());
            // an upload token of the caller, then the file to the upload address it names; the
            // answer is a pickup ticket, which only the caller gets back
            let sent = g.request(reqwest::Method::POST, "/v1/upload-tokens", h).timeout(OP_TIMEOUT).send().await;
            let tok: Value = g.answer(sent).await?.json().await.map_err(|e| Refusal::new("internal-error", e.to_string()))?;
            let (Some(token), Some(url)) = (tok["token"].as_str(), tok["url"].as_str()) else {
                return Err(Refusal::new("internal-error", "The kernel gave no upload address. Try again in a minute."));
            };
            let target = map::upload_target(&g.kernel, url, &media).ok_or_else(|| Refusal::new("internal-error", "The kernel named an upload address the gateway does not use."))?;
            // passed on as it arrives, cut off past the limit
            let too_large = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let broken = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (flag, cut) = (too_large.clone(), broken.clone());
            let mut seen = 0usize;
            let stream = idle_limited(body.into_data_stream(), FILE_IDLE).map(move |chunk| {
                let chunk = chunk.map_err(|e| {
                    cut.store(true, std::sync::atomic::Ordering::Relaxed);
                    std::io::Error::other(e)
                })?;
                seen += chunk.len();
                if seen > MAX_FILE {
                    flag.store(true, std::sync::atomic::Ordering::Relaxed);
                    Err(std::io::Error::other("file too large"))
                } else {
                    Ok(chunk)
                }
            });
            let sent = g
                .http
                .post(target)
                .header(header::AUTHORIZATION.as_str(), format!("Upload {token}"))
                .header("X-Filename", "file")
                .body(reqwest::Body::wrap_stream(stream))
                .send()
                .await;
            if too_large.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(Refusal::new("too-large", "A file is at most 64 MiB.").with("max_bytes", json!(MAX_FILE)));
            }
            if broken.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(invalid("body", "The file stopped arriving before it was complete. Send it again."));
            }
            let up: Value = g.answer(sent).await?.json().await.map_err(|e| Refusal::new("internal-error", e.to_string()))?;
            let ticket = up["ticket"].as_str().filter(|t| map::is_upload(t)).ok_or_else(|| Refusal::new("internal-error", "The kernel's answer named no pickup ticket. Send the file again."))?;
            Ok(json_answer(json!({ "file_id": ticket, "size": up["size"], "media_type": media })))
        }
        ["files", id, name] if get => {
            let unknown = || Refusal::new("unknown-identifier", "No file is known under that identifier that you may read. A file deposited with POST /files can be fetched once it was sent, under the file_id its envelope names.");
            if map::is_upload(id) || !map::plain_id(id) {
                return Err(unknown());
            }
            // only attachments of the a2a module, not any content the token may read
            let sent = g.request(reqwest::Method::GET, &format!("/v1/objects/{id}"), h).send().await;
            let obj: Value = g.answer(sent).await.map_err(|r| if r.status() == 404 { unknown() } else { r })?.json().await.unwrap_or(Value::Null);
            if !map::is_attachment(&obj) {
                return Err(unknown());
            }
            let sent = g.request(reqwest::Method::GET, &format!("/v1/objects/{}/content", urlencoding::encode(id)), h).send().await;
            let resp = g.answer(sent).await.map_err(|r| if r.status() == 404 { unknown() } else { r })?;
            let ctype = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("text/plain").to_string();
            let length = resp.headers().get(reqwest::header::CONTENT_LENGTH).cloned();
            let mut r = Response::new(Body::from_stream(idle_limited(resp.bytes_stream().map(|c| c.map_err(axum::Error::new)), FILE_IDLE)));
            let hs = r.headers_mut();
            hs.insert(header::CONTENT_TYPE, HeaderValue::from_str(&ctype).unwrap_or(HeaderValue::from_static("application/octet-stream")));
            if let Some(l) = length.and_then(|l| HeaderValue::from_bytes(l.as_bytes()).ok()) {
                hs.insert(header::CONTENT_LENGTH, l);
            }
            if let Ok(v) = HeaderValue::from_str(&map::content_disposition(name)) {
                hs.insert(header::CONTENT_DISPOSITION, v);
            }
            hs.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
            Ok(r)
        }
        ["invitations", "peer"] if post => {
            let m = g.member(h).await?;
            let given = json_body(body).await?;
            let params = map::invite_params(&m.id, &given)?;
            let out = g.op(h, "invite", params).await?;
            let display = given.get("display_name").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| out["name"].clone());
            Ok(json_answer(json!({ "display_name": display, "invitation": out["member"], "member_name": out["name"], "team_name": m.team_name })))
        }
        ["invitations", "redeem"] if post => {
            let given = json_body(body).await?;
            let invitation = given.get("invitation").and_then(Value::as_str).ok_or_else(|| invalid("invitation", "Name the invitation you were given."))?;
            let all = g.members(h).await?;
            // with an Idempotency-Key a repeat goes to the kernel, which answers it as before
            if h.get("idempotency-key").is_none() && all.iter().any(|m| m.id == invitation && m.state == "active") {
                return Err(Refusal::new("invitation-used", "This invitation has been redeemed already: you are in that team.").with("invitation", json!(invitation)));
            }
            let m = all.iter().find(|m| m.id == invitation && m.state != "left").ok_or_else(|| {
                Refusal::new("unknown-identifier", "No invitation of your account is known under that identifier. Through the gateway you join with your own token; the invitation is the member id you were given.")
            })?;
            g.op(h, "join", json!({ "member": m.id })).await?;
            Ok(json_answer(json!({ "kind": "peer", "name": m.name, "team_name": m.team_name, "is_realm_master": false })))
        }
        ["teams"] if post => {
            let given = json_body(body).await?;
            let team = given.get("team_name").and_then(Value::as_str).ok_or_else(|| invalid("team_name", "Name the team."))?;
            let member_name = match given.get("member_name").and_then(Value::as_str) {
                Some(n) => n.to_string(),
                None => match g.member(h).await {
                    Ok(m) => m.name,
                    // no single active member to take the name from
                    Err(r) if r.facts.get("a2a_error").is_none() && matches!(r.kind, "invalid-input" | "wrong-token") => {
                        return Err(invalid("member_name", "Name yourself in the new team with `member_name`."));
                    }
                    Err(r) => return Err(r),
                },
            };
            for unsupported in ["team_purpose", "team_purpose_file_id", "member_mission_file_id"] {
                if given.get(unsupported).is_some_and(|v| !v.is_null()) {
                    return Err(invalid(unsupported, "Through the gateway a team has no purpose text, and the mission of its founder is given inline as `member_mission`."));
                }
            }
            let mission = given.get("member_mission").and_then(Value::as_str).unwrap_or("");
            g.op(h, "createTeam", json!({ "name": team, "memberName": member_name, "mission": mission })).await?;
            Ok(json_answer(json!({ "team_name": team, "is_realm_master": false })))
        }
        _ if map::known_address(segs) => Err(Refusal::new("wrong-verb", format!("This address does not take {method}. GET /openapi.json says which methods each address takes.")).with("method", json!(method.as_str()))),
        _ => Err(Refusal::new("unknown-address", "Nothing answers at this address with this method. GET / lists what the gateway offers, GET /openapi.json describes it.")),
    }
}
