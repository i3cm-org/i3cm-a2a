//! Agents a person brings into a team: the account the module's carrier makes for them, their
//! redemption code, their end, the change of their sponsor, and the listing of them.
//!
//! An `a2a:Agent` ties a member to an agent account and holds no state of its own: whether it is
//! removed says its member (`left`), whether its account is switched off and who sponsors it says
//! the kernel (`account-info`). An operation checks first and writes afterwards, because a failed
//! order or writing host function ends the whole operation.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::rooms::{AGENT_SELF, MAILBOX, SPONSOR, SPONSOR_READER};
use crate::{
    ACTIVE, Host, INVITED, LEFT, active_member, all_ends, attr, attr_str, bad, created, error,
    expecting, first_ref, has_type, is_agent, kernel_error_id, left_slot, mailbox_room,
    module_room, not_allowed, now, param_str, query_all, refuse_full_team, requests, required,
    rooms, rules, team_room, team_slot, unless_gone,
};

/// Minutes a redemption code is valid (the kernel takes 1 to 60).
const CODE_TTL_MINUTES: u32 = 60;
/// Agent accounts of the module one person may sponsor, as the kernel limits them.
const AGENTS_PER_SPONSOR: usize = 20;
/// `origin` of the accounts the module's carrier made.
const ORIGIN: &str = "module:a2a";
/// Characters the kernel takes for the name of an agent account.
const ACCOUNT_NAME_CHARS: usize = 100;

/// An agent with what its member says, read as the carrier.
pub struct Agent {
    pub id: String,
    pub member: String,
    /// Gone once the account was released: the agent then has no sponsor either, and
    /// counts as switched off.
    pub account: Option<String>,
    /// The agent's own room below `a2a/agents`.
    pub room: String,
    pub name: String,
    pub key: String,
    pub state: String,
    pub team: String,
    /// The member's version, for `expectVersions`.
    pub version: Value,
}

impl Agent {
    /// Removed for good: its member has left.
    pub fn removed(&self) -> bool {
        self.state == LEFT
    }
}

/// Reads an agent as the carrier; `None` for anything that is no agent.
pub fn load(sys: &dyn Host, id: &str) -> Result<Option<Agent>, String> {
    let Some(a) = sys.get(id).ok().filter(|o| has_type(o, "a2a:Agent")) else {
        return Ok(None);
    };
    let broken = || format!("agent {id} without its member or team");
    let member = first_ref(&a, "member").ok_or_else(broken)?;
    let m = sys.get(&member)?;
    let t = "a2a:Member";
    Ok(Some(Agent {
        id: id.to_string(),
        account: first_ref(&a, "account"),
        room: rooms::only_room(&a, id)?,
        name: attr_str(&m, t, "name"),
        key: attr_str(&m, t, "key"),
        state: attr_str(&m, t, "state"),
        team: first_ref(&m, "team").ok_or_else(broken)?,
        version: m["_version"].clone(),
        member,
    }))
}

/// Whether the module made the account for an agent, which belongs to one member of one team. The
/// account of a released agent is told by its origin.
pub fn of_module(account: &Value) -> bool {
    first_ref(account, "a2aAgent").is_some()
        || attr_str(account, "base:AgentAccount", "origin") == ORIGIN
}

/// The agent an account belongs to, if the module made the account.
pub fn of_account(sys: &dyn Host, account: &Value) -> Result<Option<Agent>, String> {
    match first_ref(account, "a2aAgent") {
        Some(id) => load(sys, &id),
        None => Ok(None),
    }
}

pub fn unknown_agent(id: &str) -> String {
    error(
        "a2a.unknown_agent",
        404,
        "no agent with this id that you may manage",
        "Call a2a:agents for the agents you sponsor.",
        json!({ "agent": id }),
    )
}

pub fn agent_removed(id: &str) -> String {
    error(
        "a2a.agent_removed",
        409,
        "this agent is removed",
        "Removing is final: bring a new agent into the team with a2a:addAgent, under another name.",
        json!({ "agent": id }),
    )
}

/// Whether the caller administers the tenant: may the caller change group memberships at the root?
pub fn is_admin(caller: &dyn Host, sys: &dyn Host) -> Result<bool, String> {
    match first_ref(&sys.get(&module_room(sys)?)?, "parent") {
        Some(root) => caller.may(&root, "create@base:GroupMembership"),
        None => Ok(false),
    }
}

/// The sponsor of an agent; `None` when the sponsor's account was deleted, or the agent has no
/// account any more.
pub fn sponsor_of(sys: &dyn Host, agent: &Agent) -> Result<Option<String>, String> {
    match &agent.account {
        Some(a) => sponsor_in(sys, &sys.account_info(a)?),
        None => Ok(None),
    }
}

/// The sponsor `account_info` names. The kernel goes on naming one whose account is deleted, and refuses
/// every question about it, or, in the order that deleted it, answers it as deleted: that is none.
fn sponsor_in(sys: &dyn Host, info: &Value) -> Result<Option<String>, String> {
    let Some(sponsor) = param_str(info, "sponsor") else {
        return Ok(None);
    };
    match sys.get(sponsor) {
        Ok(o) if crate::deleted(&o) => Ok(None),
        Ok(_) => Ok(Some(sponsor.to_string())),
        Err(e) if kernel_error_id(&e).as_deref() == Some("object.not_found") => Ok(None),
        Err(e) => Err(e),
    }
}

/// An agent for its sponsor or an administrator; the same answer for a foreign and an unknown one.
fn managed(caller: &dyn Host, sys: &dyn Host, id: &str) -> Result<Agent, String> {
    let a = load(sys, id)?.ok_or_else(|| unknown_agent(id))?;
    if sponsor_of(sys, &a)?.as_deref() == Some(caller.me().as_str()) || is_admin(caller, sys)? {
        Ok(a)
    } else {
        Err(unknown_agent(id))
    }
}

/// The accounts a person sponsors among those the module made. The end also names accounts of
/// other modules; the carrier reads every account, so no page of it is empty before the last. Any
/// other account sponsors nobody: the kernel knows the end at people's accounts only and refuses
/// the question elsewhere (`reference.unknown_end`).
fn sponsored(sys: &dyn Host, person: &str) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    if !has_type(&sys.get(person)?, "base:PersonAccount") {
        return Ok(out);
    }
    for id in all_ends(sys, person, "sponsored")? {
        let account = sys.get(&id)?;
        if attr_str(&account, "base:AgentAccount", "origin") == ORIGIN {
            out.push(account);
        }
    }
    Ok(out)
}

/// The agents a person sponsors in any team, removed ones included.
pub fn sponsored_agents(sys: &dyn Host, person: &str) -> Result<Vec<Agent>, String> {
    let mut out = Vec::new();
    for account in sponsored(sys, person)? {
        out.extend(of_account(sys, &account)?);
    }
    Ok(out)
}

/// The agents a person sponsors in a team, removed ones included.
pub fn sponsored_in_team(sys: &dyn Host, person: &str, team: &str) -> Result<Vec<Agent>, String> {
    let mut out = sponsored_agents(sys, person)?;
    out.retain(|a| a.team == team);
    Ok(out)
}

/// The refusal of a sponsor who leaves a team, or whose account is released, while an agent of theirs
/// is in one.
pub fn sponsor_has_agents(agents: Vec<Value>) -> String {
    error(
        "a2a.sponsor_has_agents",
        409,
        "this person sponsors agents that are not removed",
        "Remove them with a2a:removeAgent, or let an administrator pass them to another member of the team with a2a:transferSponsor.",
        json!({ "agents": agents }),
    )
}

/// The id of a person's active member in a team, with its version and name.
fn active_in_team(
    sys: &dyn Host,
    person: &str,
    team: &str,
) -> Result<Option<(String, Value)>, String> {
    for id in all_ends(sys, person, "a2aMembers")? {
        let m = sys.get(&id)?;
        if attr_str(&m, "a2a:Member", "state") == ACTIVE
            && first_ref(&m, "team").as_deref() == Some(team)
        {
            return Ok(Some((id, m)));
        }
    }
    Ok(None)
}

/// Whether `person` is an active member of the team (for the check at the end of an order).
pub fn is_active_in_team(sys: &dyn Host, person: &str, team: &str) -> Result<bool, String> {
    Ok(active_in_team(sys, person, team)?.is_some())
}

pub fn switched_off(account: &Value) -> bool {
    attr(account, "base:Account", "deactivated").and_then(Value::as_bool) == Some(true)
}

/// An update that changes nothing but the version of a member the operation relies on: with
/// `expectVersions` a member that left or was removed meanwhile refuses the order.
pub fn touch(member: &str, state: &str) -> Value {
    json!({ "op": "update", "id": member, "types": { "a2a:Member": { "state": state } } })
}

/// Brings an agent into the caller's team, in one order: a member (invited until the agent joins),
/// a room of the agent below `a2a/agents`, an agent account the kernel makes there with the caller
/// as its sponsor, the `a2a:Agent`, the mailbox, the rights of the agent and of its sponsor, and a
/// code the agent redeems for its token. The code stands in this answer only.
pub fn add_agent(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    // the account that may go meanwhile is the caller's: nobody else sees the new one yet
    bring_agent(caller, sys, p).map_err(|e| unless_gone(sys, &caller.me(), e))
}

fn bring_agent(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let refused = || {
        not_allowed(
            "you may not bring agents into a team",
            "Ask a tenant administrator for the profile a2a:agentHost; only people hold it.",
        )
    };
    let me = caller.me();
    let person = has_type(&sys.get(&me)?, "base:PersonAccount");
    if !person || !caller.may(&module_room(sys)?, "create@a2a:Hosting")? {
        return Err(refused());
    }
    let own = active_member(caller, sys, p)?;
    let given = required(p, "name")?;
    let bad_name = |description: &str| {
        bad(
            "a2a.bad_parameters",
            description,
            "Choose a short name like 'reviewer-2' or 'Review Agent'.",
            json!({ "field": "name", "name": given }),
        )
    };
    let name = rules::name(given, "name").map_err(|_| {
        bad_name(
            "a name has 1 to 64 characters: letters, digits, '_', '-' and single spaces inside",
        )
    })?;
    let team_key = own.key.split('/').next().unwrap_or_default();
    let key = format!("{team_key}/{}", rules::key(&name));
    if key.chars().count() > ACCOUNT_NAME_CHARS {
        return Err(bad_name(
            "the names of team and agent together have at most 99 characters",
        ));
    }
    let mission = rules::mission(param_str(p, "mission").unwrap_or(""), "mission")?;
    let taken = |agent: Option<String>| {
        let mut params = json!({ "name": name });
        if let Some(a) = agent {
            params["agent"] = json!(a);
        }
        error(
            "a2a.name_taken",
            409,
            "this name is taken in the team",
            "Choose another name; names stay taken for good. If params name an agent of yours, get a new code for it with a2a:issueCode.",
            params,
        )
    };
    let found = sys.query("a2a:Member", &json!({ "equals": { "key": key } }))?;
    if let Some(id) = found
        .as_array()
        .and_then(|a| a.first())
        .and_then(|m| param_str(m, "id"))
    {
        // the caller learns of the agent only when it is their own
        let agent = match first_ref(&sys.get(id)?, "agent") {
            Some(a) => load(sys, &a)?,
            None => None,
        };
        let mine = match agent {
            Some(a) if sponsor_of(sys, &a)?.as_deref() == Some(me.as_str()) => Some(a.id),
            _ => None,
        };
        return Err(taken(mine));
    }
    refuse_full_team(sys, &own.team)?;
    let used = sponsored(sys, &me)?.len();
    if used >= AGENTS_PER_SPONSOR {
        return Err(error(
            "a2a.agent_limit",
            409,
            "you sponsor as many agents as one person may",
            "An administrator can pass one of them to another sponsor with a2a:transferSponsor; removed and switched-off agents count as well.",
            json!({ "max": AGENTS_PER_SPONSOR, "used": used }),
        ));
    }
    let team_name = attr_str(&sys.get(&own.team)?, "a2a:Team", "name");
    let tr = team_room(sys, &own.team)?;
    let agents_room = rooms::agents_room(sys)?;

    // the account does not exist yet: the member first holds a slot derived from its key
    let done = sys
        .order(&expecting(
            vec![
                touch(&own.id, ACTIVE),
                json!({ "op": "create", "ref": "member", "room": tr, "types": { "a2a:Member": { "name": name, "key": key, "mission": mission, "state": INVITED, "slot": format!("pending:{key}"), "teamName": team_name } } }),
                json!({ "op": "link", "reference": "a2a:Member.team", "from": "member", "to": own.team }),
            ],
            &[(&own.id, &own.version)],
        ))
        .map_err(|e| {
            if kernel_error_id(&e).is_some_and(|id| id.ends_with("not_unique")) {
                taken(None)
            } else {
                e
            }
        })?;
    let member = created(&done, "member")?;
    let done = sys.order(&json!([rooms::room_op("ar", &member, &agents_room)]))?;
    let account = sys.create_agent_account(&key, &created(&done, "ar")?)?;
    let mut ops = vec![
        json!({ "op": "create", "ref": "agent", "room": "ar", "types": { "a2a:Agent": {} } }),
        json!({ "op": "link", "reference": "a2a:Agent.member", "from": "agent", "to": member }),
        json!({ "op": "link", "reference": "a2a:Agent.account", "from": "agent", "to": account }),
        json!({ "op": "link", "reference": "a2a:Member.account", "from": member, "to": account }),
        json!({ "op": "update", "id": member, "types": { "a2a:Member": { "slot": team_slot(&own.team, &account) } } }),
        rooms::room_op("mb", &key, &tr),
        json!({ "op": "place", "id": member, "room": "mb" }),
    ];
    ops.extend(rooms::assignment_ops("am", MAILBOX, &account, "mb"));
    ops.extend(rooms::assignment_ops("as", AGENT_SELF, &account, "ar"));
    ops.extend(rooms::assignment_ops("sp", SPONSOR, &me, "ar"));
    ops.extend(rooms::assignment_ops("sr", SPONSOR_READER, &me, "mb"));
    let done = sys.order(&Value::Array(ops))?;
    let code = sys.issue_redeem_code(&account, CODE_TTL_MINUTES)?;
    Ok(
        json!({ "agent": done["agent"], "member": member, "account": account, "code": code["secret"], "expires": code["expires"] }),
    )
}

/// A new code for an agent, for its sponsor only. It always ends the agent's tokens and an open
/// code first, so a running agent stops until it has redeemed the new one.
pub fn issue_code(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "agent")?;
    let a = load(sys, id)?.ok_or_else(|| unknown_agent(id))?;
    let Some(account) = &a.account else {
        // nobody sponsors it any more; only an administrator learns that there was such an agent
        return Err(if a.removed() && is_admin(caller, sys)? {
            agent_removed(id)
        } else {
            unknown_agent(id)
        });
    };
    let info = sys.account_info(account)?;
    if param_str(&info, "sponsor") != Some(caller.me().as_str()) {
        return Err(unknown_agent(id));
    }
    if a.removed() {
        return Err(agent_removed(id));
    }
    if info["active"] != json!(true) {
        let by = attr(&sys.get(account)?, "base:AgentAccount", "deactivatedBy").cloned();
        return Err(error(
            "a2a.agent_deactivated",
            409,
            "the account of this agent is switched off",
            &format!("A tenant administrator switches it on: #a=_id&n=o:{account}"),
            json!({ "agent": id, "deactivatedBy": by }),
        ));
    }
    sys.revoke_tokens(account)?;
    // the kernel looks at the sponsor again, under its lock: the agent was passed on meanwhile
    let code =
        sys.issue_redeem_code(account, CODE_TTL_MINUTES)
            .map_err(|e| match kernel_error_id(&e).as_deref() {
                Some("agent.not_sponsor") => unknown_agent(id),
                _ => e,
            })?;
    Ok(json!({ "code": code["secret"], "expires": code["expires"] }))
}

/// Removes an agent for good, for its sponsor or an administrator: the account is switched off and
/// its tokens end, the member leaves the team, open requests are withdrawn. Rights granted to the
/// agent stay at the switched-off account until somebody ends them. Repeating it only withdraws a
/// request that came in meanwhile.
pub fn remove_agent(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "agent")?;
    let a = managed(caller, sys, id)?;
    let mut ops = Vec::new();
    if !a.removed() {
        ops.push(json!({ "op": "update", "id": a.member, "types": { "a2a:Member": { "state": LEFT, "slot": left_slot(&a.member) } } }));
        // the membership in the team's group ended with the account
        if a.state == ACTIVE
            && let Some(account) = &a.account
        {
            ops.extend(rooms::membership_end_ops(sys, &a.key, &a.team, account)?);
        }
    }
    let open = requests::open_of(sys, &a.id)?;
    if !open.is_empty() {
        let at = now(caller)?;
        for r in &open {
            let withdrawn = json!({ "result": requests::WITHDRAWN, "decidedAt": at });
            ops.extend(requests::close_ops(&r.id, withdrawn));
        }
    }
    if !a.removed()
        && let Some(account) = &a.account
    {
        sys.deactivate_account(account)?;
        sys.revoke_tokens(account)?;
    }
    if !ops.is_empty() {
        // the member is written unless the agent was removed before: an agent that joined
        // meanwhile is in the team's group, which `ops` would not know
        let mut versions = vec![(a.member.as_str(), &a.version)];
        versions.extend(open.iter().map(|r| (r.id.as_str(), &r.version)));
        sys.order(&expecting(ops, &versions))?;
    }
    Ok(json!({ "agent": id, "removed": true }))
}

/// Passes an agent to another sponsor, an active person in the agent's team; for an administrator
/// with the guardian role (the kernel checks that role). The agent keeps its rights and tokens.
/// What the old sponsor held at the agent goes to the new one, open requests with it. Repeating it
/// with the same sponsor writes only what is missing.
pub fn transfer_sponsor(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "agent")?;
    let a = match load(sys, id)? {
        Some(a) if is_admin(caller, sys)? => a,
        _ => return Err(unknown_agent(id)),
    };
    let account = match &a.account {
        Some(account) if !a.removed() => account,
        _ => return Err(agent_removed(id)),
    };
    let new = required(p, "sponsor")?;
    let bad_sponsor = || {
        error(
            "a2a.bad_sponsor",
            409,
            "the new sponsor is an active person account and an active member of the agent's team",
            "Pass the id of a person's account whose member in this team is active.",
            json!({ "agent": id, "sponsor": new }),
        )
    };
    sys.get(new)
        .ok()
        .filter(|o| has_type(o, "base:PersonAccount") && !switched_off(o))
        .ok_or_else(bad_sponsor)?;
    let (new_member, m) = active_in_team(sys, new, &a.team)?.ok_or_else(bad_sponsor)?;

    let old = sponsor_of(sys, &a)?;
    let changes = old.as_deref() != Some(new);
    // the account that hands over; on a repetition nobody does
    let old = old.filter(|_| changes);
    let mailbox = mailbox_room(sys, &a.member, &team_room(sys, &a.team)?)?;
    let holders: Vec<&str> = old.iter().map(String::as_str).chain([new]).collect();
    let mut ops = Vec::new();
    for (local, profile, room) in [("sp", SPONSOR, &a.room), ("sr", SPONSOR_READER, &mailbox)] {
        let mut held = rooms::assignments_of(sys, profile, &holders)?;
        held.retain(|h| h.room == *room);
        for h in held.iter().filter(|h| old.as_ref() == Some(&h.holder)) {
            ops.push(json!({ "op": "delete", "id": h.id }));
        }
        if !held.iter().any(|h| h.holder == new) {
            ops.extend(rooms::assignment_ops(local, profile, new, room));
        }
    }
    let open = requests::open_of(sys, &a.id)?;
    for r in &open {
        // read first: ending a link that is not there refuses the order, and the kernel would
        // make a second link beside an equal one
        let assignees = all_ends(sys, &r.id, "assignees")?;
        if let Some(o) = old.as_ref().filter(|o| assignees.contains(o)) {
            ops.push(json!({ "op": "unlink", "id": r.id, "end": "assignees", "target": o }));
        }
        if !assignees.iter().any(|x| x == new) {
            ops.push(json!({ "op": "link", "reference": "tasks:Task.assignees", "from": r.id, "to": new }));
        }
    }
    if changes {
        sys.set_sponsor(account, new)?;
    }
    if changes || !ops.is_empty() {
        // first, so that whatever changed meanwhile answers `a2a.changed`; every open request,
        // so that the old sponsor decides none beside the transfer
        let mut held = vec![touch(&new_member, ACTIVE), touch(&a.member, &a.state)];
        held.extend(open.iter().map(|r| requests::hold(&r.id)));
        ops.splice(0..0, held);
        let mut versions = vec![
            (new_member.as_str(), &m["_version"]),
            (a.member.as_str(), &a.version),
        ];
        versions.extend(open.iter().map(|r| (r.id.as_str(), &r.version)));
        sys.order(&expecting(ops, &versions))?;
    }
    Ok(json!({ "agent": id, "sponsor": new }))
}

/// Who sponsors an agent, as `{account, member, name}`: member and name as in the agent's team.
/// `None` when the sponsor's account was deleted.
fn sponsor_entry(sys: &dyn Host, sponsor: Option<&str>, team: &str) -> Result<Value, String> {
    let Some(account) = sponsor else {
        return Ok(Value::Null);
    };
    let member = active_in_team(sys, account, team)?;
    Ok(json!({
        "account": account,
        "member": member.as_ref().map(|(id, _)| id),
        "name": member.as_ref().map(|(_, m)| attr_str(m, "a2a:Member", "name")),
    }))
}

/// What `peers` says about a member beyond its own entry: nothing for a member that is no agent of
/// the module, else `{member, name}` of the sponsor, who reads the agent's mail, or `null` when it
/// has none or the sponsor's account is switched off. An agent without its account has no sponsor;
/// its last one reads on while the assignment at the mailbox lasts, and is named by it.
pub fn peer_sponsor(sys: &dyn Host, member: &str) -> Result<Option<Value>, String> {
    let Some(agent) = first_ref(&sys.get(member)?, "agent") else {
        return Ok(None);
    };
    let Some(a) = load(sys, &agent)? else {
        return Ok(None);
    };
    let sponsor = match &a.account {
        Some(_) => sponsor_of(sys, &a)?,
        None => {
            let mailbox = mailbox_room(sys, &a.member, &team_room(sys, &a.team)?)?;
            rooms::holder_at(sys, SPONSOR_READER, &mailbox)?
        }
    };
    let Some(sponsor) = sponsor else {
        return Ok(Some(Value::Null));
    };
    if switched_off(&sys.get(&sponsor)?) {
        return Ok(Some(Value::Null));
    }
    Ok(Some(match active_in_team(sys, &sponsor, &a.team)? {
        Some((id, m)) => json!({ "member": id, "name": attr_str(&m, "a2a:Member", "name") }),
        None => Value::Null,
    }))
}

/// The agents the caller sees: a person those they sponsor, an administrator all of them (and the
/// agent accounts without a sponsor that are members of a team), an agent itself.
pub fn agents(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let (offset, limit) = rules::window(p)?;
    let team = param_str(p, "team").filter(|t| !t.is_empty());
    let me = caller.me();
    let account = sys.get(&me)?;
    if is_agent(&account) {
        let own =
            of_account(sys, &account)?.filter(|a| team.is_none_or(|t| t == a.team) && offset == 0);
        let entries = match own {
            Some(a) => {
                let sponsor = sponsor_of(sys, &a)?;
                vec![json!({
                    "agent": a.id, "member": a.member, "name": a.name, "team": a.team, "removed": a.removed(),
                    "sponsor": sponsor_entry(sys, sponsor.as_deref(), &a.team)?,
                    "openRequests": requests::open_of(sys, &a.id)?.len(),
                })]
            }
            None => vec![],
        };
        return Ok(json!({ "entries": entries }));
    }
    let admin = is_admin(caller, sys)?;
    let mine = sponsored(sys, &me)?;
    // the mailboxes the caller reads along in: they tell the last sponsor of an agent without account
    let along: Vec<String> = rooms::assignments_of(sys, SPONSOR_READER, &[&me])?
        .into_iter()
        .map(|a| a.room)
        .collect();
    let ids: Vec<String> = if admin {
        query_all(sys, "a2a:Agent", json!({ "where": "", "limit": 500 }))?
            .iter()
            .filter_map(|a| param_str(a, "id").map(String::from))
            .collect()
    } else {
        let mut ids: Vec<String> = mine
            .iter()
            .filter_map(|a| first_ref(a, "a2aAgent"))
            .collect();
        if !along.is_empty() {
            for a in query_all(
                sys,
                "a2a:Agent",
                json!({ "where": "@a2a:released", "references": true, "limit": 500 }),
            )? {
                if let (Some(id), Some(member)) = (param_str(&a, "id"), first_ref(&a, "member"))
                    && mailbox_among(sys, &member, &along)?.is_some()
                {
                    ids.push(id.to_string());
                }
            }
        }
        ids
    };
    let open = requests::open_by_agent(sys)?;
    let mut window = Window::new(offset, limit);
    for id in &ids {
        if window.full() {
            break;
        }
        // without a filter, what lies before the window need not be read
        if team.is_none() && window.skip() {
            continue;
        }
        let Some(a) = load(sys, id)? else { continue };
        if team.is_some_and(|t| t != a.team) || (team.is_some() && window.skip()) {
            continue;
        }
        window.push(match &a.account {
            Some(account) => agent_entry(sys, &a, account, &me, admin, &open)?,
            None => released_entry(sys, &a, &along)?,
        });
    }
    if admin && !window.full() {
        for m in query_all(
            sys,
            "a2a:Member",
            json!({ "where": "state = 'active'", "references": true, "limit": 500 }),
        )? {
            if window.full() {
                break;
            }
            if let Some(e) = unsponsored_entry(sys, &m, team)?
                && !window.skip()
            {
                window.push(e);
            }
        }
    }
    let may_add = has_type(&account, "base:PersonAccount")
        && caller.may(&module_room(sys)?, "create@a2a:Hosting")?;
    Ok(json!({
        "entries": window.entries,
        "limit": { "max": AGENTS_PER_SPONSOR, "used": mine.len() },
        "may": { "addAgent": may_add && mine.len() < AGENTS_PER_SPONSOR },
    }))
}

/// The one of `boxes` a member lies in: its mailbox, as far as it is among them.
fn mailbox_among(sys: &dyn Host, member: &str, boxes: &[String]) -> Result<Option<String>, String> {
    let mut lies = rooms::rooms_of(&sys.get(member)?).into_iter();
    Ok(lies.find(|r| boxes.contains(r)))
}

/// The fields of an entry that tell about the access of the account.
const ACCESS: [&str; 5] = [
    "redeemedAt",
    "attemptsAfterUse",
    "tokens",
    "tokenExpires",
    "lastUsed",
];

/// The entry of an agent whose account was released. Nothing is left to do with it; its
/// last sponsor reads its mail while the assignment at the mailbox lasts.
fn released_entry(sys: &dyn Host, a: &Agent, along: &[String]) -> Result<Value, String> {
    let mut e = json!({
        "agent": a.id, "member": a.member, "account": null, "name": a.name, "team": a.team,
        "removed": a.removed(), "released": true, "active": false, "deactivatedBy": null,
        "sponsor": null, "openRequests": 0,
        "may": { "issueCode": false, "removeAgent": false, "transferSponsor": false, "releaseAccount": false },
    });
    for k in ACCESS {
        e[k] = Value::Null;
    }
    if let Some(mailbox) = mailbox_among(sys, &a.member, along)? {
        e["mailbox"] = json!(mailbox);
    }
    Ok(e)
}

fn agent_entry(
    sys: &dyn Host,
    a: &Agent,
    account_id: &str,
    me: &str,
    admin: bool,
    open: &BTreeMap<String, usize>,
) -> Result<Value, String> {
    let info = sys.account_info(account_id)?;
    let account = sys.get(account_id)?;
    let sponsor = sponsor_in(sys, &info)?;
    let own = sponsor.as_deref() == Some(me);
    let active = info["active"] == json!(true);
    let mut e = json!({
        "agent": a.id, "member": a.member, "account": account_id, "name": a.name, "team": a.team,
        "removed": a.removed(), "released": false, "active": active,
        "deactivatedBy": attr(&account, "base:AgentAccount", "deactivatedBy"),
        "sponsor": sponsor_entry(sys, sponsor.as_deref(), &a.team)?,
        "openRequests": open.get(&a.id).copied().unwrap_or(0),
        "may": {
            "issueCode": own && !a.removed() && active,
            "removeAgent": !a.removed(),
            "transferSponsor": admin && !a.removed(),
            "releaseAccount": admin && a.removed() && !active,
        },
    });
    for k in ACCESS {
        e[k] = info[k].clone();
    }
    if own {
        e["mailbox"] = json!(mailbox_room(sys, &a.member, &team_room(sys, &a.team)?)?);
    }
    Ok(e)
}

/// The entry of an agent account an administrator made and invited, which has no sponsor.
fn unsponsored_entry(
    sys: &dyn Host,
    member: &Value,
    team: Option<&str>,
) -> Result<Option<Value>, String> {
    let in_team = first_ref(member, "team");
    if team.is_some() && in_team.as_deref() != team {
        return Ok(None);
    }
    let Some(account) = first_ref(member, "account") else {
        return Ok(None);
    };
    let o = sys.get(&account)?;
    if !is_agent(&o) || first_ref(&o, "a2aAgent").is_some() {
        return Ok(None);
    }
    Ok(Some(json!({
        "agent": null, "member": member["id"], "account": account, "name": attr_str(member, "a2a:Member", "name"),
        "team": in_team, "removed": false, "released": false, "active": !switched_off(&o), "sponsor": null, "openRequests": 0,
        "may": { "issueCode": false, "removeAgent": false, "transferSponsor": false, "releaseAccount": false },
    })))
}

/// A window over a list that is read only as far as needed.
pub struct Window {
    skip: usize,
    limit: usize,
    pub entries: Vec<Value>,
}

impl Window {
    pub fn new(offset: usize, limit: usize) -> Window {
        Window {
            skip: offset,
            limit,
            entries: Vec::new(),
        }
    }
    pub fn full(&self) -> bool {
        self.entries.len() >= self.limit
    }
    /// Counts one item before the window; false once the window has begun.
    pub fn skip(&mut self) -> bool {
        let before = self.skip > 0;
        self.skip -= usize::from(before);
        before
    }
    pub fn push(&mut self, e: Value) {
        self.entries.push(e);
    }
}
