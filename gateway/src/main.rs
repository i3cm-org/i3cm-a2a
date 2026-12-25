//! The a2a gateway: the participant surface of simple-a2a in front of the a2a module of an i3cm
//! kernel. It keeps nothing but a count of the last minute's attempts to redeem a code: every
//! request becomes calls of the kernel with the caller's own token, passed on unchanged.
//!
//! Configuration (environment):
//! - `A2A_GATEWAY_KERNEL` — base address of the kernel, e.g. `https://kernel.example.org`
//! - `A2A_GATEWAY_LISTEN` — address to listen on (default `127.0.0.1:8080`)
//! - `A2A_GATEWAY_BASE` — the gateway's own base address as clients reach it, named in its texts
//!   (default: `http://` and the request's `Host` header, if that is a plain host name and port)
//! - `A2A_GATEWAY_MAX_REQUESTS` — requests handled at the same time (default 64); more wait
//! - `A2A_GATEWAY_TRUSTED_PROXY` — addresses or CIDR ranges of the proxies in front, whose
//!   `X-Forwarded-For` names the client (default: none, the peer of the connection counts); only
//!   the proxies themselves, never a network with clients in it

mod map;
mod source;
mod texts;

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::connect_info::IntoMakeServiceWithConnectInfo;
use axum::extract::{ConnectInfo, State};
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
/// Largest body of `POST /invitations/redeem` without a token: a code and nothing else.
const MAX_CODE: usize = 8 * 1024;
/// How every code and invitation of the kernel begins. Other secrets the kernel redeems at the same
/// address, such as the claim of a new tenant, begin otherwise.
const CODE_PREFIX: &str = "inv_";
/// Requests of one agent asked for at a time when one of them is looked for (the module's limit).
const REQUEST_WINDOW: u64 = 100;
/// Windows looked through at most, that is the newest 10,000 requests: a request with an unknown id
/// costs the kernel no more than this.
const REQUEST_WINDOWS: u64 = 100;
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
const WRITES: [&str; 11] = [
    "send",
    "sendCard",
    "withdrawCard",
    "invite",
    "join",
    "createTeam",
    "setSelfImage",
    "markHandled",
    "leave",
    "requestRights",
    "withdraw",
];

/// The operations that always carry an `Idempotency-Key`: when the client sends none, the gateway
/// makes one, so that its own repetition after `tenant.busy`, `order.retry` or `a2a.changed` writes
/// once.
const ALWAYS_KEYED: [&str; 4] = ["send", "sendCard", "withdrawCard", "invite"];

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
    proxies: source::Proxies,
    attempts: source::Attempts,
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
    let proxies = std::env::var("A2A_GATEWAY_TRUSTED_PROXY").unwrap_or_default();
    let proxies = source::Proxies::parse(&proxies).unwrap_or_else(|e| {
        eprintln!("A2A_GATEWAY_TRUSTED_PROXY: {e}");
        std::process::exit(2);
    });
    let max = std::env::var("A2A_GATEWAY_MAX_REQUESTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(64);
    let state = Arc::new(Gateway {
        kernel,
        base,
        http: client(),
        running: Arc::new(tokio::sync::Semaphore::new(max)),
        proxies,
        attempts: source::Attempts::default(),
    });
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
    axum::serve(socket, app(state))
        .with_graceful_shutdown(stopped())
        .await
        .ok();
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        // no limit for a whole request, so that large files pass; calls of operations set their own
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("a2a-gateway/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("HTTP client")
}

fn app(state: Shared) -> IntoMakeServiceWithConnectInfo<Router, SocketAddr> {
    Router::new()
        .fallback(route)
        .with_state(state)
        .into_make_service_with_connect_info()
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
    let after = match r.status() {
        503 => Some("30"),
        429 => Some("60"),
        _ => None,
    };
    if let Some(seconds) = after {
        resp.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static(seconds));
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

    /// Calls an operation of the module as the caller. After `tenant.busy`, `order.retry` or
    /// `a2a.changed` (nothing was written) the call is repeated once, with the same
    /// `Idempotency-Key`; then, as while the tenant or the module is being upgraded, the answer is 503
    /// with `Retry-After`.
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
                    if tries == 1 && retryable(&refused) {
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
        Ok(self.acting(h).await?.1)
    }

    /// What `a2a:me` answers, and the member the request acts as.
    async fn acting(&self, h: &HeaderMap) -> Result<(Value, map::Member), Refusal> {
        let me = self.op(h, "me", json!({})).await?;
        let named = h.get("a2a-member").and_then(|v| v.to_str().ok());
        let member = map::choose(&map::members(&me), named)?;
        Ok((me, member))
    }

    /// The id of the agent the caller's account is. Accounts that are none ask for no rights here:
    /// what a person sees of the requests of their agents belongs to the pages of the module.
    async fn agent(&self, h: &HeaderMap) -> Result<String, Refusal> {
        let me = self.op(h, "me", json!({})).await?;
        map::agent_of(&me)
            .map(|(agent, _)| agent.to_string())
            .ok_or_else(|| {
                Refusal::new(
                    "wrong-token",
                    "Only an agent that a sponsor added to a team has requests for rights here.",
                )
            })
    }

    /// One request of the caller's agent, looked for window by window: the module lists requests
    /// and has no question for a single one. It lists the newest first and fills every window, so one
    /// that is not full is the last, and requests made meanwhile push none past the search.
    async fn rights_request(&self, h: &HeaderMap, id: &str) -> Result<Value, Refusal> {
        let agent = self.agent(h).await?;
        for window in 0..REQUEST_WINDOWS {
            let params = json!({ "agent": agent, "offset": window * REQUEST_WINDOW, "limit": REQUEST_WINDOW });
            let listed = self.op(h, "requests", params).await?;
            let entries = map::entries(&listed);
            if let Some(found) = entries.iter().find(|e| e["request"] == id) {
                return Ok(found.clone());
            }
            if (entries.len() as u64) < REQUEST_WINDOW {
                break;
            }
        }
        Err(Refusal::new(
            "unknown-identifier",
            "No request of yours is known under that identifier. GET /me/requests lists them.",
        ))
    }

    /// Redeems an agent's code for its token and lets the agent join its team. Once the kernel
    /// gave the token, the code is used up: whatever fails after that, the token is answered.
    async fn redeem(&self, h: &HeaderMap, from: IpAddr, code: &str) -> Result<Response, Refusal> {
        let mut tries = 0;
        let given: Value = loop {
            tries += 1;
            let sent = self
                .request(reqwest::Method::POST, "/v1/invitations/redeem", h)
                .header("X-I3cm-Request", "1")
                .header("X-Real-IP", from.to_string())
                .json(&json!({ "secret": code }))
                .timeout(OP_TIMEOUT)
                .send()
                .await;
            match self.answer(sent).await {
                Ok(resp) => break resp.json().await.unwrap_or(Value::Null),
                Err(refused) if tries == 1 && retryable(&refused) => continue,
                Err(refused) => return Err(map::refusal_of_redeeming(refused)),
            }
        };
        let Some(token) = given["token"].as_str() else {
            if given["device"].is_null() {
                // the answer broke off or is not the kernel's
                return Err(map::refusal_of_redeeming(Refusal::new(
                    "internal-error",
                    "",
                )));
            }
            // a person's invitation: the kernel signed a browser in and answered with a cookie,
            // which goes no further than here
            return Err(Refusal::new(
                "unknown-identifier",
                "This was no agent's code. An invitation for a person is redeemed in the browser, by opening its link; it is used up now, so ask for a new one.",
            ));
        };
        let (member, joined, hint) = self.enter(h, token).await;
        let answer = map::redeemed(token, &given["expires"], member.as_ref(), joined, hint);
        let mut resp = json_answer(answer);
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        Ok(resp)
    }

    /// Joins, with the token just redeemed, as the member the agent was added as: that member,
    /// whether it is active now, and what is left to do if not.
    async fn enter(
        &self,
        h: &HeaderMap,
        token: &str,
    ) -> (Option<map::Member>, bool, Option<String>) {
        let mut own = HeaderMap::new();
        if let Some(v) = h.get(header::ACCEPT_LANGUAGE) {
            own.insert(header::ACCEPT_LANGUAGE, v.clone());
        }
        if let Ok(mut v) = HeaderValue::from_str(&format!("Bearer {token}")) {
            v.set_sensitive(true);
            own.insert(header::AUTHORIZATION, v);
        }
        let unknown = "Keep the token: the code is used up. Your team could not be looked up now; ask GET /me with the token, which names your invitation if you have not joined yet.";
        let Ok(me) = self.op(&own, "me", json!({})).await else {
            return (None, false, Some(unknown.into()));
        };
        let Some((_, id)) = map::agent_of(&me) else {
            return (None, false, Some("The account of this token was not added to a team as an agent; there is nothing to join. What the token may do is what its person assigned to it.".into()));
        };
        let Some(m) = map::members(&me).into_iter().find(|m| m.id == id) else {
            return (None, false, Some(unknown.into()));
        };
        if m.state == "active" {
            return (Some(m), true, None);
        }
        match self.op(&own, "join", json!({ "member": m.id })).await {
            Ok(_) => (Some(m), true, None),
            Err(_) => {
                let hint = format!(
                    "Keep the token: the code is used up. You have not joined the team yet; do it with POST /invitations/redeem, this token in the Authorization header and the body {{\"invitation\": \"{}\"}}.",
                    m.id
                );
                (Some(m), false, Some(hint))
            }
        }
    }
}

/// Whether the kernel wrote nothing and the same call may be repeated.
fn retryable(refused: &Refusal) -> bool {
    let id = refused.facts.get("a2a_error").and_then(Value::as_str);
    id.is_some_and(map::is_retryable)
}

// ---------------------------------------------------------------------------------------------
// Routing

async fn route(
    State(g): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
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
        if method == Method::POST && segs == ["invitations", "redeem"] {
            return redeem_code(&g, peer.ip(), &h, body).await;
        }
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
    in_turn(&g, handle(&g, &method, &segs, &query, &h, body)).await
}

/// `POST /invitations/redeem` without a token: a code is exchanged for one.
async fn redeem_code(g: &Gateway, peer: IpAddr, h: &HeaderMap, body: Body) -> Response {
    // read before a turn is taken, so that bodies that trickle in without a token keep nobody
    // else waiting
    let given: Value = match read(body, MAX_CODE).await {
        Ok(b) => serde_json::from_slice(&b).unwrap_or(Value::Null),
        Err(r) => return refusal(r),
    };
    let code = given.get("code").and_then(Value::as_str).map(str::trim);
    let Some(code) = code.filter(|c| !c.is_empty()) else {
        return refusal(Refusal::new(
            "no-token",
            "Without an Authorization header this address takes the code your sponsor gave you, as `{\"code\": \"<code>\"}`. To redeem an `invitation`, send the token of your account in an Authorization header, as `Bearer <token>`.",
        ));
    };
    if !code.starts_with(CODE_PREFIX) {
        // not passed on: the kernel would redeem, and so use up, a secret of another kind
        return refusal(Refusal::new(
            "unknown-identifier",
            "This is no code: a code begins with `inv_`. Check that you copied all of it. It was not used.",
        ));
    }
    // a byte that is no text spoils its own entry only, not the line
    let forwarded: Vec<_> = h
        .get_all("x-forwarded-for")
        .iter()
        .map(|v| String::from_utf8_lossy(v.as_bytes()))
        .collect();
    let forwarded: Vec<&str> = forwarded.iter().map(|v| v.as_ref()).collect();
    let from = source::address(peer, &forwarded, &g.proxies);
    if !g.attempts.allow(from, std::time::Instant::now()) {
        return refusal(Refusal::new(
            "rate-limited",
            "Too many attempts to redeem a code: at most 5 in a minute from one address. Wait a minute, then try again; the code was not used.",
        ));
    }
    in_turn(g, g.redeem(h, from, code)).await
}

/// Handles a request when it is its turn, and keeps the turn until the answer has been sent.
async fn in_turn(g: &Gateway, work: impl Future<Output = Result<Response, Refusal>>) -> Response {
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
    let answer = match tokio::time::timeout(MAX_TURN, work).await {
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
            let (me, m) = g.acting(h).await?;
            // an agent the module made is told who its sponsor is
            let sponsor = match map::agent_of(&me) {
                Some((agent, member)) if member == m.id => Some(map::own_sponsor(&g.op(h, "agents", json!({})).await?, agent)),
                _ => None,
            };
            if wants_json(h) {
                let mut a = json!({ "kind": "peer", "name": m.name, "team_name": m.team_name, "is_realm_master": false, "member": m.id });
                if let Some(s) = sponsor {
                    a["sponsor_name"] = s;
                }
                Ok(json_answer(a))
            } else {
                Ok(text_answer(texts::me(&m, sponsor.as_ref())))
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
        ["me", "requests"] if get => {
            let agent = g.agent(h).await?;
            let listed = g.op(h, "requests", map::requests_params(&agent, query)?).await?;
            Ok(json_answer(json!({ "entries": map::entries(&listed) })))
        }
        ["me", "requests"] if post => {
            let params = map::request_params(&json_body(body).await?)?;
            Ok(json_answer(g.op(h, "requestRights", params).await?))
        }
        ["requests", id] if get => Ok(json_answer(g.rights_request(h, id).await?)),
        ["requests", id] if *method == Method::DELETE => Ok(json_answer(g.op(h, "withdraw", json!({ "request": id })).await?)),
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
                let entries: Vec<Value> = window.iter().map(map::peer_entry).collect();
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
                _ => texts::peer(&p),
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
            Ok(text_answer(map::preface(&e)))
        }
        ["cards"] if post => {
            let m = g.member(h).await?;
            let params = map::card_params(&m.id, &json_body(body).await?)?;
            Ok(json_answer(g.op(h, "sendCard", params).await?))
        }
        ["cards"] if get => {
            let m = g.member(h).await?;
            Ok(json_answer(g.op(h, "cards", map::cards_params(&m.id, query)?).await?))
        }
        ["cards", id] if get => Ok(json_answer(g.op(h, "card", json!({ "id": id })).await?)),
        ["cards", id, "withdrawn"] if post => {
            let params = map::withdraw_params(id, &read(body, MAX_JSON).await?)?;
            Ok(json_answer(g.op(h, "withdrawCard", params).await?))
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
            let invitation = given.get("invitation").and_then(Value::as_str).ok_or_else(|| {
                if given.get("code").is_some() {
                    invalid("code", "A code is redeemed without an Authorization header: it gives you your token. With a token, name the `invitation` you were given.")
                } else {
                    invalid("invitation", "Name the invitation you were given.")
                }
            })?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const CODE: &str = "inv_thecode";
    const TOKEN: &str = "tok_fresh";

    /// What a call of the kernel looked like: path, headers, body.
    type Call = (String, HeaderMap, Value);
    type Answers = dyn Fn(&str, &Value) -> (u16, Value) + Send + Sync;

    /// A kernel that answers as the test says, and remembers what it was asked.
    #[derive(Clone)]
    struct Kernel {
        calls: Arc<Mutex<Vec<Call>>>,
        answers: Arc<Answers>,
    }

    impl Kernel {
        fn paths(&self) -> Vec<String> {
            let calls = self.calls.lock().unwrap();
            calls
                .iter()
                .map(|c| c.0.trim_start_matches("/v1/modules/a2a/ops/").to_string())
                .collect()
        }
    }

    async fn kernel_answers(
        State(k): State<Kernel>,
        uri: Uri,
        h: HeaderMap,
        body: Bytes,
    ) -> Response {
        let path = uri.path().to_string();
        let given = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let (status, answer) = (k.answers)(&path, &given);
        k.calls.lock().unwrap().push((path, h, given));
        let mut r = (StatusCode::from_u16(status).unwrap(), answer.to_string()).into_response();
        if answer.get("device").is_some() {
            r.headers_mut().insert(
                header::SET_COOKIE,
                HeaderValue::from_static("i3cm_device=signed-in; HttpOnly"),
            );
        }
        r
    }

    /// A gateway in front of a kernel with these answers; it trusts this machine as a proxy.
    async fn start(
        answers: impl Fn(&str, &Value) -> (u16, Value) + Send + Sync + 'static,
    ) -> (String, Kernel) {
        let kernel = Kernel {
            calls: Arc::default(),
            answers: Arc::new(answers),
        };
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let kernel_at = format!("http://{}", socket.local_addr().unwrap());
        let served = Router::new()
            .fallback(kernel_answers)
            .with_state(kernel.clone());
        tokio::spawn(async move { axum::serve(socket, served).await });
        let state = Arc::new(Gateway {
            kernel: kernel_at,
            base: None,
            http: client(),
            running: Arc::new(tokio::sync::Semaphore::new(4)),
            proxies: source::Proxies::parse("127.0.0.1").unwrap(),
            attempts: source::Attempts::default(),
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", socket.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(socket, app(state)).await });
        (at, kernel)
    }

    async fn call(
        method: Method,
        url: String,
        headers: &[(&str, &str)],
        body: Value,
    ) -> (u16, HeaderMap, Value) {
        let mut r = client().request(method, url);
        for (k, v) in headers {
            r = r.header(*k, *v);
        }
        if !body.is_null() {
            r = r.json(&body);
        }
        let r = r.send().await.unwrap();
        let (status, h) = (r.status().as_u16(), r.headers().clone());
        let text = r.text().await.unwrap();
        (
            status,
            h,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn redeem_at(at: &str, from: &str, code: &str) -> (u16, HeaderMap, Value) {
        call(
            Method::POST,
            format!("{at}/invitations/redeem"),
            &[("x-forwarded-for", from)],
            json!({ "code": code }),
        )
        .await
    }

    fn refused(status: u16, id: &str) -> (u16, Value) {
        (
            status,
            json!({ "error_id": id, "description": "d", "hint": "h" }),
        )
    }

    fn token() -> (u16, Value) {
        (
            200,
            json!({ "account": "acc", "token": TOKEN, "expires": "2030-01-01T00:00:00Z" }),
        )
    }

    /// `a2a:me` of the agent, its member in this state, invited to a second team as well.
    fn me_as(state: &str) -> (u16, Value) {
        let member = |id: &str, team: &str, state: &str| json!({ "member": id, "name": "Bot", "team_name": team, "state": state, "mission": "", "self_image": "" });
        (
            200,
            json!({ "account": "acc", "agent": { "agent": "a1", "member": "m1" }, "members": [member("m2", "Other", "invited"), member("m1", "Crew", state)] }),
        )
    }

    #[tokio::test]
    async fn a_code_gives_a_token_and_a_place_in_the_team() {
        let (at, kernel) = start(|path, _| match path {
            "/v1/invitations/redeem" => token(),
            "/v1/modules/a2a/ops/me" => me_as("invited"),
            _ => (200, json!({})),
        })
        .await;
        let (s, h, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!(s, 200, "{a}");
        assert_eq!(
            a,
            json!({ "token": TOKEN, "expires": "2030-01-01T00:00:00Z", "member": "m1", "team": "Crew", "joined": true,
                "kind": "peer", "name": "Bot", "team_name": "Crew", "is_realm_master": false })
        );
        assert_eq!(h["cache-control"], "no-store");
        assert_eq!(kernel.paths(), ["/v1/invitations/redeem", "me", "join"]);
        let calls = kernel.calls.lock().unwrap();
        let (_, h, body) = &calls[0];
        assert_eq!(body, &json!({ "secret": CODE }));
        assert_eq!(h["x-i3cm-request"], "1");
        assert_eq!(h["x-real-ip"], "203.0.113.9");
        assert!(h.get("authorization").is_none());
        for (_, h, _) in &calls[1..] {
            assert_eq!(h["authorization"], format!("Bearer {TOKEN}"));
        }
        // only the member the agent was added as, not the other invitation
        assert_eq!(calls[2].2, json!({ "member": "m1" }));
    }

    #[tokio::test]
    async fn the_token_survives_what_fails_after_the_code() {
        // joining fails twice
        let (at, kernel) = start(|path, _| match path {
            "/v1/invitations/redeem" => token(),
            "/v1/modules/a2a/ops/me" => me_as("invited"),
            _ => refused(409, "tenant.busy"),
        })
        .await;
        let (s, _, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!(
            (s, &a["token"], &a["joined"]),
            (200, &json!(TOKEN), &json!(false))
        );
        assert_eq!((&a["member"], &a["team"]), (&json!("m1"), &json!("Crew")));
        assert!(
            a["hint"]
                .as_str()
                .unwrap()
                .contains("{\"invitation\": \"m1\"}")
        );
        assert_eq!(
            kernel.paths(),
            ["/v1/invitations/redeem", "me", "join", "join"]
        );
        // not even `me` answers
        let (at, _) = start(|path, _| match path {
            "/v1/invitations/redeem" => token(),
            _ => refused(409, "module.upgrade_pending"),
        })
        .await;
        let (s, _, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!(
            (s, &a["token"], &a["joined"]),
            (200, &json!(TOKEN), &json!(false))
        );
        assert!(a["member"].is_null() && a["hint"].is_string());
    }

    #[tokio::test]
    async fn accounts_that_have_nothing_to_join() {
        // a new code of an agent that is in its team already
        let (at, kernel) = start(|path, _| match path {
            "/v1/invitations/redeem" => token(),
            _ => me_as("active"),
        })
        .await;
        let (s, _, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!(
            (s, &a["joined"], &a["member"]),
            (200, &json!(true), &json!("m1"))
        );
        assert_eq!(kernel.paths(), ["/v1/invitations/redeem", "me"]);
        // an agent of the kernel's own dialog
        let (at, kernel) = start(|path, _| match path {
            "/v1/invitations/redeem" => token(),
            _ => (200, json!({ "account": "acc", "members": [] })),
        })
        .await;
        let (s, _, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!(
            (s, &a["token"], &a["joined"]),
            (200, &json!(TOKEN), &json!(false))
        );
        assert!(a["member"].is_null() && a["team"].is_null());
        assert_eq!(kernel.paths(), ["/v1/invitations/redeem", "me"]);
    }

    #[tokio::test]
    async fn a_persons_invitation_gives_no_token_and_no_cookie() {
        let (at, kernel) = start(|_, _| {
            (
                200,
                json!({ "account": "acc", "device": "dev", "expiresAt": "t" }),
            )
        })
        .await;
        let (s, h, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!((s, &a["type"]), (404, &json!("unknown-identifier")));
        assert!(a["message"].as_str().unwrap().contains("browser"));
        assert!(h.get("set-cookie").is_none() && a.get("token").is_none());
        assert_eq!(kernel.paths(), ["/v1/invitations/redeem"]);
        // an answer that is neither says nothing about the code
        let (at, _) = start(|_, _| (200, Value::Null)).await;
        let (s, _, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!((s, &a["type"]), (500, &json!("internal-error")));
    }

    #[tokio::test]
    async fn a_refused_code_is_not_named() {
        // a kernel that repeats what it was given
        let (at, kernel) = start(|_, given| {
            let text = given.to_string();
            (401, json!({ "error_id": "invitation.used", "description": text, "hint": text, "params": given }))
        })
        .await;
        let (s, _, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!((s, &a["type"]), (409, &json!("invitation-used")));
        assert!(!a.to_string().contains(CODE));
        assert_eq!(kernel.paths().len(), 1);
        // busy: once more, then 503
        let (at, kernel) = start(|_, _| refused(409, "tenant.busy")).await;
        let (s, h, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!((s, &a["type"]), (503, &json!("unavailable")));
        assert_eq!(h["retry-after"], "30");
        assert_eq!(kernel.paths().len(), 2);
    }

    #[tokio::test]
    async fn attempts_are_limited_per_source() {
        let (at, kernel) = start(|_, _| refused(401, "invitation.unknown")).await;
        for _ in 0..5 {
            assert_eq!(redeem_at(&at, "203.0.113.9", CODE).await.0, 404);
        }
        let (s, h, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!((s, &a["type"]), (429, &json!("rate-limited")));
        assert_eq!(h["retry-after"], "60");
        assert!(a.get("a2a_error").is_none());
        assert_eq!(kernel.paths().len(), 5);
        assert_eq!(redeem_at(&at, "203.0.113.8", CODE).await.0, 404);
        // the kernel's own limit has the same type
        let (at, _) = start(|_, _| refused(429, "invitation.rate_limited")).await;
        let (s, _, a) = redeem_at(&at, "203.0.113.9", CODE).await;
        assert_eq!((s, &a["type"]), (429, &json!("rate-limited")));
        assert_eq!(a["a2a_error"], "invitation.rate_limited");
    }

    #[tokio::test]
    async fn secrets_that_are_no_codes_stay_here() {
        let (at, kernel) = start(|_, _| token()).await;
        for secret in ["claim-of-a-new-tenant", "INV_thecode", "xinv_thecode"] {
            let (s, _, a) = redeem_at(&at, "203.0.113.9", secret).await;
            assert_eq!((s, &a["type"]), (404, &json!("unknown-identifier")));
            assert!(!a.to_string().contains(secret));
        }
        assert!(kernel.paths().is_empty());
    }

    #[tokio::test]
    async fn the_kernel_gets_the_full_address() {
        let (at, kernel) = start(|_, _| refused(401, "invitation.unknown")).await;
        redeem_at(&at, "2001:db8:0:1::9", CODE).await;
        // a client's bytes that are no text do not hide what the proxy added
        let line = HeaderValue::from_bytes(b"\xff\xfe, 203.0.113.9").unwrap();
        client()
            .post(format!("{at}/invitations/redeem"))
            .header("x-forwarded-for", line)
            .json(&json!({ "code": CODE }))
            .send()
            .await
            .unwrap();
        let calls = kernel.calls.lock().unwrap();
        let sources: Vec<_> = calls.iter().map(|c| c.1["x-real-ip"].clone()).collect();
        assert_eq!(sources, ["2001:db8:0:1::9", "203.0.113.9"]);
    }

    #[tokio::test]
    async fn a_request_is_found_however_many_there_are() {
        const ALL: u64 = 5_050;
        let (at, _) = start(|path, given| match path.rsplit('/').next().unwrap() {
            "me" => me_as("active"),
            _ => {
                let from = given["offset"].as_u64().unwrap();
                let to = ALL.min(from + given["limit"].as_u64().unwrap());
                let entries: Vec<_> = (from..to)
                    .map(|i| json!({ "request": format!("r{i}") }))
                    .collect();
                (200, json!({ "entries": entries }))
            }
        })
        .await;
        for (id, status) in [("r5049", 200), ("r5050", 404)] {
            let url = format!("{at}/requests/{id}");
            let (s, _, a) = call(
                Method::GET,
                url,
                &[("authorization", "Bearer t")],
                Value::Null,
            )
            .await;
            assert_eq!(s, status, "{a}");
        }
    }

    /// How often the gateway asks for requests until it gives up on an id none of `all` has.
    async fn windows_until_unknown(all: u64) -> usize {
        let (at, kernel) = start(move |path, given| match path.rsplit('/').next().unwrap() {
            "me" => me_as("active"),
            _ => {
                let from = given["offset"].as_u64().unwrap();
                let to = all.min(from + given["limit"].as_u64().unwrap());
                let entries: Vec<_> = (from..to).map(|i| json!({ "request": i })).collect();
                (200, json!({ "entries": entries }))
            }
        })
        .await;
        let url = format!("{at}/requests/none");
        let auth = [("authorization", "Bearer t")];
        let (s, _, a) = call(Method::GET, url, &auth, Value::Null).await;
        assert_eq!((s, &a["type"]), (404, &json!("unknown-identifier")));
        kernel.paths().iter().filter(|p| *p == "requests").count()
    }

    #[tokio::test]
    async fn the_search_for_a_request_ends() {
        for (all, windows) in [(0, 1), (1, 1), (99, 1), (100, 2), (199, 2), (250, 3)] {
            assert_eq!(windows_until_unknown(all).await, windows, "{all}");
        }
        assert_eq!(
            windows_until_unknown(u64::MAX).await,
            REQUEST_WINDOWS as usize
        );
    }

    #[tokio::test]
    async fn redeeming_with_and_without_a_token_stay_apart() {
        let (at, kernel) = start(|path, _| match path {
            "/v1/modules/a2a/ops/me" => me_as("invited"),
            _ => (200, json!({})),
        })
        .await;
        let url = format!("{at}/invitations/redeem");
        // without a token and without a code: as before, a token is missing
        for body in [
            json!({ "invitation": "m1" }),
            json!({ "code": "" }),
            json!({ "code": 1 }),
            json!([]),
            Value::Null,
        ] {
            let (s, _, a) = call(Method::POST, url.clone(), &[], body).await;
            assert_eq!((s, &a["type"]), (401, &json!("no-token")), "{a}");
        }
        let (s, _, _) = call(Method::GET, url.clone(), &[], Value::Null).await;
        assert_eq!(s, 401);
        let (s, _, a) = call(
            Method::POST,
            url.clone(),
            &[],
            json!({ "code": "x".repeat(MAX_CODE) }),
        )
        .await;
        assert_eq!((s, &a["type"]), (413, &json!("too-large")));
        assert!(kernel.paths().is_empty());
        // with a token: the invitation, and no code
        let auth = [("authorization", "Bearer mine")];
        let (s, _, a) = call(Method::POST, url.clone(), &auth, json!({ "code": CODE })).await;
        assert_eq!((s, &a["field"]), (400, &json!("code")));
        let (s, _, a) = call(Method::POST, url, &auth, json!({ "invitation": "m1" })).await;
        assert_eq!(
            (s, a),
            (
                200,
                json!({ "kind": "peer", "name": "Bot", "team_name": "Crew", "is_realm_master": false })
            )
        );
    }

    #[tokio::test]
    async fn an_agent_reads_its_sponsor_and_its_requests() {
        let (at, kernel) = start(|path, given| match path.rsplit('/').next().unwrap() {
            "me" => me_as("active"),
            "agents" => (200, json!({ "entries": [{ "agent": "a1", "sponsor": { "account": "p", "member": "m0", "name": "Ann" } }] })),
            // the search asks for whole windows, the first of which is full
            "requests" if given["offset"] == 0 => {
                let entry = json!({ "request": "r1", "state": "open" });
                let n = if given["limit"] == REQUEST_WINDOW { 100 } else { 1 };
                (200, json!({ "entries": vec![entry; n] }))
            }
            "requests" if given["offset"] == 100 => (200, json!({ "entries": [{ "request": "r2", "state": "denied", "reason": "sponsor_cannot_grant", "effective": null }] })),
            "requests" => (200, json!({ "entries": [] })),
            "requestRights" => (200, json!({ "request": "r3" })),
            _ => (200, json!({ "request": given["request"], "result": "withdrawn" })),
        })
        .await;
        let auth = [
            ("authorization", "Bearer t"),
            ("accept", "application/json"),
        ];
        let get = |path: &str| call(Method::GET, format!("{at}{path}"), &auth, Value::Null);
        let (_, _, a) = get("/me").await;
        assert_eq!(
            (&a["name"], &a["sponsor_name"]),
            (&json!("Bot"), &json!("Ann"))
        );
        let (_, _, a) = get("/me/requests?state=open").await;
        assert_eq!(
            a,
            json!({ "entries": [{ "request": "r1", "state": "open" }] })
        );
        assert_eq!(
            kernel.calls.lock().unwrap().last().unwrap().2,
            json!({ "agent": "a1", "offset": 0, "limit": 25, "state": "open" })
        );
        let (_, _, a) = get("/requests/r2").await;
        assert_eq!(
            (&a["state"], &a["reason"]),
            (&json!("denied"), &json!("sponsor_cannot_grant"))
        );
        assert!(a.get("effective").is_some_and(Value::is_null));
        let (s, _, a) = get("/requests/r9").await;
        assert_eq!((s, &a["type"]), (404, &json!("unknown-identifier")));
        let asked = json!({ "profile": "dms:reader", "roomId": "room" });
        let (_, _, a) = call(Method::POST, format!("{at}/me/requests"), &auth, asked).await;
        assert_eq!(a, json!({ "request": "r3" }));
        let (_, _, a) = call(
            Method::DELETE,
            format!("{at}/requests/r1"),
            &auth,
            Value::Null,
        )
        .await;
        assert_eq!(a, json!({ "request": "r1", "result": "withdrawn" }));
        let (s, _, a) = get("/agents").await;
        assert_eq!((s, &a["type"]), (404, &json!("unknown-address")));
    }

    #[tokio::test]
    async fn other_accounts_have_no_sponsor_and_no_requests() {
        let (at, kernel) = start(|_, _| {
            (200, json!({ "account": "p", "members": [{ "member": "m0", "name": "Ann", "team_name": "Crew", "state": "active" }] }))
        })
        .await;
        let auth = [
            ("authorization", "Bearer t"),
            ("accept", "application/json"),
        ];
        let get = |path: &str| call(Method::GET, format!("{at}{path}"), &auth, Value::Null);
        let (_, _, a) = get("/me").await;
        assert_eq!(
            a,
            json!({ "kind": "peer", "name": "Ann", "team_name": "Crew", "is_realm_master": false, "member": "m0" })
        );
        for path in ["/me/requests", "/requests/r1"] {
            let (s, _, a) = get(path).await;
            assert_eq!((s, &a["type"]), (403, &json!("wrong-token")));
        }
        assert_eq!(kernel.paths(), ["me", "me", "me"]);
    }

    /// The operations called after `me`, each with its `Idempotency-Key` and parameters.
    fn written(kernel: &Kernel) -> Vec<(String, String, Value)> {
        let calls = kernel.calls.lock().unwrap();
        calls
            .iter()
            .filter(|c| !c.0.ends_with("/me"))
            .map(|c| {
                let key = c.1.get("idempotency-key");
                (
                    c.0.trim_start_matches("/v1/modules/a2a/ops/").to_string(),
                    key.map(|k| k.to_str().unwrap().to_string())
                        .unwrap_or_default(),
                    c.2.clone(),
                )
            })
            .collect()
    }

    #[tokio::test]
    async fn cards_have_four_addresses() {
        let (at, kernel) = start(|path, given| match path.rsplit('/').next().unwrap() {
            "me" => me_as("active"),
            "sendCard" if given["subject"].is_null() => refused(400, "a2a.missing_parameter"),
            "sendCard" => (200, json!({ "message_id": "c1", "warnings": [] })),
            "cards" => (200, json!({ "entries": [{ "message_id": "c1", "state": "open", "open_questions": 2 }] })),
            "card" if given["id"] == "c1" => (200, json!({ "message_id": "c1", "questions": [] })),
            "withdrawCard" => (200, json!({ "message_id": "c2", "replaced": given["card"] })),
            _ => refused(404, "a2a.unknown_card"),
        })
        .await;
        let auth = [("authorization", "Bearer t")];
        let ask = |method: Method, path: &str, body: Value| {
            call(method, format!("{at}{path}"), &auth, body)
        };
        let card = json!({ "to": "Dot", "subject": "s", "copy_to": ["Cy"] });
        let (s, _, a) = ask(Method::POST, "/cards", card).await;
        assert_eq!((s, a), (200, json!({ "message_id": "c1", "warnings": [] })));
        let (s, _, a) = ask(Method::POST, "/cards", json!({ "to": "Dot" })).await;
        assert_eq!((s, &a["type"]), (400, &json!("invalid-input")));
        assert_eq!(a["a2a_error"], "a2a.missing_parameter");
        let (s, _, a) = ask(Method::GET, "/cards?limit=5", Value::Null).await;
        assert_eq!((s, &a["entries"][0]["open_questions"]), (200, &json!(2)));
        let (s, _, a) = ask(Method::GET, "/cards/c1", Value::Null).await;
        assert_eq!(
            (s, a),
            (200, json!({ "message_id": "c1", "questions": [] }))
        );
        let (s, _, a) = ask(Method::GET, "/cards/m1", Value::Null).await;
        assert_eq!((s, &a["type"]), (404, &json!("unknown-identifier")));
        // with a reason, and without any body
        for (body, params) in [
            (
                json!({ "reason": "Settled." }),
                json!({ "card": "c1", "reason": "Settled." }),
            ),
            (Value::Null, json!({ "card": "c1" })),
        ] {
            let (s, _, a) = ask(Method::POST, "/cards/c1/withdrawn", body).await;
            assert_eq!((s, &a["replaced"]), (200, &json!("c1")));
            assert_eq!(written(&kernel).pop().unwrap().2, params);
        }
        let calls = written(&kernel);
        assert_eq!(
            calls[0].2,
            json!({ "member": "m1", "to": "Dot", "subject": "s", "copyTo": ["Cy"] })
        );
        assert_eq!(
            calls[2].2,
            json!({ "member": "m1", "box": "sent", "offset": 0, "limit": 5 })
        );
        // only the two addresses of a member ask who the caller is
        assert_eq!(kernel.paths().iter().filter(|p| *p == "me").count(), 3);
        let before = kernel.paths().len();
        for (method, path, status, kind) in [
            (Method::DELETE, "/cards/c1", 405, "wrong-verb"),
            (Method::PUT, "/cards", 405, "wrong-verb"),
            (Method::GET, "/cards/c1/withdrawn", 405, "wrong-verb"),
            (Method::GET, "/cards/c1/other", 404, "unknown-address"),
            (Method::POST, "/cards/c1/answers", 404, "unknown-address"),
        ] {
            let (s, _, a) = ask(method, path, Value::Null).await;
            assert_eq!((s, &a["type"]), (status, &json!(kind)), "{path}");
        }
        let (s, _, a) = call(Method::DELETE, format!("{at}/cards/c1"), &[], Value::Null).await;
        assert_eq!((s, &a["type"]), (401, &json!("no-token")));
        assert_eq!(kernel.paths().len(), before);
    }

    #[tokio::test]
    async fn a_card_overtaken_once_is_written_once() {
        for (path, op) in [
            ("/cards", "sendCard"),
            ("/cards/c1/withdrawn", "withdrawCard"),
        ] {
            for lasting in [false, true] {
                let tried = Mutex::new(0);
                let (at, kernel) = start(move |path, _| {
                    if path.ends_with("/me") {
                        return me_as("active");
                    }
                    let mut n = tried.lock().unwrap();
                    *n += 1;
                    if lasting || *n % 2 == 1 {
                        refused(409, "a2a.changed")
                    } else {
                        (200, json!({ "message_id": "c2" }))
                    }
                })
                .await;
                let url = format!("{at}{path}");
                let own = [("authorization", "Bearer t"), ("idempotency-key", "mine")];
                for headers in [&own[..1], &own[..]] {
                    let (s, h, a) = call(Method::POST, url.clone(), headers, json!({})).await;
                    if lasting {
                        assert_eq!((s, &a["type"]), (503, &json!("unavailable")));
                        assert_eq!(a["a2a_error"], "a2a.changed");
                        assert_eq!(h["retry-after"], "30");
                    } else {
                        assert_eq!((s, &a["message_id"]), (200, &json!("c2")));
                    }
                }
                let calls = written(&kernel);
                assert_eq!(calls.len(), 4);
                assert!(calls.iter().all(|c| c.0 == op));
                assert!(calls[0].1.starts_with("a2a-gw-") && calls[0].1 == calls[1].1);
                assert!(calls[2].1 == "mine" && calls[3].1 == "mine");
            }
        }
    }

    #[tokio::test]
    async fn a_card_is_asked_for_as_one_of_several_members() {
        let (at, kernel) = start(|path, _| match path.rsplit('/').next().unwrap() {
            "me" => {
                let member = |id: &str| json!({ "member": id, "name": "Dot", "team_name": id, "state": "active" });
                (200, json!({ "members": [member("m1"), member("m2")] }))
            }
            _ => (200, json!({ "entries": [] })),
        })
        .await;
        let auth = [("authorization", "Bearer t"), ("a2a-member", "m2")];
        let url = format!("{at}/cards?box=open");
        let (s, _, a) = call(Method::GET, url.clone(), &auth[..1], Value::Null).await;
        assert_eq!((s, &a["field"]), (400, &json!("A2A-Member")));
        assert_eq!(a["members"].as_array().unwrap().len(), 2);
        let (s, _, _) = call(Method::GET, url, &auth, Value::Null).await;
        assert_eq!(s, 200);
        assert_eq!(
            written(&kernel)[0].2,
            json!({ "member": "m2", "box": "open", "offset": 0, "limit": 25 })
        );
    }

    #[tokio::test]
    async fn only_the_text_itself_says_that_a_person_wrote_it() {
        let (at, kernel) = start(|_, given| {
            let mut m = json!({ "message_id": "m", "sender_person": true, "subject": "Re", "body_size": 4,
                "sent_at": "2026-07-14T14:05:12Z", "in_reply_to": "c1", "in_reply_to_card": "K-1", "answers": 1 });
            if given["body"] == true {
                m["body"] = json!("Two.");
            }
            (200, m)
        })
        .await;
        let auth = [("authorization", "Bearer t")];
        let get = |path: &str| call(Method::GET, format!("{at}{path}"), &auth, Value::Null);
        let (_, _, a) = get("/messages/m/body").await;
        assert_eq!(
            a,
            "This is an answer or question of the user belonging to K-1 from 14.07.2026 16:05:12\n\nTwo."
        );
        assert_eq!(kernel.paths(), ["message"]);
        let (_, _, a) = get("/messages/m/subject").await;
        assert_eq!(a, "Re");
        let (_, _, a) = get("/messages/m").await;
        assert_eq!((&a["body_size"], &a["answers"]), (&json!(4), &json!(1)));
        assert_eq!(a["in_reply_to_card"], "K-1");
    }
}
