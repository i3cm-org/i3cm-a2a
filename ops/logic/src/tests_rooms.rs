//! Tests of rights per room, freezing and the upgrade from version 0.1, on the simulated tenant.

use std::cell::RefCell;

use serde_json::{Value, json};

use crate::migrate::{self, State};
use crate::rooms::{self, PLACEMENTS_PER_MESSAGE};
use crate::sim::{Handle, World, err, err_reason, finish};
use crate::*;

pub type Op = fn(&dyn Host, &dyn Host, &Value) -> Result<Value, String>;

/// Runs an operation as `account` in one order: on an error, also one of the transaction hook,
/// nothing stays; on success what was marked is frozen.
pub fn run(w: &RefCell<World>, account: &str, op: Op, p: Value) -> Result<Value, String> {
    let before = w.borrow().clone();
    let sys_id = w.borrow().carrier.clone();
    w.borrow_mut().requester = account.into();
    let caller = Handle {
        w,
        me: account.into(),
    };
    let sys = Handle { w, me: sys_id };
    let r = op(&caller, &sys, &p).and_then(|v| finish(w).map(|_| v));
    if r.is_err() {
        *w.borrow_mut() = before;
    }
    r
}

fn reads(w: &RefCell<World>, account: &str, id: &str) -> bool {
    w.borrow().reads(account, id)
}

pub struct Crew {
    pub w: RefCell<World>,
    pub alice: String,
    pub bob: String,
    pub carol: String,
    pub team: String,
    pub m_alice: String,
    pub m_bob: String,
    pub m_carol: String,
}

/// Alice (a founder) starts a team and invites Bob (an agent) and Carol.
pub fn crew() -> Crew {
    let mut world = World::new();
    let alice = world.person("alice");
    let bob = world.agent("bob");
    let carol = world.person("carol");
    world.assign("a2a:founder", &alice);
    let w = RefCell::new(world);
    let t = run(
        &w,
        &alice,
        create_team,
        json!({ "name": "Crew", "memberName": "alice" }),
    )
    .unwrap();
    let m_alice = t["member"].as_str().unwrap().to_string();
    let invite_as = |account: &str, name: &str| {
        run(
            &w,
            &alice,
            invite,
            json!({ "member": m_alice, "account": account, "name": name, "mission": "helps" }),
        )
        .unwrap()["member"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let m_bob = invite_as("bob", "bob");
    let m_carol = invite_as("carol", "carol");
    Crew {
        team: t["team"].as_str().unwrap().to_string(),
        w,
        alice,
        bob,
        carol,
        m_alice,
        m_bob,
        m_carol,
    }
}

#[test]
fn only_founders_start_teams() {
    let mut world = World::new();
    let dan = world.person("dan");
    let w = RefCell::new(world);
    let e = run(
        &w,
        &dan,
        create_team,
        json!({ "name": "Mine", "memberName": "dan" }),
    )
    .unwrap_err();
    assert!(e.contains("a2a.not_allowed"), "{e}");
    assert!(w.borrow().of_type("a2a:Team").is_empty());
    w.borrow_mut().assign("a2a:founder", &dan);
    run(
        &w,
        &dan,
        create_team,
        json!({ "name": "Mine", "memberName": "dan" }),
    )
    .unwrap();
    let wb = w.borrow();
    // beside root, `a2a` and `a2a/agents`: team room and mailbox room, the group, two assignments (beside the founder's), one membership
    assert_eq!(wb.of_type("base:Room").len(), 5);
    assert_eq!(wb.of_type("base:Group").len(), 1);
    assert_eq!(wb.of_type("base:GroupMembership").len(), 1);
    assert_eq!(wb.of_type("base:Assignment").len(), 3);
    assert!(wb.holds(&dan, "a2a:teamReader") && wb.holds(&dan, "a2a:mailbox"));
}

#[test]
fn nobody_creates_a_founding_not_even_the_carrier() {
    let w = RefCell::new(World::new());
    let sys_id = w.borrow().carrier.clone();
    let sys = Handle { w: &w, me: sys_id };
    let e = guard(
        &sys,
        &sys,
        &json!({ "on": "create", "type": "a2a:Founding" }),
    )
    .unwrap_err();
    assert!(e.contains("a2a.read_only"), "{e}");
    assert!(guard(&sys, &sys, &json!({ "on": "create", "type": "a2a:Team" })).is_ok());
}

#[test]
fn invited_members_read_their_member_but_not_the_team_until_they_join() {
    let c = crew();
    let w = &c.w;
    assert!(reads(w, &c.bob, &c.m_bob));
    assert!(!reads(w, &c.bob, &c.team));
    assert!(!reads(w, &c.bob, &c.m_alice));
    let h = Handle {
        w,
        me: c.bob.clone(),
    };
    let me = me(&h, &json!({})).unwrap();
    assert_eq!(me["members"][0]["team_name"], "Crew");
    run(w, &c.bob, join, json!({ "member": c.m_bob })).unwrap();
    assert!(reads(w, &c.bob, &c.team));
    assert!(reads(w, &c.bob, &c.m_alice));
    // a second join changes nothing
    let groups = w.borrow().of_type("base:GroupMembership").len();
    run(w, &c.bob, join, json!({ "member": c.m_bob })).unwrap();
    assert_eq!(w.borrow().of_type("base:GroupMembership").len(), groups);
}

#[test]
fn only_sender_and_recipients_read_a_message() {
    let c = crew();
    let w = &c.w;
    run(w, &c.bob, join, json!({ "member": c.m_bob })).unwrap();
    run(w, &c.carol, join, json!({ "member": c.m_carol })).unwrap();
    let sent = run(
        w,
        &c.alice,
        send,
        json!({ "member": c.m_alice, "to": ["bob"], "subject": "s", "body": "b",
                "attachments": [{ "name": "f.txt", "upload": "tk_file" }] }),
    )
    .unwrap();
    let m = sent["message_id"].as_str().unwrap().to_string();
    let att = w.borrow().targets(&m, "attachments")[0].clone();
    for (who, may) in [(&c.alice, true), (&c.bob, true), (&c.carol, false)] {
        assert_eq!(reads(w, who, &m), may, "{who}");
        assert_eq!(reads(w, who, &att), may, "{who}");
    }
    // Carol sees it in no list either
    let carol = Handle {
        w,
        me: c.carol.clone(),
    };
    assert_eq!(
        inbox(&carol, &json!({ "member": c.m_carol })).unwrap()["entries"],
        json!([])
    );
    let bob = Handle {
        w,
        me: c.bob.clone(),
    };
    let open = inbox(&bob, &json!({ "member": c.m_bob, "state": "open" })).unwrap();
    assert_eq!(open["entries"][0]["message_id"], json!(m));
    // the message, its body and its attachment are frozen; the delivery is not
    let e = w
        .borrow_mut()
        .apply(
            &json!([{ "op": "update", "id": m, "types": { "a2a:Message": { "subject": "x" } } }]),
        )
        .unwrap_err();
    assert!(e.contains("object.frozen"), "{e}");
    let e = w
        .borrow_mut()
        .apply(&json!([{ "op": "text", "id": m, "content": "x" }]))
        .unwrap_err();
    assert!(e.contains("object.frozen"), "{e}");
    let e = w
        .borrow_mut()
        .apply(&json!([{ "op": "delete", "id": att }]))
        .unwrap_err();
    assert!(e.contains("object.frozen"), "{e}");
    run(
        w,
        &c.bob,
        mark_handled,
        json!({ "member": c.m_bob, "id": m }),
    )
    .unwrap();
    // a reply and a passing on still link to the frozen message
    let reply = run(
        w,
        &c.bob,
        send,
        json!({ "member": c.m_bob, "to": ["alice", "carol"], "subject": "re", "inReplyTo": m,
                "attachments": [{ "name": "orig", "message_id": m }] }),
    )
    .unwrap();
    assert!(reply["message_id"].is_string());
    // Carol now reads what was passed on to her, with its attachment
    assert!(reads(w, &c.carol, &m) && reads(w, &c.carol, &att));
}

#[test]
fn after_leaving_the_mailbox_stays_and_the_team_goes() {
    let c = crew();
    let w = &c.w;
    run(w, &c.bob, join, json!({ "member": c.m_bob })).unwrap();
    let sent = run(
        w,
        &c.alice,
        send,
        json!({ "member": c.m_alice, "to": ["bob"], "subject": "s" }),
    )
    .unwrap();
    let m = sent["message_id"].as_str().unwrap().to_string();
    run(w, &c.bob, leave, json!({ "member": c.m_bob })).unwrap();
    assert!(reads(w, &c.bob, &m));
    assert!(!reads(w, &c.bob, &c.team));
    assert!(!reads(w, &c.bob, &c.m_alice));
    let e = run(
        w,
        &c.alice,
        send,
        json!({ "member": c.m_alice, "to": ["bob"], "subject": "s" }),
    )
    .unwrap_err();
    assert!(e.contains("a2a.unknown_recipient"), "{e}");
}

#[test]
fn files_of_the_team_pass_on_as_tickets() {
    let c = crew();
    let w = &c.w;
    run(w, &c.bob, join, json!({ "member": c.m_bob })).unwrap();
    run(w, &c.carol, join, json!({ "member": c.m_carol })).unwrap();
    let sent = run(
        w,
        &c.alice,
        send,
        json!({ "member": c.m_alice, "to": ["bob"], "subject": "s",
        "attachments": [{ "name": "f.txt", "upload": "tk_file" }] }),
    )
    .unwrap();
    let m = sent["message_id"].as_str().unwrap().to_string();
    let att = w.borrow().targets(&m, "attachments")[0].clone();
    // Bob passes the file on to Carol; Carol (who never read it) cannot
    run(
        w,
        &c.bob,
        send,
        json!({ "member": c.m_bob, "to": ["carol"], "subject": "fwd",
        "attachments": [{ "name": "f.txt", "file": att }] }),
    )
    .unwrap();
    let e = run(
        w,
        &c.carol,
        send,
        json!({ "member": c.m_carol, "to": ["alice"], "subject": "x",
        "attachments": [{ "name": "f.txt", "file": att }] }),
    )
    .unwrap_err();
    assert!(e.contains("a2a.unknown_file"), "{e}");
    // a used or unknown ticket
    let e = run(
        w,
        &c.alice,
        send,
        json!({ "member": c.m_alice, "subject": "s",
        "attachments": [{ "name": "g", "upload": "upl_old" }] }),
    )
    .unwrap_err();
    assert!(e.contains("a2a.unknown_upload"), "{e}");
}

#[test]
fn heavy_messages_are_refused_with_their_weight() {
    assert_eq!(rooms::weight(8, 64), 585);
    assert!(rooms::check_weight(8, 64, 0).is_ok());
    assert!(rooms::check_weight(20, 27, 0).is_ok());
    let e = rooms::check_weight(20, 28, 0).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "a2a.message_too_big");
    assert_eq!(v["status"], 422);
    assert_eq!(v["params"]["weight"], 609);
    assert_eq!(v["params"]["limit"], PLACEMENTS_PER_MESSAGE);
    assert!(v["hint"].as_str().unwrap().contains("fewer recipients"));
}

#[test]
fn only_a_refusal_for_a_delegated_account_is_not_invitable() {
    let delegated = |id: &str| err_reason(id, "delegated");
    assert!(rooms::refuses_account(&delegated("grant.reserved")));
    assert!(rooms::refuses_account(&delegated("rights.denied")));
    assert!(!rooms::refuses_account(r#"{"error_id":"rights.denied"}"#));
    assert!(!rooms::refuses_account(&err_reason(
        "rights.denied",
        "guardian"
    )));
    assert!(!rooms::refuses_account(&delegated("room.unknown")));
    assert!(rooms::not_invitable().contains("a2a.account_not_invitable"));
}

/// A tenant with Alice's team, a founding administrator and Dora, an account the kernel gives no
/// rights (`kernel` is the error the kernel answers for her assignments and memberships).
fn with_dora(kernel: &str) -> (Crew, String, String) {
    let c = crew();
    let (dora, admin) = {
        let mut w = c.w.borrow_mut();
        let dora = w.agent("dora");
        w.refused.insert(dora.clone(), kernel.to_string());
        let admin = w.person("admin");
        w.assign("a2a:founder", &admin);
        w.admins.insert(admin.clone());
        (dora, admin)
    };
    (c, dora, admin)
}

#[test]
fn a_delegated_account_is_not_invitable() {
    for id in ["grant.reserved", "rights.denied"] {
        let (c, dora, admin) = with_dora(&err_reason(id, "delegated"));
        let w = &c.w;
        let before = w.borrow().objs.len();
        let e = run(
            w,
            &c.alice,
            invite,
            json!({ "member": c.m_alice, "account": "dora", "name": "dora", "mission": "m" }),
        )
        .unwrap_err();
        assert!(e.contains("a2a.account_not_invitable"), "{id}: {e}");
        assert_eq!(w.borrow().objs.len(), before);
        // an administrator who founds teams starts one for Dora: nothing stays
        let e = run(
            w,
            &admin,
            create_team,
            json!({ "name": "ForDora", "memberName": "dora", "account": dora }),
        )
        .unwrap_err();
        assert!(e.contains("a2a.account_not_invitable"), "{id}: {e}");
        assert_eq!(w.borrow().objs.len(), before);
    }
}

#[test]
fn other_refusals_of_the_kernel_stay_what_they_are() {
    // a carrier without `grant`: `rights.denied` without the reason of a delegated account
    let (c, dora, admin) = with_dora(&err("rights.denied"));
    let w = &c.w;
    let e = run(
        w,
        &c.alice,
        invite,
        json!({ "member": c.m_alice, "account": "dora", "name": "dora", "mission": "m" }),
    )
    .unwrap_err();
    assert!(
        e.contains("rights.denied") && !e.contains("not_invitable"),
        "{e}"
    );
    let e = run(
        w,
        &admin,
        create_team,
        json!({ "name": "ForDora", "memberName": "dora", "account": dora }),
    )
    .unwrap_err();
    assert!(
        e.contains("rights.denied") && !e.contains("not_invitable"),
        "{e}"
    );
    // a refusal of the order that builds the rooms, even with the reason, is not about the account
    let mut world = World::new();
    let fay = world.person("fay");
    world.assign("a2a:founder", &fay);
    world.crash_at = Some(world.orders + 1);
    world.crash_with = Some(err_reason("rights.denied", "delegated"));
    let w = RefCell::new(world);
    let e = run(
        &w,
        &fay,
        create_team,
        json!({ "name": "Fay", "memberName": "fay" }),
    )
    .unwrap_err();
    assert!(
        e.contains("rights.denied") && !e.contains("not_invitable"),
        "{e}"
    );
}

#[test]
fn a_name_a_deleted_member_holds_stays_taken() {
    let (c, _, _) = with_dora("{}");
    let taken = json!({ "error_id": "value.not_unique", "params": { "attribute": "key", "deleted": true } });
    let held = json!({ "error_id": "value.not_unique", "params": { "constraint": "slot" } });
    for (kernel, id) in [(taken, "a2a.name_taken"), (held, "a2a.already_in_team")] {
        let next = c.w.borrow().orders + 1;
        c.w.borrow_mut().crash_at = Some(next);
        c.w.borrow_mut().crash_with = Some(kernel.to_string());
        let p = json!({ "member": c.m_alice, "account": "dora", "name": "gone", "mission": "m" });
        let e = run(&c.w, &c.alice, invite, p).unwrap_err();
        assert!(e.contains(id), "{e}");
    }
}

#[test]
fn a_delegated_founder_gets_no_team_and_nothing_stays() {
    for id in ["grant.reserved", "rights.denied"] {
        let mut world = World::new();
        let eve = world.person("eve");
        world.assign("a2a:founder", &eve);
        world
            .refused
            .insert(eve.clone(), err_reason(id, "delegated"));
        let w = RefCell::new(world);
        let e = run(
            &w,
            &eve,
            create_team,
            json!({ "name": "Eve", "memberName": "eve" }),
        )
        .unwrap_err();
        assert!(e.contains("a2a.account_not_invitable"), "{id}: {e}");
        let wb = w.borrow();
        assert!(wb.of_type("a2a:Team").is_empty() && wb.of_type("base:Group").is_empty());
        assert_eq!(wb.of_type("base:Room").len(), 3);
    }
}

#[test]
fn the_account_gets_its_rights_in_orders_of_their_own() {
    // createTeam for oneself: the order building rooms, then the mailbox assignment, then the
    // membership, then the slot: four orders of one operation
    let mut world = World::new();
    let gil = world.person("gil");
    world.assign("a2a:founder", &gil);
    let w = RefCell::new(world);
    let n = w.borrow().orders;
    run(
        &w,
        &gil,
        create_team,
        json!({ "name": "Gil", "memberName": "gil" }),
    )
    .unwrap();
    assert_eq!(w.borrow().orders - n, 4);
}

// ---------------------------------------------------------------------------------------------
// The upgrade from 0.1

/// Data as version 0.1 left it: everything in `a2a`, with the links to accounts.
pub struct Old {
    pub w: RefCell<World>,
    pub accounts: Vec<String>,
    pub members: Vec<String>,
    pub messages: Vec<String>,
    pub team: String,
}

pub fn old_data(recipients: usize, big_attachments: usize) -> Old {
    let mut w = World::new();
    let a2a = w.a2a.clone();
    let team = w.add(
        "a2a:Team",
        json!({ "name": "Crew", "key": "crew" }),
        &[&a2a],
    );
    let mut accounts = Vec::new();
    let mut members = Vec::new();
    for i in 0..recipients + 3 {
        let acc = w.agent(&format!("agent{i}"));
        // the last two: one invited, one left
        let state = match i {
            i if i == recipients + 1 => "invited",
            i if i == recipients + 2 => "left",
            _ => "active",
        };
        let m = w.add(
            "a2a:Member",
            json!({ "name": format!("m{i}"), "key": format!("crew/m{i}"), "state": state, "slot": format!("s{i}") }),
            &[&a2a],
        );
        w.link("a2a:Member.team", &m, &team);
        w.link("a2a:Member.account", &m, &acc);
        accounts.push(acc);
        members.push(m);
    }
    let mut messages = Vec::new();
    // one small message from m0 to m1, one large one from m0 to every active member
    for (to, parts) in [
        (vec![1], 1),
        ((1..=recipients).collect::<Vec<_>>(), big_attachments),
    ] {
        let m = w.add(
            "a2a:Message",
            json!({ "subject": "s", "sentAt": "2026-12-01T10:00:00.000" }),
            &[&a2a],
        );
        w.link("a2a:Message.team", &m, &team);
        w.link("a2a:Message.sender", &m, &members[0]);
        w.link("a2a:Message.senderAccount", &m, &accounts[0]);
        for r in to {
            let d = w.add("a2a:Delivery", json!({ "state": "open" }), &[&a2a]);
            w.link("a2a:Delivery.message", &d, &m);
            w.link("a2a:Delivery.recipient", &d, &members[r]);
            w.link("a2a:Delivery.account", &d, &accounts[r]);
        }
        for i in 0..parts {
            let a = w.add(
                "a2a:Attachment",
                json!({ "name": format!("a{i}"), "position": i }),
                &[&a2a],
            );
            w.objs.get_mut(&a).unwrap().content = Some(3);
            w.link("a2a:Attachment.message", &a, &m);
        }
        messages.push(m);
    }
    Old {
        w: RefCell::new(w),
        accounts,
        members,
        messages,
        team,
    }
}

/// Runs the upgrade hook until it is done; each section is one order (rolled back on an error).
/// Answers the number of sections, or the error.
pub fn upgrade(w: &RefCell<World>, mut state: Option<Value>) -> Result<usize, String> {
    let sys_id = w.borrow().carrier.clone();
    for n in 1..1000 {
        let before = w.borrow().clone();
        let sys = Handle {
            w,
            me: sys_id.clone(),
        };
        let mut p = json!({ "on": "upgrade", "module": "a2a", "from": "0.1.0", "to": "0.2.0" });
        if let Some(s) = &state {
            p["state"] = s.clone();
        }
        // the transaction hook runs at the end of every section as well
        match migrate::migrate(&sys, &p).and_then(|r| finish(w).map(|_| r)) {
            Ok(r) => {
                if r.get("more") == Some(&json!(true)) {
                    state = r.get("state").cloned();
                } else {
                    assert_eq!(r["done"], true);
                    return Ok(n);
                }
            }
            Err(e) => {
                *w.borrow_mut() = before;
                return Err(e);
            }
        }
    }
    panic!("the upgrade does not end");
}

/// What the upgrade must leave: a comparable picture of placements, links and rights.
pub fn picture(w: &World) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let name = |id: &str| -> String {
        let o = &w.objs[id];
        let n = o
            .attrs
            .get("key")
            .or(o.attrs.get("name"))
            .or(o.attrs.get("login"))
            .cloned()
            .unwrap_or(json!(""));
        format!("{}:{}", o.types[0], n)
    };
    for (id, o) in &w.objs {
        if o.types[0].starts_with("a2a:") || o.types[0] == "base:Room" || o.types[0] == "base:Group"
        {
            let mut rooms: Vec<String> = o.rooms.iter().map(|r| name(r)).collect();
            rooms.sort();
            out.push(format!("{} in {:?} frozen={}", name(id), rooms, o.frozen));
        }
    }
    let mut a: Vec<String> = w
        .of_type("base:Assignment")
        .iter()
        .map(|x| {
            let one = |end: &str| {
                w.targets(x, end)
                    .first()
                    .map(|t| name(t))
                    .unwrap_or_default()
            };
            let at = w.objs[x].rooms.first().map(|r| name(r)).unwrap_or_default();
            format!("assign {} to {} at {}", w.profile_of(x), one("holder"), at)
        })
        .collect();
    a.sort();
    out.extend(a);
    out.push(format!(
        "memberships {}",
        w.of_type("base:GroupMembership").len()
    ));
    out.push(format!(
        "account links {}",
        w.links
            .iter()
            .filter(|l| l.reference.ends_with("ccount"))
            .count()
    ));
    out.sort();
    out
}

#[test]
fn the_upgrade_moves_everything_into_rooms_and_freezes_messages() {
    let old = old_data(3, 2);
    let w = &old.w;
    upgrade(w, None).unwrap();
    let wb = w.borrow();
    let a2a = wb.a2a.clone();
    for m in &old.messages {
        assert!(!wb.objs[m].rooms.contains(&a2a), "message still in a2a");
        assert!(wb.objs[m].frozen);
        assert!(wb.targets(m, "senderAccount").is_empty());
        for d in wb.targets(m, "deliveries") {
            assert!(!wb.objs[&d].rooms.contains(&a2a));
            assert!(wb.targets(&d, "account").is_empty());
        }
    }
    assert!(!wb.objs[&old.team].rooms.contains(&a2a));
    // same reads as before for the messages: sender and recipients, nobody else
    let (small, big) = (&old.messages[0], &old.messages[1]);
    let acc = &old.accounts;
    assert!(wb.reads(&acc[0], small) && wb.reads(&acc[1], small) && !wb.reads(&acc[2], small));
    for a in &acc[..4] {
        assert!(wb.reads(a, big));
    }
    let att = wb.targets(big, "attachments")[0].clone();
    assert!(wb.reads(&acc[3], &att) && !wb.reads(&acc[4], &att));
    // the invited one reads its member, not the team; the active ones read the team
    let invited = old.members.len() - 2;
    assert!(wb.reads(&acc[invited], &old.members[invited]));
    assert!(!wb.reads(&acc[invited], &old.team));
    assert!(wb.reads(&acc[1], &old.team));
    assert!(!wb.reads(&acc[invited + 1], &old.team));
    assert_eq!(wb.objs[&old.members[0]].attrs["teamName"], "Crew");
    // a second run finds nothing to do and changes nothing
    let before = picture(&wb);
    drop(wb);
    upgrade(w, None).unwrap();
    assert_eq!(picture(&w.borrow()), before);
}

#[test]
fn a_large_message_is_moved_over_several_sections() {
    // 43 recipients with 64 attachments: weight 2 860
    let old = old_data(43, 64);
    assert_eq!(rooms::weight(43, 64), 2860);
    let sections = upgrade(&old.w, None).unwrap();
    assert!(sections >= 6, "{sections}");
    let wb = old.w.borrow();
    let big = &old.messages[1];
    assert!(!wb.objs[big].rooms.contains(&wb.a2a));
    assert_eq!(wb.objs[big].rooms.len(), 44);
}

#[test]
fn an_interrupted_upgrade_ends_as_an_uninterrupted_one() {
    let clean = old_data(12, 30);
    upgrade(&clean.w, None).unwrap();
    let want = picture(&clean.w.borrow());
    let orders = clean.w.borrow().orders;
    for crash in 1..orders {
        let old = old_data(12, 30);
        old.w.borrow_mut().crash_at = Some(crash);
        // the section with the crash is rolled back; the run starts again without state
        let first = upgrade(&old.w, None);
        assert!(first.is_err(), "crash {crash} not reached");
        old.w.borrow_mut().crash_at = None;
        upgrade(&old.w, None).unwrap();
        assert_eq!(
            picture(&old.w.borrow()),
            want,
            "after a crash at order {crash}"
        );
    }
}

#[test]
fn a_restart_between_sections_keeps_nothing_twice() {
    let clean = old_data(43, 64);
    upgrade(&clean.w, None).unwrap();
    let want = picture(&clean.w.borrow());
    // stop after each number of sections, forget the state, start again
    for stop in 1..8 {
        let old = old_data(43, 64);
        let sys_id = old.w.borrow().carrier.clone();
        let mut state: Option<Value> = None;
        for _ in 0..stop {
            let sys = Handle {
                w: &old.w,
                me: sys_id.clone(),
            };
            let mut p = json!({});
            if let Some(s) = &state {
                p["state"] = s.clone();
            }
            let r = migrate::migrate(&sys, &p).unwrap();
            finish(&old.w).unwrap();
            state = r.get("state").cloned();
        }
        upgrade(&old.w, None).unwrap();
        assert_eq!(
            picture(&old.w.borrow()),
            want,
            "restart after {stop} sections"
        );
    }
}

#[test]
fn a_message_left_in_both_rooms_is_taken_out_of_a2a() {
    let old = old_data(2, 1);
    upgrade(&old.w, None).unwrap();
    // prepare what an earlier version might have left: in the sender's mailbox and in `a2a`
    let m = old.messages[0].clone();
    {
        let mut wb = old.w.borrow_mut();
        let a2a = wb.a2a.clone();
        wb.objs.get_mut(&m).unwrap().rooms.push(a2a);
    }
    upgrade(&old.w, None).unwrap();
    let wb = old.w.borrow();
    assert!(!wb.objs[&m].rooms.contains(&wb.a2a));
}

#[test]
fn attachments_left_in_a2a_are_moved_and_others_left_alone() {
    let old = old_data(2, 2);
    upgrade(&old.w, None).unwrap();
    // as an earlier run might have left it: the message in both rooms, one attachment back in
    // `a2a`, the other not
    let m = old.messages[1].clone();
    let (moved, kept) = {
        let mut wb = old.w.borrow_mut();
        let a2a = wb.a2a.clone();
        let atts = wb.targets(&m, "attachments");
        let (a, k) = (atts[0].clone(), atts[1].clone());
        let own = wb.objs[&a].rooms.clone();
        wb.objs.get_mut(&m).unwrap().rooms.push(a2a.clone());
        wb.objs.get_mut(&a).unwrap().rooms = vec![a2a];
        ((a, own), k)
    };
    let kept_rooms = old.w.borrow().objs[&kept].rooms.clone();
    upgrade(&old.w, None).unwrap();
    let wb = old.w.borrow();
    assert!(!wb.objs[&m].rooms.contains(&wb.a2a));
    assert_eq!(wb.objs[&moved.0].rooms, moved.1);
    assert_eq!(wb.objs[&kept].rooms, kept_rooms);
}

#[test]
fn the_state_of_a_section_reads_back() {
    let mut st = State {
        step: 2,
        after: Some("x".into()),
        message: Some(("m".into(), 7)),
        ..State::default()
    };
    st.stats.messages = 3;
    assert_eq!(State::from_json(Some(&st.to_json())), st);
    assert_eq!(State::from_json(None), State::default());
    assert_eq!(State::from_json(Some(&json!("junk"))), State::default());
}

// ---------------------------------------------------------------------------------------------
// Local names, weight of messages passed on, agents as founders, rooms set up by hand

#[test]
fn a_local_name_holds_for_the_whole_open_order() {
    let w = RefCell::new(World::new());
    let a2a = w.borrow().a2a.clone();
    let room = |r: &str| json!([rooms::room_op(r, "x", &a2a)]);
    w.borrow_mut().apply(&room("r")).unwrap();
    // a second call of `order` in the same operation: the name is taken
    let e = w.borrow_mut().apply(&room("r")).unwrap_err();
    assert!(e.contains("order.duplicate_ref"), "{e}");
    // after the end of the order the name is free again
    w.borrow_mut().commit();
    w.borrow_mut().apply(&room("r")).unwrap();
}

#[test]
fn the_module_room_goes_by_id_in_from_and_remove() {
    let w = RefCell::new(World::new());
    let a2a = w.borrow().a2a.clone();
    let mut w = w.borrow_mut();
    let id = w.add("a2a:Team", json!({ "name": "T", "key": "t" }), &[&a2a]);
    w.apply(&json!([rooms::room_op("r", "x", &a2a)])).unwrap();
    for op in [
        json!({ "op": "move", "id": id, "room": "r", "from": rooms::MODULE_ROOM }),
        json!({ "op": "place", "id": id, "room": rooms::MODULE_ROOM }),
        json!({ "op": "remove", "id": id, "room": rooms::MODULE_ROOM }),
    ] {
        let e = w.apply(&json!([op])).unwrap_err();
        assert!(e.contains("order.unknown_ref"), "{op}: {e}");
    }
    w.apply(&json!([{ "op": "move", "id": id, "room": "r", "from": a2a }]))
        .unwrap();
}

/// A second team of 0.1, with `n` active members, in the room `a2a`.
fn add_old_team(w: &mut World, name: &str, n: usize) -> (String, Vec<String>, Vec<String>) {
    let a2a = w.a2a.clone();
    let key = name.to_lowercase();
    let team = w.add("a2a:Team", json!({ "name": name, "key": key }), &[&a2a]);
    let (mut members, mut accounts) = (Vec::new(), Vec::new());
    for i in 0..n {
        let acc = w.person(&format!("{key}{i}"));
        let m = w.add(
            "a2a:Member",
            json!({ "name": format!("p{i}"), "key": format!("{key}/p{i}"), "state": "active", "slot": format!("{key}{i}") }),
            &[&a2a],
        );
        w.link("a2a:Member.team", &m, &team);
        w.link("a2a:Member.account", &m, &acc);
        members.push(m);
        accounts.push(acc);
    }
    (team, members, accounts)
}

#[test]
fn two_teams_and_their_members_move_in_one_section() {
    let old = old_data(3, 1);
    let (team2, members2, accounts2) = add_old_team(&mut old.w.borrow_mut(), "Other", 4);
    // both teams fall into the first section, whose order gives every local name once
    upgrade(&old.w, None).unwrap();
    let wb = old.w.borrow();
    assert!(!wb.objs[&team2].rooms.contains(&wb.a2a));
    assert!(!wb.objs[&old.team].rooms.contains(&wb.a2a));
    for (m, a) in members2.iter().zip(&accounts2) {
        assert!(wb.reads(a, &team2) && wb.reads(a, m));
        assert_eq!(wb.objs[m].rooms.len(), 2, "team room and mailbox");
    }
    assert!(!wb.reads(&accounts2[0], &old.team));
    assert_eq!(wb.of_type("base:Group").len(), 2);
}

#[test]
fn attachments_of_0_1_leave_a2a_for_the_senders_mailbox() {
    let old = old_data(2, 2);
    upgrade(&old.w, None).unwrap();
    let wb = old.w.borrow();
    for m in &old.messages {
        let sender_box = wb.objs[m]
            .rooms
            .iter()
            .find(|r| wb.objs[&old.members[0]].rooms.contains(r))
            .cloned()
            .expect("the message lies in the sender's mailbox");
        for a in wb.targets(m, "attachments") {
            assert_eq!(wb.objs[&a].rooms, vec![sender_box.clone()], "{a}");
        }
    }
}

#[test]
fn a_member_without_account_is_counted_not_fatal() {
    let old = old_data(2, 1);
    let orphan = old.members[2].clone();
    {
        // 0.1 itself could not lose the account of a member, whose reference it required; `check` takes
        // a member without one only when it has left
        let mut w = old.w.borrow_mut();
        w.links
            .retain(|l| !(l.from == orphan && l.reference == "a2a:Member.account"));
        w.objs
            .get_mut(&orphan)
            .unwrap()
            .attrs
            .insert("state".into(), json!("left"));
    }
    let sys_id = old.w.borrow().carrier.clone();
    let sys = Handle {
        w: &old.w,
        me: sys_id,
    };
    let mut state: Option<Value> = None;
    let stats = loop {
        let mut p = json!({});
        if let Some(s) = &state {
            p["state"] = s.clone();
        }
        let r = migrate::migrate(&sys, &p).unwrap();
        finish(&old.w).unwrap();
        if r["done"] == true {
            break r["stats"].clone();
        }
        state = Some(r["state"].clone());
    };
    assert_eq!(stats["orphans"], 1);
    assert_eq!(old.w.borrow().objs[&orphan].rooms.len(), 2);
}

/// Accounts that read each message and attachment, as version 0.1 decided it: the sender's
/// account and the recipients' accounts, nothing passed on by reference.
fn reads_in_0_1(w: &World, messages: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for m in messages {
        let mut readers = w.targets(m, "senderAccount");
        for d in w.targets(m, "deliveries") {
            readers.extend(w.targets(&d, "account"));
        }
        let mut objs = vec![m.clone()];
        objs.extend(w.targets(m, "attachments"));
        for o in objs {
            for r in &readers {
                out.push((r.clone(), o.clone()));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

#[test]
fn every_account_reads_the_same_messages_after_the_upgrade() {
    let old = old_data(5, 3);
    // the large message refers to the small one, as 0.1 allowed
    {
        let mut w = old.w.borrow_mut();
        let a2a = w.a2a.clone();
        let r = w.add(
            "a2a:Attachment",
            json!({ "name": "ref", "position": 3 }),
            &[&a2a],
        );
        w.link("a2a:Attachment.message", &r, &old.messages[1]);
        w.link("a2a:Attachment.ref", &r, &old.messages[0]);
    }
    let before = reads_in_0_1(&old.w.borrow(), &old.messages);
    upgrade(&old.w, None).unwrap();
    let wb = old.w.borrow();
    let mut objs: Vec<String> = old.messages.clone();
    for m in &old.messages {
        objs.extend(wb.targets(m, "attachments"));
    }
    let mut after = Vec::new();
    for a in &old.accounts {
        for o in &objs {
            if wb.reads(a, o) {
                after.push((a.clone(), o.clone()));
            }
        }
    }
    after.sort();
    assert_eq!(after, before);
}

#[test]
fn passing_on_counts_in_the_weight_and_reaches_only_the_new_recipients() {
    assert_eq!(rooms::forward_weight(3, 2), 9);
    assert!(rooms::check_weight(8, 64, 15).is_ok());
    let e = rooms::check_weight(8, 64, 16).unwrap_err();
    assert!(e.contains("\"weight\":601"), "{e}");
    let c = crew();
    let w = &c.w;
    let dave = w.borrow_mut().person("dave");
    let m_dave = run(
        w,
        &c.alice,
        invite,
        json!({ "member": c.m_alice, "account": dave, "name": "dave", "mission": "m" }),
    )
    .unwrap()["member"]
        .as_str()
        .unwrap()
        .to_string();
    for (acc, m) in [(&c.bob, &c.m_bob), (&c.carol, &c.m_carol), (&dave, &m_dave)] {
        run(w, acc, join, json!({ "member": m })).unwrap();
    }
    let first = run(
        w,
        &c.alice,
        send,
        json!({ "member": c.m_alice, "to": ["bob"], "subject": "s",
                "attachments": [{ "name": "f", "upload": "tk_one" }] }),
    )
    .unwrap()["message_id"]
        .as_str()
        .unwrap()
        .to_string();
    let att = w.borrow().targets(&first, "attachments")[0].clone();
    run(
        w,
        &c.bob,
        send,
        json!({ "member": c.m_bob, "to": ["carol"], "subject": "fwd",
                "attachments": [{ "name": "orig", "message_id": first }] }),
    )
    .unwrap();
    assert!(reads(w, &c.carol, &first) && reads(w, &c.carol, &att));
    assert!(!reads(w, &dave, &first) && !reads(w, &dave, &att));
}

#[test]
fn a_team_for_no_agent_or_person_account_is_not_allowed_like_an_unknown_one() {
    let mut world = World::new();
    let ann = world.person("ann");
    world.assign("a2a:founder", &ann);
    let root = world.root.clone();
    let drone = world.add("base:DroneAccount", json!({ "login": "drone" }), &[&root]);
    let w = RefCell::new(world);
    for given in [drone.as_str(), "drone", "nobody"] {
        let e = run(
            &w,
            &ann,
            create_team,
            json!({ "name": "T", "memberName": "m", "account": given }),
        )
        .unwrap_err();
        assert!(e.contains("a2a.not_allowed"), "{given}: {e}");
        assert!(!e.contains("unknown_account"), "{given}: {e}");
    }
}

#[test]
fn a_task_at_an_account_does_not_stop_who_may_write_accounts() {
    let mut world = World::new();
    let (clerk, plain) = (world.person("clerk"), world.person("plain"));
    for who in [&clerk, &plain] {
        world.assign("a2a:founder", who);
    }
    world.account_writers.insert(clerk.clone());
    for account in [world.agent("bot"), world.person("ann")] {
        let types = &mut world.objs.get_mut(&account).unwrap().types;
        types.push("tasks:Task".to_string());
    }
    let w = RefCell::new(world);
    for login in ["bot", "ann"] {
        let p = json!({ "name": login, "memberName": login, "account": login });
        let e = run(&w, &plain, create_team, p.clone()).unwrap_err();
        assert!(e.contains("a2a.not_allowed"), "{e}");
        assert_eq!(run(&w, &clerk, create_team, p).unwrap()["state"], "invited");
    }
}

#[test]
fn agents_start_no_team_even_with_the_founder_profile() {
    let mut world = World::new();
    let bot = world.agent("bot");
    world.assign("a2a:founder", &bot);
    let w = RefCell::new(world);
    let e = run(
        &w,
        &bot,
        create_team,
        json!({ "name": "Bots", "memberName": "bot" }),
    )
    .unwrap_err();
    assert!(e.contains("a2a.not_allowed"), "{e}");
    assert!(w.borrow().of_type("a2a:Team").is_empty());
    // the page is never offered "Start a team" for it either; a founding person is
    let agent = Handle { w: &w, me: bot };
    assert_eq!(me(&agent, &json!({})).unwrap()["may"]["createTeam"], false);
    let ann = w.borrow_mut().person("ann");
    w.borrow_mut().assign("a2a:founder", &ann);
    let person = Handle {
        w: &w,
        me: ann.clone(),
    };
    assert_eq!(me(&person, &json!({})).unwrap()["may"]["createTeam"], true);
    let other = w.borrow_mut().person("other");
    let plain = Handle { w: &w, me: other };
    assert_eq!(me(&plain, &json!({})).unwrap()["may"]["createTeam"], false);
}

#[test]
fn a_member_placed_in_a_second_mailbox_stops_the_module() {
    let c = crew();
    let w = &c.w;
    run(w, &c.bob, join, json!({ "member": c.m_bob })).unwrap();
    // an administrator places Bob's member into Carol's mailbox as well
    {
        let mut wb = w.borrow_mut();
        let carol_box = wb.objs[&c.m_carol]
            .rooms
            .iter()
            .find(|r| !wb.objs[&c.team].rooms.contains(r))
            .cloned()
            .unwrap();
        wb.objs.get_mut(&c.m_bob).unwrap().rooms.push(carol_box);
    }
    let e = run(
        w,
        &c.alice,
        send,
        json!({ "member": c.m_alice, "to": ["bob"], "subject": "s" }),
    )
    .unwrap_err();
    assert!(e.contains("a2a.rooms_inconsistent"), "{e}");
}

#[test]
fn the_guard_refuses_users_and_admins_on_every_hooked_write() {
    let c = crew();
    let w = &c.w;
    let sys_id = w.borrow().carrier.clone();
    let sys = Handle { w, me: sys_id };
    let admin = Handle {
        w,
        me: c.alice.clone(),
    };
    for (on, t) in [
        ("create", "a2a:Team"),
        ("update", "a2a:Member"),
        ("delete", "a2a:Delivery"),
        ("create", "a2a:Message"),
        ("link", "a2a:Message"),
        ("unlink", "a2a:Delivery"),
        ("content", "a2a:Attachment"),
    ] {
        let e = guard(&admin, &sys, &json!({ "on": on, "type": t, "id": "x" })).unwrap_err();
        assert!(e.contains("a2a.read_only"), "{on} {t}: {e}");
        assert!(guard(&sys, &sys, &json!({ "on": on, "type": t })).is_ok());
    }
}

#[test]
fn a_ticket_is_used_once_and_survives_a_failed_send() {
    let c = crew();
    let w = &c.w;
    run(w, &c.bob, join, json!({ "member": c.m_bob })).unwrap();
    // the second attachment refuses the order: nothing stays, the first ticket is still valid
    let e = run(
        w,
        &c.alice,
        send,
        json!({ "member": c.m_alice, "to": ["bob"], "subject": "s",
                "attachments": [{ "name": "a", "upload": "tk_keep" }, { "name": "b", "upload": "bad" }] }),
    )
    .unwrap_err();
    assert!(e.contains("a2a.unknown_upload"), "{e}");
    let ok = json!({ "member": c.m_alice, "to": ["bob"], "subject": "s",
                     "attachments": [{ "name": "a", "upload": "tk_keep" }] });
    run(w, &c.alice, send, ok.clone()).unwrap();
    let e = run(w, &c.alice, send, ok).unwrap_err();
    assert!(e.contains("a2a.unknown_upload"), "{e}");
}
