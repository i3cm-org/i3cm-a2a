//! Rooms, groups and assignments of the module, without the kernel: names, the order operations
//! that build them, and the weight of a message in placements.
//!
//! Every team has a room below the module's room `a2a`, with a group of its active members that
//! holds `a2a:teamReader` there. Every member has a mailbox room below its team room, where its
//! account holds `a2a:mailbox`. A message lies in the mailbox of its sender and of each recipient.

use serde_json::{Value, json};

use crate::{Host, error};

/// The module's own room, as `module.ts` declares it.
pub const MODULE_ROOM: &str = "a2a";
/// Profile assigned at a team room to the team's group.
pub const TEAM_READER: &str = "a2a:teamReader";
/// Profile assigned at a mailbox room to the member's account.
pub const MAILBOX: &str = "a2a:mailbox";
/// Placements one message may cause at most when it is sent.
pub const PLACEMENTS_PER_MESSAGE: usize = 600;
/// Placements one section of the upgrade writes at most.
pub const SECTION_WEIGHT: usize = 500;

/// Name of the group of a team's active members.
pub fn group_name(team_key: &str) -> String {
    format!("a2a:team:{team_key}")
}

/// Placements a message causes: the message in the sender's mailbox and in each recipient's,
/// and each part (attachment) along with it. Deliveries are created, not placed, and do not count.
pub fn weight(recipients: usize, parts: usize) -> usize {
    1 + recipients + parts * (recipients + 1)
}

/// Placements passing a message on causes: the message goes into each new mailbox (one it does
/// not lie in yet), and its own parts with it.
pub fn forward_weight(new_mailboxes: usize, parts_of_forwarded: usize) -> usize {
    new_mailboxes * (1 + parts_of_forwarded)
}

/// Refuses a message heavier than [`PLACEMENTS_PER_MESSAGE`]; `forwarded` is the sum of
/// [`forward_weight`] over the messages passed on.
pub fn check_weight(recipients: usize, parts: usize, forwarded: usize) -> Result<usize, String> {
    let w = weight(recipients, parts) + forwarded;
    if w > PLACEMENTS_PER_MESSAGE {
        return Err(error(
            "a2a.message_too_big",
            422,
            "the message with its attachments goes to more mailboxes than one message may reach",
            "Send the attachments to fewer recipients, or split the message into several.",
            json!({ "weight": w, "limit": PLACEMENTS_PER_MESSAGE, "recipients": recipients, "attachments": parts }),
        ));
    }
    Ok(w)
}

/// Order operations that create a room `local` named `name` below `parent`.
pub fn room_op(local: &str, name: &str, parent: &str) -> Value {
    json!({ "op": "create", "ref": local, "room": parent, "types": { "base:Room": { "name": name } } })
}

/// Order operations that create a group `local` named `name` in `room`.
pub fn group_op(local: &str, name: &str, room: &str) -> Value {
    json!({ "op": "create", "ref": local, "room": room, "types": { "base:Group": { "name": name } } })
}

/// Order operations that make `member` (an account) a member of `group`; the membership lies in
/// the group's room.
pub fn membership_ops(local: &str, group: &str, member: &str, room: &str) -> Vec<Value> {
    vec![
        json!({ "op": "create", "ref": local, "room": room, "types": { "base:GroupMembership": {} } }),
        json!({ "op": "link", "reference": "base:GroupMembership.group", "from": local, "to": group }),
        json!({ "op": "link", "reference": "base:GroupMembership.member", "from": local, "to": member }),
    ]
}

/// Order operations that assign the profile named `profile` (`<module>:<name>`) to `holder` (an
/// account or a group) at `room`: every right of the profile acts at that room. The assignment
/// names its profile as an attribute; it carries no other type and never changes.
pub fn assignment_ops(local: &str, profile: &str, holder: &str, room: &str) -> Vec<Value> {
    vec![
        json!({ "op": "create", "ref": local, "room": room, "types": { "base:Assignment": { "profile": profile } } }),
        json!({ "op": "link", "reference": "base:Assignment.holder", "from": local, "to": holder }),
    ]
}

/// The rooms an object lies in, as `get` answers them (readable rooms only).
pub fn rooms_of(obj: &Value) -> Vec<String> {
    obj.get("rooms")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// The answer when the module's rooms are not as it built them (an object placed elsewhere by
/// hand, a second group of the same name): the module stops rather than guess.
pub fn inconsistent(what: &str, id: &str, found: &[String]) -> String {
    error(
        "a2a.rooms_inconsistent",
        409,
        "the rooms or groups of the module are not as the module built them",
        "Ask a tenant administrator to undo the placement or group made by hand; params name the object and what was found.",
        json!({ "what": what, "id": id, "found": found }),
    )
}

/// The one room an object lies in (a team lies in its team room only).
pub fn only_room(obj: &Value, id: &str) -> Result<String, String> {
    let r = rooms_of(obj);
    match r.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(inconsistent("room", id, &r)),
    }
}

/// The mailbox room of a member: the one room it lies in that lies directly below its team
/// room. None or several refuse the call.
pub fn mailbox_below(
    sys: &dyn Host,
    member: &Value,
    id: &str,
    team_room: &str,
) -> Result<String, String> {
    let mut found = Vec::new();
    for r in rooms_of(member) {
        if r != team_room && rooms_of(&sys.get(&r)?).iter().any(|p| p == team_room) {
            found.push(r);
        }
    }
    match found.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(inconsistent("mailbox", id, &found)),
    }
}

/// The group of a team: the one group of its exact name that lies in the team room.
pub fn team_group(sys: &dyn Host, team_key: &str, team_room: &str) -> Result<String, String> {
    let name = group_name(team_key);
    let found = sys.query("base:Group", &json!({ "equals": { "name": name } }))?;
    let mut ids = Vec::new();
    for g in found.as_array().into_iter().flatten() {
        let Some(id) = g.get("id").and_then(Value::as_str) else {
            continue;
        };
        // the kernel's answer of a query need not carry rooms: read the group itself
        if rooms_of(&sys.get(id)?).iter().any(|r| r == team_room) {
            ids.push(id.to_string());
        }
    }
    match ids.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(inconsistent("group", team_key, &ids)),
    }
}

/// Whether an error of the kernel refuses rights for the account an order grants them to because
/// it is delegated to an agent of a person: `grant.reserved` or `rights.denied` with
/// `params.reason` `delegated`. Only meaningful for the error of an order that holds nothing but
/// the assignment or the membership of that account; any other refusal (a carrier lacking `grant`,
/// for one) stays what it is.
///
/// The kernel refuses a membership of a delegated account with `grant.reserved` and reason
/// `group`; the module never meets it: in `createTeam` and `invite` the mailbox assignment of that
/// account, refused with `delegated`, comes in an order before its membership, so a delegated
/// account never holds a member to `join` with, and a delegated caller is refused with `delegated`
/// as well. So `group` is not mapped here.
pub fn refuses_account(e: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(e) else {
        return false;
    };
    let id = v
        .get("error_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let reason = v
        .pointer("/params/reason")
        .and_then(Value::as_str)
        .unwrap_or_default();
    (id == "grant.reserved" || id == "rights.denied") && reason == "delegated"
}

/// Maps the error of an order holding only an assignment or membership for an account: a refusal
/// for a delegated account becomes [`not_invitable`], anything else stays.
pub fn account_order_error(e: String) -> String {
    if refuses_account(&e) {
        not_invitable()
    } else {
        e
    }
}

/// The answer for an account the module may not make a participant.
pub fn not_invitable() -> String {
    error(
        "a2a.account_not_invitable",
        409,
        "this account cannot take part in a team: the kernel refuses rights for it",
        "Accounts delegated to an agent of a person take no part; invite an agent account or a person.",
        json!({}),
    )
}
