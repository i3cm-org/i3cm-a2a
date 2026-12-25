//! The transaction hook: checks over several objects on the end state of an order, whoever wrote
//! it. It runs as the module's carrier, reads only, and refuses the whole order with an error.
//!
//! It is the net behind the checks of the operations. It does not know the person who called: the
//! kernel names the account that wrote, which is the carrier. That only the sponsor decides is
//! checked by `decide`; here, only that a decision came through an operation of the module, once.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::cards::{self, ANSWER, ASKS, Card, DELIVERY, INFO};
use crate::requests::{APPROVED, DECISION, REQUEST, TASK};
use crate::rooms::SPONSOR;
use crate::{
    ACTIVE, Host, KEPT_BY_TASKS, LEFT, agents, all_ends, attr, attr_str, error, first_ref,
    has_type, param_str, query_all, refs, requests,
};

const ACCOUNT: &str = "base:Account";

/// The refusal: ids only, because the hook's list of changes is not filtered by rights.
pub(crate) fn inconsistent(what: &str, id: &str) -> String {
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
    if t == ACCOUNT {
        return accounts_gone(sys, p);
    }
    // the answers of one message belong to one card: it is read once
    let mut answered = BTreeMap::new();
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
            ANSWER => answer(sys, id, &mut answered)?,
            DELIVERY => delivery(sys, id, c)?,
            _ => {}
        }
    }
    Ok(json!({}))
}

/// Accounts deleted in this order, whoever deleted them: no member that has not left was bound to one
/// of them. The kernel ends the links of what it deletes, so the member is found by its slot, which
/// names the account; one that lost another account earlier stops nothing. Who deletes an account may not
/// know of its teams: the answer names nobody.
fn accounts_gone(sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let changed = p.get("changed").and_then(Value::as_array);
    let gone: BTreeSet<&str> = changed
        .into_iter()
        .flatten()
        .filter(|c| c.get("deleted").and_then(Value::as_bool) == Some(true))
        .filter_map(|c| param_str(c, "id"))
        .collect();
    if gone.is_empty() {
        return Ok(json!({}));
    }
    let unbound = json!({ "where": "@a2a:unbound", "limit": 500 });
    for m in query_all(sys, "a2a:Member", unbound)? {
        let slot = attr_str(&m, "a2a:Member", "slot");
        if slot.split(':').any(|part| gone.contains(part)) {
            return Err(error(
                "a2a.account_bound",
                409,
                "this account is a member of a team, or invited to one",
                "Switch the account off instead of deleting it, or switch it off, let a tenant administrator release it with a2a:releaseAccount, and then delete it.",
                json!({}),
            ));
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
/// switched off or gone and none of its requests is open; no card waits for somebody who has left.
/// Any other member has its account. Only what the module's carrier wrote is checked: others write no
/// more than parts of other modules, and an administrator may have switched the account on again since,
/// which is no reason to refuse their order.
fn member(sys: &dyn Host, id: &str, c: &Value) -> Result<(), String> {
    if !wrote(c, &sys.me()) {
        return Ok(());
    }
    let wrong = || inconsistent("member", id);
    let m = sys.get(id).map_err(|_| wrong())?;
    let account = first_ref(&m, "account");
    if attr_str(&m, "a2a:Member", "state") != LEFT {
        return if account.is_some() {
            Ok(())
        } else {
            Err(wrong())
        };
    }
    if let Some(agent) = first_ref(&m, "agent") {
        let a = agents::load(sys, &agent).ok().flatten().ok_or_else(wrong)?;
        if a.account != account {
            return Err(wrong());
        }
        let off = match &account {
            Some(account) => sys.account_info(account)?["active"] == json!(false),
            None => true,
        };
        if !off || !requests::open_of(sys, &a.id)?.is_empty() {
            return Err(wrong());
        }
        return Ok(());
    }
    if !cards::open_tasks_of(sys, id)?.is_empty() {
        return Err(wrong());
    }
    let (Some(account), Some(team)) = (account, first_ref(&m, "team")) else {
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

/// An agent: member and account belong together, the account is one the module made; a new agent's
/// sponsor is an active member of its team. A removed agent may be without its account, together with
/// its member.
fn agent(sys: &dyn Host, id: &str, c: &Value) -> Result<(), String> {
    let wrong = || inconsistent("agent", id);
    let a = agents::load(sys, id).ok().flatten().ok_or_else(wrong)?;
    let m = sys.get(&a.member).map_err(|_| wrong())?;
    let new = lists(c, "kinds", "create");
    let fits = a.account.is_some() || (a.removed() && !new);
    if first_ref(&m, "account") != a.account || !fits {
        return Err(wrong());
    }
    let sponsor = agents::sponsor_of(sys, &a).map_err(|_| wrong())?;
    if new {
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
        // a decision made in this order was written by the carrier and nobody else, but for `tasks`, which
        // takes its mark off with the task
        let writers = c.get("by").and_then(Value::as_array).map_or(1, Vec::len);
        let marks = usize::from(lists(c, "detached", KEPT_BY_TASKS[0]));
        let own = wrote(c, &carrier) && writers <= 1 + marks;
        if approved != assigned || (lists(c, "attached", DECISION) && !own) {
            return Err(wrong());
        }
    } else if wrote(c, &carrier) {
        let agent = first_ref(&r, "agent").ok_or_else(wrong)?;
        let a = agents::load(sys, &agent)?.ok_or_else(wrong)?;
        let answers = match agents::sponsor_of(sys, &a)? {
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
    if named != reached {
        return Err(wrong());
    }
    match cards::load(sys, id)? {
        Some(card) => sent_card(sys, &card),
        // only a card replaces something or asks questions
        None if first_ref(&m, "replaces").is_some() || !refs(&m, "questions").is_empty() => {
            Err(inconsistent("card", id))
        }
        None => Ok(()),
    }
}

/// The delivery of a card carries its task exactly while a question waits for an active member.
fn task_fits(sys: &dyn Host, card: &Card) -> Result<bool, String> {
    let Some(d) = card.delivery() else {
        return Ok(true);
    };
    let active = attr_str(&sys.get(&d.recipient)?, "a2a:Member", "state") == ACTIVE;
    Ok(d.task == (card.is_open() && active))
}

/// A new card: one delivery to a person (none only when it takes the place of a card whose recipient
/// has left), questions exactly when it asks, and the card it replaces is one of the same sender to
/// the same person that nobody answered.
fn sent_card(sys: &dyn Host, card: &Card) -> Result<(), String> {
    let wrong = || inconsistent("card", &card.id);
    let old = match &card.replaces {
        Some(r) => Some(cards::load(sys, r)?.ok_or_else(wrong)?),
        None => None,
    };
    let before = match &old {
        Some(o) => {
            let d = o.delivery().ok_or_else(wrong)?;
            let answered = o.questions.iter().any(|q| q.answered);
            if o.sender != card.sender || answered || !task_fits(sys, o)? {
                return Err(wrong());
            }
            Some(&d.recipient)
        }
        None => None,
    };
    match (card.deliveries.as_slice(), before) {
        ([d], before) => {
            let account = first_ref(&sys.get(&d.recipient)?, "account").ok_or_else(wrong)?;
            if before.is_some_and(|b| *b != d.recipient)
                || d.recipient == card.sender
                || !cards::is_person(&sys.get(&account)?)
            {
                return Err(wrong());
            }
        }
        ([], Some(b)) if card.kind == INFO && cards::has_left(sys, b)? => {}
        _ => return Err(wrong()),
    }
    let mut copies = BTreeSet::new();
    for c in &card.copy_to {
        let elsewhere = first_ref(&sys.get(c)?, "team").as_ref() != Some(&card.team);
        let twice = !copies.insert(c);
        if elsewhere
            || twice
            || *c == card.sender
            || card.delivery().is_some_and(|d| d.recipient == *c)
        {
            return Err(wrong());
        }
    }
    let mut keys = BTreeSet::new();
    let formed = card.questions.iter().all(|q| {
        !q.question.is_empty()
            && q.explained
            && q.options.len() >= 2
            && q.options.contains(&q.recommendation)
            && keys.insert(&q.key)
    });
    let asks = match card.kind.as_str() {
        ASKS => !card.questions.is_empty(),
        INFO => card.questions.is_empty(),
        _ => false,
    };
    if !formed || !asks || !task_fits(sys, card)? {
        return Err(wrong());
    }
    Ok(())
}

/// An answer: a part of a message of the card's recipient that replies to the card, to one of its
/// questions, each answered once in the message.
fn answer(
    sys: &dyn Host,
    id: &str,
    read: &mut BTreeMap<String, (Card, BTreeSet<String>)>,
) -> Result<(), String> {
    let wrong = || inconsistent("answer", id);
    let a = sys.get(id).map_err(|_| wrong())?;
    let message = first_ref(&a, "message").ok_or_else(wrong)?;
    let question = first_ref(&a, "question").ok_or_else(wrong)?;
    if !read.contains_key(&message) {
        let m = sys.get(&message)?;
        let replied = first_ref(&m, "inReplyTo").ok_or_else(wrong)?;
        let card = cards::load(sys, &replied)?.ok_or_else(wrong)?;
        let received = card
            .delivery()
            .is_some_and(|d| first_ref(&m, "sender").as_ref() == Some(&d.recipient));
        if card.kind != ASKS || card.replaced_by.is_some() || !received || !task_fits(sys, &card)? {
            return Err(wrong());
        }
        read.insert(message.clone(), (card, BTreeSet::new()));
    }
    let (card, seen) = read.get_mut(&message).ok_or_else(wrong)?;
    let q = card
        .questions
        .iter()
        .find(|q| q.id == question)
        .ok_or_else(wrong)?;
    let filled = |name: &str| {
        attr(&a, ANSWER, name)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(String::from)
    };
    let choice = filled("choice");
    if choice.as_ref().is_some_and(|c| !q.options.contains(c))
        || (choice.is_none() && filled("text").is_none())
        || !seen.insert(question)
    {
        return Err(wrong());
    }
    Ok(())
}

/// A type put onto the delivery of a card or taken off it: only the carrier does, only the task is
/// ever there, and it is there while a question waits. What `tasks` keeps at a task may hang beside it,
/// and `tasks` writes that itself. Other deliveries are left to `guard`.
fn delivery(sys: &dyn Host, id: &str, c: &Value) -> Result<(), String> {
    let wrong = || inconsistent("delivery", id);
    let d = sys.get(id).map_err(|_| wrong())?;
    let message = first_ref(&d, "message").ok_or_else(wrong)?;
    let Some(card) = cards::load(sys, &message)? else {
        return Ok(());
    };
    let own = card
        .deliveries
        .iter()
        .find(|x| x.id == id)
        .ok_or_else(wrong)?;
    let kept = |t: &str| KEPT_BY_TASKS.contains(&t);
    let foreign = (own.types.iter()).any(|t| t != DELIVERY && t != TASK && !(own.task && kept(t)));
    let marked_only = ["attached", "detached"]
        .iter()
        .filter_map(|f| c.get(f).and_then(Value::as_array))
        .flatten()
        .all(|t| t.as_str().is_some_and(kept));
    if !(marked_only || wrote(c, &sys.me())) || foreign || !task_fits(sys, &card)? {
        return Err(wrong());
    }
    Ok(())
}
