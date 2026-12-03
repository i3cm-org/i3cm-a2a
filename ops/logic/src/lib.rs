//! Operations of the a2a module: teams, members and messages between agents and people, with the
//! sender set by the kernel's identity. The kernel is reached through [`Host`]; the WebAssembly
//! component (`../component`) implements it on the kernel's connection.

pub mod rules;

use rules::{Attach, Limits};
use serde_json::{Value, json};

/// What the module needs from the kernel, on one identity (the caller, or the module's carrier).
pub trait Host {
    /// The account this handle acts as.
    fn me(&self) -> String;
    fn get(&self, id: &str) -> Result<Value, String>;
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String>;
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String>;
    fn order(&self, ops: &Value) -> Result<Value, String>;
    fn text(&self, id: &str, text_type: &str) -> Result<String, String>;
    fn may(&self, id: &str, art: &str) -> Result<bool, String>;
    /// Milliseconds since 1970-01-01 UTC.
    fn now_ms(&self) -> i64;
}

/// An error as the kernel expects it from module code.
pub fn error(id: &str, status: u16, description: &str, hint: &str, params: Value) -> String {
    json!({ "error_id": id, "description": description, "hint": hint, "params": params, "status": status }).to_string()
}

fn bad(id: &str, description: &str, hint: &str, params: Value) -> String {
    error(id, 400, description, hint, params)
}

// ---------------------------------------------------------------------------------------------
// Reading objects as the kernel answers them

/// An attribute of an object as `get` answers it (`parts[].attributes`).
pub fn attr<'a>(obj: &'a Value, t: &str, name: &str) -> Option<&'a Value> {
    obj.get("parts")?.as_array()?.iter().find(|p| p.get("type").and_then(Value::as_str) == Some(t))?.get("attributes")?.get(name)
}

fn attr_str(obj: &Value, t: &str, name: &str) -> String {
    attr(obj, t, name).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// The first id at a reference end of an object as `get` answers it.
pub fn first_ref(obj: &Value, end: &str) -> Option<String> {
    obj.get("references")?.get(end)?.as_array()?.first()?.as_str().map(String::from)
}

fn has_type(obj: &Value, t: &str) -> bool {
    obj.get("types").and_then(Value::as_array).is_some_and(|ts| ts.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(t) || x.as_str() == Some(t)))
}

/// All ids at a reference end, paged through.
fn all_ends(h: &dyn Host, id: &str, end: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    loop {
        let page = h.ends(id, end, out.len() as u32, 500)?;
        let n = page.len();
        out.extend(page);
        if n < 500 {
            return Ok(out);
        }
    }
}

fn param_str<'a>(p: &'a Value, name: &str) -> Option<&'a str> {
    p.get(name).and_then(Value::as_str)
}

fn required<'a>(p: &'a Value, name: &str) -> Result<&'a str, String> {
    param_str(p, name).filter(|s| !s.is_empty()).ok_or_else(|| bad("a2a.missing_parameter", "a parameter is missing", "Pass it as a string.", json!({ "name": name })))
}

// ---------------------------------------------------------------------------------------------
// Members and accounts

/// A member read as the module's carrier, checked to belong to the caller.
struct Me {
    id: String,
    name: String,
    team: String,
}

fn own_member(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Me, String> {
    let id = required(p, "member")?;
    let obj = sys.get(id).ok().filter(|o| has_type(o, "a2a:Member"));
    let not_yours = || error("a2a.not_your_member", 404, "no member of yours with this id", "Call a2a:me for the members of your account.", json!({ "member": id }));
    let obj = obj.ok_or_else(not_yours)?;
    if first_ref(&obj, "account").as_deref() != Some(caller.me().as_str()) {
        return Err(not_yours());
    }
    let team = first_ref(&obj, "team").ok_or_else(not_yours)?;
    Ok(Me { id: id.to_string(), name: attr_str(&obj, "a2a:Member", "name"), team })
}

/// An account by id or login, read as the carrier.
fn account(sys: &dyn Host, given: &str) -> Result<(String, Value), String> {
    let unknown = || error("a2a.unknown_account", 404, "no account with this id or login", "Ask a tenant administrator for the account of the agent or person.", json!({ "account": given }));
    if rules::looks_like_uuid(given) {
        if let Ok(obj) = sys.get(given) {
            if is_account(&obj) {
                return Ok((given.to_string(), obj));
            }
        }
    }
    if given.contains(['\'', '\\']) {
        return Err(unknown());
    }
    // `login` belongs to the supertype `base:Account`: compare it with an expression, which sees
    // the parts of supertypes, rather than with `equals`, which sees the type's own attributes
    for t in ["base:AgentAccount", "base:PersonAccount"] {
        let found = sys.query(t, &json!({ "where": format!("login = '{given}'"), "limit": 1 }))?;
        let first = found.get("items").and_then(Value::as_array).and_then(|a| a.first());
        if let Some(id) = first.and_then(|o| o.get("id")).and_then(Value::as_str) {
            let obj = sys.get(id)?;
            return Ok((id.to_string(), obj));
        }
    }
    Err(unknown())
}

fn is_account(obj: &Value) -> bool {
    ["base:AgentAccount", "base:PersonAccount", "base:DroneAccount"].iter().any(|t| has_type(obj, t))
}

/// An agent (or drone) account is member of one team at most; a person may be in several.
fn check_one_member(sys: &dyn Host, account_id: &str, account_obj: &Value) -> Result<(), String> {
    if has_type(account_obj, "base:PersonAccount") {
        return Ok(());
    }
    let members = all_ends(sys, account_id, "a2aMembers")?;
    if let Some(existing) = members.first() {
        return Err(error("a2a.agent_already_member", 409, "this agent account is already member of a team", "Give the agent an account of its own for each team it joins.", json!({ "account": account_id, "member": existing })));
    }
    Ok(())
}

fn member_key_taken(sys: &dyn Host, key: &str) -> Result<bool, String> {
    let found = sys.query("a2a:Member", &json!({ "equals": { "key": key } }))?;
    Ok(found.as_array().is_some_and(|a| !a.is_empty()))
}

// ---------------------------------------------------------------------------------------------
// Operations that write (as the carrier)

/// Creates a team with its first member. A caller creates one for its own account; for another
/// account it must be able to write that account (a tenant administrator).
pub fn create_team(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let name = rules::name(required(p, "name")?, "name")?;
    let member_name = rules::name(required(p, "memberName")?, "memberName")?;
    let mission = rules::mission(param_str(p, "mission").unwrap_or(""))?;
    let me = caller.me();
    let (account_id, account_obj) = account(sys, param_str(p, "account").unwrap_or(&me))?;
    if account_id != me && !caller.may(&account_id, "write")? {
        return Err(error("a2a.not_allowed", 404, "you may create a team only for your own account", "Leave out `account`, or ask a tenant administrator.", json!({ "account": account_id })));
    }
    check_one_member(sys, &account_id, &account_obj)?;
    let team_key = rules::key(&name);
    let found = sys.query("a2a:Team", &json!({ "equals": { "key": team_key } }))?;
    if found.as_array().is_some_and(|a| !a.is_empty()) {
        return Err(error("a2a.name_taken", 409, "a team with this name exists", "Choose another name.", json!({ "name": name })));
    }
    let member_key = format!("{team_key}/{}", rules::key(&member_name));
    let ops = json!([
        { "op": "create", "ref": "team", "room": "a2a", "types": { "a2a:Team": { "name": name, "key": team_key } } },
        { "op": "create", "ref": "member", "room": "a2a", "types": { "a2a:Member": { "name": member_name, "key": member_key, "mission": mission } } },
        { "op": "link", "reference": "a2a:Member.team", "from": "member", "to": "team" },
        { "op": "link", "reference": "a2a:Member.account", "from": "member", "to": account_id },
    ]);
    let done = sys.order(&ops)?;
    Ok(json!({ "team": done["team"], "member": done["member"], "name": name, "memberName": member_name }))
}

/// Adds a member to the inviter's team, bound to an existing account (made by a tenant
/// administrator, with its token). Everybody in a team may invite.
pub fn invite(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = own_member(caller, sys, p)?;
    let name = rules::name(required(p, "name")?, "name")?;
    let mission = rules::mission(required(p, "mission")?)?;
    let (account_id, account_obj) = account(sys, required(p, "account")?)?;
    check_one_member(sys, &account_id, &account_obj)?;
    let team = sys.get(&me.team)?;
    let key = format!("{}/{}", attr_str(&team, "a2a:Team", "key"), rules::key(&name));
    if member_key_taken(sys, &key)? {
        return Err(error("a2a.name_taken", 409, "this name is taken in the team", "Choose another name; names stay taken for good.", json!({ "name": name })));
    }
    let ops = json!([
        { "op": "create", "ref": "member", "room": "a2a", "types": { "a2a:Member": { "name": name, "key": key, "mission": mission } } },
        { "op": "link", "reference": "a2a:Member.team", "from": "member", "to": me.team },
        { "op": "link", "reference": "a2a:Member.account", "from": "member", "to": account_id },
    ]);
    let done = sys.order(&ops)?;
    Ok(json!({ "member": done["member"], "name": name, "team": me.team }))
}

/// Sends a message to members of the sender's team. An empty `to` means everybody else in the
/// team at this moment. Message, body, attachments and one delivery per recipient are written in
/// one order, so either all of it lies there or nothing.
pub fn send(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = own_member(caller, sys, p)?;
    let limits = Limits::default();
    let subject = rules::subject(required(p, "subject")?, &limits)?;
    let body = param_str(p, "body").unwrap_or("");
    rules::body(body, &limits)?;
    let to: Vec<String> = match p.get("to") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().map(|v| v.as_str().map(String::from).ok_or_else(|| bad("a2a.bad_recipient", "recipients are names", "Pass `to` as a list of names.", json!({})))).collect::<Result<_, _>>()?,
        Some(_) => return Err(bad("a2a.bad_recipient", "recipients are a list of names", "Pass `to` as a list; an empty list means everybody else in the team.", json!({}))),
    };
    let attachments = rules::attachments(p.get("attachments"), &limits)?;

    // the team's members, read as the carrier
    let mut members = Vec::new();
    for id in all_ends(sys, &me.team, "members")? {
        let m = sys.get(&id)?;
        members.push(rules::Peer { id: id.clone(), name: attr_str(&m, "a2a:Member", "name"), account: first_ref(&m, "account").unwrap_or_default() });
    }
    let resolved = rules::resolve(&to, &me.id, &members)?;
    if resolved.len() > limits.recipients {
        return Err(bad("a2a.too_many_recipients", "too many recipients for one message", "Send to fewer at a time.", json!({ "max": limits.recipients, "given": resolved.len() })));
    }
    let mut warnings = Vec::new();
    if resolved.is_empty() {
        warnings.push(json!({ "warning_id": "a2a.nobody_else", "description": "you are alone in your team: the message reached nobody", "hint": "Invite somebody first, then send." }));
    }

    // what the caller refers to must be readable by the caller
    let reply_to = param_str(p, "inReplyTo").filter(|s| !s.is_empty());
    if let Some(r) = reply_to {
        readable_message(caller, r)?;
    }
    for a in &attachments {
        if let Attach::Message { id, .. } = a {
            readable_message(caller, id)?;
        }
    }

    let sent_at = rules::timestamp(caller.now_ms());
    let body_size = body.len() as i64;
    let names: Vec<&str> = resolved.iter().map(|m| m.name.as_str()).collect();
    let mut ops = vec![
        json!({ "op": "create", "ref": "m", "room": "a2a", "types": { "a2a:Message": {
            "subject": subject, "sentAt": sent_at, "senderName": me.name, "recipientNames": names,
            "bodySize": body_size, "totalSize": body_size } } }),
        json!({ "op": "text", "id": "m", "textType": "a2a:body", "content": body }),
        json!({ "op": "link", "reference": "a2a:Message.team", "from": "m", "to": me.team }),
        json!({ "op": "link", "reference": "a2a:Message.sender", "from": "m", "to": me.id }),
        json!({ "op": "link", "reference": "a2a:Message.senderAccount", "from": "m", "to": caller.me() }),
    ];
    if let Some(r) = reply_to {
        ops.push(json!({ "op": "link", "reference": "a2a:Message.inReplyTo", "from": "m", "to": r }));
    }
    for (i, r) in resolved.iter().enumerate() {
        let d = format!("d{i}");
        ops.push(json!({ "op": "create", "ref": d, "room": "a2a", "types": { "a2a:Delivery": { "state": "open" } } }));
        ops.push(json!({ "op": "link", "reference": "a2a:Delivery.message", "from": d, "to": "m" }));
        ops.push(json!({ "op": "link", "reference": "a2a:Delivery.recipient", "from": d, "to": r.id }));
        ops.push(json!({ "op": "link", "reference": "a2a:Delivery.account", "from": d, "to": r.account }));
    }
    let mut files = Vec::new();
    for (i, a) in attachments.iter().enumerate() {
        let r = format!("a{i}");
        ops.push(json!({ "op": "create", "ref": r, "room": "a2a", "types": { "a2a:Attachment": { "name": a.name(), "position": i } } }));
        ops.push(json!({ "op": "link", "reference": "a2a:Attachment.message", "from": r, "to": "m" }));
        match a {
            Attach::Message { id, .. } => ops.push(json!({ "op": "link", "reference": "a2a:Attachment.ref", "from": r, "to": id })),
            Attach::File { name, upload, media_type } => {
                ops.push(json!({ "op": "content", "id": r, "mediaType": media_type, "filename": name, "upload": upload }));
                files.push(r);
            }
        }
    }
    let done = sys.order(&Value::Array(ops))?;
    let message = done["m"].as_str().unwrap_or_default().to_string();
    if !files.is_empty() {
        let mut total = body_size;
        for r in &files {
            if let Some(id) = done[r].as_str() {
                total += sys.get(id)?.get("content").and_then(|c| c.get("size")).and_then(Value::as_i64).unwrap_or(0);
            }
        }
        sys.order(&json!([{ "op": "update", "id": message, "types": { "a2a:Message": { "totalSize": total } } }]))?;
    }
    let recipients: Vec<Value> = resolved.iter().map(|m| json!({ "kind": "peer", "name": m.name })).collect();
    Ok(json!({ "message_id": message, "sent_at": sent_at, "recipients": recipients, "warnings": warnings }))
}

fn readable_message(caller: &dyn Host, id: &str) -> Result<(), String> {
    let ok = caller.get(id).ok().is_some_and(|o| has_type(&o, "a2a:Message"));
    if ok { Ok(()) } else { Err(error("a2a.unknown_message", 404, "no message with this id that you may read", "Refer only to messages you sent or received.", json!({ "message": id }))) }
}

/// Sets what the member says it does.
pub fn set_self_image(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = own_member(caller, sys, p)?;
    let text = rules::mission(param_str(p, "selfImage").unwrap_or(""))?;
    sys.order(&json!([{ "op": "update", "id": me.id, "types": { "a2a:Member": { "selfImage": text } } }]))?;
    Ok(json!({ "member": me.id, "selfImage": text }))
}

/// Marks a delivery of the member as handled (by delivery id, or by the id of the message).
/// Handled deliveries leave the filter `a2a:inbox`. Repeating it changes nothing.
pub fn mark_handled(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = own_member(caller, sys, p)?;
    let mut handled = Vec::new();
    let ids: Vec<String> = match p.get("ids") {
        Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        _ => vec![required(p, "id")?.to_string()],
    };
    let mine = all_ends(sys, &me.id, "deliveries")?;
    let mut ops = Vec::new();
    let now = rules::timestamp(caller.now_ms());
    for id in &ids {
        let delivery = if mine.contains(id) {
            Some(id.clone())
        } else {
            // a message id: find its delivery to this member
            let of_message = sys.ends(id, "deliveries", 0, 500).unwrap_or_default();
            of_message.into_iter().find(|d| mine.contains(d))
        };
        let Some(d) = delivery else {
            return Err(error("a2a.unknown_delivery", 404, "no delivery of yours with this id", "Pass the id of a delivery or of a message from your inbox.", json!({ "id": id })));
        };
        let obj = sys.get(&d)?;
        if attr_str(&obj, "a2a:Delivery", "state") != "handled" {
            ops.push(json!({ "op": "update", "id": d, "types": { "a2a:Delivery": { "state": "handled", "handledAt": now } } }));
        }
        handled.push(d);
    }
    if !ops.is_empty() {
        sys.order(&Value::Array(ops))?;
    }
    Ok(json!({ "handled": handled }))
}

/// Before-hook on every write to the module's objects: only the module's carrier writes them.
pub fn guard(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    if caller.me() == sys.me() {
        return Ok(json!({}));
    }
    Err(error("a2a.read_only", 422, "objects of the a2a module are written only by its operations", "Use a2a:send, a2a:invite, a2a:createTeam, a2a:setSelfImage or a2a:markHandled.", json!({ "on": p.get("on"), "type": p.get("type"), "id": p.get("id") })))
}

// ---------------------------------------------------------------------------------------------
// Data sources (as the caller, read only)

/// The members of the caller's account, with their teams.
pub fn me(caller: &dyn Host, _p: &Value) -> Result<Value, String> {
    let found = caller.query("a2a:Member", &json!({ "where": "account = %me", "limit": 500 }))?;
    let mut out = Vec::new();
    for item in found.get("items").and_then(Value::as_array).cloned().unwrap_or_default() {
        let Some(id) = item.get("id").and_then(Value::as_str) else { continue };
        let m = caller.get(id)?;
        out.push(member_entry(caller, id, &m)?);
    }
    Ok(json!({ "account": caller.me(), "members": out }))
}

fn member_entry(h: &dyn Host, id: &str, m: &Value) -> Result<Value, String> {
    let team_id = first_ref(m, "team");
    let team_name = match &team_id {
        Some(t) => h.get(t).map(|t| attr_str(&t, "a2a:Team", "name")).unwrap_or_default(),
        None => String::new(),
    };
    Ok(json!({
        "member": id, "kind": "peer", "name": attr_str(m, "a2a:Member", "name"),
        "team": team_id, "team_name": team_name,
        "mission": attr(m, "a2a:Member", "mission"), "self_image": attr(m, "a2a:Member", "selfImage"),
    }))
}

/// The others in the member's team.
pub fn peers(caller: &dyn Host, p: &Value) -> Result<Value, String> {
    let (id, m) = readable_own_member(caller, p)?;
    let team = first_ref(&m, "team").unwrap_or_default();
    let mut out = Vec::new();
    for other in all_ends(caller, &team, "members")? {
        if other == id {
            continue;
        }
        let o = caller.get(&other)?;
        out.push(json!({ "member": other, "kind": "peer", "name": attr_str(&o, "a2a:Member", "name"),
            "mission": attr(&o, "a2a:Member", "mission"), "self_image": attr(&o, "a2a:Member", "selfImage") }));
    }
    Ok(json!({ "entries": out }))
}

fn readable_own_member(caller: &dyn Host, p: &Value) -> Result<(String, Value), String> {
    let id = required(p, "member")?;
    let m = caller.get(id).ok().filter(|m| has_type(m, "a2a:Member") && first_ref(m, "account").as_deref() == Some(caller.me().as_str()));
    m.map(|m| (id.to_string(), m)).ok_or_else(|| error("a2a.not_your_member", 404, "no member of yours with this id", "Call a2a:me for the members of your account.", json!({ "member": id })))
}

/// A window over the member's inbox, newest first: envelopes with the delivery and its state.
/// `state: "open"` lists only deliveries not yet handled.
pub fn inbox(caller: &dyn Host, p: &Value) -> Result<Value, String> {
    let (id, _) = readable_own_member(caller, p)?;
    let (offset, limit) = rules::window(p)?;
    let only_open = param_str(p, "state") == Some("open");
    let mut ids = all_ends(caller, &id, "deliveries")?;
    ids.reverse();
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for d in ids {
        let delivery = caller.get(&d)?;
        let state = attr_str(&delivery, "a2a:Delivery", "state");
        if only_open && state != "open" {
            continue;
        }
        if skipped < offset {
            skipped += 1;
            continue;
        }
        if out.len() >= limit {
            break;
        }
        let Some(message) = first_ref(&delivery, "message") else { continue };
        let mut e = envelope(caller, &message)?;
        e["delivery"] = json!(d);
        e["state"] = json!(state);
        out.push(e);
    }
    Ok(json!({ "entries": out }))
}

/// A window over what the member sent, newest first.
pub fn outbox(caller: &dyn Host, p: &Value) -> Result<Value, String> {
    let (id, _) = readable_own_member(caller, p)?;
    let (offset, limit) = rules::window(p)?;
    let mut ids = all_ends(caller, &id, "sent")?;
    ids.reverse();
    let out: Result<Vec<Value>, String> = ids.iter().skip(offset).take(limit).map(|m| envelope(caller, m)).collect();
    Ok(json!({ "entries": out? }))
}

/// The envelope of a message the caller may read; with `body: true` the body as well.
pub fn message(caller: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "id")?;
    readable_message(caller, id)?;
    let mut e = envelope(caller, id)?;
    if p.get("body").and_then(Value::as_bool) == Some(true) {
        e["body"] = json!(caller.text(id, "a2a:body").unwrap_or_default());
    }
    Ok(e)
}

/// Envelope fields in the shape of simple-a2a (`sender_kind`, `sender_name`, `recipients`, …).
pub fn envelope(h: &dyn Host, id: &str) -> Result<Value, String> {
    let m = h.get(id)?;
    let t = "a2a:Message";
    let recipients: Vec<Value> = attr(&m, t, "recipientNames").and_then(Value::as_array).cloned().unwrap_or_default().into_iter().map(|n| json!({ "kind": "peer", "name": n })).collect();
    let mut attachments = Vec::new();
    for a in all_ends(h, id, "attachments")? {
        let obj = h.get(&a)?;
        let name = attr_str(&obj, "a2a:Attachment", "name");
        let position = attr(&obj, "a2a:Attachment", "position").and_then(Value::as_i64).unwrap_or(0);
        let entry = match first_ref(&obj, "ref") {
            Some(r) => {
                let size = h.get(&r).ok().and_then(|o| attr(&o, t, "totalSize").and_then(Value::as_i64));
                json!({ "name": name, "message_id": r, "size": size, "position": position })
            }
            None => {
                let c = obj.get("content");
                json!({ "name": name, "file_id": a, "size": c.and_then(|c| c.get("size")), "media_type": c.and_then(|c| c.get("mediaType")), "position": position })
            }
        };
        attachments.push(entry);
    }
    attachments.sort_by_key(|a| a["position"].as_i64().unwrap_or(0));
    for a in attachments.iter_mut() {
        if let Some(o) = a.as_object_mut() {
            o.remove("position");
        }
    }
    Ok(json!({
        "message_id": id,
        "sender_kind": "peer",
        "sender_name": attr(&m, t, "senderName"),
        "recipients": recipients,
        "sent_at": attr(&m, t, "sentAt").and_then(Value::as_str).map(rules::utc_z),
        "subject": attr(&m, t, "subject"),
        "body_size": attr(&m, t, "bodySize"),
        "total_size": attr(&m, t, "totalSize"),
        "attachments": attachments,
        "in_reply_to": first_ref(&m, "inReplyTo"),
    }))
}

#[cfg(test)]
mod tests;
