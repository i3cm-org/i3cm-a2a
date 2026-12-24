//! The transaction hook: checks over several objects on the end state of an order, whoever wrote
//! it. It runs as the module's carrier, reads only, and refuses the whole order with an error.
//!
//! It is the net behind the checks of the operations. It does not know the person who called: the
//! kernel names the account that wrote, which is the carrier. That only the sponsor decides is
//! checked by `decide`; here, only that a decision came through an operation of the module, once.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::requests::{APPROVED, DECISION, REQUEST, TASK};
use crate::rooms::SPONSOR;
use crate::{
    Host, LEFT, agents, all_ends, attr, attr_str, error, first_ref, has_type, param_str, requests,
};

/// The refusal: ids only, because the hook's list of changes is not filtered by rights.
fn inconsistent(what: &str, id: &str) -> String {
    error(
        "a2a.inconsistent",
        409,
        "the order would leave objects of the module that do not fit together",
        "Repeat the operation; if it happens again, report it to the tenant administrator. Nothing is written.",
        json!({ "what": what, "id": id }),
    )
}

pub fn check(sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let t = param_str(p, "type").unwrap_or_default();
    for c in p
        .get("changed")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if c.get("deleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let id = param_str(c, "id").unwrap_or_default();
        match t {
            "a2a:Member" => member(sys, id, c)?,
            "a2a:Agent" => agent(sys, id, c)?,
            REQUEST => request(sys, id, c)?,
            "a2a:Message" => message(sys, id)?,
            _ => {}
        }
    }
    Ok(json!({}))
}

fn lists(c: &Value, field: &str, value: &str) -> bool {
    c.get(field)
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(value)))
}

/// Whether `account` is among those that wrote the object: the kernel names one id, or a list.
fn wrote(c: &Value, account: &str) -> bool {
    param_str(c, "by") == Some(account) || lists(c, "by", account)
}

/// A member that has left: a person sponsors no agent in that team any more; an agent's account is
/// switched off and none of its requests is open. Only what the module's carrier wrote is checked:
/// others write no more than parts of other modules, and an administrator may have switched the account
/// on again since, which is no reason to refuse their order.
fn member(sys: &dyn Host, id: &str, c: &Value) -> Result<(), String> {
    if !wrote(c, &sys.me()) {
        return Ok(());
    }
    let wrong = || inconsistent("member", id);
    let m = sys.get(id).map_err(|_| wrong())?;
    if attr_str(&m, "a2a:Member", "state") != LEFT {
        return Ok(());
    }
    if let Some(agent) = first_ref(&m, "agent") {
        let a = agents::load(sys, &agent).ok().flatten().ok_or_else(wrong)?;
        let off = sys.account_info(&a.account)?["active"] == json!(false);
        if !off || !requests::open_of(sys, &a.id)?.is_empty() {
            return Err(wrong());
        }
        return Ok(());
    }
    // a member of version 0.1 may lack its account
    let (Some(account), Some(team)) = (first_ref(&m, "account"), first_ref(&m, "team")) else {
        return Ok(());
    };
    if !has_type(
        &sys.get(&account).map_err(|_| wrong())?,
        "base:PersonAccount",
    ) {
        return Ok(());
    }
    let left: Vec<Value> = agents::sponsored_in_team(sys, &account, &team)?
        .iter()
        .filter(|a| !a.removed())
        .map(|a| json!({ "id": a.id }))
        .collect();
    if left.is_empty() {
        Ok(())
    } else {
        Err(agents::sponsor_has_agents(left))
    }
}

/// An agent: member and account are set and belong together, the account is one the module made; a
/// new agent's sponsor is an active member of its team.
fn agent(sys: &dyn Host, id: &str, c: &Value) -> Result<(), String> {
    let wrong = || inconsistent("agent", id);
    let a = agents::load(sys, id).ok().flatten().ok_or_else(wrong)?;
    let m = sys.get(&a.member).map_err(|_| wrong())?;
    if first_ref(&m, "account").as_deref() != Some(a.account.as_str()) {
        return Err(wrong());
    }
    let sponsor = agents::sponsor_of(sys, &a.account).map_err(|_| wrong())?;
    if lists(c, "kinds", "create") {
        let sponsor = sponsor.ok_or_else(wrong)?;
        if !agents::is_active_in_team(sys, &sponsor, &a.team)? {
            return Err(wrong());
        }
    }
    Ok(())
}

/// A request carries either its task or its decision. What the module's carrier wrote is checked
/// further; others may write the task part (the escalation of the tasks module does), and refusing
/// their order would refuse everything else in it.
fn request(sys: &dyn Host, id: &str, c: &Value) -> Result<(), String> {
    let wrong = || inconsistent("request", id);
    let r = sys.get(id).map_err(|_| wrong())?;
    let (open, decided) = (has_type(&r, TASK), has_type(&r, DECISION));
    if open == decided {
        return Err(wrong());
    }
    let carrier = sys.me();
    if decided {
        let approved = attr_str(&r, DECISION, "result") == APPROVED;
        let assigned = attr(&r, DECISION, "assignmentId").is_some_and(|a| !a.is_null());
        // a decision made in this order was written by the carrier and nobody else
        let own = param_str(c, "by") == Some(carrier.as_str());
        if approved != assigned || (lists(c, "attached", DECISION) && !own) {
            return Err(wrong());
        }
    } else if wrote(c, &carrier) {
        let agent = first_ref(&r, "agent").ok_or_else(wrong)?;
        let a = agents::load(sys, &agent)?.ok_or_else(wrong)?;
        let answers = match agents::sponsor_of(sys, &a.account)? {
            Some(s) => all_ends(sys, id, "assignees")?.contains(&s),
            None => true,
        };
        if attr_str(&r, TASK, "role") != SPONSOR || !answers || a.removed() {
            return Err(wrong());
        }
    }
    Ok(())
}

/// A message: one delivery for each recipient it names, all of them members of its team.
fn message(sys: &dyn Host, id: &str) -> Result<(), String> {
    let wrong = || inconsistent("message", id);
    let m = sys.get(id).map_err(|_| wrong())?;
    let team = first_ref(&m, "team").ok_or_else(wrong)?;
    let mut named: Vec<String> = attr(&m, "a2a:Message", "recipientNames")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_str().map(String::from))
        .collect();
    let mut recipients = BTreeSet::new();
    let mut reached = Vec::new();
    for d in all_ends(sys, id, "deliveries")? {
        let delivery = sys.get(&d).map_err(|_| wrong())?;
        let recipient = first_ref(&delivery, "recipient").ok_or_else(wrong)?;
        let r = sys.get(&recipient).map_err(|_| wrong())?;
        if first_ref(&r, "team").as_ref() != Some(&team) || !recipients.insert(recipient) {
            return Err(wrong());
        }
        reached.push(attr_str(&r, "a2a:Member", "name"));
    }
    named.sort();
    reached.sort();
    if named == reached {
        Ok(())
    } else {
        Err(wrong())
    }
}
