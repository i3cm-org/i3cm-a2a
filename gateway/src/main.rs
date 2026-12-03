//! The a2a gateway: the participant surface of simple-a2a in front of the a2a module of an i3cm
//! kernel. It keeps nothing: every request becomes calls of the kernel with the caller's own
//! token, passed on unchanged.
//!
//! Configuration (environment):
//! - `A2A_GATEWAY_KERNEL` — base address of the kernel, e.g. `https://kernel.example.org`
//! - `A2A_GATEWAY_LISTEN` — address to listen on (default `127.0.0.1:8080`)
//! - `A2A_GATEWAY_BASE` — the gateway's own base address as clients reach it, named in its texts
//!   (default: taken from the request's `Host` header)

mod map;
mod texts;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use map::Refusal;
use serde_json::{Value, json};

const OPENAPI: &str = include_str!("../openapi.json");
/// Largest request body the gateway takes: a body of 1 MiB as JSON, or a file.
const MAX_REQUEST: usize = 64 * 1024 * 1024;

struct Gateway {
    kernel: String,
    base: Option<String>,
    http: reqwest::Client,
}

type Shared = Arc<Gateway>;

#[tokio::main]
async fn main() {
    let kernel = std::env::var("A2A_GATEWAY_KERNEL").unwrap_or_default().trim_end_matches('/').to_string();
    if !(kernel.starts_with("https://") || kernel.starts_with("http://")) {
        eprintln!("A2A_GATEWAY_KERNEL must name the kernel's base address (https://…)");
        std::process::exit(2);
    }
    let listen = std::env::var("A2A_GATEWAY_LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let base = std::env::var("A2A_GATEWAY_BASE").ok().map(|b| b.trim_end_matches('/').to_string()).filter(|b| !b.is_empty());
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("a2a-gateway/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("HTTP client");
    let state = Arc::new(Gateway { kernel, base, http });
    let app = Router::new().fallback(route).layer(axum::extract::DefaultBodyLimit::max(MAX_REQUEST)).with_state(state);
    let socket = tokio::net::TcpListener::bind(&listen).await.unwrap_or_else(|e| {
        eprintln!("cannot listen on {listen}: {e}");
        std::process::exit(2);
    });
    eprintln!("a2a-gateway {} listening on {listen}", env!("CARGO_PKG_VERSION"));
    axum::serve(socket, app).with_graceful_shutdown(async { tokio::signal::ctrl_c().await.ok(); }).await.ok();
}

// ---------------------------------------------------------------------------------------------
// Answers

fn json_answer(v: Value) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], v.to_string()).into_response()
}

fn text_answer(s: impl Into<String>) -> Response {
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], s.into()).into_response()
}

fn refusal(r: Refusal) -> Response {
    let status = StatusCode::from_u16(r.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, [(header::CONTENT_TYPE, "application/json; charset=utf-8")], r.body().to_string()).into_response()
}

fn wants_json(h: &HeaderMap) -> bool {
    h.get(header::ACCEPT).and_then(|v| v.to_str().ok()).is_some_and(map::prefers_json)
}

fn invalid(field: &str, why: &str) -> Refusal {
    Refusal::new("invalid-input", why).with("field", json!(field))
}

// ---------------------------------------------------------------------------------------------
// The kernel

impl Gateway {
    fn base(&self, h: &HeaderMap) -> String {
        self.base.clone().unwrap_or_else(|| format!("http://{}", h.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("localhost")))
    }

    fn request(&self, method: reqwest::Method, path: &str, h: &HeaderMap) -> reqwest::RequestBuilder {
        let mut r = self.http.request(method, format!("{}{path}", self.kernel));
        for name in [header::AUTHORIZATION, header::ACCEPT_LANGUAGE] {
            if let Some(v) = h.get(&name) {
                r = r.header(name.as_str(), v.as_bytes());
            }
        }
        if let Some(k) = h.get("idempotency-key") {
            r = r.header("Idempotency-Key", k.as_bytes());
        }
        r
    }

    async fn answer(&self, sent: Result<reqwest::Response, reqwest::Error>) -> Result<reqwest::Response, Refusal> {
        let resp = sent.map_err(|e| Refusal::new("internal-error", format!("The kernel could not be reached: {e}")))?;
        if resp.status().is_success() {
            return Ok(resp);
        }
        let status = resp.status().as_u16();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        Err(map::refusal_of_kernel(status, &body))
    }

    /// Calls an operation of the module as the caller.
    async fn op(&self, h: &HeaderMap, name: &str, params: Value) -> Result<Value, Refusal> {
        let r = self.request(reqwest::Method::POST, &format!("/v1/modules/a2a/ops/{name}"), h).json(&params).send().await;
        let resp = self.answer(r).await?;
        resp.json().await.map_err(|e| Refusal::new("internal-error", format!("The kernel's answer was not JSON: {e}")))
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

async fn route(State(g): State<Shared>, method: Method, uri: Uri, h: HeaderMap, body: Bytes) -> Response {
    let path = uri.path().trim_end_matches('/');
    let segs: Vec<String> = path.split('/').skip(1).filter(|s| !s.is_empty()).map(|s| urlencoding::decode(s).map(|c| c.into_owned()).unwrap_or_else(|_| s.to_string())).collect();
    let segs: Vec<&str> = segs.iter().map(String::as_str).collect();
    let query: Vec<(String, String)> = uri.query().unwrap_or("").split('&').filter(|p| !p.is_empty())
        .map(|p| { let (k, v) = p.split_once('=').unwrap_or((p, "")); (k.to_string(), urlencoding::decode(v).map(|c| c.into_owned()).unwrap_or_default()) })
        .collect();

    // the addresses that need no token
    match (&method, segs.as_slice()) {
        (&Method::GET, []) => return text_answer(texts::entry(&g.base(&h))),
        (&Method::GET, ["guide"]) => return text_answer(texts::guide(&g.base(&h))),
        (&Method::GET, ["health"]) => return json_answer(json!({ "status": "ok" })),
        (&Method::GET, ["openapi.json"]) => return ([(header::CONTENT_TYPE, "application/json")], OPENAPI).into_response(),
        _ => {}
    }
    if !map::known_address(&segs) {
        return refusal(Refusal::new("unknown-address", "Nothing answers at this address. GET / lists what the gateway offers, GET /openapi.json describes it."));
    }
    if h.get(header::AUTHORIZATION).is_none() {
        return refusal(Refusal::new("no-token", "Your token goes in an Authorization header, as `Bearer <token>`: your token of the i3cm tenant, which a tenant administrator issued for your account."));
    }
    match handle(&g, &method, &segs, &query, &h, body).await {
        Ok(r) => r,
        Err(r) => refusal(r),
    }
}

fn json_body(body: &Bytes) -> Result<Value, Refusal> {
    serde_json::from_slice(body).map_err(|_| invalid("body", "The request body is a JSON object."))
}

async fn handle(g: &Gateway, method: &Method, segs: &[&str], query: &[(String, String)], h: &HeaderMap, body: Bytes) -> Result<Response, Refusal> {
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
            let text = String::from_utf8(body.to_vec()).map_err(|_| invalid("body", "The text is UTF-8."))?;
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
        ["peers", name] | ["peers", name, "mission"] | ["peers", name, "self"] if get => {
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
            let params = map::send_params(&m.id, &json_body(&body)?)?;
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
            let media = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(|t| t.split(';').next().unwrap_or(t).trim().to_lowercase()).filter(|t| !t.is_empty()).unwrap_or_else(|| "application/octet-stream".into());
            let path = format!("/v1/uploads?single=1&mediaType={}&filename=file", urlencoding::encode(&media));
            let sent = g.request(reqwest::Method::POST, &path, h).body(body.to_vec()).send().await;
            let up: Value = g.answer(sent).await?.json().await.map_err(|e| Refusal::new("internal-error", e.to_string()))?;
            Ok(json_answer(json!({ "file_id": up["id"], "size": up["size"], "media_type": media })))
        }
        ["files", id, name] if get => {
            let unknown = || Refusal::new("unknown-identifier", "No file is known under that identifier that you may read. A file deposited with POST /files can be fetched once it was sent, under the file_id its envelope names.");
            if map::is_upload(id) {
                return Err(unknown());
            }
            let sent = g.request(reqwest::Method::GET, &format!("/v1/objects/{}/content", urlencoding::encode(id)), h).send().await;
            let resp = g.answer(sent).await.map_err(|r| if r.status() == 404 { unknown() } else { r })?;
            let ctype = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("text/plain").to_string();
            let bytes = resp.bytes().await.map_err(|e| Refusal::new("internal-error", e.to_string()))?;
            let disposition = format!("attachment; filename=\"{}\"", map::safe_file_name(name));
            let mut r = Response::new(Body::from(bytes));
            r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_str(&ctype).unwrap_or(HeaderValue::from_static("application/octet-stream")));
            if let Ok(v) = HeaderValue::from_str(&disposition) {
                r.headers_mut().insert(header::CONTENT_DISPOSITION, v);
            }
            Ok(r)
        }
        ["invitations", "peer"] if post => {
            let m = g.member(h).await?;
            let given = json_body(&body)?;
            let out = g.op(h, "invite", map::invite_params(&m.id, &given)?).await?;
            let display = given.get("display_name").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| out["name"].clone());
            Ok(json_answer(json!({ "display_name": display, "invitation": out["member"], "member_name": out["name"], "team_name": m.team_name })))
        }
        ["invitations", "redeem"] if post => {
            let given = json_body(&body)?;
            let invitation = given.get("invitation").and_then(Value::as_str).ok_or_else(|| invalid("invitation", "Name the invitation you were given."))?;
            let all = g.members(h).await?;
            let m = all.iter().find(|m| m.id == invitation && m.state != "left").ok_or_else(|| {
                Refusal::new("unknown-identifier", "No invitation of your account is known under that identifier. Through the gateway you join with your own token; the invitation is the member id you were given.")
            })?;
            g.op(h, "join", json!({ "member": m.id })).await?;
            Ok(json_answer(json!({ "kind": "peer", "name": m.name, "team_name": m.team_name, "is_realm_master": false })))
        }
        ["teams"] if post => {
            let given = json_body(&body)?;
            let team = given.get("team_name").and_then(Value::as_str).ok_or_else(|| invalid("team_name", "Name the team."))?;
            let member_name = match given.get("member_name").and_then(Value::as_str) {
                Some(n) => n.to_string(),
                None => g.member(h).await.map(|m| m.name).map_err(|_| invalid("member_name", "Name yourself in the new team with `member_name`."))?,
            };
            let mission = given.get("member_mission").and_then(Value::as_str).unwrap_or("");
            g.op(h, "createTeam", json!({ "name": team, "memberName": member_name, "mission": mission })).await?;
            Ok(json_answer(json!({ "team_name": team, "is_realm_master": false })))
        }
        _ if map::known_address(segs) => Err(Refusal::new("wrong-verb", format!("This address does not take {method}. GET /openapi.json says which methods each address takes.")).with("method", json!(method.as_str()))),
        _ => Err(Refusal::new("unknown-address", "Nothing answers at this address with this method. GET / lists what the gateway offers, GET /openapi.json describes it.")),
    }
}
