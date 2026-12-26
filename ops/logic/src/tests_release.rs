//! Tests of members and agents without an account: how an account is released, what is left of them,
//! and what refuses the deletion of an account in use, on the simulated tenant.

use std::cell::RefCell;
use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::agents::*;
use crate::cards::{answer, card, send_card};
use crate::release::release_account;
use crate::requests::{TASK, decide, request_rights, requests, revoke_rights};
use crate::sim::{Handle, World, err, finish};
use crate::tests_agents::{
    Hosted, forced, hosted, overtaken, overtaken_anywhere, overtaken_at, refusal, snapshot, text,
};
use crate::tests_rooms::{Op, run};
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

/// A member without its account, as an operator who purges the account leaves it.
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
fn an_account_a_member_points_at_is_not_deleted() {
    let h = hosted().joined();
    let w = &h.c.w;
    let bound = |id: &str| {
        refusal(
            delete(w, &h.admin, id).map(|_| json!({})),
            "object.referenced",
        );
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
    // those that left go once they are released, and leave their names
    h.ok(&h.c.carol, leave, json!({ "member": h.c.m_carol }));
    h.remove(&h.c.alice);
    off(&h, &h.c.carol);
    for (id, member) in [(&h.c.carol, &h.c.m_carol), (&h.account, &h.member)] {
        bound(id);
        assert_eq!(&h.targets(member, "account")[0], id);
        release(&h, id);
        delete(w, &h.admin, id).unwrap();
        assert!(h.targets(member, "account").is_empty());
        assert_eq!(h.attr(member, "state"), "left");
    }
}

#[test]
fn whoever_takes_an_account_off_a_member_learns_how_it_is_done() {
    let h = hosted().joined();
    let refused = |on: &str, t: &str, end: &str| -> Value {
        let as_ = |me: &str| Handle {
            w: &h.c.w,
            me: me.into(),
        };
        let (caller, sys) = (as_(&h.admin), as_(&h.c.w.borrow().carrier));
        let p = json!({ "on": on, "type": t, "end": end, "id": "x" });
        serde_json::from_str(&guard(&caller, &sys, &p).unwrap_err()).unwrap()
    };
    // the kernel advises both: to end the link, and to delete what holds it
    for t in ["a2a:Member", "a2a:Agent"] {
        for (on, end) in [("unlink", "account"), ("delete", "")] {
            let e = refused(on, t, end);
            assert_eq!(e["error_id"], "a2a.read_only");
            assert!(e["hint"].as_str().unwrap().contains("a2a:releaseAccount"));
        }
    }
    for (on, t, end) in [
        ("unlink", "a2a:Member", "team"),
        ("update", "a2a:Agent", ""),
        ("delete", "a2a:Team", ""),
        ("unlink", "a2a:Delivery", "account"),
    ] {
        let e = refused(on, t, end);
        assert!(!e["hint"].as_str().unwrap().contains("a2a:releaseAccount"));
    }
}

#[test]
fn nobody_freezes_what_must_let_go_of_an_account() {
    let (h, request) = asked_and_removed();
    let w = &h.c.w;
    for id in [&h.agent, &h.member, &h.c.team, &request] {
        let r = w
            .borrow_mut()
            .apply_as(&h.admin, &json!([{ "op": "freeze", "id": id }]));
        refusal(r, "a2a.read_only");
    }
    release(&h, &h.account);
    delete(w, &h.admin, &h.account).unwrap();
}

#[test]
fn an_agent_outlives_the_account_of_its_sponsor() {
    let h = hosted().joined();
    let w = &h.c.w;
    let asked = text(
        &h.ok(&h.account, send_card, asking(&h, &h.member, "carol")),
        "message_id",
    );
    h.remove(&h.c.alice);
    h.ok(&h.c.alice, leave, json!({ "member": h.c.m_alice }));
    off(&h, &h.c.alice);
    release(&h, &h.c.alice);
    delete(w, &h.admin, &h.c.alice).unwrap();
    // the kernel goes on naming the sponsor
    assert_eq!(w.borrow().sponsor(&h.account), Some(h.c.alice.clone()));
    let e = h.ok(&h.admin, agents, json!({}))["entries"][0].clone();
    assert_eq!(
        (&e["agent"], &e["released"], &e["sponsor"]),
        (&json!(h.agent), &json!(false), &Value::Null)
    );
    assert_eq!(e["may"]["releaseAccount"], json!(true));
    let c = h.ok(&h.c.carol, card, json!({ "id": asked }));
    assert_eq!(c["sponsor_reads"], json!({ "none": true }));
    h.ok(&h.admin, requests, json!({}));
    release(&h, &h.account);
    delete(w, &h.admin, &h.account).unwrap();
}

#[test]
fn an_account_the_running_order_deleted_is_gone() {
    let h = hosted().joined();
    let w = &h.c.w;
    let gone = |id: &str| {
        delete(w, &h.admin, id).unwrap();
        w.borrow_mut().deleted_here.insert(id.to_string());
    };
    let dora = w.borrow_mut().person("dora");
    gone(&dora);
    let p = json!({ "member": h.c.m_alice, "account": dora, "name": "dora", "mission": "m" });
    h.no(&h.c.alice, invite, p, "a2a.unknown_account");
    // nor is it a sponsor any more
    h.remove(&h.c.alice);
    h.ok(&h.c.alice, leave, json!({ "member": h.c.m_alice }));
    off(&h, &h.c.alice);
    release(&h, &h.c.alice);
    gone(&h.c.alice);
    let e = h.ok(&h.admin, agents, json!({}))["entries"][0].clone();
    assert_eq!(
        (&e["agent"], &e["sponsor"]),
        (&json!(h.agent), &Value::Null)
    );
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
    release(&h, &h.account);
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
    // it stops no deletion of another account: one in no team goes, one in a team is kept by its own member
    let nobody = w.borrow_mut().person("nobody");
    delete(w, &h.admin, &nobody).unwrap();
    refusal(
        delete(w, &h.admin, &h.c.alice).map(|_| json!({})),
        "object.referenced",
    );
}

// ---------------------------------------------------------------------------------------------
// Releasing

fn release(h: &Hosted, account: &str) -> Value {
    h.ok(&h.admin, release_account, json!({ "account": account }))
}

fn off(h: &Hosted, account: &str) {
    h.c.w.borrow_mut().switch(account, false, "admin");
}

/// The helper with a card to Carol and a granted right, removed and released.
fn released() -> (Hosted, String, String) {
    let h = hosted().joined();
    let asked = text(
        &h.ok(&h.account, send_card, asking(&h, &h.member, "carol")),
        "message_id",
    );
    let p = json!({ "profile": "files:reader", "roomId": h.files });
    let granted = text(&h.ok(&h.account, request_rights, p), "request");
    let p = json!({ "request": granted, "result": "approved" });
    h.ok(&h.c.alice, decide, p);
    h.remove(&h.c.alice);
    release(&h, &h.account);
    (h, asked, granted)
}

#[test]
fn a_removed_agent_loses_its_account_and_keeps_everything_else() {
    let h = hosted().joined();
    h.remove(&h.c.alice);
    let (name, slot) = (h.attr(&h.member, "name"), h.attr(&h.member, "slot"));
    let r = release(&h, &h.account);
    assert_eq!(
        r,
        json!({ "account": h.account, "agent": h.agent, "old_links": 0, "held_by_frozen": 0,
            "members": [{ "member": h.member, "team": h.c.team, "name": "helper", "ended": false }] })
    );
    for id in [&h.member, &h.agent] {
        assert!(h.targets(id, "account").is_empty());
    }
    assert_eq!(
        (h.attr(&h.member, "name"), h.attr(&h.member, "slot")),
        (name, slot)
    );
    // its right at the mailbox is gone, the one at its own room ends with the account
    let w = h.c.w.borrow();
    assert!(!w.holds(&h.account, "a2a:mailbox"));
    assert!(w.holds(&h.account, "a2a:agentSelf"));
    drop(w);
    // nothing is bound any more: nothing is written
    let before = snapshot(&h.c.w.borrow());
    let again = release(&h, &h.account);
    assert_eq!(
        (&again["members"], &again["agent"]),
        (&json!([]), &Value::Null)
    );
    assert_eq!(snapshot(&h.c.w.borrow()), before);
    // it belongs to its one member for good, also when it is switched on again
    h.c.w.borrow_mut().switch(&h.account, true, "");
    let p = json!({ "member": h.c.m_alice, "account": h.account, "name": "again", "mission": "m" });
    h.no(&h.c.alice, invite, p, "a2a.account_not_invitable");
    h.c.w.borrow_mut().admins.insert(h.c.alice.clone());
    let p = json!({ "name": "Own", "memberName": "x", "account": h.account });
    h.no(&h.c.alice, create_team, p, "a2a.account_not_invitable");
    delete(&h.c.w, &h.admin, &h.account).unwrap();
}

#[test]
fn a_released_agent_is_still_told_about() {
    let (h, asked, _) = released();
    let see = |who: &str, p: Value| h.ok(who, agents, p)["entries"].clone();
    let none = json!({ "issueCode": false, "removeAgent": false, "transferSponsor": false, "releaseAccount": false });
    let all = see(&h.admin, json!({}));
    let e = &all[0];
    assert_eq!(
        (&e["agent"], &e["name"]),
        (&json!(h.agent), &json!("helper"))
    );
    assert_eq!(
        (&e["removed"], &e["released"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(
        (&e["account"], &e["active"], &e["may"]),
        (&Value::Null, &json!(false), &none)
    );
    for k in [
        "sponsor",
        "tokens",
        "tokenExpires",
        "lastUsed",
        "redeemedAt",
        "deactivatedBy",
    ] {
        assert!(
            e.as_object().unwrap().contains_key(k) && e[k].is_null(),
            "{k}"
        );
    }
    assert!(e.get("mailbox").is_none());
    // the last sponsor finds it by reading along, also within the team, and nobody else does
    let mine = see(&h.c.alice, json!({ "team": h.c.team }));
    assert_eq!(mine[0]["agent"], json!(h.agent));
    assert!(mine[0]["mailbox"].is_string());
    assert_eq!(see(&h.c.carol, json!({})), json!([]));
    // its account counts until it is deleted
    let used = || h.ok(&h.c.alice, agents, json!({}))["limit"]["used"].clone();
    assert_eq!(used(), 1);
    delete(&h.c.w, &h.admin, &h.account).unwrap();
    assert_eq!(used(), 0);
    // the others read on
    h.ok(&h.c.alice, peers, json!({ "member": h.c.m_alice }));
    let c = h.ok(&h.c.carol, card, json!({ "id": asked }));
    assert_eq!(
        (&c["sender_name"], &c["state"]),
        (&json!("helper"), &json!("open"))
    );
    assert_eq!(c["sponsor_reads"], json!({ "name": "alice" }));
    let p = json!({ "card": asked, "answers": [{ "question": "1", "choice": "yes" }] });
    let r = h.ok(&h.c.carol, answer, p);
    assert_eq!(r["warnings"][0]["warning_id"], "a2a.asker_left");
}

#[test]
fn a_released_agent_is_nobodys() {
    let (h, _, granted) = released();
    let p = json!({ "agent": h.agent });
    let to_carol = json!({ "agent": h.agent, "sponsor": h.c.carol });
    let before = snapshot(&h.c.w.borrow());
    h.remove(&h.admin);
    assert_eq!(snapshot(&h.c.w.borrow()), before);
    h.no(&h.admin, issue_code, p.clone(), "a2a.agent_removed");
    h.no(
        &h.admin,
        transfer_sponsor,
        to_carol.clone(),
        "a2a.agent_removed",
    );
    for op in [issue_code, remove_agent] {
        h.no(&h.c.alice, op, p.clone(), "a2a.unknown_agent");
    }
    h.no(&h.c.alice, transfer_sponsor, to_carol, "a2a.unknown_agent");
    // its requests are shown to an administrator, who alone may still end what they gave
    let seen = |who: &str| {
        h.ok(who, requests, json!({}))["entries"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!((seen(&h.admin), seen(&h.c.alice)), (1, 0));
    h.no(&h.c.alice, requests, p, "a2a.unknown_agent");
    let p = json!({ "request": granted });
    let decided = json!({ "request": granted, "result": "denied" });
    h.no(&h.c.alice, decide, decided, "a2a.unknown_request");
    h.no(&h.c.alice, revoke_rights, p.clone(), "a2a.unknown_request");
    h.ok(&h.admin, revoke_rights, p);
}

#[test]
fn a_person_that_left_is_released_in_every_team_at_once() {
    let h = hosted().joined();
    let w = &h.c.w;
    let other = h.ok(
        &h.c.alice,
        create_team,
        json!({ "name": "Other", "memberName": "alice" }),
    );
    let p =
        json!({ "member": other["member"], "account": "carol", "name": "caro", "mission": "m" });
    let second = text(&h.ok(&h.c.alice, invite, p), "member");
    h.ok(&h.c.carol, join, json!({ "member": second }));
    let sent = text(
        &h.ok(
            &h.c.carol,
            send,
            json!({ "member": h.c.m_carol, "subject": "s", "to": ["alice"] }),
        ),
        "message_id",
    );
    for m in [&h.c.m_carol, &second] {
        h.ok(&h.c.carol, leave, json!({ "member": m }));
    }
    off(&h, &h.c.carol);
    // by login as by id
    let r = release(&h, "carol");
    assert_eq!(r["account"], json!(h.c.carol));
    assert_eq!(r["agent"], Value::Null);
    let mut named: Vec<&str> = r["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["name"].as_str().unwrap())
        .collect();
    named.sort();
    assert_eq!(named, ["caro", "carol"]);
    assert!(h.targets(&h.c.carol, "a2aMembers").is_empty());
    assert!(!w.borrow().holds(&h.c.carol, "a2a:mailbox"));
    // the others read the old mail as before
    let read = |caller: &dyn Host, _: &dyn Host, p: &Value| message(caller, p);
    let m = h.ok(&h.c.alice, read, json!({ "id": sent }));
    assert_eq!(m["sender_name"], "carol");
    // switched on again, the person comes back under another name
    w.borrow_mut().switch(&h.c.carol, true, "");
    assert_eq!(
        h.ok(&h.c.carol, |caller, _, p| me(caller, p), json!({}))["members"],
        json!([])
    );
    let own = json!({ "member": h.c.m_carol });
    h.no(&h.c.carol, leave, own, "a2a.not_your_member");
    let again = |name: &str| json!({ "member": h.c.m_alice, "account": "carol", "name": name, "mission": "m" });
    h.no(&h.c.alice, invite, again("carol"), "a2a.name_taken");
    h.ok(&h.c.alice, invite, again("carol-2"));
}

#[test]
fn a_released_sponsor_reads_no_mail_of_removed_agents() {
    let h = hosted().joined();
    h.remove(&h.c.alice);
    // a sponsor who left under an earlier version may still read along
    let kept = h.targets(&h.c.alice, "assignments");
    h.ok(&h.c.alice, leave, json!({ "member": h.c.m_alice }));
    let mut w = h.c.w.borrow_mut();
    assert!(!w.holds(&h.c.alice, "a2a:sponsorReader"));
    let mailbox = w.objs[&h.member].rooms[1].clone();
    let a = w.add(
        "base:Assignment",
        json!({ "profile": "a2a:sponsorReader" }),
        &[&mailbox],
    );
    w.link("base:Assignment.holder", &a, &h.c.alice);
    drop(w);
    assert!(!kept.is_empty());
    off(&h, &h.c.alice);
    release(&h, &h.c.alice);
    assert!(!h.c.w.borrow().holds(&h.c.alice, "a2a:sponsorReader"));
}

/// A removed agent whose request alice denied; answers the request.
fn asked_and_removed() -> (Hosted, String) {
    let h = hosted().joined();
    let p = json!({ "profile": "files:reader", "roomId": h.files });
    let r = text(&h.ok(&h.account, request_rights, p), "request");
    h.ok(
        &h.c.alice,
        decide,
        json!({ "request": r, "result": "denied" }),
    );
    h.remove(&h.c.alice);
    (h, r)
}

/// The profiles a person holds as a sponsor, with the room of each.
fn as_sponsor(h: &Hosted, who: &str) -> Vec<(String, String)> {
    let w = h.c.w.borrow();
    let mut out: Vec<(String, String)> = w
        .targets(who, "assignments")
        .iter()
        .map(|a| (w.profile_of(a), w.objs[a].rooms[0].clone()))
        .filter(|(p, _)| p.starts_with("a2a:sponsor"))
        .collect();
    out.sort();
    out
}

#[test]
fn who_leaves_reads_no_requests_of_removed_agents() {
    // with the account of the agent, and with it gone
    for deleted in [false, true] {
        let (h, r) = asked_and_removed();
        let w = &h.c.w;
        if deleted {
            off(&h, &h.account);
            release(&h, &h.account);
            delete(w, &h.admin, &h.account).unwrap();
        }
        // the last sponsor goes on reading while in the team
        assert!(w.borrow().reads(&h.c.alice, &r));
        assert_eq!(as_sponsor(&h, &h.c.alice).len(), 2);
        h.ok(&h.c.alice, leave, json!({ "member": h.c.m_alice }));
        assert!(!w.borrow().reads(&h.c.alice, &r));
        assert_eq!(as_sponsor(&h, &h.c.alice), []);
        // the agent keeps what it holds at its room
        assert!(deleted || w.borrow().holds(&h.account, "a2a:agentSelf"));
    }
}

#[test]
fn a_released_sponsor_reads_no_requests_of_removed_agents() {
    // released while in the team
    let (h, r) = asked_and_removed();
    off(&h, &h.c.alice);
    release(&h, &h.c.alice);
    assert_eq!(as_sponsor(&h, &h.c.alice), []);
    h.c.w.borrow_mut().switch(&h.c.alice, true, "");
    assert!(!h.c.w.borrow().reads(&h.c.alice, &r));
    // and after leaving under a version that left the assignment
    let (h, r) = asked_and_removed();
    let kept = as_sponsor(&h, &h.c.alice);
    h.ok(&h.c.alice, leave, json!({ "member": h.c.m_alice }));
    let mut w = h.c.w.borrow_mut();
    for (profile, room) in kept.iter().filter(|(p, _)| p == "a2a:sponsor") {
        let a = w.add(
            "base:Assignment",
            json!({ "profile": profile }),
            &[room.as_str()],
        );
        w.link("base:Assignment.holder", &a, &h.c.alice);
    }
    assert!(w.reads(&h.c.alice, &r));
    drop(w);
    off(&h, &h.c.alice);
    release(&h, &h.c.alice);
    assert_eq!(as_sponsor(&h, &h.c.alice), []);
}

#[test]
fn leaving_one_team_ends_nothing_at_the_agents_of_another() {
    let (h, _) = asked_and_removed();
    let p = json!({ "name": "Other", "memberName": "alice" });
    let other = text(&h.ok(&h.c.alice, create_team, p), "member");
    let p = json!({ "member": other, "name": "second", "mission": "m" });
    let second = h.ok(&h.c.alice, add_agent, p);
    let p = json!({ "agent": second["agent"] });
    h.ok(&h.c.alice, remove_agent, p);
    let all = as_sponsor(&h, &h.c.alice);
    assert_eq!(all.len(), 4);
    h.ok(&h.c.alice, leave, json!({ "member": h.c.m_alice }));
    let left = as_sponsor(&h, &h.c.alice);
    let room = h.c.w.borrow().objs[&text(&second, "agent")].rooms[0].clone();
    assert_eq!(left.len(), 2);
    assert!(left.contains(&("a2a:sponsor".into(), room)));
    h.ok(&h.c.alice, leave, json!({ "member": other }));
    assert_eq!(as_sponsor(&h, &h.c.alice), []);
}

#[test]
fn an_agent_account_made_by_hand_is_released_and_invited_again() {
    let h = hosted();
    h.ok(&h.c.bob, join, json!({ "member": h.c.m_bob }));
    h.ok(&h.c.bob, leave, json!({ "member": h.c.m_bob }));
    off(&h, &h.c.bob);
    let r = release(&h, "bob");
    assert_eq!(
        (&r["agent"], r["members"].as_array().unwrap().len()),
        (&Value::Null, 1)
    );
    h.c.w.borrow_mut().switch(&h.c.bob, true, "");
    let p = json!({ "member": h.c.m_alice, "account": "bob", "name": "bob-2", "mission": "m" });
    h.ok(&h.c.alice, invite, p);
}

#[test]
fn what_is_still_in_use_is_not_released() {
    let h = hosted().joined();
    let p = |id: &str| json!({ "account": id });
    let no = |id: &str, e: &str| h.no(&h.admin, release_account, p(id), e);
    // switched on
    assert_eq!(no(&h.c.carol, "a2a.account_active"), p(&h.c.carol));
    assert_eq!(no("carol", "a2a.account_active"), p(&h.c.carol));
    // an agent that is not removed
    off(&h, &h.account);
    let member =
        json!({ "member": h.member, "team": h.c.team, "name": "helper", "state": "active" });
    assert_eq!(
        no(&h.account, "a2a.still_member"),
        json!({ "members": [member] })
    );
    // its sponsor
    off(&h, &h.c.alice);
    assert_eq!(
        no(&h.c.alice, "a2a.sponsor_has_agents"),
        json!({ "agents": [{ "id": h.agent, "name": "helper", "team": h.c.team }] })
    );
    // a removed one that was switched on again
    h.remove(&h.admin);
    h.c.w.borrow_mut().switch(&h.account, true, "");
    no(&h.account, "a2a.account_active");
}

#[test]
fn only_an_administrator_releases_and_nobody_else_learns_anything() {
    let h = hosted().joined();
    h.remove(&h.c.alice);
    let carrier = h.c.w.borrow().carrier.clone();
    let told = |who: &str, account: &str| {
        let e = run(&h.c.w, who, release_account, json!({ "account": account })).unwrap_err();
        let mut e: Value = serde_json::from_str(&e).unwrap();
        assert_eq!(e["params"], json!({ "account": account }));
        e["params"] = Value::Null;
        e
    };
    let unknown = told(&h.admin, "nobody");
    assert_eq!(unknown["error_id"], "a2a.unknown_account");
    for (who, account) in [
        (&h.c.alice, h.account.as_str()),
        (&h.c.carol, "alice"),
        (&h.c.alice, "nobody"),
        (&h.admin, carrier.as_str()),
        (&h.admin, h.member.as_str()),
    ] {
        assert_eq!(told(who, account), unknown);
    }
    h.no(
        &h.admin,
        release_account,
        json!({}),
        "a2a.missing_parameter",
    );
}

#[test]
fn a_release_overtaken_by_another_call_says_that_something_changed() {
    let h = hosted().joined();
    h.remove(&h.c.alice);
    let p = json!({ "account": h.account });
    let r = overtaken(&h.c.w, &h.admin, release_account, p.clone(), &|| {
        release(&h, &h.account);
    });
    refusal(r, "a2a.changed");
    assert_eq!(release(&h, &h.account)["members"], json!([]));
    // whenever another invitation comes, the old member is released and the new one stays bound
    let n = overtaken_anywhere(|n| {
        let h = hosted();
        h.ok(&h.c.carol, leave, json!({ "member": h.c.m_carol }));
        off(&h, &h.c.carol);
        let new = RefCell::new(String::new());
        let invited = || {
            let p = json!({ "member": h.c.m_alice, "account": "carol", "name": "caro", "mission": "m" });
            *new.borrow_mut() = text(&h.ok(&h.c.alice, invite, p), "member");
        };
        let p = json!({ "account": h.c.carol });
        let r = overtaken_at(&h.c.w, &h.admin, release_account, p, &invited, Some(n))?;
        let new = new.borrow().clone();
        let ended = r.unwrap()["members"].to_string().contains(&new);
        // one that comes before the members are read ends as well
        let bound = h.targets(&h.c.carol, "a2aMembers");
        if ended {
            assert_eq!(bound, Vec::<String>::new());
            assert_eq!(h.attr(&new, "state"), "left");
        } else {
            assert_eq!(bound, [new]);
            refusal(
                delete(&h.c.w, &h.admin, &h.c.carol).map(|_| json!({})),
                "object.referenced",
            );
        }
        Some(())
    });
    assert!(n > 5, "{n}");
}

#[test]
fn a_deleted_account_is_unknown_to_a_release_and_a_switched_off_one_no_sponsor() {
    let h = hosted().joined();
    off(&h, &h.c.carol);
    let p = json!({ "agent": h.agent, "sponsor": h.c.carol });
    h.no(&h.admin, transfer_sponsor, p, "a2a.bad_sponsor");
    h.remove(&h.c.alice);
    let p = json!({ "account": h.account });
    release(&h, &h.account);
    delete(&h.c.w, &h.admin, &h.account).unwrap();
    h.no(&h.admin, release_account, p, "a2a.unknown_account");
    // also when somebody else releases and deletes it while the release runs, unless a member shows it first
    let n = overtaken_anywhere(|n| {
        let h = hosted().joined();
        h.remove(&h.c.alice);
        let p = json!({ "account": h.account });
        let gone = || {
            release(&h, &h.account);
            delete(&h.c.w, &h.admin, &h.account).unwrap();
        };
        let r = overtaken_at(&h.c.w, &h.admin, release_account, p, &gone, Some(n))?;
        if let Err(e) = r {
            let id = kernel_error_id(&e).unwrap_or(e);
            assert!(
                ["a2a.unknown_account", "a2a.changed"].contains(&id.as_str()),
                "{n}: {id}"
            );
        }
        Some(())
    });
    assert!(n > 5, "{n}");
}

#[test]
fn an_account_switched_on_during_its_release_is_not_released() {
    let p = |h: &Hosted, id: &str| {
        assert!(!h.targets(id, "a2aMembers").is_empty());
        json!({ "account": id })
    };
    // before the first write: a member that has not left, one that has, and a removed agent
    for case in 0..3 {
        let h = hosted().joined();
        let id = match case {
            0 => h.c.carol.clone(),
            1 => {
                h.ok(&h.c.carol, leave, json!({ "member": h.c.m_carol }));
                h.c.carol.clone()
            }
            _ => {
                h.remove(&h.c.alice);
                h.account.clone()
            }
        };
        off(&h, &id);
        let on = || h.c.w.borrow_mut().switch(&id, true, "");
        let r = overtaken(&h.c.w, &h.admin, release_account, p(&h, &id), &on);
        assert_eq!(refusal(r, "a2a.account_active"), json!({ "account": id }));
        assert!(!h.targets(&id, "a2aMembers").is_empty(), "{case}");
    }
    // and after any read
    let n = overtaken_anywhere(|n| {
        let h = hosted().joined();
        off(&h, &h.c.carol);
        let on = || h.c.w.borrow_mut().switch(&h.c.carol, true, "");
        let p = p(&h, &h.c.carol);
        let r = overtaken_at(&h.c.w, &h.admin, release_account, p, &on, Some(n))?;
        refusal(r, "a2a.account_active");
        assert_eq!(h.attr(&h.c.m_carol, "state"), "active");
        Some(())
    });
    assert!(n > 5, "{n}");
}

/// The errors an operation about an account answers when the account goes at any moment of it.
fn gone_during(
    make: &dyn Fn() -> (Hosted, String, String, Value),
    op: Op,
    go: &dyn Fn(&Hosted, &str),
) -> BTreeSet<String> {
    let run = |n: Option<usize>| {
        let (h, who, account, p) = make();
        let r = overtaken_at(&h.c.w, &who, op, p, &|| go(&h, &account), n)?;
        Some(kernel_error_id(&r.unwrap_err()).unwrap())
    };
    let mut ids: BTreeSet<String> = (1..).map_while(|n| run(Some(n))).collect();
    ids.insert(run(None).expect("the operation wrote nothing"));
    ids
}

#[test]
fn an_account_that_goes_during_a_call_is_unknown() {
    let deleted = |h: &Hosted, id: &str| delete(&h.c.w, &h.admin, id).unwrap();
    // an invitation, by login and by id
    for by_login in [true, false] {
        let make = || {
            let h = hosted();
            let dora = h.c.w.borrow_mut().person("dora");
            let given = if by_login { "dora" } else { dora.as_str() };
            let p =
                json!({ "member": h.c.m_alice, "account": given, "name": "dora", "mission": "m" });
            let who = h.c.alice.clone();
            (h, who, dora, p)
        };
        let ids = gone_during(&make, invite, &deleted);
        assert_eq!(ids, BTreeSet::from(["a2a.unknown_account".into()]));
    }
    // a team for another account: before the caller's right at it is asked, the answer is the usual one
    let other = || {
        let h = hosted();
        let dora = h.c.w.borrow_mut().person("dora");
        h.c.w.borrow_mut().assign("a2a:founder", &h.admin);
        let p = json!({ "name": "Other", "memberName": "dora", "account": "dora" });
        let who = h.admin.clone();
        (h, who, dora, p)
    };
    let ids = gone_during(&other, create_team, &deleted);
    assert!(ids.contains("a2a.unknown_account"), "{ids:?}");
    assert!(
        ids.iter()
            .all(|id| ["a2a.unknown_account", "a2a.not_allowed"].contains(&id.as_str())),
        "{ids:?}"
    );
    // the account of a sponsor goes only when the operator purges it, for it has a member in the team
    let lost = |h: &Hosted, id: &str| {
        let mut w = h.c.w.borrow_mut();
        w.objs.remove(id);
        w.links.retain(|l| l.from != id && l.to != id);
    };
    let h = hosted();
    let p = json!({ "member": h.c.m_alice, "name": "second", "mission": "m" });
    let r = overtaken(&h.c.w, &h.c.alice, add_agent, p, &|| lost(&h, &h.c.alice));
    assert_eq!(
        refusal(r, "a2a.unknown_account"),
        json!({ "account": h.c.alice })
    );
}

#[test]
fn whatever_else_the_kernel_misses_stays_its_own_answer() {
    let h = hosted();
    let dora = h.c.w.borrow_mut().person("dora");
    h.c.w.borrow_mut().assign("a2a:founder", &h.admin);
    let p = json!({ "member": h.c.m_alice, "account": dora, "name": "dora", "mission": "m" });
    let team = json!({ "name": "Other", "memberName": "dora", "account": "dora" });
    let agent = json!({ "member": h.c.m_alice, "name": "second", "mission": "m" });
    for (who, op, p) in [
        (&h.c.alice, invite as Op, p),
        (&h.admin, create_team, team),
        (&h.c.alice, add_agent, agent),
    ] {
        let next = h.c.w.borrow().orders + 1;
        h.c.w.borrow_mut().crash_at = Some(next);
        h.c.w.borrow_mut().crash_with = Some(err("object.not_found"));
        h.no(who, op, p, "object.not_found");
    }
}

#[test]
fn a_task_others_gave_the_account_stays_theirs() {
    let h = hosted().joined();
    let asked = text(
        &h.ok(&h.account, send_card, asking(&h, &h.member, "alice")),
        "message_id",
    );
    let d = h.targets(&asked, "deliveries").remove(0);
    let ops =
        json!([{ "op": "link", "reference": "tasks:Task.escalateTo", "from": d, "to": h.c.carol }]);
    h.c.w.borrow_mut().apply_as("tasks", &ops).unwrap();
    finish(&h.c.w).unwrap();
    h.ok(&h.c.carol, leave, json!({ "member": h.c.m_carol }));
    off(&h, &h.c.carol);
    release(&h, &h.c.carol);
    assert_eq!(h.targets(&d, "escalateTo"), vec![h.c.carol.clone()]);
    assert!(h.has(&d, TASK));
}

#[test]
fn what_version_0_1_left_at_an_account_ends_or_is_counted() {
    let h = hosted().joined();
    let sent = h.ok(
        &h.c.alice,
        send,
        json!({ "member": h.c.m_alice, "subject": "s", "to": ["carol"] }),
    );
    let id = text(&sent, "message_id");
    let d = h.targets(&id, "deliveries").remove(0);
    let mut w = h.c.w.borrow_mut();
    w.link("a2a:Delivery.account", &d, &h.c.carol);
    w.link("a2a:Message.senderAccount", &id, &h.c.carol);
    drop(w);
    h.ok(&h.c.carol, leave, json!({ "member": h.c.m_carol }));
    off(&h, &h.c.carol);
    let r = release(&h, &h.c.carol);
    assert_eq!(
        (&r["old_links"], &r["held_by_frozen"]),
        (&json!(1), &json!(1))
    );
    assert!(h.targets(&d, "account").is_empty());
}

// ---------------------------------------------------------------------------------------------
// Releasing an account that has not left

/// Carol is active in Crew with an open card to her, and invited to Other.
fn busy() -> (Hosted, String, String) {
    let h = hosted().joined();
    let asked = text(
        &h.ok(&h.account, send_card, asking(&h, &h.member, "carol")),
        "message_id",
    );
    let p = json!({ "name": "Other", "memberName": "alice" });
    let other = h.ok(&h.c.alice, create_team, p);
    let p =
        json!({ "member": other["member"], "account": "carol", "name": "caro", "mission": "m" });
    let second = text(&h.ok(&h.c.alice, invite, p), "member");
    (h, asked, second)
}

#[test]
fn releasing_a_switched_off_account_ends_its_memberships() {
    let (h, asked, second) = busy();
    let w = &h.c.w;
    let d = h.targets(&asked, "deliveries").remove(0);
    let slot = h.attr(&h.c.m_carol, "slot");
    assert!(h.has(&d, TASK));
    off(&h, &h.c.carol);
    let r = release(&h, &h.c.carol);
    let members = r["members"].as_array().unwrap();
    assert_eq!(members.len(), 2);
    assert!(members.iter().all(|m| m["ended"] == json!(true)));
    for m in [&h.c.m_carol, &second] {
        assert_eq!(h.attr(m, "state"), "left");
        assert!(h.targets(m, "account").is_empty());
    }
    assert_ne!(h.attr(&h.c.m_carol, "slot"), slot);
    assert!(!h.has(&d, TASK));
    assert!(!w.borrow().holds(&h.c.carol, "a2a:mailbox"));
    assert!(h.targets(&h.c.carol, "memberships").is_empty());
    // whoever asked sees the same as after leaving
    let c = h.ok(&h.account, card, json!({ "id": asked }));
    assert_eq!(
        (&c["state"], &c["recipient_left"]),
        (&json!("open"), &json!(true))
    );
    let nobody = w.borrow_mut().person("nobody");
    let again =
        json!({ "member": h.c.m_alice, "account": nobody, "name": "carol", "mission": "m" });
    h.no(&h.c.alice, invite, again, "a2a.name_taken");
    assert_eq!(release(&h, &h.c.carol)["members"], json!([]));
    delete(w, &h.admin, &h.c.carol).unwrap();
}

#[test]
fn it_ends_them_as_leaving_does() {
    let stock = |leaves: bool| {
        let (h, _, second) = busy();
        if leaves {
            for m in [&h.c.m_carol, &second] {
                h.ok(&h.c.carol, leave, json!({ "member": m }));
            }
        }
        off(&h, &h.c.carol);
        release(&h, &h.c.carol);
        let mut w = h.c.w.borrow_mut();
        // the number of orders differs, nothing else
        for o in w.objs.values_mut() {
            o.version = 0;
        }
        let mut links: Vec<String> = w.links.iter().map(|l| format!("{l:?}")).collect();
        links.sort();
        format!("{:?}{links:?}{:?}", w.objs, w.accounts)
    };
    assert_eq!(stock(true), stock(false));
}

#[test]
fn a_sponsor_released_while_active_reads_along_no_more() {
    let h = hosted().joined();
    h.remove(&h.c.alice);
    off(&h, &h.c.alice);
    assert!(h.c.w.borrow().holds(&h.c.alice, "a2a:sponsorReader"));
    let r = release(&h, &h.c.alice);
    assert_eq!(r["members"][0]["ended"], json!(true));
    assert!(!h.c.w.borrow().holds(&h.c.alice, "a2a:sponsorReader"));
}

#[test]
fn a_card_that_comes_during_the_release_stops_it_or_is_refused() {
    let n = overtaken_anywhere(|n| {
        let h = hosted().joined();
        off(&h, &h.c.carol);
        let p = json!({ "account": h.c.carol });
        let asks = || {
            h.ok(&h.account, send_card, asking(&h, &h.member, "carol"));
        };
        let r = overtaken_at(&h.c.w, &h.admin, release_account, p.clone(), &asks, Some(n))?;
        if r.is_err() {
            refusal(r, "a2a.changed");
            release(&h, &h.c.carol);
        }
        assert_eq!(h.attr(&h.c.m_carol, "state"), "left");
        let w = h.c.w.borrow();
        assert!(!w.objs.values().any(|o| o.types.iter().any(|t| t == TASK)));
        Some(())
    });
    assert!(n > 5, "{n}");
}
