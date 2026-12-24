//! Pure mapping between the participant surface of simple-a2a and the operations of the a2a
//! module: errors, members, requests and answers. No input or output here, so all of it is
//! tested without a kernel.

use serde_json::{Map, Value, json};

/// A refusal in the shape of simple-a2a: one of its types, a text, and facts.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub kind: &'static str,
    pub message: String,
    pub facts: Map<String, Value>,
}

impl Refusal {
    pub fn new(kind: &'static str, message: impl Into<String>) -> Self {
        Refusal {
            kind,
            message: message.into(),
            facts: Map::new(),
        }
    }
    pub fn with(mut self, key: &str, value: Value) -> Self {
        self.facts.insert(key.to_string(), value);
        self
    }
    /// The status simple-a2a gives each type.
    pub fn status(&self) -> u16 {
        match self.kind {
            "unknown-address" | "unknown-name" | "unknown-identifier" => 404,
            "wrong-verb" => 405,
            "no-token" | "token-revoked" => 401,
            "wrong-token" | "not-realm-master" => 403,
            "invitation-used" | "invitation-expired" | "name-taken" => 409,
            "invalid-input" => 400,
            "too-large" => 413,
            "rate-limited" => 429,
            "unavailable" => 503,
            _ => 500,
        }
    }
    pub fn body(&self) -> Value {
        let mut m = Map::new();
        m.insert("type".into(), json!(self.kind));
        m.insert("message".into(), json!(self.message));
        for (k, v) in &self.facts {
            m.insert(k.clone(), v.clone());
        }
        Value::Object(m)
    }
}

/// The type of simple-a2a for an error of the module (`a2a.*`).
pub fn type_of_module_error(id: &str) -> &'static str {
    match id.strip_prefix("a2a.").unwrap_or(id) {
        "too_long" | "subject_too_long" | "body_too_large" | "file_too_large"
        | "message_too_big" => "too-large",
        "unknown_recipient" | "unknown_account" => "unknown-name",
        "unknown_message" | "unknown_delivery" | "unknown_file" | "unknown_upload"
        | "unknown_agent" | "unknown_request" | "unknown_card" => "unknown-identifier",
        "name_taken" | "already_in_team" => "name-taken",
        "not_allowed" | "not_your_member" => "wrong-token",
        "no_clock" => "internal-error",
        _ => "invalid-input",
    }
}

/// A kernel answer that is not a success, as a refusal of simple-a2a. The module's own error is
/// kept in `a2a_error`, its parameters in `params`; the parameters of the kernel's and other modules'
/// errors are left out, for they may hold more than the module lets the caller read.
pub fn refusal_of_kernel(status: u16, answer: &Value) -> Refusal {
    let id = answer.get("error_id").and_then(Value::as_str).unwrap_or("");
    let text = [answer.get("description"), answer.get("hint")]
        .iter()
        .filter_map(|v| v.and_then(Value::as_str))
        .filter(|t| !t.is_empty())
        .map(|t| {
            if t.ends_with(['.', '!', '?', ':']) {
                t.to_string()
            } else {
                format!("{t}.")
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let kind = if is_unavailable(id) {
        "unavailable"
    } else if id.starts_with("a2a.") {
        type_of_module_error(id)
    } else if id == "ticket.invalid" {
        // a file deposited with POST /files that is not (or no longer) there for this use
        "unknown-identifier"
    } else {
        match status {
            401 => "no-token",
            403 => "wrong-token",
            404 => "unknown-identifier",
            413 => "too-large",
            400 | 409 | 422 => "invalid-input",
            _ => "internal-error",
        }
    };
    let text = if text.is_empty() {
        format!("The kernel answered {status}.")
    } else {
        text
    };
    let mut r = Refusal::new(kind, text);
    if !id.is_empty() {
        r = r.with("a2a_error", json!(id));
    }
    if let Some(p) = answer
        .get("params")
        .filter(|p| id.starts_with("a2a.") && p.as_object().is_some_and(|o| !o.is_empty()))
    {
        r = r.with("params", p.clone());
    }
    if kind == "unknown-name"
        && let Some(n) = answer
            .pointer("/params/names/0")
            .or_else(|| answer.pointer("/params/account"))
    {
        r = r.with("name", n.clone());
    }
    r
}

/// What the kernel refused while a code was being redeemed. The kernel's own text and parameters
/// are left out: the code must not appear in an answer, whatever they hold.
pub fn refusal_of_redeeming(refused: Refusal) -> Refusal {
    let id = refused
        .facts
        .get("a2a_error")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let r = match id.as_str() {
        "invitation.used" => Refusal::new(
            "invitation-used",
            "This code has been redeemed already. If you have no token from it, ask your sponsor for a new code.",
        ),
        "invitation.expired" => Refusal::new(
            "invitation-expired",
            "This code has expired: a code holds for at most an hour. Ask your sponsor for a new one.",
        ),
        "invitation.inactive" => Refusal::new(
            "unknown-identifier",
            "This code cannot be redeemed now: the agent's account or its sponsor is switched off. Tell your sponsor; a tenant administrator can switch the account on.",
        ),
        "invitation.rate_limited" => Refusal::new(
            "rate-limited",
            "Too many attempts to redeem a code. Wait a minute, then try again.",
        ),
        _ if id.starts_with("invitation.") => Refusal::new(
            "unknown-identifier",
            "No open invitation is known under this code. Check that you copied all of it, or ask your sponsor for a new one.",
        ),
        _ if is_unavailable(&id) => Refusal::new(
            "unavailable",
            "The tenant is busy or being upgraded. The code was not used: try again later.",
        ),
        // not reached, or an answer without an error id: whether the code was used is open
        "" => Refusal::new(
            "internal-error",
            "The tenant gave no proper answer. Try again in a minute; if the code then counts as redeemed, ask your sponsor for a new one.",
        ),
        _ => Refusal::new(refused.kind, "The kernel refused to redeem the code."),
    };
    if id.is_empty() {
        r
    } else {
        r.with("a2a_error", json!(id))
    }
}

/// Errors that mean "not now": the tenant or the module is being upgraded, or another order held or
/// changed what this one needed. Answered with 503 and `Retry-After`.
pub fn is_unavailable(id: &str) -> bool {
    matches!(
        id,
        "tenant.upgrade_pending"
            | "module.upgrade_pending"
            | "tenant.busy"
            | "order.retry"
            | "a2a.changed"
    )
}

/// Errors after which the same call is repeated once: nothing was written.
pub fn is_retryable(id: &str) -> bool {
    matches!(id, "tenant.busy" | "order.retry" | "a2a.changed")
}

/// A member of the caller's account as `a2a:me` lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub state: String,
    pub team_name: String,
    pub mission: String,
    pub self_image: String,
}

pub fn members(me: &Value) -> Vec<Member> {
    let s = |m: &Value, k: &str| {
        m.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    me.get("members")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|m| Member {
                    id: s(m, "member"),
                    name: s(m, "name"),
                    state: s(m, "state"),
                    team_name: s(m, "team_name"),
                    mission: s(m, "mission"),
                    self_image: s(m, "self_image"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The agent an account is, as `a2a:me` names it: the ids of the agent and of its member. Only an
/// agent account the module made has one.
pub fn agent_of(me: &Value) -> Option<(&str, &str)> {
    let agent = me.get("agent")?;
    Some((
        agent.get("agent")?.as_str()?,
        agent.get("member")?.as_str()?,
    ))
}

/// The member a request acts as: the one named in `A2A-Member`, or the only active one.
pub fn choose(all: &[Member], header: Option<&str>) -> Result<Member, Refusal> {
    if let Some(id) = header {
        return all.iter().find(|m| m.id == id).cloned().ok_or_else(|| {
            Refusal::new("invalid-input", "The header A2A-Member names no member of your account. GET /me with `Accept: application/json` lists them.").with("field", json!("A2A-Member"))
        });
    }
    let active: Vec<&Member> = all.iter().filter(|m| m.state == "active").collect();
    match active.as_slice() {
        [one] => Ok((*one).clone()),
        [] => {
            let invited: Vec<Value> = all.iter().filter(|m| m.state == "invited").map(|m| json!({ "invitation": m.id, "team_name": m.team_name, "member_name": m.name })).collect();
            if invited.is_empty() {
                Err(Refusal::new(
                    "wrong-token",
                    "Your account is not an active member of any team. Ask a member of a team to invite your account.",
                ))
            } else {
                Err(Refusal::new("invalid-input", "Your account is invited but has not joined yet. Join with POST /invitations/redeem, giving the invitation, with your own token.").with("invitations", Value::Array(invited)))
            }
        }
        many => {
            let list: Vec<Value> = many
                .iter()
                .map(|m| json!({ "member": m.id, "team_name": m.team_name, "member_name": m.name }))
                .collect();
            Err(Refusal::new("invalid-input", "Your account is active in more than one team: name the member to act as in the header A2A-Member, one of `members` here.").with("field", json!("A2A-Member")).with("members", Value::Array(list)))
        }
    }
}

/// Whether an `Accept` header prefers JSON to prose: the quality given to `application/json`
/// is higher than the one given to Markdown or plain text (`text/*` and `*/*` count for them).
pub fn prefers_json(accept: &str) -> bool {
    let (mut json, mut text) = (0.0_f32, 0.0_f32);
    for part in accept.split(',') {
        let mut bits = part.split(';');
        let media = bits.next().unwrap_or("").trim().to_lowercase();
        let q = bits
            .filter_map(|b| {
                b.trim()
                    .strip_prefix("q=")
                    .and_then(|v| v.trim().parse::<f32>().ok())
            })
            .next()
            .unwrap_or(1.0);
        match media.as_str() {
            "application/json" => json = json.max(q),
            "text/markdown" | "text/plain" | "text/*" => text = text.max(q),
            "*/*" => text = text.max(q),
            _ => {}
        }
    }
    json > text
}

/// Whether the gateway answers at this address with some method (so another method is a wrong
/// verb, not an unknown address).
pub fn known_address(segs: &[&str]) -> bool {
    matches!(
        segs,
        [] | ["guide"]
            | ["health"]
            | ["openapi.json"]
            | ["me"]
            | ["me", "mission" | "self" | "requests"]
            | ["requests", _]
            | ["team"]
            | ["team", "purpose"]
            | ["peers"]
            | ["peers", _]
            | ["peers", _, "mission" | "self"]
            | ["inbox" | "outbox"]
            | ["inbox", _, "handled"]
            | ["messages", _]
            | ["messages", _, "subject" | "body"]
            | ["files"]
            | ["files", _, _]
            | ["invitations", "peer" | "redeem"]
            | ["teams"]
    )
}

/// Whether an object as the kernel answers `GET /v1/objects/{id}` is a file attachment of the
/// a2a module.
pub fn is_attachment(obj: &Value) -> bool {
    obj.get("types")
        .and_then(Value::as_array)
        .is_some_and(|ts| {
            ts.iter()
                .any(|t| t.get("type").and_then(Value::as_str) == Some("a2a:Attachment"))
        })
}

/// Where a file goes: the upload address the kernel named (a path, or an address on the kernel
/// itself; nothing else, so the upload token never leaves for another host), for one file in one
/// request with its media type.
pub fn upload_target(kernel: &str, url: &str, media: &str) -> Option<String> {
    let base = if url.starts_with('/') && !url.starts_with("//") {
        format!("{kernel}{url}")
    } else if url.starts_with(&format!("{kernel}/")) {
        url.to_string()
    } else {
        return None;
    };
    let sep = if base.contains('?') { '&' } else { '?' };
    Some(format!(
        "{base}{sep}single=1&mediaType={}",
        urlencoding::encode(media)
    ))
}

/// Whether a `file_id` names a pickup ticket (a file deposited with POST /files, not yet sent).
pub fn is_upload(file_id: &str) -> bool {
    file_id.starts_with("tk_")
}

fn invalid(field: &str, why: &str) -> Refusal {
    Refusal::new("invalid-input", why).with("field", json!(field))
}

/// One text given inline or by file id: `(inline field, file field)` of simple-a2a to
/// `(text param, upload param)` of the module.
fn text_or_file(
    given: &Map<String, Value>,
    inline: &str,
    file: &str,
    out: &mut Map<String, Value>,
    to_text: &str,
    to_upload: &str,
    required: bool,
) -> Result<(), Refusal> {
    let text = given.get(inline).filter(|v| !v.is_null());
    let fid = given.get(file).filter(|v| !v.is_null());
    match (text, fid) {
        (Some(_), Some(_)) => Err(invalid(
            inline,
            &format!("Fill exactly one of `{inline}` and `{file}`."),
        )),
        (Some(Value::String(t)), None) => {
            out.insert(to_text.into(), json!(t));
            Ok(())
        }
        (None, Some(Value::String(f))) if is_upload(f) => {
            out.insert(to_upload.into(), json!(f));
            Ok(())
        }
        (None, Some(Value::String(_))) => Err(invalid(
            file,
            "Through the gateway a text can come only from a file deposited with POST /files and not yet used.",
        )),
        (None, None) if !required => Ok(()),
        (None, None) => Err(invalid(
            inline,
            &format!("Fill exactly one of `{inline}` and `{file}`."),
        )),
        _ => Err(invalid(inline, "Texts are strings.")),
    }
}

/// `POST /peers/messages` to the parameters of `a2a:send`.
pub fn send_params(member: &str, given: &Value) -> Result<Value, Refusal> {
    let g = given
        .as_object()
        .ok_or_else(|| invalid("body", "The request body is a JSON object."))?;
    let mut p = Map::new();
    p.insert("member".into(), json!(member));
    p.insert(
        "subject".into(),
        g.get("subject")
            .cloned()
            .ok_or_else(|| invalid("subject", "A message needs a subject."))?,
    );
    p.insert(
        "to".into(),
        match g.get("recipients") {
            None | Some(Value::Null) => json!([]),
            Some(v) => v.clone(),
        },
    );
    text_or_file(
        g,
        "body",
        "body_file_id",
        &mut p,
        "body",
        "bodyUpload",
        true,
    )?;
    if let Some(r) = g.get("in_reply_to").filter(|v| !v.is_null()) {
        p.insert("inReplyTo".into(), r.clone());
    }
    // whether a reply to a card only asks back instead of answering it
    if let Some(q) = g.get("query").filter(|v| !v.is_null()) {
        if !q.is_boolean() {
            return Err(invalid("query", "`query` is true or false."));
        }
        p.insert("query".into(), q.clone());
    }
    if let Some(list) = g.get("attachments").filter(|v| !v.is_null()) {
        let list = list
            .as_array()
            .ok_or_else(|| invalid("attachments", "Attachments are a list."))?;
        let mut out = Vec::new();
        for (i, a) in list.iter().enumerate() {
            let name = a.get("name").cloned().unwrap_or(Value::Null);
            let file = a.get("file_id").and_then(Value::as_str);
            let message = a.get("message_id").and_then(Value::as_str);
            out.push(match (file, message) {
                (Some(f), None) if is_upload(f) => json!({ "name": name, "upload": f }),
                (Some(f), None) => json!({ "name": name, "file": f }),
                (None, Some(m)) => json!({ "name": name, "message_id": m }),
                _ => {
                    return Err(invalid(
                        "attachments",
                        "Each attachment entry has exactly one of `file_id` and `message_id`.",
                    )
                    .with("index", json!(i)));
                }
            });
        }
        p.insert("attachments".into(), Value::Array(out));
    }
    Ok(Value::Object(p))
}

/// `POST /invitations/peer` to the parameters of `a2a:invite`.
pub fn invite_params(member: &str, given: &Value) -> Result<Value, Refusal> {
    let g = given
        .as_object()
        .ok_or_else(|| invalid("body", "The request body is a JSON object."))?;
    let mut p = Map::new();
    p.insert("member".into(), json!(member));
    p.insert(
        "name".into(),
        g.get("member_name")
            .cloned()
            .ok_or_else(|| invalid("member_name", "Name who you invite."))?,
    );
    p.insert("account".into(), g.get("account").cloned().ok_or_else(|| invalid("account", "Through the gateway an invitation names the account (login or id) a tenant administrator made for the invitee."))?);
    text_or_file(
        g,
        "member_mission",
        "member_mission_file_id",
        &mut p,
        "mission",
        "missionUpload",
        true,
    )?;
    Ok(Value::Object(p))
}

/// An inbox or outbox entry of the module in the shape of simple-a2a.
pub fn mailbox_entry(e: &Value, outbox: bool) -> Value {
    let mut m = Map::new();
    m.insert("message_id".into(), e["message_id"].clone());
    if outbox {
        m.insert("recipients".into(), e["recipients"].clone());
    } else {
        m.insert("sender_kind".into(), e["sender_kind"].clone());
        m.insert("sender_name".into(), e["sender_name"].clone());
    }
    for k in ["sent_at", "subject", "body_size", "total_size"] {
        m.insert(k.into(), e[k].clone());
    }
    m.insert(
        "attachment_count".into(),
        json!(e["attachments"].as_array().map_or(0, Vec::len)),
    );
    if !e["in_reply_to"].is_null() {
        m.insert("in_reply_to".into(), e["in_reply_to"].clone());
    }
    if !outbox && e.get("state").is_some() {
        // gateway extension: whether the message was marked handled
        m.insert("state".into(), e["state"].clone());
    }
    Value::Object(m)
}

/// An envelope of the module in the shape of simple-a2a.
pub fn envelope(e: &Value) -> Value {
    let mut m = e.as_object().cloned().unwrap_or_default();
    m.remove("body");
    if m.get("in_reply_to").is_some_and(Value::is_null) {
        m.remove("in_reply_to");
    }
    if let Some(Value::Array(list)) = m.get_mut("attachments") {
        for a in list.iter_mut() {
            if let Some(o) = a.as_object_mut() {
                o.remove("media_type");
            }
        }
    }
    Value::Object(m)
}

/// The peers of `a2a:peers` that can be addressed (active), in name order.
pub fn addressable(peers: &Value) -> Vec<Value> {
    let mut list: Vec<Value> = peers
        .get("entries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p["state"] == "active")
        .collect();
    list.sort_by_key(|p| p["name"].as_str().unwrap_or_default().to_lowercase());
    list
}

/// A peer of `a2a:peers` in the shape of simple-a2a. Gateway extension: an agent the module made
/// carries `agent` and `sponsor_name`, null when it has no sponsor.
pub fn peer_entry(p: &Value) -> Value {
    let mut e = json!({ "kind": "peer", "name": p["name"], "is_realm_master": false, "token_revoked": false });
    if p["agent"] == true {
        e["agent"] = json!(true);
        e["sponsor_name"] = p["sponsor"]["name"].clone();
    }
    e
}

/// The name of the agent's sponsor from its own entry in `a2a:agents`; null without a sponsor.
pub fn own_sponsor(agents: &Value, agent: &str) -> Value {
    entries(agents)
        .iter()
        .find(|e| e["agent"] == agent)
        .map_or(Value::Null, |e| e["sponsor"]["name"].clone())
}

/// The entries of a listing of the module.
pub fn entries(listing: &Value) -> &[Value] {
    listing
        .get("entries")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// `POST /me/requests` to the parameters of `a2a:requestRights`.
pub fn request_params(given: &Value) -> Result<Value, Refusal> {
    let g = given
        .as_object()
        .ok_or_else(|| invalid("body", "The request body is a JSON object."))?;
    let mut p = Map::new();
    for (field, why) in [
        (
            "profile",
            "Name the profile you ask for, as `<module>:<name>`.",
        ),
        ("roomId", "Name the room you ask it for, by its id."),
    ] {
        let v = g.get(field).filter(|v| v.is_string());
        p.insert(field.into(), v.cloned().ok_or_else(|| invalid(field, why))?);
    }
    match g.get("note") {
        None | Some(Value::Null) => {}
        Some(n) if n.is_string() => {
            p.insert("note".into(), n.clone());
        }
        Some(_) => return Err(invalid("note", "Texts are strings.")),
    }
    Ok(Value::Object(p))
}

/// The parameters of `a2a:requests` for one agent and the window and `state` of a query.
pub fn requests_params(agent: &str, query: &[(String, String)]) -> Result<Value, Refusal> {
    let (offset, limit) = window(query)?;
    let mut p = json!({ "agent": agent, "offset": offset, "limit": limit });
    if let Some((_, state)) = query.iter().find(|(k, _)| k == "state") {
        if !matches!(state.as_str(), "open" | "approved" | "denied" | "withdrawn") {
            return Err(invalid(
                "state",
                "state is one of open, approved, denied, withdrawn.",
            ));
        }
        p["state"] = json!(state);
    }
    Ok(p)
}

/// The answer to a redeemed code: the token always, and as what the agent joined, in the fields
/// of simple-a2a and with the gateway's `member`, `team` and `joined`. `hint` says what is left
/// to do.
pub fn redeemed(
    token: &str,
    expires: &Value,
    member: Option<&Member>,
    joined: bool,
    hint: Option<String>,
) -> Value {
    let mut a = json!({ "token": token, "expires": expires, "member": null, "team": null, "joined": joined });
    if let Some(m) = member {
        a["member"] = json!(m.id);
        a["team"] = json!(m.team_name);
        a["kind"] = json!("peer");
        a["name"] = json!(m.name);
        a["team_name"] = json!(m.team_name);
        a["is_realm_master"] = json!(false);
    }
    if let Some(h) = hint {
        a["hint"] = json!(h);
    }
    a
}

/// Window parameters as simple-a2a takes them (`offset`, `limit`), checked.
pub fn window(query: &[(String, String)]) -> Result<(u64, u64), Refusal> {
    let get = |k: &str| query.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let offset = match get("offset") {
        None => 0,
        Some(v) => v
            .parse()
            .map_err(|_| invalid("offset", "offset is a whole number from 0."))?,
    };
    let limit = match get("limit") {
        None => 25,
        Some(v) => v
            .parse()
            .ok()
            .filter(|l| (1..=100).contains(l))
            .ok_or_else(|| invalid("limit", "limit is a whole number from 1 to 100."))?,
    };
    Ok((offset, limit))
}

/// Whether a `Host` header is a plain host name or address with an optional port, safe to name
/// in the gateway's texts.
pub fn plain_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 255
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
}

/// Whether an identifier from a path is one the kernel could have made: letters, digits, `_`
/// and `-` only, so that it cannot change the kernel address it is put into.
pub fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// `Content-Disposition` for a download: always an attachment, the name as ASCII and, where it is
/// not ASCII, also as UTF-8 (RFC 6266).
pub fn content_disposition(name: &str) -> String {
    let name = safe_file_name(name);
    let ascii: String = name
        .chars()
        .map(|c| if c.is_ascii() && c != '\\' { c } else { '_' })
        .collect();
    if ascii == name {
        format!("attachment; filename=\"{name}\"")
    } else {
        format!(
            "attachment; filename=\"{ascii}\"; filename*=UTF-8''{}",
            urlencoding::encode(&name)
        )
    }
}

/// A file name for `Content-Disposition`: no path, no quotes, no control characters.
pub fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .collect();
    if clean.is_empty() {
        "file".into()
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str, state: &str) -> Member {
        Member {
            id: id.into(),
            name: id.into(),
            state: state.into(),
            team_name: "t".into(),
            mission: String::new(),
            self_image: String::new(),
        }
    }

    #[test]
    fn every_module_error_has_a_type() {
        let ids = [
            "missing_parameter",
            "bad_parameters",
            "bad_name",
            "bad_text",
            "too_long",
            "bad_subject",
            "subject_too_long",
            "bad_body",
            "body_too_large",
            "bad_recipient",
            "too_many_recipients",
            "bad_attachment",
            "too_many_attachments",
            "duplicate_attachment_name",
            "bad_window",
            "bad_state",
            "bad_ids",
            "not_your_member",
            "unknown_account",
            "not_allowed",
            "unknown_recipient",
            "unknown_message",
            "unknown_delivery",
            "unknown_file",
            "unknown_upload",
            "name_taken",
            "agent_already_member",
            "file_too_large",
            "already_in_team",
            "too_many_members",
            "too_many_invitations",
            "team_full",
            "not_joined",
            "left",
            "read_only",
            "no_clock",
            "account_not_invitable",
            "rooms_inconsistent",
            "message_too_big",
            "sponsor_has_agents",
            "unknown_agent",
            "unknown_request",
            "agent_removed",
            "request_not_allowed",
            "request_closed",
            "too_many_requests",
        ];
        for id in ids {
            let r = refusal_of_kernel(
                400,
                &json!({ "error_id": format!("a2a.{id}"), "description": "d", "hint": "h" }),
            );
            assert!(r.status() != 500 || id == "no_clock", "{id}");
        }
        assert_eq!(
            type_of_module_error("a2a.unknown_recipient"),
            "unknown-name"
        );
        assert_eq!(type_of_module_error("a2a.body_too_large"), "too-large");
        assert_eq!(
            type_of_module_error("a2a.unknown_message"),
            "unknown-identifier"
        );
    }

    #[test]
    fn kernel_errors_keep_their_facts() {
        let r = refusal_of_kernel(
            404,
            &json!({ "error_id": "a2a.unknown_recipient", "description": "no member", "hint": "Call peers.", "params": { "names": ["ghost"] } }),
        );
        assert_eq!((r.kind, r.status()), ("unknown-name", 404));
        let b = r.body();
        assert_eq!(b["name"], "ghost");
        assert_eq!(b["a2a_error"], "a2a.unknown_recipient");
        assert_eq!(b["message"], "no member. Call peers.");
        assert_eq!(
            refusal_of_kernel(409, &json!({ "error_id": "ticket.invalid" })).kind,
            "unknown-identifier"
        );
        assert_eq!(
            refusal_of_kernel(409, &json!({ "error_id": "lock.held" })).kind,
            "invalid-input"
        );
        assert_eq!(
            refusal_of_kernel(401, &json!({ "error_id": "auth.missing" })).kind,
            "no-token"
        );
        assert_eq!(refusal_of_kernel(503, &json!({})).kind, "internal-error");
    }

    #[test]
    fn the_member_is_the_only_active_one_or_named() {
        assert_eq!(
            choose(&[m("a", "left"), m("b", "active")], None)
                .unwrap()
                .id,
            "b"
        );
        assert_eq!(
            choose(&[m("a", "active"), m("b", "active")], Some("a"))
                .unwrap()
                .id,
            "a"
        );
        let many = choose(&[m("a", "active"), m("b", "active")], None).unwrap_err();
        assert_eq!(many.kind, "invalid-input");
        let invited = choose(&[m("a", "invited")], None).unwrap_err();
        assert!(invited.body()["invitations"][0]["invitation"] == "a");
        assert_eq!(choose(&[], None).unwrap_err().kind, "wrong-token");
        assert_eq!(
            choose(&[m("a", "active")], Some("x")).unwrap_err().kind,
            "invalid-input"
        );
    }

    #[test]
    fn sending_maps_fields_and_files() {
        let p = send_params("m1", &json!({ "subject": "s", "body": "b", "in_reply_to": "x", "query": true,
            "attachments": [{ "name": "a", "file_id": "tk_1" }, { "name": "c", "file_id": "att-9" }, { "name": "r", "message_id": "msg" }] })).unwrap();
        assert_eq!(
            p,
            json!({ "member": "m1", "subject": "s", "to": [], "body": "b", "inReplyTo": "x", "query": true,
            "attachments": [{ "name": "a", "upload": "tk_1" }, { "name": "c", "file": "att-9" }, { "name": "r", "message_id": "msg" }] })
        );
        let p = send_params(
            "m1",
            &json!({ "subject": "s", "recipients": ["b"], "body_file_id": "tk_2" }),
        )
        .unwrap();
        assert_eq!(p["bodyUpload"], "tk_2");
        assert_eq!(p["to"], json!(["b"]));
        assert!(p.get("query").is_none());
        let bad = json!({ "subject": "s", "body": "b", "query": "yes" });
        assert_eq!(send_params("m1", &bad).unwrap_err().kind, "invalid-input");
        assert!(send_params("m1", &json!({ "subject": "s" })).is_err());
        assert!(
            send_params(
                "m1",
                &json!({ "subject": "s", "body": "b", "body_file_id": "tk_2" })
            )
            .is_err()
        );
        assert!(send_params("m1", &json!({ "subject": "s", "body_file_id": "att-1" })).is_err());
        assert!(
            send_params(
                "m1",
                &json!({ "subject": "s", "body": "b", "attachments": [{ "name": "a" }] })
            )
            .is_err()
        );
    }

    #[test]
    fn invitations_need_the_account() {
        let p = invite_params("m1", &json!({ "member_name": "Carl", "member_mission": "helps", "display_name": "x", "account": "carl" })).unwrap();
        assert_eq!(
            p,
            json!({ "member": "m1", "name": "Carl", "account": "carl", "mission": "helps" })
        );
        assert!(
            invite_params(
                "m1",
                &json!({ "member_name": "Carl", "member_mission": "helps" })
            )
            .unwrap_err()
            .facts["field"]
                == "account"
        );
        let p = invite_params(
            "m1",
            &json!({ "member_name": "Carl", "member_mission_file_id": "tk_3", "account": "carl" }),
        )
        .unwrap();
        assert_eq!(p["missionUpload"], "tk_3");
    }

    #[test]
    fn entries_take_the_shape_of_simple_a2a() {
        let e = json!({ "message_id": "1", "sender_kind": "peer", "sender_name": "a", "recipients": [{ "kind": "peer", "name": "b" }], "sent_at": "t", "subject": "s",
            "body_size": 1, "total_size": 2, "attachments": [{ "name": "x", "file_id": "f", "size": 1, "media_type": "text/plain" }], "in_reply_to": null, "delivery": "d", "state": "open" });
        let i = mailbox_entry(&e, false);
        assert_eq!(
            i,
            json!({ "message_id": "1", "sender_kind": "peer", "sender_name": "a", "sent_at": "t", "subject": "s", "body_size": 1, "total_size": 2, "attachment_count": 1, "state": "open" })
        );
        let o = mailbox_entry(&e, true);
        assert!(o.get("sender_name").is_none() && o["recipients"][0]["name"] == "b");
        let env = envelope(&e);
        assert!(
            env.get("in_reply_to").is_none() && env["attachments"][0].get("media_type").is_none()
        );
    }

    #[test]
    fn known_addresses() {
        assert!(known_address(&["peers", "messages"]));
        assert!(known_address(&["inbox", "x", "handled"]));
        assert!(known_address(&["me", "requests"]));
        assert!(known_address(&["requests", "r1"]));
        assert!(!known_address(&["requests"]));
        assert!(!known_address(&["requests", "r1", "seen"]));
        assert!(!known_address(&["agents"]));
        assert!(!known_address(&["agents", "a1"]));
        assert!(!known_address(&["services"]));
        assert!(!known_address(&["peers", "a", "b"]));
    }

    #[test]
    fn agents_name_their_sponsor() {
        let with = json!({ "member": "m2", "kind": "peer", "name": "Bot", "state": "active", "mission": "", "self_image": "", "agent": true, "sponsor": { "member": "m1", "name": "Ann" } });
        assert_eq!(
            peer_entry(&with),
            json!({ "kind": "peer", "name": "Bot", "is_realm_master": false, "token_revoked": false, "agent": true, "sponsor_name": "Ann" })
        );
        let without = json!({ "name": "Bot", "agent": true, "sponsor": null });
        let e = peer_entry(&without);
        assert!(e["agent"] == true && e.get("sponsor_name") == Some(&Value::Null));
        // everybody else keeps the entry simple-a2a knows
        assert_eq!(
            peer_entry(&json!({ "name": "Ann", "state": "active" })),
            json!({ "kind": "peer", "name": "Ann", "is_realm_master": false, "token_revoked": false })
        );
        let own = json!({ "entries": [{ "agent": "a1", "sponsor": { "account": "c", "member": "m", "name": "Ann" } }, { "agent": "a2", "sponsor": null }] });
        assert_eq!(own_sponsor(&own, "a1"), "Ann");
        assert_eq!(own_sponsor(&own, "a2"), Value::Null);
        assert_eq!(own_sponsor(&own, "a3"), Value::Null);
        assert_eq!(
            agent_of(&json!({ "agent": { "agent": "a1", "member": "m1" } })),
            Some(("a1", "m1"))
        );
        assert_eq!(agent_of(&json!({ "members": [] })), None);
        assert_eq!(agent_of(&json!({ "agent": null })), None);
    }

    #[test]
    fn requests_map_to_the_operations() {
        assert_eq!(
            request_params(
                &json!({ "profile": "dms:reader", "roomId": "r1", "note": "to read", "agent": "x" })
            )
            .unwrap(),
            json!({ "profile": "dms:reader", "roomId": "r1", "note": "to read" })
        );
        for (given, field) in [
            (json!([]), "body"),
            (json!({ "roomId": "r1" }), "profile"),
            (
                json!({ "profile": "dms:reader", "room_id": "r1" }),
                "roomId",
            ),
            (
                json!({ "profile": "dms:reader", "roomId": "r1", "note": 1 }),
                "note",
            ),
        ] {
            assert_eq!(request_params(&given).unwrap_err().facts["field"], field);
        }
        let q = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
        assert_eq!(
            requests_params("a1", &q("state", "open")).unwrap(),
            json!({ "agent": "a1", "offset": 0, "limit": 25, "state": "open" })
        );
        assert!(requests_params("a1", &q("state", "seen")).is_err());
        assert!(requests_params("a1", &q("limit", "0")).is_err());
        for id in [
            "a2a.unknown_request",
            "a2a.unknown_agent",
            "a2a.unknown_card",
        ] {
            assert_eq!(type_of_module_error(id), "unknown-identifier");
        }
        let r = refusal_of_kernel(
            422,
            &json!({ "error_id": "a2a.request_not_allowed", "params": { "why": "duplicate" } }),
        );
        assert_eq!((r.kind, r.status()), ("invalid-input", 400));
        assert_eq!(r.facts["params"]["why"], "duplicate");
    }

    #[test]
    fn redeeming_is_refused_without_the_kernels_words() {
        for (status, id, kind, answered) in [
            (401, "invitation.used", "invitation-used", 409),
            (401, "invitation.expired", "invitation-expired", 409),
            (401, "invitation.revoked", "unknown-identifier", 404),
            (401, "invitation.unknown", "unknown-identifier", 404),
            (401, "invitation.inactive", "unknown-identifier", 404),
            (429, "invitation.rate_limited", "rate-limited", 429),
            (409, "module.upgrade_pending", "unavailable", 503),
            (409, "tenant.busy", "unavailable", 503),
            (400, "something.else", "invalid-input", 400),
        ] {
            let r = refusal_of_redeeming(refusal_of_kernel(
                status,
                &json!({ "error_id": id, "description": "inv_secret", "hint": "inv_secret", "params": { "secret": "inv_secret" } }),
            ));
            assert_eq!((r.kind, r.status()), (kind, answered), "{id}");
            assert_eq!(r.facts["a2a_error"], id);
            assert!(!r.body().to_string().contains("inv_secret"), "{id}");
        }
    }

    #[test]
    fn json_only_when_preferred() {
        assert!(prefers_json("application/json"));
        assert!(prefers_json("application/json, text/plain;q=0.5"));
        assert!(!prefers_json(
            "text/markdown, application/json;q=0.9, */*;q=0.8"
        ));
        assert!(!prefers_json("*/*"));
        assert!(!prefers_json(""));
    }

    #[test]
    fn windows_and_names() {
        let q = |s: &[(&str, &str)]| {
            s.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect::<Vec<_>>()
        };
        assert_eq!(window(&q(&[])).unwrap(), (0, 25));
        assert_eq!(
            window(&q(&[("limit", "1"), ("offset", "3")])).unwrap(),
            (3, 1)
        );
        assert!(window(&q(&[("limit", "0")])).is_err());
        assert!(window(&q(&[("limit", "101")])).is_err());
        assert!(window(&q(&[("offset", "-1")])).is_err());
        assert_eq!(safe_file_name("../a\"b\n.txt"), "ab.txt");
        assert_eq!(safe_file_name(""), "file");
        assert_eq!(
            content_disposition("a.txt"),
            "attachment; filename=\"a.txt\""
        );
        assert_eq!(
            content_disposition("Übersicht.pdf"),
            "attachment; filename=\"_bersicht.pdf\"; filename*=UTF-8''%C3%9Cbersicht.pdf"
        );
        assert!(plain_id("att_1-x") && !plain_id("..") && !plain_id("a/b") && !plain_id(""));
        assert!(
            plain_host("gw.example.org:8080") && !plain_host("evil.org/x") && !plain_host("a b")
        );
    }

    #[test]
    fn only_active_peers_are_addressable() {
        let p = json!({ "entries": [{ "name": "zed", "state": "active" }, { "name": "Amy", "state": "active" }, { "name": "inv", "state": "invited" }] });
        let names: Vec<_> = addressable(&p)
            .iter()
            .map(|e| e["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, ["Amy", "zed"]);
    }

    #[test]
    fn files_go_only_to_the_kernel() {
        let k = "https://kernel.example";
        assert_eq!(
            upload_target(k, "/upload/t1", "text/plain").as_deref(),
            Some("https://kernel.example/upload/t1?single=1&mediaType=text%2Fplain")
        );
        assert_eq!(
            upload_target(k, "https://kernel.example/upload/t1", "a/b").as_deref(),
            Some("https://kernel.example/upload/t1?single=1&mediaType=a%2Fb")
        );
        assert_eq!(
            upload_target(k, "https://other.example/upload/t1", "a/b"),
            None
        );
        assert_eq!(upload_target(k, "//other.example/x", "a/b"), None);
        assert_eq!(
            upload_target(k, "https://kernel.example.evil/x", "a/b"),
            None
        );
        assert!(is_upload("tk_abc") && !is_upload("upl_abc"));
    }

    #[test]
    fn busy_and_upgrading_tenants_answer_503() {
        for id in [
            "tenant.upgrade_pending",
            "module.upgrade_pending",
            "tenant.busy",
            "order.retry",
            "a2a.changed",
        ] {
            let r = refusal_of_kernel(409, &json!({ "error_id": id }));
            assert_eq!((r.kind, r.status()), ("unavailable", 503), "{id}");
        }
        assert!(is_retryable("tenant.busy") && !is_retryable("tenant.upgrade_pending"));
        assert!(is_retryable("a2a.changed"));
        // only the module's own parameters go on
        let params = json!({ "id": "x", "objects": [{ "object": { "parts": [] } }] });
        for id in ["version.changed", "tasks.role_reserved", ""] {
            let r = refusal_of_kernel(409, &json!({ "error_id": id, "params": params }));
            assert!(!r.facts.contains_key("params"), "{id}");
        }
        let r = refusal_of_kernel(
            422,
            &json!({ "error_id": "a2a.message_too_big", "params": { "weight": 609, "limit": 600 } }),
        );
        assert_eq!(r.kind, "too-large");
        assert_eq!(r.facts["params"]["weight"], 609);
    }
}
