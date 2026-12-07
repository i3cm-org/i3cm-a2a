//! Tests of rights per room, freezing and the upgrade from version 0.1, on the simulated tenant.

use std::cell::RefCell;

use serde_json::{Value, json};

use crate::migrate::{self, State};
use crate::rooms::{self, PLACEMENTS_PER_MESSAGE};
use crate::sim::{Handle, World};
use crate::*;

type Op = fn(&dyn Host, &dyn Host, &Value) -> Result<Value, String>;

/// Runs an operation as `account` in one order: on an error nothing stays, on success what was
/// marked is frozen.
fn run(w: &RefCell<World>, account: &str, op: Op, p: Value) -> Result<Value, String> {
    let before = w.borrow().clone();
    let sys_id = w.borrow().carrier.clone();
    let caller = Handle {
        w,
        me: account.into(),
    };
    let sys = Handle { w, me: sys_id };
    let r = op(&caller, &sys, &p);
    match &r {
        Ok(_) => w.borrow_mut().commit(),
        Err(_) => *w.borrow_mut() = before,
    }
    r
}

fn reads(w: &RefCell<World>, account: &str, id: &str) -> bool {
    w.borrow().reads(account, id)
}

struct Crew {
    w: RefCell<World>,
    alice: String,
    bob: String,
    carol: String,
    team: String,
    m_alice: String,
    m_bob: String,
    m_carol: String,
}

/// Alice (a founder) starts a team and invites Bob (an agent) and Carol.
fn crew() -> Crew {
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
    // team room and mailbox room, the group, two assignments (beside the founder's), one membership
    assert_eq!(wb.of_type("base:Room").len(), 4);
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
    assert!(rooms::check_weight(8, 64).is_ok());
    assert!(rooms::check_weight(20, 27).is_ok());
    let e = rooms::check_weight(20, 28).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "a2a.message_too_big");
    assert_eq!(v["status"], 422);
    assert_eq!(v["params"]["weight"], 609);
    assert_eq!(v["params"]["limit"], PLACEMENTS_PER_MESSAGE);
    assert!(v["hint"].as_str().unwrap().contains("fewer recipients"));
}

#[test]
fn a_delegated_account_is_not_invitable() {
    assert!(rooms::grant_reserved(r#"{"error_id":"grant.reserved"}"#));
    assert!(!rooms::grant_reserved(r#"{"error_id":"rights.denied"}"#));
    assert!(rooms::not_invitable().contains("a2a.account_not_invitable"));
}

// ---------------------------------------------------------------------------------------------
// The upgrade from 0.1

/// Data as version 0.1 left it: everything in `a2a`, with the links to accounts.
struct Old {
    w: RefCell<World>,
    accounts: Vec<String>,
    members: Vec<String>,
    messages: Vec<String>,
    team: String,
}

fn old_data(recipients: usize, big_attachments: usize) -> Old {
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
fn upgrade(w: &RefCell<World>, mut state: Option<Value>) -> Result<usize, String> {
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
        match migrate::migrate(&sys, &p) {
            Ok(r) => {
                w.borrow_mut().commit();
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
fn picture(w: &World) -> Vec<String> {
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
            format!("assign {} to {} at {}", one("profile"), one("holder"), at)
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
            old.w.borrow_mut().commit();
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
