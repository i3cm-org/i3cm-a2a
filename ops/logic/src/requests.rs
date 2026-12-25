//! Requests of an agent for a profile at a room, and their decision.
//!
//! An open request carries `tasks:Task`, a decided one `a2a:Decision`: there is no state field. The
//! module's carrier writes both. The assignment an approval gives is written on the sponsor's own
//! handle, so the kernel decides whether the sponsor may give it.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::agents::{self, Agent, Window};
use crate::rooms::SPONSOR;
use crate::{
    ACTIVE, Host, all_ends, attr, attr_str, bad, created, error, expecting, first_ref, has_type,
    is_agent, kernel_error_id, module_room, not_allowed, now, param_str, query_all, required,
    rooms, rules,
};

pub const REQUEST: &str = "a2a:RightsRequest";
pub const DECISION: &str = "a2a:Decision";
pub const TASK: &str = "tasks:Task";
/// Results of a decision.
pub const APPROVED: &str = "approved";
pub const DENIED: &str = "denied";
pub const WITHDRAWN: &str = "withdrawn";
/// The fixed reason of a request denied because the kernel refused the sponsor the assignment.
const SPONSOR_CANNOT_GRANT: &str = "sponsor_cannot_grant";
/// Open requests one agent may hold at most.
const OPEN_PER_AGENT: usize = 20;

/// An open request.
pub struct Open {
    pub id: String,
    pub profile: String,
    pub room: String,
    pub version: Value,
}

/// The objects of all open requests: those that carry a task with the module's role. Asked by the
/// role, so the cost follows what is open and not what was ever requested.
fn open_requests(sys: &dyn Host) -> Result<Vec<Value>, String> {
    query_all(
        sys,
        TASK,
        json!({ "where": format!("role = '{SPONSOR}'"), "references": true, "limit": 500 }),
    )
}

/// The open requests of an agent, read as the carrier.
pub fn open_of(sys: &dyn Host, agent: &str) -> Result<Vec<Open>, String> {
    Ok(open_requests(sys)?
        .iter()
        .filter(|r| first_ref(r, "agent").as_deref() == Some(agent))
        .map(|r| Open {
            id: param_str(r, "id").unwrap_or_default().to_string(),
            profile: attr_str(r, REQUEST, "profile"),
            room: attr_str(r, REQUEST, "roomId"),
            version: r["_version"].clone(),
        })
        .collect())
}

/// The number of open requests per agent.
pub fn open_by_agent(sys: &dyn Host) -> Result<BTreeMap<String, usize>, String> {
    let mut out = BTreeMap::new();
    for r in open_requests(sys)? {
        if let Some(a) = first_ref(&r, "agent") {
            *out.entry(a).or_insert(0) += 1;
        }
    }
    Ok(out)
}

/// An update that writes nothing but the version of a request. It stands before the operations at the
/// ends of its task: with `expectVersions` a request decided meanwhile then refuses the order with
/// `a2a.changed`, and not because the ends are gone with the task.
pub fn hold(request: &str) -> Value {
    json!({ "op": "update", "id": request, "types": { REQUEST: {} } })
}

/// The operations that take the task off an object. Every end of the task is emptied first, also
/// those others filled, because the kernel takes no type off whose ends still hold links.
pub fn task_off(id: &str) -> Vec<Value> {
    let mut ops: Vec<Value> = ["assignees", "editor", "concerns", "escalateTo"]
        .iter()
        .map(|end| json!({ "op": "unlink", "id": id, "end": end }))
        .collect();
    ops.push(json!({ "op": "detach", "id": id, "type": TASK }));
    ops
}

/// The operations that decide an open request: its task comes off and the decision goes on.
pub fn close_ops(request: &str, decision: Value) -> Vec<Value> {
    let mut ops = vec![hold(request)];
    ops.extend(task_off(request));
    ops.push(json!({ "op": "attach", "id": request, "type": DECISION, "values": decision }));
    ops
}

fn unknown_request(id: &str) -> String {
    error(
        "a2a.unknown_request",
        404,
        "no request with this id that you may handle",
        "Call a2a:requests for the requests you see.",
        json!({ "request": id }),
    )
}

fn request_closed(id: &str, description: &str) -> String {
    error(
        "a2a.request_closed",
        409,
        description,
        "Call a2a:requests for the state of the request.",
        json!({ "request": id }),
    )
}

/// A request with its agent, read as the carrier.
fn load(sys: &dyn Host, id: &str) -> Result<Option<(Value, Agent)>, String> {
    let Some(r) = sys.get(id).ok().filter(|o| has_type(o, REQUEST)) else {
        return Ok(None);
    };
    let agent = match first_ref(&r, "agent") {
        Some(a) => agents::load(sys, &a)?,
        None => None,
    };
    Ok(agent.map(|a| (r, a)))
}

/// Asks for a profile at a room, for the agent that calls. The request lies in the agent's room
/// and carries a task for its sponsor. Whether the profile and the room exist is not said here:
/// the kernel decides when the sponsor approves.
pub fn request_rights(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let account = sys.get(&caller.me())?;
    let agent = agents::of_account(sys, &account)?
        .filter(|a| a.state == ACTIVE)
        .ok_or_else(|| {
            not_allowed(
                "only an agent brought in with a2a:addAgent that has joined its team requests rights",
                "Join the team first (a2a:join); any other account gets its rights from a tenant administrator.",
            )
        })?;
    let refused = |why: &str, description: &str| {
        error(
            "a2a.request_not_allowed",
            422,
            description,
            "Pass the name of a profile of another module as <module>:<name>, and the id of a room outside the module a2a.",
            json!({ "why": why }),
        )
    };
    let profile = required(p, "profile")?;
    if !rules::is_profile_name(profile) {
        return Err(refused("bad_profile", "this is no name of a profile"));
    }
    if profile.starts_with("a2a:") {
        return Err(refused(
            "a2a_profile",
            "profiles of the module a2a are not requested: it assigns them itself",
        ));
    }
    let room = required(p, "roomId")?.to_lowercase();
    if !rules::looks_like_uuid(&room) {
        return Err(refused("bad_room", "this is no id of a room"));
    }
    if rooms::is_below(sys, &room, &module_room(sys)?)? {
        return Err(refused(
            "a2a_room",
            "rights in the rooms of the module a2a are not requested",
        ));
    }
    let note = free_text(p, "note")?;
    let open = open_of(sys, &agent.id)?;
    if open.iter().any(|o| o.profile == profile && o.room == room) {
        return Err(refused(
            "duplicate",
            "a request for this profile at this room is open already",
        ));
    }
    if open.len() >= OPEN_PER_AGENT {
        return Err(error(
            "a2a.too_many_requests",
            409,
            "this agent has as many open requests as allowed",
            "Wait for a decision, or withdraw a request with a2a:withdraw.",
            json!({ "max": OPEN_PER_AGENT }),
        ));
    }
    let mut request = json!({ "profile": profile, "roomId": room });
    if let Some(n) = note {
        request["note"] = json!(n);
    }
    // the subject holds checked values only; what the agent wrote stands at the request alone
    let subject = format!("Rights for {}: {profile} at {room}", agent.key);
    let mut ops = vec![
        json!({ "op": "create", "ref": "request", "room": agent.room, "types": {
            REQUEST: request,
            TASK: { "subject": subject, "status": "open", "role": SPONSOR },
        } }),
        json!({ "op": "link", "reference": "a2a:RightsRequest.agent", "from": "request", "to": agent.id }),
        agents::touch(&agent.member, ACTIVE),
    ];
    if let Some(sponsor) = agents::sponsor_of(sys, &agent)? {
        ops.push(json!({ "op": "link", "reference": "tasks:Task.assignees", "from": "request", "to": sponsor }));
    }
    let done = sys.order(&expecting(ops, &[(&agent.member, &agent.version)]))?;
    Ok(json!({ "request": created(&done, "request")? }))
}

/// An optional text people read: at most 2,000 characters, no control characters but line breaks
/// and tabs.
fn free_text(p: &Value, field: &str) -> Result<Option<String>, String> {
    let wrong = |description: &str| {
        bad(
            "a2a.bad_parameters",
            description,
            "Pass plain text without control characters.",
            json!({ "field": field }),
        )
    };
    match p.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(Value::String(s)) => rules::free_text(s, field).map(Some),
        Some(_) => Err(wrong("the text is a string")),
    }
}

/// Whether an error of the kernel refuses an assignment (its creation or its end) for want of
/// rights, or because profile or room are unknown. Anything else, such as a busy tenant, is no
/// answer to the request.
fn refuses_grant(id: &str) -> bool {
    id.starts_with("grant.")
        || matches!(
            id,
            "rights.denied" | "object.not_found" | "room.unknown" | "profile.unknown"
        )
}

fn grant_refused(e: String, request: &str, hint: &str) -> String {
    match kernel_error_id(&e).filter(|id| refuses_grant(id)) {
        Some(kernel) => error(
            "a2a.grant_refused",
            409,
            "the kernel does not let you give or end this right",
            hint,
            json!({ "request": request, "kernel": kernel }),
        ),
        None => e,
    }
}

/// Decides an open request, for the agent's sponsor. An approval creates the assignment on the
/// sponsor's own handle, together with the decision or not at all. When the kernel refuses it,
/// nothing is written; the sponsor then denies with `refused: true`, and the agent reads the fixed
/// reason `sponsor_cannot_grant`.
pub fn decide(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "request")?;
    let wrong = |description: &str, field: &str| {
        bad(
            "a2a.bad_parameters",
            description,
            "Pass result \"approved\" or \"denied\", with a reason if you like; refused: true only with \"denied\" and without a reason.",
            json!({ "field": field }),
        )
    };
    let result = required(p, "result")?;
    if result != APPROVED && result != DENIED {
        return Err(wrong("result is \"approved\" or \"denied\"", "result"));
    }
    let refused = match p.get("refused") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(wrong("refused is true or false", "refused")),
    };
    let mut reason = free_text(p, "reason")?;
    if refused {
        if result == APPROVED || reason.is_some() {
            return Err(wrong(
                "refused: true goes only with \"denied\" and without a reason",
                "refused",
            ));
        }
        reason = Some(SPONSOR_CANNOT_GRANT.to_string());
    }
    let (r, agent) = load(sys, id)?.ok_or_else(|| unknown_request(id))?;
    let account = match &agent.account {
        Some(a) if agents::sponsor_of(sys, &agent)?.as_deref() == Some(caller.me().as_str()) => a,
        _ => return Err(unknown_request(id)),
    };
    if agent.removed() {
        return Err(agents::agent_removed(&agent.id));
    }
    if !has_type(&r, TASK) {
        return Err(request_closed(id, "this request is decided already"));
    }
    let mut decision = json!({ "result": result, "decidedAt": now(caller)? });
    if let Some(t) = reason {
        decision["reason"] = json!(t);
    }
    if result == APPROVED {
        let profile = attr_str(&r, REQUEST, "profile");
        let room = attr_str(&r, REQUEST, "roomId");
        let done = caller
            .order(&Value::Array(rooms::assignment_ops(
                "grant",
                &profile,
                account,
                &room,
            )))
            .map_err(|e| {
                grant_refused(
                    e,
                    id,
                    "Nothing is written. Deny the request with result \"denied\" and refused: true, or ask a tenant administrator.",
                )
            })?;
        decision["assignmentId"] = json!(created(&done, "grant")?);
    }
    sys.order(&expecting(close_ops(id, decision), &[(id, &r["_version"])]))?;
    Ok(json!({ "request": id, "result": result }))
}

/// Takes back an open request, for the agent that made it.
pub fn withdraw(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "request")?;
    let (r, _) = load(sys, id)?
        .filter(|(_, a)| a.account.as_deref() == Some(caller.me().as_str()))
        .ok_or_else(|| unknown_request(id))?;
    if !has_type(&r, TASK) {
        return Err(request_closed(id, "this request is decided already"));
    }
    let decision = json!({ "result": WITHDRAWN, "decidedAt": now(caller)? });
    sys.order(&expecting(close_ops(id, decision), &[(id, &r["_version"])]))?;
    Ok(json!({ "request": id, "result": WITHDRAWN }))
}

/// Ends the assignment an approved request gave, for the agent's sponsor or an administrator and on
/// the caller's own handle: the kernel decides who may end it. The request stays as it is.
pub fn revoke_rights(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "request")?;
    let (r, agent) = load(sys, id)?.ok_or_else(|| unknown_request(id))?;
    if agents::sponsor_of(sys, &agent)?.as_deref() != Some(caller.me().as_str())
        && !agents::is_admin(caller, sys)?
    {
        return Err(unknown_request(id));
    }
    let assignment = attr_str(&r, DECISION, "assignmentId");
    if attr_str(&r, DECISION, "result") != APPROVED || assignment.is_empty() {
        return Err(request_closed(id, "this request was not approved"));
    }
    caller
        .order(&json!([{ "op": "delete", "id": assignment }]))
        .map_err(|e| {
            // the kernel answers the same for an assignment that ended and for one the caller
            // may neither end nor read
            if kernel_error_id(&e).as_deref() == Some("object.not_found") {
                error(
                    "a2a.not_ended",
                    409,
                    "the assignment has ended already, or you may not end it",
                    "A tenant administrator can check the assignments of the agent's account.",
                    json!({ "request": id }),
                )
            } else {
                grant_refused(e, id, "Ask a tenant administrator to end the assignment.")
            }
        })?;
    Ok(json!({ "request": id }))
}

/// The state of a request: `open`, or the result of its decision.
fn state_of(r: &Value) -> String {
    if has_type(r, DECISION) {
        attr_str(r, DECISION, "result")
    } else {
        "open".to_string()
    }
}

/// The requests the caller sees, newest first: an agent its own, a person those of the agents they
/// sponsor, an administrator all.
pub fn requests(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let (offset, limit) = rules::window(p)?;
    let state = param_str(p, "state").filter(|s| !s.is_empty());
    if state.is_some_and(|s| !["open", APPROVED, DENIED, WITHDRAWN].contains(&s)) {
        return Err(bad(
            "a2a.bad_state",
            "state is \"open\", \"approved\", \"denied\", \"withdrawn\" or absent",
            "Leave it out to list every request.",
            json!({}),
        ));
    }
    let me = caller.me();
    let is_agent = is_agent(&sys.get(&me)?);
    let admin = !is_agent && agents::is_admin(caller, sys)?;
    // an administrator needs no profile of the module: after the check the carrier reads
    let reader = if admin { sys } else { caller };
    let mut seen = Seen {
        sys,
        me: &me,
        is_agent,
        admin,
        agents: BTreeMap::new(),
    };
    let wanted = param_str(p, "agent").filter(|a| !a.is_empty());
    if let Some(a) = wanted
        && !seen.sees(a)?
    {
        return Err(agents::unknown_agent(a));
    }
    let mut window = Window::new(offset, limit);
    if let Some(agent) = wanted {
        // the end lists the requests in the order they were linked, that is oldest first; each is
        // read only as far as the window goes
        for id in all_ends(reader, agent, "requests")?.iter().rev() {
            if window.full() {
                break;
            }
            if state.is_none() && window.skip() {
                continue;
            }
            let mut r = reader.get(id)?;
            r["id"] = json!(id);
            if state.is_some_and(|s| s != state_of(&r)) || (state.is_some() && window.skip()) {
                continue;
            }
            window.push(seen.entry(caller, &r, agent));
        }
        return Ok(json!({ "entries": window.entries }));
    }
    let mut found = query_all(
        reader,
        REQUEST,
        json!({ "where": "", "references": true, "limit": 100 }),
    )?;
    found.sort_by(|a, b| {
        crate::created_at(b)
            .cmp(&crate::created_at(a))
            .then_with(|| b["id"].as_str().cmp(&a["id"].as_str()))
    });
    for r in &found {
        if window.full() {
            break;
        }
        let agent = first_ref(r, "agent").unwrap_or_default();
        if state.is_some_and(|s| s != state_of(r)) || !seen.sees(&agent)? || window.skip() {
            continue;
        }
        window.push(seen.entry(caller, r, &agent));
    }
    Ok(json!({ "entries": window.entries }))
}

/// The agents met while listing requests, each looked up once.
struct Seen<'a> {
    sys: &'a dyn Host,
    me: &'a str,
    is_agent: bool,
    admin: bool,
    /// Per agent: whether it is the caller's own (as the agent, or as its sponsor), and whether it
    /// is removed. `None` when there is no such agent.
    agents: BTreeMap<String, Option<(bool, bool)>>,
}

impl Seen<'_> {
    fn sees(&mut self, agent: &str) -> Result<bool, String> {
        if !self.agents.contains_key(agent) {
            let known = match agents::load(self.sys, agent)? {
                Some(a) if self.is_agent => {
                    Some((a.account.as_deref() == Some(self.me), a.removed()))
                }
                Some(a) => {
                    let sponsor = agents::sponsor_of(self.sys, &a)?;
                    Some((sponsor.as_deref() == Some(self.me), a.removed()))
                }
                None => None,
            };
            self.agents.insert(agent.to_string(), known);
        }
        Ok(self.agents[agent].is_some_and(|(own, _)| own || self.admin))
    }

    fn entry(&self, caller: &dyn Host, r: &Value, agent: &str) -> Value {
        let (own, removed) = self.agents[agent].unwrap_or((false, true));
        let state = state_of(r);
        let assignment = attr(r, DECISION, "assignmentId").and_then(Value::as_str);
        // not readable means ended or hidden from the caller, which cannot be told apart
        let effective = (state == APPROVED && assignment.is_some_and(|a| caller.get(a).is_ok()))
            .then_some(true);
        json!({
            "request": r["id"], "agent": agent,
            "profile": attr(r, REQUEST, "profile"), "roomId": attr(r, REQUEST, "roomId"), "note": attr(r, REQUEST, "note"),
            "state": state, "decidedAt": attr(r, DECISION, "decidedAt"), "reason": attr(r, DECISION, "reason"),
            "assignmentId": assignment, "effective": effective,
            "may": {
                "decide": !self.is_agent && own && !removed && state == "open",
                "withdraw": self.is_agent && own && state == "open",
                "revokeRights": !self.is_agent && state == APPROVED,
            },
        })
    }
}
