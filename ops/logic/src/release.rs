//! Releasing an account: every reference of the module to it ends, so that the kernel can delete it.
//! What the account did stays: its members keep their names and their mail, and an agent its requests.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::check::inconsistent;
use crate::rooms::{self, MAILBOX};
use crate::{
    Host, LEFT, Me, account, agents, all_ends, end_membership, error, expecting, first_ref,
    param_str, requests, required, settled, unknown_account, unless_gone,
};

fn unlink_account(id: &str) -> Value {
    json!({ "op": "unlink", "id": id, "end": "account" })
}

/// Releases a switched-off account for good, for a tenant administrator: all its members and its agent
/// lose it in one order, or none. Who is switched off cannot leave any more: a member that has not left does
/// so in the same order, with the steps of `leave`; an agent is removed first. The rights at the mailboxes of
/// these members end, those of the account itself and those it held as the sponsor of agents in their teams.
/// Repeating it writes nothing.
pub fn release_account(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let given = required(p, "account")?;
    release(caller, sys, given).map_err(|e| unless_gone(sys, given, e))
}

fn release(caller: &dyn Host, sys: &dyn Host, given: &str) -> Result<Value, String> {
    // one answer for an unknown account and for a caller who may not ask
    if !agents::is_admin(caller, sys)? {
        return Err(unknown_account(given));
    }
    let (found, _) = account(sys, given)?;
    let held = sys.get(&found).map_err(|_| unknown_account(given))?;
    let id = param_str(&held, "id").unwrap_or(&found).to_string();
    let switched_on = || {
        error(
            "a2a.account_active",
            409,
            "this account is switched on",
            "Switch the account off first. Releasing it cannot be undone.",
            json!({ "account": id }),
        )
    };
    if !agents::switched_off(&held) {
        return Err(switched_on());
    }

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
                return Err(error(
                    "a2a.still_member",
                    409,
                    "this account belongs to an agent that is not removed",
                    "Remove the agent first with a2a:removeAgent.",
                    json!({ "members": [e] }),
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
    let mut endings = BTreeMap::new();
    for (m, _) in members.iter().filter(|(m, _)| m.state != LEFT) {
        endings.insert(m.id.clone(), end_membership(sys, m, &id)?);
    }

    // members, then the agent, then deliveries, each by id: the order every operation locks in
    let mut ops = Vec::new();
    let mut versions = Vec::new();
    for (m, _) in &members {
        ops.extend(endings.get(&m.id).map(|e| e.update.clone()));
        ops.push(unlink_account(&m.id));
        versions.push((m.id.as_str(), &m.version));
    }
    if let Some((a, version)) = &agent {
        ops.push(unlink_account(a));
        versions.push((a.as_str(), version));
    }
    let mut deliveries: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for d in endings.values().flat_map(|e| &e.asked) {
        deliveries.insert(d.id.clone(), d.update_ops(None, true));
        versions.push((d.id.as_str(), &d.version));
    }
    // version 0.1 bound deliveries and messages to accounts; the upgrade ended that
    let old = all_ends(sys, &id, "a2aDeliveries")?;
    for d in &old {
        let steps = deliveries.entry(d.clone()).or_default();
        steps.push(unlink_account(d));
    }
    ops.extend(deliveries.into_values().flatten());

    // the places in the groups of the teams and the rights at the mailboxes, each once
    let mut ends: BTreeSet<String> = endings
        .values()
        .flat_map(|e| &e.ends)
        .filter_map(|op| param_str(op, "id").map(String::from))
        .collect();
    if !members.is_empty() {
        for a in rooms::assignments_of(sys, MAILBOX, &[&id])? {
            if members.iter().any(|(_, lies)| lies.contains(&a.room)) {
                ends.insert(a.id);
            }
        }
        let mut teams: Vec<&str> = members.iter().map(|(m, _)| m.team.as_str()).collect();
        teams.sort();
        teams.dedup();
        ends.extend(rooms::sponsoring(sys, &id, &teams)?);
    }
    ops.extend(ends.iter().map(|a| json!({ "op": "delete", "id": a })));
    if !ops.is_empty() {
        sys.order(&expecting(ops, &versions))?;
        // `expectVersions` says nothing of the account, which the order does not write. But the kernel holds the
        // target of a link it ends until the operation is over: nobody switches the account on from here on,
        // and whoever did so since it was read shows now. Mostly it does not come to this: once the order has
        // written something, an account changed since the operation began is `order.retry`, the kernel repeats
        // the operation once, and that ends at the first check. In a transaction of the caller the hold ends with
        // this call; until the end the kernel then keeps the account only from being deleted
        if !agents::switched_off(&sys.get(&id)?) {
            return Err(switched_on());
        }
    }
    let released: Vec<Value> = members
        .iter()
        .map(|(m, _)| {
            json!({ "member": m.id, "team": m.team, "name": m.name, "ended": endings.contains_key(&m.id) })
        })
        .collect();
    Ok(json!({
        "account": id, "members": released, "agent": agent.map(|(a, _)| a), "old_links": old.len(),
        "held_by_frozen": all_ends(sys, &id, "a2aSent")?.len(),
    }))
}
