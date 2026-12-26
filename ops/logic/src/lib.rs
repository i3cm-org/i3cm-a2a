//! Operations of the a2a module: teams, members and messages between agents and people, with the
//! sender set by the kernel's identity. Rights come from rooms: a room per team, a mailbox room per
//! member below it (see [`rooms`]). The kernel is reached through [`Host`]; the WebAssembly
//! component (`../component`) implements it on the kernel's connection.

pub mod agents;
pub mod cards;
pub mod check;
pub mod migrate;
pub mod release;
pub mod requests;
pub mod rooms;
pub mod rules;

use rooms::{MAILBOX, MODULE_ROOM, TEAM_READER};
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
    /// The bytes of a pickup ticket (`tk_…`), without using it up.
    fn upload(&self, ticket: &str) -> Result<Vec<u8>, String>;
    /// A fresh pickup ticket for the content of an object the identity may read.
    fn content_ticket(&self, id: &str) -> Result<String, String>;
    /// The module's rooms in the tenant as `{name: id}`.
    fn rooms(&self) -> Result<Value, String>;
    /// Milliseconds since 1970-01-01 UTC, or an error if the clock cannot be read.
    fn now_ms(&self) -> Result<i64, String>;

    // The agent accounts the module makes for a person. The functions that write work on the
    // carrier's handle only, and a failed one ends the whole operation, also when it is caught.
    /// A new agent account named `name` in `room`, sponsored by the person who asks; its id.
    fn create_agent_account(&self, name: &str, room: &str) -> Result<String, String>;
    /// A redemption code as `{invitation, secret, expires}`; the secret is told once.
    fn issue_redeem_code(&self, account: &str, ttl_minutes: u32) -> Result<Value, String>;
    fn deactivate_account(&self, account: &str) -> Result<(), String>;
    /// Ends every token and every open code of the account; how many tokens were valid.
    fn revoke_tokens(&self, account: &str) -> Result<u32, String>;
    /// `{account, active, sponsor, redeemedAt, attemptsAfterUse, tokens, tokenExpires, lastUsed}`.
    fn account_info(&self, account: &str) -> Result<Value, String>;
    fn set_sponsor(&self, account: &str, sponsor: &str) -> Result<(), String>;
}

/// An error as the kernel expects it from module code.
pub fn error(id: &str, status: u16, description: &str, hint: &str, params: Value) -> String {
    json!({ "error_id": id, "description": description, "hint": hint, "params": params, "status": status }).to_string()
}

fn bad(id: &str, description: &str, hint: &str, params: Value) -> String {
    error(id, 400, description, hint, params)
}

/// Members of a team at most: everybody else in a full team is within the recipient limit.
pub fn team_limit() -> usize {
    Limits::default().recipients + 1
}

/// Active members (teams) one account may hold at most.
const MEMBERS_PER_ACCOUNT: usize = 20;
/// Open invitations one account may hold at most; declining frees one.
const INVITATIONS_PER_ACCOUNT: usize = 20;

/// States of a member.
const INVITED: &str = "invited";
const ACTIVE: &str = "active";
const LEFT: &str = "left";
/// Ids `markHandled` takes in one call.
const HANDLED_PER_CALL: usize = 100;

// ---------------------------------------------------------------------------------------------
// Reading objects as the kernel answers them

/// An attribute of an object as `get` answers it (`parts[].attributes`).
pub fn attr<'a>(obj: &'a Value, t: &str, name: &str) -> Option<&'a Value> {
    obj.get("parts")?
        .as_array()?
        .iter()
        .find(|p| p.get("type").and_then(Value::as_str) == Some(t))?
        .get("attributes")?
        .get(name)
}

fn attr_str(obj: &Value, t: &str, name: &str) -> String {
    attr(obj, t, name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The first id at a reference end of an object as `get` answers it.
pub fn first_ref(obj: &Value, end: &str) -> Option<String> {
    refs(obj, end).into_iter().next()
}

/// The ids at a reference end of an object as `get` answers it (at most 100 per end).
pub fn refs(obj: &Value, end: &str) -> Vec<String> {
    obj.get("references")
        .and_then(|r| r.get(end))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

pub fn has_type(obj: &Value, t: &str) -> bool {
    obj.get("types")
        .and_then(Value::as_array)
        .is_some_and(|ts| {
            ts.iter()
                .any(|x| x.get("type").and_then(Value::as_str) == Some(t))
        })
}

/// All ids at a reference end, paged through. A page may be shorter than asked while more
/// follow (the kernel leaves out what the handle cannot read after paging), so this pages by
/// fixed steps until a page comes back empty. A page of nothing but unreadable targets would end
/// it early; the module reads only ends whose targets the handle reads in full.
pub fn all_ends(h: &dyn Host, id: &str, end: &str) -> Result<Vec<String>, String> {
    const PAGE: u32 = 500;
    let mut out = Vec::new();
    let mut offset = 0u32;
    loop {
        let page = h.ends(id, end, offset, PAGE)?;
        if page.is_empty() {
            return Ok(out);
        }
        out.extend(page);
        offset += PAGE;
    }
}

/// All objects of a query with a `where` expression, paged by key.
fn query_all(h: &dyn Host, t: &str, filter: Value) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    let mut f = filter;
    loop {
        let page = h.query(t, &f)?;
        out.extend(
            page.get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
        );
        match page.get("next").and_then(Value::as_str) {
            Some(next) => f["after"] = json!(next),
            None => return Ok(out),
        }
    }
}

fn param_str<'a>(p: &'a Value, name: &str) -> Option<&'a str> {
    p.get(name).and_then(Value::as_str)
}

fn required<'a>(p: &'a Value, name: &str) -> Result<&'a str, String> {
    param_str(p, name).filter(|s| !s.is_empty()).ok_or_else(|| {
        bad(
            "a2a.missing_parameter",
            "a parameter is missing",
            "Pass it as a string.",
            json!({ "name": name }),
        )
    })
}

/// A text given inline (`field`) or as a pickup ticket (`upload_field`), never both. The ticket is
/// read, not used up, as UTF-8.
fn text_param(
    caller: &dyn Host,
    p: &Value,
    field: &str,
    upload_field: &str,
    max_bytes: usize,
) -> Result<Option<String>, String> {
    let inline = match p.get(field) {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => {
            return Err(bad(
                "a2a.bad_text",
                "the text is a string",
                "Pass it as text.",
                json!({ "field": field }),
            ));
        }
    };
    let handle = param_str(p, upload_field).filter(|h| !h.is_empty());
    match (inline, handle) {
        (Some(_), Some(_)) => Err(bad(
            "a2a.bad_text",
            "give the text inline or as an upload, not both",
            "Leave out one of the two.",
            json!({ "field": field, "upload": upload_field }),
        )),
        (Some(t), None) => Ok(Some(t)),
        (None, None) => Ok(None),
        (None, Some(h)) => {
            let bytes = caller
                .upload(h)
                .map_err(|e| match kernel_error_id(&e).as_deref() {
                    Some("module.content_too_large") => bad(
                        "a2a.too_long",
                        "the text is longer than allowed",
                        "Shorten it.",
                        json!({ "field": upload_field, "max": max_bytes }),
                    ),
                    Some("ticket.invalid") | None => unknown_upload(),
                    Some(_) => e,
                })?;
            if bytes.len() > max_bytes {
                return Err(bad(
                    "a2a.too_long",
                    "the text is longer than allowed",
                    "Shorten it.",
                    json!({ "field": upload_field, "bytes": bytes.len(), "max": max_bytes }),
                ));
            }
            String::from_utf8(bytes).map(Some).map_err(|_| {
                bad(
                    "a2a.bad_text",
                    "the upload is not UTF-8 text",
                    "Upload the text as UTF-8.",
                    json!({ "field": upload_field }),
                )
            })
        }
    }
}

/// A pickup ticket that is unknown, used or expired.
fn unknown_upload() -> String {
    error(
        "a2a.unknown_upload",
        404,
        "no valid pickup ticket under this name",
        "Upload the file again (POST /v1/upload-tokens, then the upload address) and pass the new ticket.",
        json!({}),
    )
}

/// The answer to a caller who may not do this at all; it tells nothing about what exists.
fn not_allowed(description: &str, hint: &str) -> String {
    error("a2a.not_allowed", 404, description, hint, json!({}))
}

/// An error of an order as the module's handles pass it on. When a version differs, the kernel adds
/// the present state of the objects as the writing account reads them. That is the carrier, which reads
/// more than the caller, so only ids and versions go on. The module answers with an id of its own: for
/// an error under the kernel's id the kernel puts its original back, with the objects.
pub fn order_error(e: String) -> String {
    if kernel_error_id(&e).as_deref() != Some("version.changed") {
        return e;
    }
    let mut params = serde_json::from_str::<Value>(&e)
        .map(|v| v["params"].clone())
        .unwrap_or_default();
    let objects = params.get_mut("objects").and_then(Value::as_array_mut);
    for o in objects.into_iter().flatten() {
        if let Some(o) = o.as_object_mut() {
            o.remove("object");
        }
    }
    error(
        "a2a.changed",
        409,
        "something this operation had read changed before it wrote",
        "Nothing is written. Repeat the call.",
        params,
    )
}

/// Order operations that apply only while the named objects still have the versions read before.
/// The kernel compares versions only of objects the same order writes.
fn expecting(ops: Vec<Value>, versions: &[(&str, &Value)]) -> Value {
    let expected: serde_json::Map<String, Value> = versions
        .iter()
        .map(|(id, v)| (id.to_string(), (*v).clone()))
        .collect();
    json!({ "ops": ops, "expectVersions": expected })
}

/// The id of an object an order created under a local name.
fn created(done: &Value, local: &str) -> Result<String, String> {
    param_str(done, local)
        .map(String::from)
        .ok_or_else(|| format!("the order did not create {local}"))
}

/// The id of the module's room `a2a`.
fn module_room(sys: &dyn Host) -> Result<String, String> {
    sys.rooms()?
        .get(MODULE_ROOM)
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| "the module's room a2a is missing in this tenant".to_string())
}

/// The room a team lies in (its team room; `a2a` for a team of version 0.1 not yet moved).
fn team_room(sys: &dyn Host, team: &str) -> Result<String, String> {
    rooms::only_room(&sys.get(team)?, team)
}

/// The mailbox room of a member, read as the carrier.
fn mailbox_room(sys: &dyn Host, member: &str, team_room: &str) -> Result<String, String> {
    rooms::mailbox_below(sys, &sys.get(member)?, member, team_room)
}

fn now(h: &dyn Host) -> Result<String, String> {
    let ms = h.now_ms()?;
    // before 2020: the clock is not set
    if ms < 1_577_836_800_000 {
        return Err(error(
            "a2a.no_clock",
            422,
            "the module cannot read the time",
            "Report this to the tenant administrator.",
            json!({}),
        ));
    }
    Ok(rules::timestamp(ms))
}

// ---------------------------------------------------------------------------------------------
// Members and accounts

/// A member read as the module's carrier, checked to belong to the caller.
struct Me {
    id: String,
    name: String,
    team: String,
    state: String,
    key: String,
    version: Value,
}

impl Me {
    /// `None` for a member without its team, which the module never writes.
    fn of(id: &str, obj: &Value) -> Option<Me> {
        let t = "a2a:Member";
        Some(Me {
            id: id.to_string(),
            name: attr_str(obj, t, "name"),
            team: first_ref(obj, "team")?,
            state: attr_str(obj, t, "state"),
            key: attr_str(obj, t, "key"),
            version: obj["_version"].clone(),
        })
    }
}

fn own_member(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Me, String> {
    let id = required(p, "member")?;
    let not_yours = || {
        error(
            "a2a.not_your_member",
            404,
            "no member of yours with this id",
            "Call a2a:me for the members of your account.",
            json!({ "member": id }),
        )
    };
    let obj = sys
        .get(id)
        .ok()
        .filter(|o| has_type(o, "a2a:Member"))
        .ok_or_else(not_yours)?;
    if first_ref(&obj, "account").as_deref() != Some(caller.me().as_str()) {
        return Err(not_yours());
    }
    Me::of(id, &obj).ok_or_else(not_yours)
}

/// An object whose version the operation relies on, read twice: the kernel reads the version of an
/// object after its attributes, so those of a single read may be older than the version beside them.
fn settled(sys: &dyn Host, id: &str) -> Result<Value, String> {
    let version = sys.get(id)?["_version"].clone();
    let mut o = sys.get(id)?;
    o["_version"] = version;
    Ok(o)
}

/// The caller's member, which has to be active (joined, not left).
fn active_member(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Me, String> {
    let me = own_member(caller, sys, p)?;
    match me.state.as_str() {
        ACTIVE => Ok(me),
        INVITED => Err(error(
            "a2a.not_joined",
            409,
            "this member has not joined its team yet",
            "Call a2a:join with this member first, or a2a:leave to decline.",
            json!({ "member": me.id }),
        )),
        _ => Err(error(
            "a2a.left",
            409,
            "this member has left its team",
            "Ask a member of the team to invite you again under another name.",
            json!({ "member": me.id }),
        )),
    }
}

/// The answer for an account that is unknown, or that the caller learns nothing about.
fn unknown_account(given: &str) -> String {
    error(
        "a2a.unknown_account",
        404,
        "no agent or person account with this id or login",
        "Ask a tenant administrator for the account of the agent or person.",
        json!({ "account": given }),
    )
}

/// The error of an operation about an account: `a2a.unknown_account` when the kernel missed an object, or
/// refused a link to a deleted one, and somebody deleted the account meanwhile, else what it was.
fn unless_gone(sys: &dyn Host, given: &str, e: String) -> String {
    let id = kernel_error_id(&e);
    if !matches!(id.as_deref(), Some("object.not_found" | "object.deleted")) {
        return e;
    }
    let unknown = unknown_account(given);
    match account(sys, given) {
        Err(now) if now == unknown => unknown,
        _ => e,
    }
}

/// An agent or person account by id or login, read as the carrier. Not the carrier itself.
fn account(sys: &dyn Host, given: &str) -> Result<(String, Value), String> {
    let found = if rules::looks_like_uuid(given) {
        sys.get(given)
            .ok()
            .filter(|o| is_account(o) && !deleted(o))
            .map(|o| (given.to_string(), o))
    } else if given.contains(['\'', '\\']) {
        None
    } else {
        // `login` belongs to the supertype `base:Account`: an expression sees the parts of
        // supertypes, `equals` only the type's own attributes
        let mut hit = None;
        for t in ["base:AgentAccount", "base:PersonAccount"] {
            let page = sys.query(
                t,
                &json!({ "where": format!("login = '{given}'"), "references": true, "limit": 1 }),
            )?;
            if let Some(item) = page
                .get("items")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .cloned()
                && let Some(id) = item.get("id").and_then(Value::as_str)
            {
                hit = Some((id.to_string(), item));
                break;
            }
        }
        hit
    };
    match found {
        Some((id, _)) if id == sys.me() => Err(unknown_account(given)),
        Some(f) => Ok(f),
        None => Err(unknown_account(given)),
    }
}

/// Whether the running order deleted the object: since 0.13.0-beta.2 the kernel goes on answering it there.
fn deleted(obj: &Value) -> bool {
    obj.get("deleted").and_then(Value::as_bool) == Some(true)
}

fn is_account(obj: &Value) -> bool {
    ["base:AgentAccount", "base:PersonAccount"]
        .iter()
        .any(|t| has_type(obj, t))
}

/// Which of the two an account is ([`is_account`]).
fn account_type(obj: &Value) -> &'static str {
    if has_type(obj, "base:AgentAccount") {
        "base:AgentAccount"
    } else {
        "base:PersonAccount"
    }
}

fn is_agent(obj: &Value) -> bool {
    !has_type(obj, "base:PersonAccount")
}

/// A member an account holds.
struct Held {
    id: String,
    state: String,
    team: String,
}

/// The members of an account with their state and team, read as the carrier.
fn members_of(sys: &dyn Host, account_id: &str) -> Result<Vec<Held>, String> {
    let mut out = Vec::new();
    for id in all_ends(sys, account_id, "a2aMembers")? {
        let m = sys.get(&id)?;
        out.push(Held {
            state: attr_str(&m, "a2a:Member", "state"),
            team: first_ref(&m, "team").unwrap_or_default(),
            id,
        });
    }
    Ok(out)
}

fn count(held: &[Held], state: &str) -> usize {
    held.iter().filter(|h| h.state == state).count()
}

// Values of `slot`, unique in the tenant, so that the kernel refuses a second member even when two
// calls race: the active member of an agent account holds the account's slot (one team), every
// other member that has not left holds the slot of its team and account (once per team).
fn agent_slot(account_id: &str) -> String {
    format!("agent:{account_id}")
}
fn team_slot(team_id: &str, account_id: &str) -> String {
    format!("team:{team_id}:{account_id}")
}
fn left_slot(member_id: &str) -> String {
    format!("left:{member_id}")
}

fn too_many_invitations() -> String {
    error(
        "a2a.too_many_invitations",
        409,
        "this account holds as many open invitations as allowed",
        "Ask the account to join or decline its invitations first.",
        json!({ "max": INVITATIONS_PER_ACCOUNT }),
    )
}

fn too_many_members() -> String {
    error(
        "a2a.too_many_members",
        409,
        "this account is active in as many teams as allowed",
        "Leave a team you no longer need.",
        json!({ "max": MEMBERS_PER_ACCOUNT }),
    )
}

fn agent_already_member() -> String {
    error(
        "a2a.agent_already_member",
        409,
        "this agent account is already an active member of a team",
        "Give the agent an account of its own for each team, or let it leave its team first.",
        json!({}),
    )
}

// ---------------------------------------------------------------------------------------------
// Operations that write (as the carrier)

/// Creates a team with its first member, in one order: the team room below `a2a`, the team's
/// group, the team, the member, its mailbox room, and the assignments `a2a:teamReader` (group at
/// the team room) and `a2a:mailbox` (account at the mailbox room). Only callers with
/// `a2a:founder` start teams. A caller creates one for its own account, whose member is active at
/// once and joins the group; for another account it must be able to write that account (a tenant
/// administrator), and that account's member is invited until the account joins.
pub fn create_team(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = caller.me();
    let of = param_str(p, "account").unwrap_or(&me);
    found_team(caller, sys, p).map_err(|e| unless_gone(sys, of, e))
}

fn found_team(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let name = rules::name(required(p, "name")?, "name")?;
    let member_name = rules::name(required(p, "memberName")?, "memberName")?;
    let mission = rules::mission(param_str(p, "mission").unwrap_or(""), "mission")?;
    let me = caller.me();
    let not_allowed = |given: &str| {
        error(
            "a2a.not_allowed",
            404,
            "you may not start a team here",
            "Ask a tenant administrator for the profile a2a:founder; a team for another account needs the right to write that account.",
            json!({ "account": given }),
        )
    };
    let a2a = module_room(sys)?;
    if !caller.may(&a2a, "create@a2a:Founding")? {
        return Err(not_allowed(""));
    }
    // teams are started by people: an agent or drone account is refused even if it was given
    // the founder profile (the profile is meant for persons, which the kernel does not enforce)
    if is_agent(&sys.get(&me)?) {
        return Err(not_allowed(""));
    }
    let (account_id, account_obj) = match param_str(p, "account").filter(|a| *a != me) {
        None => (me.clone(), caller.get(&me)?),
        Some(given) => {
            // one answer for "no such account" and "not yours", so that the call reveals nothing
            let (id, obj) = account(sys, given).map_err(|_| not_allowed(given))?;
            // the caller's own login names the caller. The right counts at the account's own type: another
            // module may have attached a type, such as a task, that the caller may not write. A login may
            // name a drone, which is no account of either type
            if id != me
                && !(is_account(&obj)
                    && caller.may(&id, &format!("write@{}", account_type(&obj)))?)
            {
                return Err(not_allowed(given));
            }
            (id, obj)
        }
    };
    // teams are for agent and person accounts; anything else gets the same answer as an unknown
    // or foreign account, so that the call tells nothing about what exists
    if !is_account(&account_obj) {
        return Err(not_allowed(param_str(p, "account").unwrap_or("")));
    }
    if agents::of_module(&account_obj) {
        return Err(rooms::not_invitable_agent());
    }
    let agent = is_agent(&account_obj);
    let own = account_id == me;
    let held = members_of(sys, &account_id)?;
    if own && agent && count(&held, ACTIVE) > 0 {
        return Err(agent_already_member());
    }
    if own && count(&held, ACTIVE) >= MEMBERS_PER_ACCOUNT {
        return Err(too_many_members());
    }
    if !own && count(&held, INVITED) >= INVITATIONS_PER_ACCOUNT {
        return Err(too_many_invitations());
    }
    let team_key = rules::key(&name);
    let found = sys.query("a2a:Team", &json!({ "equals": { "key": team_key } }))?;
    if found.as_array().is_some_and(|a| !a.is_empty()) {
        return Err(error(
            "a2a.name_taken",
            409,
            "a team with this name exists",
            "Choose another name; names stay taken for good.",
            json!({ "name": name }),
        ));
    }
    let member_key = format!("{team_key}/{}", rules::key(&member_name));
    // the team's id is known only after its creation: the first slot names the team by its key
    let (state, first_slot) = match (own, agent) {
        (true, true) => (ACTIVE, agent_slot(&account_id)),
        _ => (
            if own { ACTIVE } else { INVITED },
            team_slot(&format!("key:{team_key}"), &account_id),
        ),
    };
    let mut ops = vec![
        rooms::room_op("tr", &team_key, MODULE_ROOM),
        rooms::group_op("g", &rooms::group_name(&team_key), "tr"),
        json!({ "op": "create", "ref": "team", "room": "tr", "types": { "a2a:Team": { "name": name, "key": team_key } } }),
        json!({ "op": "create", "ref": "member", "room": "tr", "types": { "a2a:Member": { "name": member_name, "key": member_key, "mission": mission, "state": state, "slot": first_slot, "teamName": name } } }),
        json!({ "op": "link", "reference": "a2a:Member.team", "from": "member", "to": "team" }),
        json!({ "op": "link", "reference": "a2a:Member.account", "from": "member", "to": account_id }),
        rooms::room_op("mb", &member_key, "tr"),
        json!({ "op": "place", "id": "member", "room": "mb" }),
    ];
    ops.extend(rooms::assignment_ops("ar", TEAM_READER, "g", "tr"));
    // a team deleted past the hooks left its members' names taken
    let done = sys.order(&Value::Array(ops)).map_err(|e| {
        if held_by_deleted(&e) {
            name_taken(&member_name)
        } else {
            e
        }
    })?;
    // the mailbox assignment of the member's account and its membership each in an order of its
    // own, in the same operation: only a refusal of such an order says that the kernel gives the
    // account no rights
    sys.order(&Value::Array(rooms::assignment_ops(
        "am",
        MAILBOX,
        &account_id,
        "mb",
    )))
    .map_err(rooms::account_order_error)?;
    if state == ACTIVE {
        sys.order(&Value::Array(rooms::membership_ops(
            "gm",
            "g",
            &account_id,
            "tr",
        )))
        .map_err(rooms::account_order_error)?;
    }
    if !first_slot.starts_with("agent:") {
        // now that the team has its id: the slot every later check uses
        let (team, member) = (
            done["team"].as_str().unwrap_or_default(),
            done["member"].as_str().unwrap_or_default(),
        );
        sys.order(&json!([{ "op": "update", "id": member, "types": { "a2a:Member": { "slot": team_slot(team, &account_id) } } }]))?;
    }
    Ok(
        json!({ "team": done["team"], "member": done["member"], "name": name, "memberName": member_name, "state": state }),
    )
}

/// Invites an existing account (made by a tenant administrator, with its token) into the
/// inviter's team. The new member is `invited` until the account joins with `join`; it may also
/// decline with `leave`. It gets its mailbox room at once, so the invitee reads its own member
/// (with the team's name), but not the team and its other members before it joins. Every active
/// member may invite.
pub fn invite(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let of = param_str(p, "account").unwrap_or_default();
    invite_account(caller, sys, p).map_err(|e| unless_gone(sys, of, e))
}

fn invite_account(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = active_member(caller, sys, p)?;
    let name = rules::name(required(p, "name")?, "name")?;
    let mission =
        text_param(caller, p, "mission", "missionUpload", 16 * 1024)?.ok_or_else(|| {
            bad(
                "a2a.missing_parameter",
                "a parameter is missing",
                "Pass `mission`, or `missionUpload` with a pickup ticket.",
                json!({ "name": "mission" }),
            )
        })?;
    let mission = rules::mission(&mission, "mission")?;
    let (account_id, account_obj) = account(sys, required(p, "account")?)?;
    // an agent brought in with `addAgent` belongs to the member it was made for, also once removed or
    // released
    if agents::of_module(&account_obj) {
        return Err(rooms::not_invitable_agent());
    }
    let held = members_of(sys, &account_id)?;
    if held.iter().any(|h| h.team == me.team && h.state != LEFT) {
        return Err(error(
            "a2a.already_in_team",
            409,
            "this account is already member of the team or invited to it",
            "Call a2a:peers for the members of your team.",
            json!({}),
        ));
    }
    if count(&held, INVITED) >= INVITATIONS_PER_ACCOUNT {
        return Err(too_many_invitations());
    }
    refuse_full_team(sys, &me.team)?;
    let team_key = me.key.split('/').next().unwrap_or_default().to_string();
    let key = format!("{team_key}/{}", rules::key(&name));
    let taken = sys.query("a2a:Member", &json!({ "equals": { "key": key } }))?;
    if taken.as_array().is_some_and(|a| !a.is_empty()) {
        return Err(name_taken(&name));
    }
    let team_obj = sys.get(&me.team)?;
    let team_name = attr_str(&team_obj, "a2a:Team", "name");
    let tr = team_room(sys, &me.team)?;
    let ops = vec![
        json!({ "op": "create", "ref": "member", "room": tr, "types": { "a2a:Member": { "name": name, "key": key, "mission": mission, "state": INVITED, "slot": team_slot(&me.team, &account_id), "teamName": team_name } } }),
        json!({ "op": "link", "reference": "a2a:Member.team", "from": "member", "to": me.team }),
        json!({ "op": "link", "reference": "a2a:Member.account", "from": "member", "to": account_id }),
        rooms::room_op("mb", &key, &tr),
        json!({ "op": "place", "id": "member", "room": "mb" }),
    ];
    let done = sys.order(&Value::Array(ops)).map_err(|e| {
        if held_by_deleted(&e) {
            name_taken(&name)
        } else if kernel_error_id(&e).is_some_and(|id| id.ends_with("not_unique")) {
            error(
                "a2a.already_in_team",
                409,
                "this account is already member of the team or invited to it",
                "Call a2a:peers for the members of your team.",
                json!({}),
            )
        } else {
            e
        }
    })?;
    // the mailbox of the invited account in an order of its own, in the same operation: only a
    // refusal of this order says that the kernel gives the account no rights
    let grants = rooms::assignment_ops("am", MAILBOX, &account_id, "mb");
    sys.order(&Value::Array(grants))
        .map_err(rooms::account_order_error)?;
    Ok(json!({ "member": done["member"], "name": name, "team": me.team, "state": INVITED }))
}

fn name_taken(name: &str) -> String {
    error(
        "a2a.name_taken",
        409,
        "this name is taken in the team",
        "Choose another name; names stay taken for good.",
        json!({ "name": name }),
    )
}

/// Whether an error of the kernel says that a deleted object still holds a value: only the name key
/// of a member is held that way (`@identifying`).
fn held_by_deleted(e: &str) -> bool {
    kernel_error_id(e).as_deref() == Some("value.not_unique")
        && serde_json::from_str::<Value>(e).is_ok_and(|v| v["params"]["deleted"] == json!(true))
}

/// Refuses a team that holds as many members as allowed (those that left do not count).
fn refuse_full_team(sys: &dyn Host, team: &str) -> Result<(), String> {
    let mut in_team = 0;
    for id in all_ends(sys, team, "members")? {
        if attr_str(&sys.get(&id)?, "a2a:Member", "state") != LEFT {
            in_team += 1;
        }
    }
    if in_team >= team_limit() {
        return Err(error(
            "a2a.team_full",
            409,
            "the team has as many members as allowed",
            "Start another team for further members.",
            json!({ "max": team_limit() }),
        ));
    }
    Ok(())
}

/// Accepts an invitation: the member becomes active, its account joins the team's group (and so
/// reads the team and its members), and it receives messages from then on. An agent brought in with
/// `addAgent` joins only as the member it was made for.
pub fn join(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = own_member(caller, sys, p)?;
    let account_id = caller.me();
    let account_obj = sys.get(&account_id)?;
    if agents::of_account(sys, &account_obj)?.is_some_and(|a| a.member != me.id) {
        return Err(not_allowed(
            "this agent belongs to another member and joins only as that one",
            "Call a2a:me: agent.member names the member to join with.",
        ));
    }
    match me.state.as_str() {
        ACTIVE => return Ok(json!({ "member": me.id, "state": ACTIVE })),
        LEFT => {
            return Err(error(
                "a2a.left",
                409,
                "this member has left its team",
                "Ask a member of the team to invite you again under another name.",
                json!({ "member": me.id }),
            ));
        }
        _ => {}
    }
    let agent = is_agent(&account_obj);
    let held = members_of(sys, &account_id)?;
    if agent && held.iter().any(|h| h.state == ACTIVE && h.id != me.id) {
        return Err(agent_already_member());
    }
    if count(&held, ACTIVE) >= MEMBERS_PER_ACCOUNT {
        return Err(too_many_members());
    }
    let new_slot = if agent {
        agent_slot(&account_id)
    } else {
        team_slot(&me.team, &account_id)
    };
    let team_key = me.key.split('/').next().unwrap_or_default().to_string();
    let tr = team_room(sys, &me.team)?;
    let group = rooms::team_group(sys, &team_key, &tr)?;
    let mut ops = vec![
        json!({ "op": "update", "id": me.id, "types": { "a2a:Member": { "state": ACTIVE, "slot": new_slot } } }),
    ];
    ops.extend(rooms::membership_ops("gm", &group, &account_id, &tr));
    // a member that left or was removed meanwhile does not come back
    sys.order(&expecting(ops, &[(&me.id, &me.version)]))
        .map_err(|e| {
            if kernel_error_id(&e).is_some_and(|id| id.ends_with("not_unique")) {
                agent_already_member()
            } else if rooms::refuses_account(&e) {
                // an account delegated to an agent of a person joins nothing
                rooms::not_invitable()
            } else {
                e
            }
        })?;
    Ok(json!({ "member": me.id, "state": ACTIVE }))
}

/// What ends the membership of an account in one team. Nothing of it is written yet.
pub(crate) struct Ending {
    /// The member has left. Its name stays taken.
    pub update: Value,
    /// The deliveries of cards nobody will answer any more: their tasks come off, the cards stay readable.
    pub asked: Vec<cards::Delivered>,
    /// The deletions that take the account out of the team's group and end what it holds as a sponsor there.
    pub ends: Vec<Value>,
}

/// How a member leaves its team, by itself or because its account is released.
pub(crate) fn end_membership(sys: &dyn Host, me: &Me, account: &str) -> Result<Ending, String> {
    let mut ends = Vec::new();
    if me.state == ACTIVE {
        ends = rooms::membership_end_ops(sys, &me.key, &me.team, account)?;
    }
    for id in rooms::sponsoring(sys, account, &[&me.team])? {
        ends.push(json!({ "op": "delete", "id": id }));
    }
    Ok(Ending {
        update: json!({ "op": "update", "id": me.id, "types": { "a2a:Member": { "state": LEFT, "slot": left_slot(&me.id) } } }),
        asked: cards::open_tasks_of(sys, &me.id)?,
        ends,
    })
}

/// Leaves the team, or declines an invitation. The account leaves the team's group, so it no
/// longer reads the team and its members; its mailbox stays readable, and nothing more arrives.
/// The member keeps its name and its history. Repeating it changes nothing.
///
/// A person who sponsors an agent of the team stays until the agent is removed or passed on, and
/// stops reading the mail and the requests of the removed ones by leaving, also of those without an account.
/// An agent brought in with `addAgent` does not leave: its sponsor removes it. The open cards of somebody who leaves stay unanswered.
pub fn leave(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = own_member(caller, sys, p)?;
    let account_id = caller.me();
    if agents::of_account(sys, &sys.get(&account_id)?)?.is_some_and(|a| a.member == me.id) {
        return Err(not_allowed(
            "an agent does not leave its team by itself",
            "Its sponsor or a tenant administrator removes it with a2a:removeAgent.",
        ));
    }
    if me.state != LEFT {
        let held: Vec<Value> = agents::sponsored_in_team(sys, &account_id, &me.team)?
            .iter()
            .filter(|a| !a.removed())
            .map(|a| json!({ "id": a.id, "name": a.name }))
            .collect();
        if !held.is_empty() {
            return Err(agents::sponsor_has_agents(held));
        }
        let ending = end_membership(sys, &me, &account_id)?;
        let mut ops = vec![ending.update];
        for d in &ending.asked {
            ops.extend(d.update_ops(None, true));
        }
        ops.extend(ending.ends);
        // a member that joined meanwhile is in the team's group, which `ops` would not know
        let mut versions = vec![(me.id.as_str(), &me.version)];
        versions.extend(ending.asked.iter().map(|d| (d.id.as_str(), &d.version)));
        sys.order(&expecting(ops, &versions))?;
    }
    Ok(json!({ "member": me.id, "state": LEFT }))
}

/// The `error_id` of an error the kernel answered as JSON.
fn kernel_error_id(e: &str) -> Option<String> {
    // the kernel may also answer plain text
    serde_json::from_str::<Value>(e)
        .ok()?
        .get("error_id")?
        .as_str()
        .map(String::from)
}

/// Sends a message to active members of the sender's team. An empty `to` means every other active
/// member at this moment. Message, body, attachments and one delivery per recipient are written in
/// one order, so either all of it lies there or nothing.
///
/// Who received a card and replies to it answers all its open questions with the message, unless
/// `query` says that it only asks back; an empty `to` then means the asker (and, unless it asks back,
/// those who get the answers as well), never the whole team.
pub fn send(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = active_member(caller, sys, p)?;
    let limits = Limits::default();
    let subject = rules::subject(required(p, "subject")?, &limits)?;
    if p.get("body")
        .is_some_and(|b| !b.is_null() && !b.is_string())
    {
        return Err(bad(
            "a2a.bad_body",
            "the body is a string",
            "Pass the body as Markdown text.",
            json!({}),
        ));
    }
    let body_owned =
        text_param(caller, p, "body", "bodyUpload", limits.body_bytes)?.unwrap_or_default();
    let body = body_owned.as_str();
    rules::body(body, &limits)?;
    let to: Vec<String> = match p.get("to") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| {
                v.as_str().map(String::from).ok_or_else(|| {
                    bad(
                        "a2a.bad_recipient",
                        "recipients are names",
                        "Pass `to` as a list of names.",
                        json!({}),
                    )
                })
            })
            .collect::<Result<_, _>>()?,
        Some(_) => {
            return Err(bad(
                "a2a.bad_recipient",
                "recipients are a list of names",
                "Pass `to` as a list; an empty list means everybody else in the team.",
                json!({}),
            ));
        }
    };
    if to.len() > limits.recipients {
        return Err(bad(
            "a2a.too_many_recipients",
            "too many recipients for one message",
            "Send to fewer at a time, or to everybody with an empty list.",
            json!({ "max": limits.recipients, "given": to.len() }),
        ));
    }
    let attachments = rules::attachments(p.get("attachments"), &limits)?;

    let members = active_peers(sys, &me.team)?;
    let reply_to = param_str(p, "inReplyTo").filter(|s| !s.is_empty());
    // what a message of the recipient of a card means for the card
    let reply = cards::reply(caller, sys, p, &me, reply_to)?;
    let mut warnings = Vec::new();
    let resolved = match &reply {
        None => rules::resolve(&to, &me.id, &members)?,
        Some(r) => r.recipients(sys, &to, &me.id, &members, &mut warnings)?,
    };
    if resolved.len() > limits.recipients {
        return Err(bad(
            "a2a.too_many_recipients",
            "too many recipients for one message",
            "Send to fewer at a time.",
            json!({ "max": limits.recipients, "given": resolved.len() }),
        ));
    }
    if resolved.is_empty() && to.is_empty() && reply.is_none() {
        warnings.push(json!({ "warning_id": "a2a.nobody_else", "description": "nobody else in your team is active: the message reached nobody", "hint": "Invite somebody first, then send." }));
    } else if resolved.is_empty() && !to.is_empty() {
        warnings.push(json!({ "warning_id": "a2a.only_yourself", "description": "you named only yourself: the message reached nobody", "hint": "Name the recipients, or pass an empty list for everybody else." }));
    }
    let parts = match &reply {
        Some(r) => r.answers(body)?,
        None => Vec::new(),
    };

    // every part lies in the sender's mailbox and in each recipient's
    // (messages passed on count as well; they are added once their rooms are known)
    rooms::check_weight(resolved.len(), attachments.len() + parts.len(), 0)?;

    // what the caller refers to must be a message of the same team the caller may read
    // (a card received by this member is one)
    if let (Some(r), None) = (reply_to, &reply) {
        team_message(caller, r, &me.team)?;
    }
    let sent_at = now(caller)?;
    let mut draft = Draft::new(&me, &subject, body, &sent_at, &resolved);
    draft.attachments = &attachments;
    if let Some(r) = reply_to {
        draft.links.push(("a2a:Message.inReplyTo", r.to_string()));
    }
    let answered = reply.as_ref().filter(|r| r.answers).map(|r| r.open_keys());
    if let Some(r) = reply.as_ref().filter(|r| r.answers) {
        r.card.settle(&mut draft, true)?;
    }
    draft.parts = parts;
    let message = draft.post(caller, sys)?;
    let mut answer = json!({ "message_id": message, "sent_at": rules::utc_z(&sent_at), "recipients": recipients(&resolved), "warnings": warnings });
    if let Some(keys) = answered {
        answer["answered"] = json!(keys);
    }
    Ok(answer)
}

/// The active members of a team, read as the carrier (a team holds at most `team_limit()` members
/// that have not left).
fn active_peers(sys: &dyn Host, team: &str) -> Result<Vec<rules::Peer>, String> {
    let mut members = Vec::new();
    for id in all_ends(sys, team, "members")? {
        let m = sys.get(&id)?;
        if attr_str(&m, "a2a:Member", "state") == ACTIVE {
            members.push(rules::Peer {
                id: id.clone(),
                name: attr_str(&m, "a2a:Member", "name"),
                account: first_ref(&m, "account").unwrap_or_default(),
            });
        }
    }
    Ok(members)
}

/// The recipients as an answer names them.
fn recipients(to: &[rules::Peer]) -> Vec<Value> {
    to.iter()
        .map(|m| json!({ "kind": "peer", "name": m.name }))
        .collect()
}

/// `a2a:Message.senderKind` of a message that a person's own account sent.
const PERSON: &str = "person";

/// How the deliveries of a message come into being.
#[derive(Clone, Copy, PartialEq)]
enum Deliver {
    /// Open, as every ordinary message.
    Open,
    /// Open, with a task of the recipient: the message asks questions.
    Task,
    /// Handled already: the message only notes something and wakes nobody.
    Handled,
}

/// A part of a message besides its attachments: a question of a card, or an answer.
struct Part {
    of_type: &'static str,
    values: Value,
    /// The question an answer belongs to.
    question: Option<String>,
}

/// A message about to be written, with everything that is written along with it in the same order.
struct Draft<'a> {
    me: &'a Me,
    subject: &'a str,
    body: &'a str,
    sent_at: &'a str,
    to: &'a [rules::Peer],
    attachments: &'a [Attach],
    /// The values of `a2a:Card`, when the message is a card.
    card: Option<Value>,
    parts: Vec<Part>,
    /// References of the message besides its team and sender.
    links: Vec<(&'static str, String)>,
    deliver: Deliver,
    /// Updates that stand first in the order, always in the same sequence (the member asked, then
    /// deliveries of cards), so that two operations at the same person never wait for each other.
    first: Vec<Value>,
    /// The versions these updates rely on.
    expected: Vec<(String, Value)>,
}

impl<'a> Draft<'a> {
    fn new(
        me: &'a Me,
        subject: &'a str,
        body: &'a str,
        sent_at: &'a str,
        to: &'a [rules::Peer],
    ) -> Draft<'a> {
        Draft {
            me,
            subject,
            body,
            sent_at,
            to,
            attachments: &[],
            card: None,
            parts: Vec::new(),
            links: Vec::new(),
            deliver: Deliver::Open,
            first: Vec::new(),
            expected: Vec::new(),
        }
    }

    /// Writes the message in one order, and answers its id: created in the sender's mailbox, placed
    /// with its parts into every recipient's, with one delivery each.
    fn post(self, caller: &dyn Host, sys: &dyn Host) -> Result<String, String> {
        let team = &self.me.team;
        let prepared = prepare(caller, sys, team, self.attachments)?;
        let tr = team_room(sys, team)?;
        let own_box = mailbox_room(sys, &self.me.id, &tr)?;
        let mut boxes = Vec::new();
        for r in self.to {
            boxes.push(mailbox_room(sys, &r.id, &tr)?);
        }
        // a message passed on goes, with its parts, into every recipient's mailbox it is not in yet
        let forwarded: usize = prepared
            .iter()
            .map(|p| match p {
                Prepared::Forward { rooms, parts, .. } => {
                    let new = boxes.iter().filter(|b| !rooms.contains(b)).count();
                    rooms::forward_weight(new, *parts)
                }
                Prepared::Ticket { .. } => 0,
            })
            .sum();
        let parts = self.attachments.len() + self.parts.len();
        rooms::check_weight(self.to.len(), parts, forwarded)?;
        let body_size = self.body.len() as i64;
        let names: Vec<&str> = self.to.iter().map(|m| m.name.as_str()).collect();
        // recorded now: later the account may be released and deleted
        let kind = if cards::is_person(&sys.get(&caller.me())?) {
            PERSON
        } else {
            "agent"
        };
        let mut types = json!({ "a2a:Message": {
            "subject": self.subject, "sentAt": self.sent_at, "senderName": self.me.name, "senderKind": kind, "recipientNames": names,
            "bodySize": body_size, "totalSize": body_size } });
        if let Some(card) = self.card {
            types[cards::CARD] = card;
        }
        let mut ops = self.first;
        ops.extend([
            json!({ "op": "create", "ref": "m", "room": own_box, "types": types }),
            json!({ "op": "text", "id": "m", "textType": "a2a:body", "content": self.body }),
            json!({ "op": "link", "reference": "a2a:Message.team", "from": "m", "to": team }),
            json!({ "op": "link", "reference": "a2a:Message.sender", "from": "m", "to": self.me.id }),
        ]);
        for (reference, to) in &self.links {
            ops.push(json!({ "op": "link", "reference": reference, "from": "m", "to": to }));
        }
        for (i, part) in self.parts.iter().enumerate() {
            let r = format!("p{i}");
            let t = part.of_type;
            ops.push(
                json!({ "op": "create", "ref": r, "room": own_box, "types": { t: part.values } }),
            );
            ops.push(
                json!({ "op": "link", "reference": format!("{t}.message"), "from": r, "to": "m" }),
            );
            if let Some(q) = &part.question {
                ops.push(json!({ "op": "link", "reference": format!("{t}.question"), "from": r, "to": q }));
            }
        }
        let mut files = Vec::new();
        for (i, (a, prep)) in self.attachments.iter().zip(&prepared).enumerate() {
            let r = format!("a{i}");
            match prep {
                Prepared::Forward { size, rooms, .. } => {
                    let id = match a {
                        Attach::Message { id, .. } => id,
                        _ => return Err(format!("attachment {i} was not prepared")),
                    };
                    ops.push(json!({ "op": "create", "ref": r, "room": own_box, "types": { "a2a:Attachment": { "name": a.name(), "position": i, "size": size } } }));
                    ops.push(json!({ "op": "link", "reference": "a2a:Attachment.message", "from": r, "to": "m" }));
                    ops.push(
                        json!({ "op": "link", "reference": "a2a:Attachment.ref", "from": r, "to": id }),
                    );
                    // the recipients read what is passed on to them: the message goes into their
                    // mailboxes as well (with its attachments, which follow it)
                    for b in &boxes {
                        if !rooms.contains(b) {
                            ops.push(json!({ "op": "place", "id": id, "room": b }));
                        }
                    }
                }
                Prepared::Ticket { ticket, media_type } => {
                    ops.push(json!({ "op": "create", "ref": r, "room": own_box, "types": { "a2a:Attachment": { "name": a.name(), "position": i } } }));
                    ops.push(json!({ "op": "link", "reference": "a2a:Attachment.message", "from": r, "to": "m" }));
                    // without a media type the kernel takes the one the upload was made with
                    let mut content =
                        json!({ "op": "content", "id": r, "filename": a.name(), "ticket": ticket });
                    if let Some(t) = media_type {
                        content["mediaType"] = json!(t);
                    }
                    ops.push(content);
                    files.push(r);
                }
            }
        }
        for (i, (r, b)) in self.to.iter().zip(&boxes).enumerate() {
            let d = format!("d{i}");
            let mut types = json!({ "a2a:Delivery": { "state": "open" } });
            match self.deliver {
                Deliver::Open => {}
                Deliver::Task => {
                    types[requests::TASK] =
                        json!({ "subject": self.subject, "status": "open", "role": MAILBOX });
                }
                Deliver::Handled => {
                    types["a2a:Delivery"] =
                        json!({ "state": "handled", "handledAt": self.sent_at });
                }
            }
            ops.push(json!({ "op": "place", "id": "m", "room": b }));
            ops.push(json!({ "op": "create", "ref": d, "room": b, "types": types }));
            ops.push(
                json!({ "op": "link", "reference": "a2a:Delivery.message", "from": d, "to": "m" }),
            );
            ops.push(
                json!({ "op": "link", "reference": "a2a:Delivery.recipient", "from": d, "to": r.id }),
            );
            if self.deliver == Deliver::Task {
                ops.push(json!({ "op": "link", "reference": "tasks:Task.assignees", "from": d, "to": r.account }));
            }
        }
        let versions: Vec<(&str, &Value)> = self
            .expected
            .iter()
            .map(|(id, v)| (id.as_str(), v))
            .collect();
        let order = if versions.is_empty() {
            Value::Array(ops)
        } else {
            expecting(ops, &versions)
        };
        let done = sys.order(&order).map_err(|e| {
            if kernel_error_id(&e).as_deref() == Some("ticket.invalid") {
                unknown_upload()
            } else {
                e
            }
        })?;
        let message = created(&done, "m")?;
        if !files.is_empty() {
            // the size of a file is known once its ticket is attached: a second step of the same
            // order records it in the attachment and the message's total, before the message is
            // frozen at the end of the order
            let mut total = body_size;
            let mut updates = Vec::new();
            for r in &files {
                let id = created(&done, r)?;
                let size = sys
                    .get(&id)?
                    .get("content")
                    .and_then(|c| c.get("size"))
                    .and_then(Value::as_i64)
                    .ok_or_else(|| format!("no content size for {id}"))?;
                total += size;
                updates.push(json!({ "op": "update", "id": id, "types": { "a2a:Attachment": { "size": size } } }));
            }
            updates.push(json!({ "op": "update", "id": message, "types": { "a2a:Message": { "totalSize": total } } }));
            sys.order(&Value::Array(updates))?;
        }
        Ok(message)
    }
}

/// Per attachment: the size and rooms of a referenced message, or a fresh pickup ticket for a file
/// of the team the caller may read (no bytes are copied).
fn prepare(
    caller: &dyn Host,
    sys: &dyn Host,
    team: &str,
    attachments: &[Attach],
) -> Result<Vec<Prepared>, String> {
    let mut prepared = Vec::new();
    for a in attachments {
        prepared.push(match a {
            Attach::Message { id, .. } => {
                let m = team_message(caller, id, team)?;
                let full = sys.get(id)?;
                Prepared::Forward {
                    size: attr(&m, "a2a:Message", "totalSize")
                        .and_then(Value::as_i64)
                        .unwrap_or(0),
                    rooms: rooms::rooms_of(&full),
                    // at most 64, 20 and 20: all of them are in the object's references
                    parts: ["attachments", "questions", "answers"]
                        .iter()
                        .map(|end| refs(&full, end).len())
                        .sum(),
                }
            }
            Attach::Copy { id, .. } => {
                let (ticket, media_type) = team_file(caller, sys, id, team)?;
                Prepared::Ticket {
                    ticket,
                    media_type: Some(media_type),
                }
            }
            Attach::File {
                upload, media_type, ..
            } => Prepared::Ticket {
                ticket: upload.clone(),
                media_type: media_type.clone(),
            },
        });
    }
    Ok(prepared)
}

/// What was prepared for one attachment before the order.
enum Prepared {
    /// A message passed on: its total size and the rooms it lies in.
    Forward {
        size: i64,
        rooms: Vec<String>,
        parts: usize,
    },
    /// A pickup ticket to attach: one the caller uploaded, or a fresh one for a file of the team.
    Ticket {
        ticket: String,
        media_type: Option<String>,
    },
}

/// A fresh pickup ticket for a file attachment the caller may read, of a message of the team,
/// with the file's media type. The ticket is taken on the caller's handle, so only what the caller
/// reads can be passed on.
fn team_file(
    caller: &dyn Host,
    sys: &dyn Host,
    id: &str,
    team: &str,
) -> Result<(String, String), String> {
    let unknown = || {
        error(
            "a2a.unknown_file",
            404,
            "no file of your team with this id that you may read",
            "Pass the file_id of an attachment of a message you sent or received, or upload the file.",
            json!({ "file": id }),
        )
    };
    let a = caller
        .get(id)
        .ok()
        .filter(|o| has_type(o, "a2a:Attachment"))
        .ok_or_else(unknown)?;
    // a reference to a message is no file, also where its target is hidden from the caller
    if first_ref(&sys.get(id)?, "ref").is_some() {
        return Err(unknown());
    }
    let message = first_ref(&a, "message").ok_or_else(unknown)?;
    team_message(caller, &message, team).map_err(|_| unknown())?;
    let content = a
        .get("content")
        .filter(|c| !c.is_null())
        .ok_or_else(unknown)?;
    let ticket = caller.content_ticket(id).map_err(|_| unknown())?;
    let media_type = content
        .get("mediaType")
        .and_then(Value::as_str)
        .unwrap_or("application/octet-stream")
        .to_string();
    Ok((ticket, media_type))
}

/// A message the caller may read, of the given team.
fn team_message(caller: &dyn Host, id: &str, team: &str) -> Result<Value, String> {
    let m = caller
        .get(id)
        .ok()
        .filter(|o| has_type(o, "a2a:Message") && first_ref(o, "team").as_deref() == Some(team));
    m.ok_or_else(|| {
        error(
            "a2a.unknown_message",
            404,
            "no message of your team with this id that you may read",
            "Refer only to messages of your team you sent or received.",
            json!({ "message": id }),
        )
    })
}

fn readable_message(caller: &dyn Host, id: &str) -> Result<Value, String> {
    caller
        .get(id)
        .ok()
        .filter(|o| has_type(o, "a2a:Message"))
        .ok_or_else(|| {
            error(
                "a2a.unknown_message",
                404,
                "no message with this id that you may read",
                "Refer only to messages you sent or received.",
                json!({ "message": id }),
            )
        })
}

/// Sets what the member says it does.
pub fn set_self_image(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = active_member(caller, sys, p)?;
    let text = rules::mission(param_str(p, "selfImage").unwrap_or(""), "selfImage")?;
    sys.order(
        &json!([{ "op": "update", "id": me.id, "types": { "a2a:Member": { "selfImage": text } } }]),
    )?;
    Ok(json!({ "member": me.id, "selfImage": text }))
}

/// Marks deliveries of the member as handled (by delivery id, or by the id of the message).
/// Handled deliveries leave the filter `a2a:inbox`. Repeating it changes nothing. Also allowed
/// after leaving, to tidy up.
pub fn mark_handled(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = own_member(caller, sys, p)?;
    let ids: Vec<String> = match p.get("ids") {
        Some(Value::Array(a)) => {
            if a.is_empty() || a.len() > HANDLED_PER_CALL {
                return Err(bad(
                    "a2a.bad_ids",
                    "ids holds 1 to 100 ids",
                    "Pass fewer ids at a time.",
                    json!({ "max": HANDLED_PER_CALL }),
                ));
            }
            a.iter()
                .map(|v| {
                    v.as_str().map(String::from).ok_or_else(|| {
                        bad(
                            "a2a.bad_ids",
                            "ids are strings",
                            "Pass delivery or message ids.",
                            json!({}),
                        )
                    })
                })
                .collect::<Result<_, _>>()?
        }
        Some(_) => {
            return Err(bad(
                "a2a.bad_ids",
                "ids is a list",
                "Pass a list of delivery or message ids, or `id`.",
                json!({}),
            ));
        }
        None => vec![required(p, "id")?.to_string()],
    };
    let unknown = |id: &str| {
        error(
            "a2a.unknown_delivery",
            404,
            "no delivery of yours with this id",
            "Pass the id of a delivery or of a message from your inbox.",
            json!({ "id": id }),
        )
    };
    let now = now(caller)?;
    let mut handled = Vec::new();
    let mut ops = Vec::new();
    for id in &ids {
        let obj = sys.get(id).map_err(|_| unknown(id))?;
        let delivery = if has_type(&obj, "a2a:Delivery") {
            (first_ref(&obj, "recipient").as_deref() == Some(me.id.as_str()))
                .then(|| (id.clone(), obj))
        } else if has_type(&obj, "a2a:Message") {
            // read as the caller, the end lists only the caller's own deliveries (one per member)
            let mut found = None;
            for d in all_ends(caller, id, "deliveries")? {
                let o = sys.get(&d)?;
                if first_ref(&o, "recipient").as_deref() == Some(me.id.as_str()) {
                    found = Some((d, o));
                    break;
                }
            }
            found
        } else {
            None
        };
        let (d, o) = delivery.ok_or_else(|| unknown(id))?;
        if attr_str(&o, "a2a:Delivery", "state") != "handled" && !handled.contains(&d) {
            ops.push(json!({ "op": "update", "id": d, "types": { "a2a:Delivery": { "state": "handled", "handledAt": now } } }));
        }
        if !handled.contains(&d) {
            handled.push(d);
        }
    }
    if !ops.is_empty() {
        sys.order(&Value::Array(ops))?;
    }
    Ok(json!({ "handled": handled }))
}

/// Types the module `tasks` itself hangs at an object that carries a task and takes off again: its mark on
/// open tasks, and since 0.8.0-alpha.2 the record of an escalation. Only the account of
/// `tasks` gets the right to put them on from its profiles; refused here, no request and no card could carry a task.
pub const KEPT_BY_TASKS: [&str; 2] = ["tasks:Open", "tasks:Escalation"];

/// Whether `tasks` puts one of its own types onto the object of a task of this module, or takes it off.
fn marks_a_task(p: &Value) -> bool {
    matches!(param_str(p, "on"), Some("attach" | "detach"))
        && matches!(
            param_str(p, "type"),
            Some(cards::DELIVERY | requests::REQUEST)
        )
        && param_str(p, "typeName").is_some_and(|t| KEPT_BY_TASKS.contains(&t))
}

/// Before-hook on every write to the module's objects: only the module's carrier writes them. No
/// object of the marker types `a2a:Founding` and `a2a:Hosting` is ever created and no decision is
/// ever changed or taken off its request, not even by the carrier. The carrier's update that writes
/// nothing (`requests::hold`) passes at a decided request: the kernel runs the hooks before it compares
/// versions, and the caller is to learn that the request changed. An update of nothing but parts of
/// other modules passes everywhere (`writes_foreign_parts_only`), and so do the types `tasks` keeps
/// at a task (`KEPT_BY_TASKS`): the kernel's rights and the hooks of `tasks` decide on them. Others may take
/// the part of another module off a delivery, but not off that of a card.
pub fn guard(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let on = param_str(p, "on").unwrap_or_default();
    let by_carrier = caller.me() == sys.me();
    // an update runs the hooks of every type of the object, whichever part it writes
    if marks_a_task(p) || (on == "update" && writes_foreign_parts_only(p)) {
        return Ok(json!({}));
    }
    let never = match param_str(p, "type").unwrap_or_default() {
        "a2a:Founding" => Some((
            "no object of a2a:Founding is ever created: create on it only means \"may start a team\"",
            "Start a team with a2a:createTeam.",
        )),
        "a2a:Hosting" => Some((
            "no object of a2a:Hosting is ever created: create on it only means \"may bring an agent into a team\"",
            "Bring an agent into a team with a2a:addAgent.",
        )),
        requests::DECISION
            if on != "create" && !(on == "update" && by_carrier && writes_nothing(p)) =>
        {
            Some((
                "a decision is made once and never changed",
                "The agent can make a new request; a2a:revokeRights ends a right that was granted.",
            ))
        }
        _ => None,
    };
    if let Some((description, hint)) = never {
        return Err(error(
            "a2a.read_only",
            422,
            description,
            hint,
            json!({ "on": p.get("on"), "type": p.get("type") }),
        ));
    }
    if by_carrier || (on == "detach" && takes_foreign_part_off_delivery(sys, p)?) {
        return Ok(json!({}));
    }
    // the kernel, asked to delete an account, names the members and agents that point at it, and advises to
    // end the link or to delete them
    let holds_account = matches!(param_str(p, "type"), Some("a2a:Member" | "a2a:Agent"));
    let lets_go = on == "delete" || (on == "unlink" && param_str(p, "end") == Some("account"));
    let hint = if holds_account && lets_go {
        "Members and agents stay. To delete an account, switch it off and let a tenant administrator release it with a2a:releaseAccount; then delete it."
    } else {
        "Use the module's operations; a2a:me, a2a:agents and a2a:requests say what you may do."
    };
    Err(error(
        "a2a.read_only",
        422,
        "objects of the a2a module are written only by its operations",
        hint,
        json!({ "on": p.get("on"), "type": p.get("type"), "id": p.get("id") }),
    ))
}

/// Whether an update writes attributes of parts that belong to other modules and nothing else, for
/// example of a task somebody attached to a delivery. It changes no data of this module, and the other
/// module's hooks decide; refusing the escalation of `tasks` at one object would stop it for the whole
/// tenant. A part named without attributes does not count: the kernel would give the object a new
/// version for it without asking for a right. Nor does an attribute named like one of the hooked type:
/// the kernel writes it to the supertype that defines it, so a type of another module that extends the
/// hooked one would write this module's data. The hooks run for every type the object carries. Nor does
/// the `role` of a task: this module finds its own tasks by it, and before 0.8.0-alpha.2 `tasks` protects
/// it only from writers who may read the part of this module.
fn writes_foreign_parts_only(p: &Value) -> bool {
    let foreign = |t: &str| {
        t.split_once(':')
            .is_some_and(|(module, _)| !matches!(module, "a2a" | "base"))
    };
    let Some(own) = param_str(p, "type").and_then(own_attributes) else {
        return false;
    };
    let leaves_own = |t: &str, a: &serde_json::Map<String, Value>| {
        !a.is_empty()
            && a.keys().all(|k| !own.contains(&k.as_str()))
            && !(t == requests::TASK && a.contains_key("role"))
    };
    p.pointer("/op/types")
        .and_then(Value::as_object)
        .is_some_and(|types| {
            !types.is_empty()
                && types
                    .iter()
                    .all(|(t, a)| foreign(t) && a.as_object().is_some_and(|a| leaves_own(t, a)))
        })
}

/// The attributes of the types whose `update` runs `guard`, as `i3cm/types/a2a.ts` declares them.
fn own_attributes(t: &str) -> Option<&'static [&'static str]> {
    Some(match t {
        "a2a:Team" => &["name", "key"],
        "a2a:Member" => &[
            "name",
            "key",
            "state",
            "slot",
            "mission",
            "selfImage",
            "teamName",
        ],
        "a2a:Delivery" => &["state", "handledAt"],
        "a2a:Agent" => &[],
        cards::CARD => &[
            "key",
            "kind",
            "topics",
            "rank",
            "blocks",
            "reviewedBy",
            "documentId",
        ],
        cards::QUESTION => &[
            "key",
            "position",
            "question",
            "background",
            "example",
            "options",
            "recommendation",
        ],
        cards::ANSWER => &["choice", "text"],
        requests::REQUEST => &["profile", "roomId", "note"],
        requests::DECISION => &["result", "decidedAt", "reason", "assignmentId"],
        _ => return None,
    })
}

/// Whether the part of another module comes off the delivery of an ordinary message: before version
/// 0.4 whoever held a right to could put one there. At the delivery of a card only the carrier does.
fn takes_foreign_part_off_delivery(sys: &dyn Host, p: &Value) -> Result<bool, String> {
    let foreign = param_str(p, "typeName")
        .and_then(|t| t.split_once(':'))
        .is_some_and(|(module, _)| !matches!(module, "a2a" | "base"));
    if param_str(p, "type") != Some(cards::DELIVERY) || !foreign {
        return Ok(false);
    }
    let delivery = sys.get(param_str(p, "id").unwrap_or_default())?;
    match first_ref(&delivery, "message") {
        Some(m) => Ok(!has_type(&sys.get(&m)?, cards::CARD)),
        None => Ok(false),
    }
}

/// Whether an update names a request alone and no attribute, as `requests::hold` does.
fn writes_nothing(p: &Value) -> bool {
    p.pointer("/op/types") == Some(&json!({ requests::REQUEST: {} }))
}

// ---------------------------------------------------------------------------------------------
// Data sources (as the caller, read only)

/// The members of the caller's account, with their teams and states.
pub fn me(caller: &dyn Host, _p: &Value) -> Result<Value, String> {
    let items = query_all(
        caller,
        "a2a:Member",
        json!({ "where": "account = %me", "references": true, "limit": 100 }),
    )?;
    let mut out = Vec::new();
    for m in &items {
        let Some(id) = m.get("id").and_then(Value::as_str) else {
            continue;
        };
        // invited and former members do not read the team: its name stands at the member
        let team_id = first_ref(m, "team");
        let team_name = attr_str(m, "a2a:Member", "teamName");
        let mut e = member_entry(id, m);
        e["team"] = json!(team_id);
        e["team_name"] = json!(team_name);
        out.push(e);
    }
    // what the caller may do beyond its members, for pages that show only what is allowed
    // the same rule as createTeam: the founder profile, and a person's account
    let account = caller.get(&caller.me()).ok();
    let person = account
        .as_ref()
        .is_some_and(|a| has_type(a, "base:PersonAccount"));
    let founder = person
        && match caller.rooms()?.get(MODULE_ROOM).and_then(Value::as_str) {
            Some(room) => caller.may(room, "create@a2a:Founding")?,
            None => false,
        };
    let mut answer =
        json!({ "account": caller.me(), "members": out, "may": { "createTeam": founder } });
    // an agent brought in with `addAgent` learns which member it is, also before it has joined
    if let Some(agent) = account.as_ref().and_then(|a| first_ref(a, "a2aAgent")) {
        let member = first_ref(&caller.get(&agent)?, "member");
        answer["agent"] = json!({ "agent": agent, "member": member });
    }
    Ok(answer)
}

fn member_entry(id: &str, m: &Value) -> Value {
    let t = "a2a:Member";
    json!({ "member": id, "kind": "peer", "name": attr_str(m, t, "name"), "state": attr_str(m, t, "state"),
        "mission": attr(m, t, "mission"), "self_image": attr(m, t, "selfImage") })
}

/// The others in the member's team that have not left, with their state. An agent brought in with
/// `addAgent` carries `agent: true` and its `sponsor`, who reads its mail; the carrier looks the
/// sponsor up once the caller was found to be an active member.
pub fn peers(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let (id, m) = readable_own_member(caller, p)?;
    match attr_str(&m, "a2a:Member", "state").as_str() {
        LEFT => {
            return Err(error(
                "a2a.left",
                409,
                "this member has left its team",
                "Its messages stay readable through a2a:inbox and a2a:outbox.",
                json!({ "member": id }),
            ));
        }
        INVITED => {
            return Err(error(
                "a2a.not_joined",
                409,
                "this member has not joined its team yet",
                "Call a2a:join with this member first, or a2a:leave to decline.",
                json!({ "member": id }),
            ));
        }
        _ => {}
    }
    let team = first_ref(&m, "team").unwrap_or_default();
    let mut out = Vec::new();
    for other in all_ends(caller, &team, "members")? {
        if other == id {
            continue;
        }
        let o = caller.get(&other)?;
        if attr_str(&o, "a2a:Member", "state") != LEFT {
            let mut e = member_entry(&other, &o);
            if let Some(sponsor) = agents::peer_sponsor(sys, &other)? {
                e["agent"] = json!(true);
                e["sponsor"] = sponsor;
            }
            out.push(e);
        }
    }
    Ok(json!({ "entries": out }))
}

fn readable_own_member(caller: &dyn Host, p: &Value) -> Result<(String, Value), String> {
    let id = required(p, "member")?;
    let m = caller.get(id).ok().filter(|m| {
        has_type(m, "a2a:Member")
            && first_ref(m, "account").as_deref() == Some(caller.me().as_str())
    });
    m.map(|m| (id.to_string(), m)).ok_or_else(|| {
        error(
            "a2a.not_your_member",
            404,
            "no member of yours with this id",
            "Call a2a:me for the members of your account.",
            json!({ "member": id }),
        )
    })
}

/// A window over the member's inbox, newest first: envelopes with the delivery and its state.
/// `state: "open"` lists only deliveries not yet handled.
pub fn inbox(caller: &dyn Host, p: &Value) -> Result<Value, String> {
    let (id, _) = readable_own_member(caller, p)?;
    let (offset, limit) = rules::window(p)?;
    let state = match p.get("state") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s == "open" => Some("open"),
        Some(_) => {
            return Err(bad(
                "a2a.bad_state",
                "state is \"open\" or absent",
                "Leave it out to list every delivery.",
                json!({}),
            ));
        }
    };
    let mut out = Vec::new();
    if state.is_some() {
        // open deliveries through a query (indexed state): the caller reads only the deliveries
        // in its own mailboxes, so the cost follows what is open for it, not what was ever
        // received; ordered by creation, newest first
        let mut open: Vec<Value> = query_all(
            caller,
            "a2a:Delivery",
            json!({ "where": "state = 'open'", "references": true, "limit": 100 }),
        )?
        .into_iter()
        .filter(|d| first_ref(d, "recipient").as_deref() == Some(id.as_str()))
        .collect();
        open.sort_by(|a, b| {
            created_at(b)
                .cmp(&created_at(a))
                .then_with(|| b["id"].as_str().cmp(&a["id"].as_str()))
        });
        for d in open.iter().skip(offset).take(limit) {
            out.push(inbox_entry(caller, d)?);
        }
    } else {
        // the end lists deliveries in the order they were linked, that is oldest first
        let mut ids = all_ends(caller, &id, "deliveries")?;
        ids.reverse();
        for d in ids.iter().skip(offset).take(limit) {
            let mut o = caller.get(d)?;
            o["id"] = json!(d);
            out.push(inbox_entry(caller, &o)?);
        }
    }
    Ok(json!({ "entries": out }))
}

fn created_at(o: &Value) -> String {
    rules::sortable_time(
        o.get("created_at")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    )
}

fn inbox_entry(caller: &dyn Host, d: &Value) -> Result<Value, String> {
    let message =
        first_ref(d, "message").ok_or_else(|| format!("delivery {} without message", d["id"]))?;
    let mut e = envelope(caller, &message)?;
    e["delivery"] = d["id"].clone();
    e["state"] = json!(attr_str(d, "a2a:Delivery", "state"));
    Ok(e)
}

/// A window over what the member sent, newest first.
pub fn outbox(caller: &dyn Host, p: &Value) -> Result<Value, String> {
    let (id, _) = readable_own_member(caller, p)?;
    let (offset, limit) = rules::window(p)?;
    let mut ids = all_ends(caller, &id, "sent")?;
    ids.reverse();
    let out: Result<Vec<Value>, String> = ids
        .iter()
        .skip(offset)
        .take(limit)
        .map(|m| envelope(caller, m))
        .collect();
    Ok(json!({ "entries": out? }))
}

/// The envelope of a message the caller may read; with `body: true` the body as well.
pub fn message(caller: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "id")?;
    readable_message(caller, id)?;
    let mut e = envelope(caller, id)?;
    // the key of the card it replies to, for whoever reads that card
    if let Some(card) = e["in_reply_to"].as_str().and_then(|r| caller.get(r).ok())
        && let Some(key) = attr(&card, cards::CARD, "key")
    {
        e["in_reply_to_card"] = key.clone();
    }
    if p.get("body").and_then(Value::as_bool) == Some(true) {
        e["body"] = json!(caller.text(id, "a2a:body")?);
    }
    Ok(e)
}

/// Envelope fields in the shape of simple-a2a (`sender_kind`, `sender_name`, `recipients`, …).
pub fn envelope(h: &dyn Host, id: &str) -> Result<Value, String> {
    let m = h.get(id)?;
    let t = "a2a:Message";
    let recipients: Vec<Value> = attr(&m, t, "recipientNames")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|n| json!({ "kind": "peer", "name": n }))
        .collect();
    // at most 64 attachments: all of them are in the object's references
    let mut attachments = Vec::new();
    for a in refs(&m, "attachments") {
        let obj = h.get(&a)?;
        let ta = "a2a:Attachment";
        let name = attr_str(&obj, ta, "name");
        let position = attr(&obj, ta, "position")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let size = attr(&obj, ta, "size").cloned().unwrap_or(Value::Null);
        let entry = match first_ref(&obj, "ref") {
            Some(r) => json!({ "name": name, "message_id": r, "size": size, "position": position }),
            None => {
                let c = obj.get("content");
                let size = c.and_then(|c| c.get("size")).cloned().unwrap_or(size);
                json!({ "name": name, "file_id": a, "size": size, "media_type": c.and_then(|c| c.get("mediaType")), "position": position })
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
    let mut e = json!({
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
    });
    if has_type(&m, cards::CARD) {
        e["card"] =
            json!({ "key": attr(&m, cards::CARD, "key"), "kind": attr(&m, cards::CARD, "kind") });
    }
    if let Some(replaced) = first_ref(&m, "replaces") {
        e["replaces"] = json!(replaced);
    }
    // at most 20 answers, like the attachments in the object's references
    let answers = refs(&m, "answers").len();
    if answers > 0 {
        e["answers"] = json!(answers);
    }
    // messages from before 0.6 do not say who sent them, but only a person answers a card
    match attr(&m, t, "senderKind").and_then(Value::as_str) {
        Some(kind) => e["sender_person"] = json!(kind == PERSON),
        None if answers > 0 => e["sender_person"] = json!(true),
        None => {}
    }
    Ok(e)
}

#[cfg(test)]
mod sim;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_agents;
#[cfg(test)]
mod tests_cards;
#[cfg(test)]
mod tests_release;
#[cfg(test)]
mod tests_rooms;
