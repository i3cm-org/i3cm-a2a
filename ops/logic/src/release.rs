//! Releasing an account: every reference of the module to it ends, so that the kernel can delete it.
//! What the account did stays: its members keep their names and their mail, and an agent its requests.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::check::inconsistent;
use crate::rooms::{self, MAILBOX};
use crate::{
    Host, LEFT, Me, account, agents, all_ends, error, expecting, first_ref, kernel_error_id,
    param_str, requests, required, settled, team_room, unknown_account,
};

/// The refusal of an account that is somewhere a member still.
fn still_member(members: Vec<Value>, hint: &str) -> String {
    error(
        "a2a.still_member",
        409,
        "this account is a member of a team that has not left",
        hint,
        json!({ "members": members }),
    )
}

fn unlink_account(id: &str) -> Value {
    json!({ "op": "unlink", "id": id, "end": "account" })
}

/// Releases a switched-off account for good, for a tenant administrator: all its members and its agent
/// lose it in one order, or none. The rights at the mailboxes of these members end, those of the account
/// itself and those by which it read along with agents in their teams. Repeating it writes nothing.
pub fn release_account(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let given = required(p, "account")?;
    release(caller, sys, given).map_err(|e| {
        // somebody deleted the account meanwhile
        let missing = kernel_error_id(&e).as_deref() == Some("object.not_found");
        if missing && account(sys, given).is_err() {
            unknown_account(given)
        } else {
            e
        }
    })
}

fn release(caller: &dyn Host, sys: &dyn Host, given: &str) -> Result<Value, String> {
    // one answer for an unknown account and for a caller who may not ask
    if !agents::is_admin(caller, sys)? {
        return Err(unknown_account(given));
    }
    let (found, _) = account(sys, given)?;
    let held = sys.get(&found).map_err(|_| unknown_account(given))?;
    let id = param_str(&held, "id").unwrap_or(&found).to_string();
    if !agents::switched_off(&held) {
        return Err(error(
            "a2a.account_active",
            409,
            "this account is switched on",
            "Switch the account off first. Releasing it cannot be undone.",
            json!({ "account": id }),
        ));
    }
    let entry = |m: &Me| json!({ "member": m.id, "team": m.team, "name": m.name });
    let with_state = |m: &Me| {
        let mut e = entry(m);
        e["state"] = json!(m.state);
        e
    };

    let mut members = Vec::new();
    for m in all_ends(sys, &id, "a2aMembers")? {
        let o = settled(sys, &m)?;
        // another call may have released it since the end was read
        if first_ref(&o, "account").as_ref() == Some(&id) {
            let me = Me::of(&m, &o).ok_or_else(|| inconsistent("member", &m))?;
            members.push((me, rooms::rooms_of(&o)));
        }
    }
    members.sort_by(|(a, _), (b, _)| a.id.cmp(&b.id));

    let agent = match first_ref(&held, "a2aAgent") {
        Some(a) => {
            let version = sys.get(&a)?["_version"].clone();
            let a = agents::load(sys, &a)?.ok_or_else(|| inconsistent("agent", &a))?;
            if !a.removed() {
                let e =
                    json!({ "member": a.member, "team": a.team, "name": a.name, "state": a.state });
                return Err(still_member(
                    vec![e],
                    "Remove the agent first with a2a:removeAgent.",
                ));
            }
            if !requests::open_of(sys, &a.id)?.is_empty() {
                return Err(inconsistent("agent", &a.id));
            }
            Some((a.id, version))
        }
        None => None,
    };
    let sponsored: Vec<Value> = agents::sponsored_agents(sys, &id)?
        .iter()
        .filter(|a| !a.removed())
        .map(|a| json!({ "id": a.id, "name": a.name, "team": a.team }))
        .collect();
    if !sponsored.is_empty() {
        return Err(agents::sponsor_has_agents(sponsored));
    }
    let staying: Vec<Value> = members
        .iter()
        .filter(|(m, _)| m.state != LEFT)
        .map(|(m, _)| with_state(m))
        .collect();
    if !staying.is_empty() {
        return Err(still_member(
            staying,
            "Switch the account on again and let it leave with a2a:leave.",
        ));
    }

    // members, then the agent, then deliveries, each by id: the order every operation locks in
    let mut ops = Vec::new();
    let mut versions = Vec::new();
    for (m, _) in &members {
        ops.push(unlink_account(&m.id));
        versions.push((m.id.as_str(), &m.version));
    }
    if let Some((a, version)) = &agent {
        ops.push(unlink_account(a));
        versions.push((a.as_str(), version));
    }
    // version 0.1 bound deliveries and messages to accounts; the upgrade ended that
    let mut deliveries: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let old = all_ends(sys, &id, "a2aDeliveries")?;
    for d in &old {
        let steps = deliveries.entry(d.clone()).or_default();
        steps.push(unlink_account(d));
    }
    ops.extend(deliveries.into_values().flatten());

    // the rights at the mailboxes, each once
    let mut ends = BTreeSet::new();
    if !members.is_empty() {
        for a in rooms::assignments_of(sys, MAILBOX, &[&id])? {
            if members.iter().any(|(_, lies)| lies.contains(&a.room)) {
                ends.insert(a.id);
            }
        }
        let mut teams = Vec::new();
        for (m, _) in &members {
            teams.push(team_room(sys, &m.team)?);
        }
        ends.extend(rooms::reading_along(sys, &id, &teams)?);
    }
    ops.extend(ends.iter().map(|a| json!({ "op": "delete", "id": a })));
    if !ops.is_empty() {
        sys.order(&expecting(ops, &versions))?;
    }
    let released: Vec<Value> = members
        .iter()
        .map(|(m, _)| {
            let mut e = entry(m);
            e["ended"] = json!(false);
            e
        })
        .collect();
    Ok(json!({
        "account": id, "members": released, "agent": agent.map(|(a, _)| a), "old_links": old.len(),
        "held_by_frozen": all_ends(sys, &id, "a2aSent")?.len(),
    }))
}
