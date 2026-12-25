//! Tests of members and agents without an account: how an account is released, what is left of them,
//! and what refuses the deletion of an account in use, on the simulated tenant.

use std::cell::RefCell;

use serde_json::{Value, json};

use crate::agents::*;
use crate::cards::{card, send_card};
use crate::sim::{World, finish};
use crate::tests_agents::{Hosted, forced, hosted, refusal, text};
use crate::*;

/// Deletes an object as an order of its own; nothing is written when a hook refuses.
fn delete(w: &RefCell<World>, by: &str, id: &str) -> Result<(), String> {
    let before = w.borrow().clone();
    let r = w
        .borrow_mut()
        .apply_as(by, &json!([{ "op": "delete", "id": id }]))
        .map(|_| ());
    let r = r.and_then(|_| finish(w));
    if r.is_err() {
        *w.borrow_mut() = before;
    }
    r
}

/// The kernel ends a link past every hook, as through one of the gaps the documentation names.
fn lose_account(w: &RefCell<World>, member: &str) {
    w.borrow_mut()
        .links
        .retain(|l| !(l.from == member && l.reference == "a2a:Member.account"));
}

fn asking(h: &Hosted, member: &str, to: &str) -> Value {
    json!({ "member": member, "to": to, "subject": "Discount", "key": "Q-1", "kind": "question",
        "questions": [{ "question": "Yes?", "background": "It is late.", "example": "Today.",
            "options": ["yes", "no"], "recommendation": "yes" }], "topics": [h.c.team] })
}

#[test]
fn an_account_in_use_is_not_deleted() {
    let h = hosted().joined();
    let w = &h.c.w;
    let bound = |id: &str| {
        let e: Value = serde_json::from_str(&delete(w, &h.admin, id).unwrap_err()).unwrap();
        assert_eq!(e["error_id"], "a2a.account_bound");
        // nobody is named: who deletes the account may not know of the team
        assert_eq!(e["params"], json!({}));
        assert!(!e.to_string().contains("Crew") && !e.to_string().contains(id));
    };
    // an active person, an active agent of the module, an invited account
    for id in [&h.c.carol, &h.account, &h.c.bob] {
        bound(id);
    }
    // one never in a team goes, a station's as well
    let mut world = w.borrow_mut();
    let nobody = world.person("nobody");
    let root = world.root.clone();
    let station = world.add("base:DroneAccount", json!({ "login": "s" }), &[&root]);
    drop(world);
    delete(w, &h.admin, &nobody).unwrap();
    delete(w, &h.admin, &station).unwrap();
    // those that left go, and leave their names
    h.ok(&h.c.carol, leave, json!({ "member": h.c.m_carol }));
    h.remove(&h.c.alice);
    for (id, member) in [(&h.c.carol, &h.c.m_carol), (&h.account, &h.member)] {
        delete(w, &h.admin, id).unwrap();
        assert!(h.targets(member, "account").is_empty());
        assert_eq!(h.attr(member, "state"), "left");
    }
}

#[test]
fn the_hook_keeps_members_and_agents_with_their_account() {
    let h = hosted().joined();
    let w = &h.c.w;
    let unlink = |id: &str| json!({ "op": "unlink", "id": id, "end": "account" });
    let left = |id: &str| json!({ "op": "update", "id": id, "types": { "a2a:Member": { "state": "left" } } });
    // a member that has not left
    let member = |id: &str| json!({ "what": "member", "id": id });
    assert_eq!(
        forced(w, json!([unlink(&h.c.m_carol)])),
        member(&h.c.m_carol)
    );
    // while a card waits for it, not even together with its leaving
    h.ok(&h.account, send_card, asking(&h, &h.member, "carol"));
    let both = json!([left(&h.c.m_carol), unlink(&h.c.m_carol)]);
    assert_eq!(forced(w, both), member(&h.c.m_carol));
    // the agent alone, whose member keeps the account, and the member alone
    let agent = json!({ "what": "agent", "id": h.agent });
    assert_eq!(forced(w, json!([unlink(&h.agent)])), agent);
    h.remove(&h.c.alice);
    assert_eq!(forced(w, json!([unlink(&h.agent)])), agent);
    assert_eq!(forced(w, json!([unlink(&h.member)])), member(&h.member));
    // both together is what releasing does
    w.borrow_mut()
        .apply(&json!([unlink(&h.member), unlink(&h.agent)]))
        .unwrap();
    finish(w).unwrap();
    // and what touches them later passes
    w.borrow_mut()
        .apply(&json!([
            left(&h.member),
            unlink(&h.member),
            unlink(&h.agent)
        ]))
        .unwrap();
    finish(w).unwrap();
}

#[test]
fn leaving_ends_all_reading_along_also_when_the_agent_has_no_account() {
    let h = hosted().joined();
    let w = &h.c.w;
    let asked = text(
        &h.ok(&h.account, send_card, asking(&h, &h.member, "carol")),
        "message_id",
    );
    h.remove(&h.c.alice);
    delete(w, &h.admin, &h.account).unwrap();
    // the last sponsor still sees the agent, reads its mail, and is named
    let mine = h.ok(&h.c.alice, agents, json!({}));
    let e = &mine["entries"][0];
    assert_eq!(
        (&e["agent"], &e["account"], &e["released"]),
        (&json!(h.agent), &Value::Null, &json!(true))
    );
    assert_eq!(e["mailbox"], json!(w.borrow().objs[&h.member].rooms[1]));
    assert!(w.borrow().reads(&h.c.alice, &asked));
    let reads = |who: &str| h.ok(who, card, json!({ "id": asked }))["sponsor_reads"].clone();
    assert_eq!(reads(&h.c.carol), json!({ "name": "alice" }));
    h.ok(&h.c.alice, leave, json!({ "member": h.c.m_alice }));
    assert!(!w.borrow().reads(&h.c.alice, &asked));
    assert_eq!(h.ok(&h.c.alice, agents, json!({}))["entries"], json!([]));
    assert_eq!(reads(&h.c.carol), json!({ "none": true }));
}

#[test]
fn a_member_that_lost_its_account_stops_nobody_else() {
    let h = hosted().joined();
    let w = &h.c.w;
    h.ok(&h.c.bob, join, json!({ "member": h.c.m_bob }));
    let asked = text(
        &h.ok(&h.account, send_card, asking(&h, &h.member, "carol")),
        "message_id",
    );
    lose_account(w, &h.c.m_carol);
    // the others go on
    let peers_of = |who: &str, member: &str| h.ok(who, peers, json!({ "member": member }));
    assert!(
        peers_of(&h.c.alice, &h.c.m_alice)["entries"]
            .to_string()
            .contains("carol")
    );
    h.ok(&h.c.alice, agents, json!({}));
    h.ok(&h.admin, agents, json!({}));
    assert_eq!(
        h.ok(&h.account, card, json!({ "id": asked }))["recipient_name"],
        "carol"
    );
    let sent = h.ok(
        &h.c.alice,
        send,
        json!({ "member": h.c.m_alice, "subject": "s" }),
    );
    assert_eq!(sent["recipients"].as_array().unwrap().len(), 3);
    h.ok(
        &h.c.bob,
        |caller, _, p| inbox(caller, p),
        json!({ "member": h.c.m_bob }),
    );
    // a card to it is refused, not broken off
    let params = h.no(
        &h.account,
        send_card,
        asking(&h, &h.member, "carol"),
        "a2a.card_recipient",
    );
    assert_eq!(params["why"], "not_a_person");
    // it stops the deletion of its own account no more, nor that of one in no team
    let nobody = w.borrow_mut().person("nobody");
    delete(w, &h.admin, &nobody).unwrap();
    refusal(
        delete(w, &h.admin, &h.c.alice).map(|_| json!({})),
        "a2a.account_bound",
    );
}
