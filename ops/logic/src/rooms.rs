//! Rooms, groups and assignments of the module, without the kernel: names, the order operations
//! that build them, and the weight of a message in placements.
//!
//! Every team has a room below the module's room `a2a`, with a group of its active members that
//! holds `a2a:teamReader` there. Every member has a mailbox room below its team room, where its
//! account holds `a2a:mailbox`. A message lies in the mailbox of its sender and of each recipient.

use serde_json::{Value, json};

use crate::{Host, all_ends, error, first_ref, has_type, query_all, team_room};

/// The module's own room, as `module.ts` declares it.
pub const MODULE_ROOM: &str = "a2a";
/// The room below it that holds one room per agent, as `module.ts` declares it.
pub const AGENTS_ROOM: &str = "a2a/agents";
/// Profile assigned at a team room to the team's group.
pub const TEAM_READER: &str = "a2a:teamReader";
/// Profile assigned at a mailbox room to the member's account.
pub const MAILBOX: &str = "a2a:mailbox";
/// Profile assigned at an agent's room to the agent's account.
pub const AGENT_SELF: &str = "a2a:agentSelf";
/// Profile assigned at an agent's room to its sponsor; also the responsible role of its requests.
pub const SPONSOR: &str = "a2a:sponsor";
/// Profile assigned at an agent's mailbox room to its sponsor, who reads along.
pub const SPONSOR_READER: &str = "a2a:sponsorReader";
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

/// An assignment of a profile of the module.
pub struct Assigned {
    pub id: String,
    pub holder: String,
    pub room: String,
}

/// The assignments of one of the module's profiles, as a query answers them, each with its id and
/// holder. Asked by the profile's name
/// and not through the ends of the account: an account may hold any number of assignments the
/// carrier cannot read, and paging through an end does not say reliably where it stops. The carrier
/// reads only assignments in the module's rooms.
fn assignments(sys: &dyn Host, profile: &str) -> Result<Vec<(String, String)>, String> {
    let filter =
        json!({ "where": format!("profile = '{profile}'"), "references": true, "limit": 500 });
    let found = query_all(sys, "base:Assignment", filter)?;
    Ok(found
        .iter()
        .filter_map(|a| Some((a.get("id")?.as_str()?.to_string(), first_ref(a, "holder")?)))
        .collect())
}

/// The assignments of one of the module's profiles to any of `holders`.
pub fn assignments_of(
    sys: &dyn Host,
    profile: &str,
    holders: &[&str],
) -> Result<Vec<Assigned>, String> {
    let mut out = Vec::new();
    for (id, holder) in assignments(sys, profile)? {
        if holders.contains(&holder.as_str()) {
            out.push(Assigned {
                room: only_room(&sys.get(&id)?, &id)?,
                id,
                holder,
            });
        }
    }
    Ok(out)
}

/// Who holds one of the module's profiles at a room. The answer of a query names no rooms, so each
/// assignment is read until one lies there.
pub fn holder_at(sys: &dyn Host, profile: &str, room: &str) -> Result<Option<String>, String> {
    for (id, holder) in assignments(sys, profile)? {
        if rooms_of(&sys.get(&id)?).iter().any(|r| r == room) {
            return Ok(Some(holder));
        }
    }
    Ok(None)
}

/// The assignments an account holds as the sponsor of agents of these teams, whatever became of the agents:
/// those by which it reads along in their mailboxes, all at rooms directly below one of the team rooms, and
/// those at the agents' own rooms, where their requests lie.
pub fn sponsoring(sys: &dyn Host, account: &str, teams: &[&str]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let along = assignments_of(sys, SPONSOR_READER, &[account])?;
    if !along.is_empty() {
        let mut team_rooms = Vec::new();
        for team in teams {
            team_rooms.push(team_room(sys, team)?);
        }
        for a in along {
            let above = rooms_of(&sys.get(&a.room)?);
            if above.iter().any(|r| team_rooms.contains(r)) {
                out.push(a.id);
            }
        }
    }
    // an agent's room lies below `a2a/agents` and says nothing of the team: the agents of the team do
    let mut at_agents = assignments_of(sys, SPONSOR, &[account])?;
    for team in teams {
        if at_agents.is_empty() {
            break;
        }
        for member in all_ends(sys, team, "members")? {
            let Some(agent) = first_ref(&sys.get(&member)?, "agent") else {
                continue;
            };
            let room = only_room(&sys.get(&agent)?, &agent)?;
            let (here, elsewhere) = at_agents.into_iter().partition(|a| a.room == room);
            at_agents = elsewhere;
            out.extend(here.into_iter().map(|a: Assigned| a.id));
        }
    }
    Ok(out)
}

/// The operations that take an account out of its team's group: none when an administrator ended
/// the membership already.
pub fn membership_end_ops(
    sys: &dyn Host,
    member_key: &str,
    team: &str,
    account: &str,
) -> Result<Vec<Value>, String> {
    let team_key = member_key.split('/').next().unwrap_or_default();
    let group = team_group(sys, team_key, &team_room(sys, team)?)?;
    let mut ops = Vec::new();
    for gm in all_ends(sys, &group, "memberships")? {
        if first_ref(&sys.get(&gm)?, "member").as_deref() == Some(account) {
            ops.push(json!({ "op": "delete", "id": gm }));
        }
    }
    Ok(ops)
}

/// The id of the room `a2a/agents`.
pub fn agents_room(sys: &dyn Host) -> Result<String, String> {
    sys.rooms()?
        .get(AGENTS_ROOM)
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| "the module's room a2a/agents is missing in this tenant".to_string())
}

/// Whether `room` is `top` or lies below it. A room the carrier does not find, or an object that is
/// no room, is not.
pub fn is_below(sys: &dyn Host, room: &str, top: &str) -> Result<bool, String> {
    let mut at = Some(room.to_string());
    while let Some(r) = at {
        if r == top {
            return Ok(true);
        }
        at = match sys.get(&r) {
            Ok(o) if has_type(&o, "base:Room") => first_ref(&o, "parent"),
            _ => None,
        };
    }
    Ok(false)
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

/// The answer for an agent account of the module: it belongs to the one member it was made for.
pub fn not_invitable_agent() -> String {
    error(
        "a2a.account_not_invitable",
        409,
        "this agent account belongs to one member of one team and joins no other",
        "Bring another agent into the team with a2a:addAgent.",
        json!({}),
    )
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
