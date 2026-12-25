//! Tests of agents, their requests for rights, the sponsor reading along, and the transaction hook,
//! on the simulated tenant.

use std::cell::{Cell, RefCell};

use serde_json::{Value, json};

use crate::agents::*;
use crate::requests::*;
use crate::rooms::{AGENT_SELF, MAILBOX, SPONSOR, SPONSOR_READER};
use crate::sim::{Handle, TASKS, WORKER, World, err, finish};
use crate::tests_rooms::{Crew, Op, crew, old_data, picture, run, upgrade};
use crate::*;

/// The crew with Carol joined, a tenant administrator with the guardian role, and an agent
/// "helper" that Alice brought in. Nobody has redeemed its code yet.
pub struct Hosted {
    pub c: Crew,
    pub admin: String,
    pub agent: String,
    pub member: String,
    pub account: String,
    code: String,
    /// A room outside the module where Alice may give rights, and one where she may not.
    pub files: String,
    vault: String,
}

pub fn text(v: &Value, name: &str) -> String {
    v[name]
        .as_str()
        .unwrap_or_else(|| panic!("{name} in {v}"))
        .to_string()
}

pub fn hosted() -> Hosted {
    let c = crew();
    run(&c.w, &c.carol, join, json!({ "member": c.m_carol })).unwrap();
    let (admin, files, vault) = {
        let mut w = c.w.borrow_mut();
        w.assign("a2a:agentHost", &c.alice);
        let admin = w.person("admin");
        w.admins.insert(admin.clone());
        w.guardians.insert(admin.clone());
        let root = w.root.clone();
        let files = w.add("base:Room", json!({ "name": "files" }), &[&root]);
        let vault = w.add("base:Room", json!({ "name": "vault" }), &[&root]);
        w.granters.insert((c.alice.clone(), files.clone()));
        w.assignment_readers.insert(c.alice.clone());
        (admin, files, vault)
    };
    let a = run(
        &c.w,
        &c.alice,
        add_agent,
        json!({ "member": c.m_alice, "name": "helper", "mission": "helps" }),
    )
    .unwrap();
    Hosted {
        agent: text(&a, "agent"),
        member: text(&a, "member"),
        account: text(&a, "account"),
        code: text(&a, "code"),
        c,
        admin,
        files,
        vault,
    }
}

impl Hosted {
    /// The agent redeems its code and joins.
    pub fn joined(self) -> Hosted {
        self.c.w.borrow_mut().redeem(&self.account, &self.code);
        self.ok(&self.account, join, json!({ "member": self.member }));
        self
    }

    pub fn ok(&self, who: &str, op: Op, p: Value) -> Value {
        run(&self.c.w, who, op, p).unwrap()
    }

    /// The operation is refused with this error and writes nothing; answers its parameters.
    pub fn no(&self, who: &str, op: Op, p: Value, id: &str) -> Value {
        let before = snapshot(&self.c.w.borrow());
        let params = refusal(run(&self.c.w, who, op, p), id);
        assert_eq!(snapshot(&self.c.w.borrow()), before, "{id} wrote something");
        params
    }

    fn request(&self, profile: &str, room: &str) -> String {
        text(
            &self.ok(
                &self.account,
                request_rights,
                json!({ "profile": profile, "roomId": room, "note": "please" }),
            ),
            "request",
        )
    }

    pub fn has(&self, id: &str, t: &str) -> bool {
        self.c.w.borrow().is(id, t)
    }

    pub fn attr(&self, id: &str, name: &str) -> Value {
        self.c.w.borrow().objs[id]
            .attrs
            .get(name)
            .cloned()
            .unwrap_or(Value::Null)
    }

    pub fn targets(&self, id: &str, end: &str) -> Vec<String> {
        self.c.w.borrow().targets(id, end)
    }

    pub fn remove(&self, who: &str) {
        self.ok(who, remove_agent, json!({ "agent": self.agent }));
    }

    fn transfer(&self, to: &str) {
        self.ok(
            &self.admin,
            transfer_sponsor,
            json!({ "agent": self.agent, "sponsor": to }),
        );
    }

    /// The assignments of the agent's account: profile by profile.
    fn rights(&self) -> Vec<String> {
        let w = self.c.w.borrow();
        let mut out: Vec<String> = w
            .targets(&self.account, "assignments")
            .iter()
            .map(|a| w.profile_of(a))
            .collect();
        out.sort();
        out
    }
}

/// Everything in the world an operation could write.
pub fn snapshot(w: &World) -> String {
    format!("{:?}{:?}{:?}", w.objs, w.links, w.accounts)
}

pub fn refusal(r: Result<Value, String>, id: &str) -> Value {
    let e = r.expect_err(id);
    let v: Value = serde_json::from_str(&e).unwrap_or_else(|_| panic!("{id}, not {e}"));
    assert_eq!(v["error_id"], id, "{e}");
    if id == "a2a.changed" {
        // ids and versions, and nothing of what the carrier reads
        assert_eq!(v["status"], 409);
        let objects = v["params"]["objects"].as_array().unwrap();
        assert!(!objects.is_empty());
        for o in objects {
            let keys: Vec<&String> = o.as_object().unwrap().keys().collect();
            assert_eq!(keys, ["current", "expected", "id"]);
            assert_ne!(o["current"], o["expected"]);
        }
    }
    v["params"].clone()
}

#[test]
fn an_error_of_an_order_keeps_everything_but_the_state_of_the_objects() {
    let changed = json!({ "error_id": "version.changed", "params": { "id": "a", "expected": "1", "current": "2", "objects": [
        { "id": "a", "expected": 1, "current": 2, "object": { "parts": ["secret"] } },
        { "id": "b", "expected": 3, "current": 4, "object": null },
    ] } });
    let params = refusal(Err(order_error(changed.to_string())), "a2a.changed");
    assert_eq!(
        params,
        json!({ "id": "a", "expected": "1", "current": "2", "objects": [
            { "id": "a", "expected": 1, "current": 2 },
            { "id": "b", "expected": 3, "current": 4 },
        ] })
    );
    for other in [err("order.retry"), err("a2a.read_only"), "no json".into()] {
        assert_eq!(order_error(other.clone()), other);
    }
}

// ---------------------------------------------------------------------------------------------
// Bringing agents in

#[test]
fn an_agent_comes_with_its_account_rooms_rights_and_code_in_one_order() {
    let h = hosted();
    let w = h.c.w.borrow();
    let m = &w.objs[&h.member];
    assert_eq!(m.attrs["state"], "invited");
    assert_eq!(m.attrs["key"], "crew/helper");
    assert_eq!(m.attrs["teamName"], "Crew");
    assert_eq!(m.attrs["mission"], "helps");
    assert_eq!(m.attrs["slot"], format!("team:{}:{}", h.c.team, h.account));
    assert_eq!(
        w.targets(&h.member, "account"),
        std::slice::from_ref(&h.account)
    );
    assert_eq!(
        w.targets(&h.agent, "member"),
        std::slice::from_ref(&h.member)
    );
    assert_eq!(
        w.targets(&h.agent, "account"),
        std::slice::from_ref(&h.account)
    );
    // the agent's room is named after the member and holds the agent and its account
    let room = w.objs[&h.agent].rooms[0].clone();
    assert_eq!(w.objs[&room].attrs["name"], json!(h.member));
    assert_eq!(w.objs[&room].rooms, std::slice::from_ref(&w.agents));
    assert_eq!(w.objs[&h.account].rooms, std::slice::from_ref(&room));
    assert_eq!(w.objs[&h.account].attrs["purpose"], "crew/helper");
    assert_eq!(w.sponsor(&h.account), Some(h.c.alice.clone()));
    // the member lies in the team room and in its mailbox
    let mailbox = m.rooms[1].clone();
    assert_eq!(m.rooms.len(), 2);
    let held = |who: &str, at: &str| -> Vec<String> {
        w.targets(who, "assignments")
            .iter()
            .filter(|a| w.objs[*a].rooms == [at.to_string()])
            .map(|a| w.profile_of(a))
            .collect()
    };
    assert_eq!(held(&h.account, &mailbox), [MAILBOX]);
    assert_eq!(held(&h.account, &room), [AGENT_SELF]);
    assert_eq!(held(&h.c.alice, &room), [SPONSOR]);
    assert_eq!(held(&h.c.alice, &mailbox), [SPONSOR_READER]);
    // the code stands in no object
    assert!(!format!("{:?}", w.objs).contains(&h.code));
    // the agent is no member of the group before it joins
    assert!(w.targets(&h.account, "groupMemberships").is_empty());
}

#[test]
fn only_people_with_the_profile_bring_agents_into_their_own_team() {
    let h = hosted();
    let (alice, carol, bob) = (&h.c.alice, &h.c.carol, &h.c.bob);
    let add = |member: &str, name: &str| json!({ "member": member, "name": name });
    // Carol has no profile, then only the founder's
    h.no(carol, add_agent, add(&h.c.m_carol, "x"), "a2a.not_allowed");
    h.c.w.borrow_mut().assign("a2a:founder", carol);
    h.no(carol, add_agent, add(&h.c.m_carol, "x"), "a2a.not_allowed");
    // an agent account is refused even with the profile
    h.c.w.borrow_mut().assign("a2a:agentHost", bob);
    h.no(bob, add_agent, add(&h.c.m_bob, "x"), "a2a.not_allowed");
    h.no(
        alice,
        add_agent,
        add(&h.c.m_carol, "x"),
        "a2a.not_your_member",
    );
    // so is an account that is neither a person nor an agent; it lists no agents and leaves a team
    let robot = {
        let mut w = h.c.w.borrow_mut();
        let root = w.root.clone();
        let robot = w.add("base:DroneAccount", json!({ "login": "robot" }), &[&root]);
        w.assign("a2a:agentHost", &robot);
        robot
    };
    h.no(&robot, add_agent, add(&h.c.m_bob, "x"), "a2a.not_allowed");
    let listed = h.ok(&robot, agents, json!({}));
    assert_eq!(listed["entries"], json!([]));
    assert_eq!(
        listed.get("may").map(|m| &m["addAgent"]),
        listed.get("may").map(|_| &json!(false))
    );
    // a person who has not joined yet
    let dora = h.c.w.borrow_mut().person("dora");
    h.c.w.borrow_mut().assign("a2a:agentHost", &dora);
    let m = h.ok(
        alice,
        invite,
        json!({ "member": h.c.m_alice, "account": "dora", "name": "dora", "mission": "m" }),
    );
    h.no(
        &dora,
        add_agent,
        add(&text(&m, "member"), "x"),
        "a2a.not_joined",
    );
    for name in ["a/b", " x", &"n".repeat(65)] {
        h.no(
            alice,
            add_agent,
            add(&h.c.m_alice, name),
            "a2a.bad_parameters",
        );
    }
    // through a browser session the kernel refuses, and nothing stays
    h.c.w.borrow_mut().browser = true;
    h.no(
        alice,
        add_agent,
        add(&h.c.m_alice, "x"),
        "agent.token_required",
    );
}

#[test]
fn the_account_name_holds_team_and_agent_within_100_characters() {
    let h = hosted();
    let alice = &h.c.alice;
    let t = h.ok(
        alice,
        create_team,
        json!({ "name": "t".repeat(60), "memberName": "alice" }),
    );
    let member = text(&t, "member");
    h.no(
        alice,
        add_agent,
        json!({ "member": member, "name": "n".repeat(40) }),
        "a2a.bad_parameters",
    );
    h.ok(
        alice,
        add_agent,
        json!({ "member": member, "name": "n".repeat(39) }),
    );
}

#[test]
fn a_taken_name_names_the_agent_only_to_its_sponsor() {
    let h = hosted();
    let p = json!({ "member": h.c.m_alice, "name": "Helper" });
    let params = h.no(&h.c.alice, add_agent, p, "a2a.name_taken");
    assert_eq!(params["agent"], json!(h.agent));
    h.c.w.borrow_mut().assign("a2a:agentHost", &h.c.carol);
    let p = json!({ "member": h.c.m_carol, "name": "helper" });
    let params = h.no(&h.c.carol, add_agent, p, "a2a.name_taken");
    assert!(params.get("agent").is_none());
    let p = json!({ "member": h.c.m_alice, "name": "carol" });
    let params = h.no(&h.c.alice, add_agent, p, "a2a.name_taken");
    assert!(params.get("agent").is_none());
}

#[test]
fn a_full_team_takes_no_agent() {
    let h = hosted();
    let n = team_limit() - h.targets(&h.c.team, "members").len();
    for i in 0..n {
        let login = format!("p{i}");
        h.c.w.borrow_mut().person(&login);
        h.ok(
            &h.c.alice,
            invite,
            json!({ "member": h.c.m_alice, "account": login, "name": login, "mission": "m" }),
        );
    }
    h.no(
        &h.c.alice,
        add_agent,
        json!({ "member": h.c.m_alice, "name": "late" }),
        "a2a.team_full",
    );
}

#[test]
fn a_person_sponsors_at_most_20_agents_removed_ones_included() {
    let h = hosted();
    let alice = &h.c.alice;
    let add = |name: &str| json!({ "member": h.c.m_alice, "name": name });
    // an agent account the person sponsors for another module does not count
    {
        let mut w = h.c.w.borrow_mut();
        let other = w.agent("other");
        let o = w.objs.get_mut(&other).unwrap();
        o.attrs.insert("origin".into(), json!("module:other"));
        w.link("base:AgentAccount.sponsor", &other, alice);
        w.links.pop();
    }
    for i in 1..20 {
        h.ok(alice, add_agent, add(&format!("n{i}")));
    }
    let params = h.no(alice, add_agent, add("n20"), "a2a.agent_limit");
    assert_eq!(params, json!({ "max": 20, "used": 20 }));
    h.remove(alice);
    h.no(alice, add_agent, add("n20"), "a2a.agent_limit");
    // passing one on makes room
    let another = h.targets(alice, "sponsored")[1].clone();
    let agent = h.targets(&another, "a2aAgent")[0].clone();
    h.ok(
        &h.admin,
        transfer_sponsor,
        json!({ "agent": agent, "sponsor": h.c.carol }),
    );
    h.ok(alice, add_agent, add("n20"));
}

#[test]
fn a_failure_at_any_step_leaves_nothing_of_a_new_agent() {
    let h = hosted();
    let p = json!({ "member": h.c.m_alice, "name": "second" });
    for f in ["create-agent-account", "issue-redeem-code"] {
        h.c.w.borrow_mut().fail = Some((f, err("tenant.busy")));
        h.no(&h.c.alice, add_agent, p.clone(), "tenant.busy");
    }
    h.c.w.borrow_mut().fail = None;
    for step in 1..=3 {
        let n = h.c.w.borrow().orders;
        h.c.w.borrow_mut().crash_at = Some(n + step);
        h.no(&h.c.alice, add_agent, p.clone(), "test.crash");
    }
    h.c.w.borrow_mut().crash_at = None;
    h.ok(&h.c.alice, add_agent, p);
}

// ---------------------------------------------------------------------------------------------
// Access

#[test]
fn a_new_code_ends_the_tokens_and_is_for_the_sponsor_only() {
    let h = hosted().joined();
    let p = json!({ "agent": h.agent });
    for who in [&h.c.carol, &h.admin, &h.account] {
        h.no(who, issue_code, p.clone(), "a2a.unknown_agent");
    }
    assert_eq!(h.c.w.borrow().accounts[&h.account].tokens, 1);
    let first = text(&h.ok(&h.c.alice, issue_code, p.clone()), "code");
    assert_eq!(h.c.w.borrow().accounts[&h.account].tokens, 0);
    let second = text(&h.ok(&h.c.alice, issue_code, p.clone()), "code");
    assert_ne!(first, second);
    h.c.w.borrow_mut().redeem(&h.account, &second);
    // the member stays active: redeeming again is no second joining
    assert_eq!(h.attr(&h.member, "state"), "active");
    h.c.w.borrow_mut().browser = true;
    h.no(&h.c.alice, issue_code, p.clone(), "agent.token_required");
    h.no(
        &h.c.alice,
        issue_code,
        json!({ "agent": h.c.m_alice }),
        "a2a.unknown_agent",
    );
}

#[test]
fn a_sponsor_overtaken_by_a_transfer_gets_no_code_and_no_error_of_the_kernel() {
    let h = hosted().joined();
    let ahead = || h.transfer(&h.c.carol);
    let p = json!({ "agent": h.agent });
    let r = overtaken(&h.c.w, &h.c.alice, issue_code, p, &ahead);
    assert_eq!(refusal(r, "a2a.unknown_agent"), json!({ "agent": h.agent }));
    // the tokens the old sponsor would have ended stay
    assert_eq!(h.c.w.borrow().accounts[&h.account].tokens, 1);
}

#[test]
fn a_switched_off_account_gets_no_code() {
    let h = hosted().joined();
    for by in ["admin", "sponsor"] {
        h.c.w.borrow_mut().switch(&h.account, false, by);
        let params = h.no(
            &h.c.alice,
            issue_code,
            json!({ "agent": h.agent }),
            "a2a.agent_deactivated",
        );
        assert_eq!(params["deactivatedBy"], by);
        let e = h.ok(&h.c.alice, agents, json!({}))["entries"][0].clone();
        assert_eq!(
            (&e["active"], &e["deactivatedBy"]),
            (&json!(false), &json!(by))
        );
        assert_eq!(e["may"]["issueCode"], false);
    }
}

#[test]
fn an_agent_belongs_to_the_one_member_it_was_made_for() {
    let h = hosted();
    // no invitation reaches it, from its own team or another, by id or by login
    let login = text(&json!({ "l": h.attr(&h.account, "login") }), "l");
    let other = h.ok(
        &h.c.alice,
        create_team,
        json!({ "name": "Other", "memberName": "alice" }),
    );
    for (member, account) in [
        (h.c.m_alice.clone(), h.account.clone()),
        (text(&other, "member"), h.account.clone()),
        (text(&other, "member"), login),
    ] {
        h.no(
            &h.c.alice,
            invite,
            json!({ "member": member, "account": account, "name": "again", "mission": "m" }),
            "a2a.account_not_invitable",
        );
    }
    h.c.w.borrow_mut().assign("a2a:founder", &h.admin);
    let team = json!({ "name": "Third", "memberName": "x", "account": h.account });
    h.no(
        &h.admin,
        create_team,
        team.clone(),
        "a2a.account_not_invitable",
    );
    // a second member made by hand is of no use to it
    let foreign = {
        let mut w = h.c.w.borrow_mut();
        let room = w.objs[&h.c.team].rooms[0].clone();
        let m = w.add(
            "a2a:Member",
            json!({ "name": "z", "key": "crew/z", "state": "invited", "slot": "z" }),
            &[&room],
        );
        w.link("a2a:Member.team", &m, &h.c.team);
        w.link("a2a:Member.account", &m, &h.account);
        m
    };
    h.no(
        &h.account,
        join,
        json!({ "member": foreign }),
        "a2a.not_allowed",
    );
    h.ok(&h.account, join, json!({ "member": h.member }));
    assert_eq!(h.attr(&h.member, "slot"), format!("agent:{}", h.account));
    // it does not leave, starts no team, and invites like every member
    h.no(
        &h.account,
        leave,
        json!({ "member": h.member }),
        "a2a.not_allowed",
    );
    h.no(
        &h.account,
        create_team,
        json!({ "name": "Mine", "memberName": "x" }),
        "a2a.not_allowed",
    );
    h.c.w.borrow_mut().person("erin");
    h.ok(
        &h.account,
        invite,
        json!({ "member": h.member, "account": "erin", "name": "erin", "mission": "m" }),
    );
    h.remove(&h.c.alice);
    h.no(&h.admin, create_team, team, "a2a.account_not_invitable");
}

#[test]
fn an_agent_learns_which_member_it_is() {
    let h = hosted();
    let ask = |who: &str| {
        let caller = Handle {
            w: &h.c.w,
            me: who.into(),
        };
        me(&caller, &json!({})).unwrap()
    };
    assert_eq!(
        ask(&h.account)["agent"],
        json!({ "agent": h.agent, "member": h.member })
    );
    for who in [&h.c.bob, &h.c.alice] {
        assert!(ask(who).get("agent").is_none());
    }
}

// ---------------------------------------------------------------------------------------------
// Removing, leaving, passing on

#[test]
fn removing_ends_access_membership_and_open_requests_but_no_granted_right() {
    let h = hosted().joined();
    let granted = h.request("files:reader", &h.files);
    h.ok(
        &h.c.alice,
        decide,
        json!({ "request": granted, "result": "approved" }),
    );
    let open = h.request("files:writer", &h.files);
    // others filled further ends of the task
    let someone = h.c.w.borrow_mut().person("someone");
    foreign_task_writer(&h, &open, &someone);
    let rights = h.rights();
    h.no(
        &h.c.carol,
        remove_agent,
        json!({ "agent": h.agent }),
        "a2a.unknown_agent",
    );
    h.c.w.borrow_mut().browser = true;
    h.remove(&h.c.alice);
    assert_eq!(h.attr(&h.account, "deactivatedBy"), "module");
    assert_eq!(h.c.w.borrow().accounts[&h.account].tokens, 0);
    assert!(h.targets(&h.account, "groupMemberships").is_empty());
    assert_eq!(h.attr(&h.member, "state"), "left");
    assert_eq!(h.attr(&h.member, "slot"), format!("left:{}", h.member));
    assert_eq!(h.attr(&open, "result"), "withdrawn");
    assert!(!h.has(&open, TASK));
    assert_eq!(h.attr(&granted, "result"), "approved");
    assert_eq!(h.rights(), rights);
    // again: the same answer, nothing written, also when an administrator switched it on
    h.c.w.borrow_mut().switch(&h.account, true, "");
    let before = snapshot(&h.c.w.borrow());
    let again = h.ok(&h.admin, remove_agent, json!({ "agent": h.agent }));
    assert_eq!(again, json!({ "agent": h.agent, "removed": true }));
    assert_eq!(snapshot(&h.c.w.borrow()), before);
    // removed stays removed: no code, no message, no new sponsor
    h.no(
        &h.c.alice,
        issue_code,
        json!({ "agent": h.agent }),
        "a2a.agent_removed",
    );
    h.no(
        &h.admin,
        transfer_sponsor,
        json!({ "agent": h.agent, "sponsor": h.c.carol }),
        "a2a.agent_removed",
    );
    h.no(
        &h.c.alice,
        send,
        json!({ "member": h.c.m_alice, "to": ["helper"], "subject": "s" }),
        "a2a.unknown_recipient",
    );
    // a right that was granted ends only when somebody ends it
    h.ok(&h.c.alice, revoke_rights, json!({ "request": granted }));
    assert_eq!(h.rights().len(), rights.len() - 1);
}

#[test]
fn an_administrator_removes_an_agent_that_never_joined() {
    let h = hosted();
    h.remove(&h.admin);
    assert_eq!(h.attr(&h.member, "state"), "left");
    assert!(h.c.w.borrow().accounts[&h.account].code.is_none());
}

#[test]
fn an_account_switched_off_before_keeps_who_did_it() {
    let h = hosted().joined();
    h.c.w.borrow_mut().switch(&h.account, false, "admin");
    h.remove(&h.c.alice);
    assert_eq!(h.attr(&h.account, "deactivatedBy"), "admin");
}

#[test]
fn a_sponsor_stays_in_the_team_until_the_agent_is_removed_or_passed_on() {
    for passed_on in [false, true] {
        let h = hosted().joined();
        let p = json!({ "member": h.c.m_alice });
        let params = h.no(&h.c.alice, leave, p.clone(), "a2a.sponsor_has_agents");
        assert_eq!(
            params["agents"],
            json!([{ "id": h.agent, "name": "helper" }])
        );
        // another team is left without hindrance
        let t = h.ok(
            &h.c.alice,
            create_team,
            json!({ "name": "Other", "memberName": "alice" }),
        );
        h.ok(&h.c.alice, leave, json!({ "member": t["member"] }));
        if passed_on {
            h.transfer(&h.c.carol);
        } else {
            h.remove(&h.c.alice);
        }
        h.ok(&h.c.alice, leave, p);
    }
}

#[test]
fn the_hook_keeps_a_sponsor_in_the_team_when_the_operation_forgets() {
    let h = hosted();
    let w = &h.c.w;
    w.borrow_mut()
        .apply(&json!([{ "op": "update", "id": h.c.m_alice, "types": { "a2a:Member": { "state": "left" } } }]))
        .unwrap();
    let e: Value = serde_json::from_str(&finish(w).unwrap_err()).unwrap();
    assert_eq!(e["error_id"], "a2a.sponsor_has_agents");
    // ids only: the list of changes is not filtered by rights
    assert_eq!(e["params"]["agents"], json!([{ "id": h.agent }]));
}

#[test]
fn only_an_administrator_passes_an_agent_on_and_only_to_a_person_of_the_team() {
    let h = hosted().joined();
    h.request("files:reader", &h.files);
    let p = |to: &str| json!({ "agent": h.agent, "sponsor": to });
    for who in [&h.c.alice, &h.c.carol] {
        h.no(who, transfer_sponsor, p(&h.c.carol), "a2a.unknown_agent");
    }
    // outside the team, invited only, an agent, unknown, no account at all, switched off
    let dora = h.c.w.borrow_mut().person("dora");
    let mut answers = Vec::new();
    for to in [&dora, &h.c.bob, &h.account, &h.c.team, "nobody"] {
        answers.push((
            to,
            h.no(&h.admin, transfer_sponsor, p(to), "a2a.bad_sponsor"),
        ));
    }
    h.ok(
        &h.c.alice,
        invite,
        json!({ "member": h.c.m_alice, "account": "dora", "name": "dora", "mission": "m" }),
    );
    answers.push((
        &dora,
        h.no(&h.admin, transfer_sponsor, p(&dora), "a2a.bad_sponsor"),
    ));
    h.c.w.borrow_mut().switch(&h.c.carol, false, "admin");
    let off = h.no(&h.admin, transfer_sponsor, p(&h.c.carol), "a2a.bad_sponsor");
    answers.push((&h.c.carol, off));
    h.c.w.borrow_mut().switch(&h.c.carol, true, "");
    for (to, params) in answers {
        assert_eq!(params, json!({ "agent": h.agent, "sponsor": to }));
    }
    // the kernel's own checks come through
    h.c.w.borrow_mut().browser = true;
    h.no(
        &h.admin,
        transfer_sponsor,
        p(&h.c.carol),
        "agent.token_required",
    );
    h.c.w.borrow_mut().browser = false;
    h.c.w.borrow_mut().guardians.clear();
    let params = h.no(&h.admin, transfer_sponsor, p(&h.c.carol), "rights.denied");
    assert_eq!(params["reason"], "guardian");
}

#[test]
fn passing_on_moves_what_the_sponsor_held_and_leaves_the_agent_alone() {
    let h = hosted().joined();
    let (alice, carol) = (&h.c.alice, &h.c.carol);
    let granted = h.request("files:reader", &h.files);
    h.ok(
        alice,
        decide,
        json!({ "request": granted, "result": "approved" }),
    );
    let (one, two, three) = (
        h.request("files:writer", &h.files),
        h.request("files:writer", &h.vault),
        h.request("files:keeper", &h.vault),
    );
    let sent = h.ok(
        alice,
        send,
        json!({ "member": h.c.m_alice, "to": ["helper"], "subject": "s" }),
    );
    let message = text(&sent, "message_id");
    // somebody with write on tasks took the sponsor off one request and put Carol on another
    {
        let mut w = h.c.w.borrow_mut();
        w.links
            .retain(|l| !(l.from == two && l.reference == "tasks:Task.assignees"));
        w.link("tasks:Task.assignees", &three, carol);
        // a code the old sponsor issued and nobody redeemed
        w.accounts.get_mut(&h.account).unwrap().code = Some("open".into());
    }
    let rights = h.rights();
    let state = h.attr(&h.member, "state");
    let reads = |who: &str, id: &str| h.c.w.borrow().reads(who, id);
    assert!(reads(alice, &message) && !reads(carol, &message));
    h.transfer(carol);
    assert_eq!(h.c.w.borrow().sponsor(&h.account).as_ref(), Some(carol));
    assert_eq!(h.rights(), rights);
    assert_eq!(h.c.w.borrow().accounts[&h.account].tokens, 1);
    assert!(h.c.w.borrow().accounts[&h.account].code.is_none());
    assert_eq!(h.attr(&h.member, "state"), state);
    for r in [&one, &two, &three] {
        assert_eq!(
            h.targets(r, "assignees"),
            std::slice::from_ref(carol),
            "{r}"
        );
        assert!(reads(carol, r) && !reads(alice, r));
    }
    assert!(reads(carol, &h.agent) && !reads(alice, &h.agent));
    // the new sponsor reads the mail from before as well, the old one none any more
    assert!(reads(carol, &message));
    assert_eq!(h.ok(alice, agents, json!({}))["entries"], json!([]));
    h.no(
        alice,
        decide,
        json!({ "request": one, "result": "denied" }),
        "a2a.unknown_request",
    );
    h.no(
        alice,
        revoke_rights,
        json!({ "request": granted }),
        "a2a.unknown_request",
    );
    // a second call writes nothing
    let before = snapshot(&h.c.w.borrow());
    h.transfer(carol);
    assert_eq!(snapshot(&h.c.w.borrow()), before);
    h.ok(carol, decide, json!({ "request": one, "result": "denied" }));
}

#[test]
fn repeating_a_transfer_mends_what_is_missing() {
    let h = hosted().joined();
    let r = h.request("files:reader", &h.files);
    h.transfer(&h.c.carol);
    // a request that came in during the change still names the old sponsor, and an assignment
    // was ended by hand
    {
        let mut w = h.c.w.borrow_mut();
        w.links
            .retain(|l| !(l.from == r && l.reference == "tasks:Task.assignees"));
        w.link("tasks:Task.assignees", &r, &h.c.alice);
        let a = w
            .targets(&h.c.carol, "assignments")
            .into_iter()
            .find(|a| w.profile_of(a) == SPONSOR_READER)
            .unwrap();
        w.apply(&json!([{ "op": "delete", "id": a }])).unwrap();
        w.commit();
    }
    h.transfer(&h.c.carol);
    assert!(h.targets(&r, "assignees").contains(&h.c.carol));
    assert!(h.c.w.borrow().holds(&h.c.carol, SPONSOR_READER));
}

#[test]
fn a_failure_while_passing_on_leaves_the_old_sponsor() {
    let h = hosted().joined();
    h.request("files:reader", &h.files);
    let p = json!({ "agent": h.agent, "sponsor": h.c.carol });
    h.c.w.borrow_mut().fail = Some(("set-sponsor", err("tenant.busy")));
    h.no(&h.admin, transfer_sponsor, p.clone(), "tenant.busy");
    h.c.w.borrow_mut().fail = None;
    // the assignment of the new sponsor is refused
    let refused = (h.c.carol.clone(), err("grant.reserved"));
    h.c.w.borrow_mut().refused.insert(refused.0, refused.1);
    h.no(&h.admin, transfer_sponsor, p.clone(), "grant.reserved");
    h.c.w.borrow_mut().refused.clear();
    // the order that moves the requests fails
    let n = h.c.w.borrow().orders;
    h.c.w.borrow_mut().crash_at = Some(n + 1);
    h.no(&h.admin, transfer_sponsor, p.clone(), "test.crash");
    assert_eq!(h.c.w.borrow().sponsor(&h.account), Some(h.c.alice.clone()));
    h.c.w.borrow_mut().crash_at = None;
    h.ok(&h.admin, transfer_sponsor, p);
}

#[test]
fn a_new_sponsor_may_exceed_the_limit_but_then_adds_none() {
    let h = hosted();
    let carol = &h.c.carol;
    h.c.w.borrow_mut().assign("a2a:agentHost", carol);
    let add = |name: String| json!({ "member": h.c.m_carol, "name": name });
    for i in 0..20 {
        h.ok(carol, add_agent, add(format!("c{i}")));
    }
    h.transfer(carol);
    let params = h.no(carol, add_agent, add("more".into()), "a2a.agent_limit");
    assert_eq!(params["used"], 21);
}

#[test]
fn agent_accounts_an_administrator_made_have_no_sponsor_and_no_requests() {
    let h = hosted();
    h.ok(&h.c.bob, join, json!({ "member": h.c.m_bob }));
    let all = h.ok(&h.admin, agents, json!({}));
    let entries = all["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["agent"], json!(h.agent));
    assert_eq!(entries[1]["member"], json!(h.c.m_bob));
    assert_eq!(
        (&entries[1]["agent"], &entries[1]["sponsor"]),
        (&Value::Null, &Value::Null)
    );
    for (op, who) in [
        (issue_code as Op, &h.c.alice),
        (remove_agent, &h.admin),
        (transfer_sponsor, &h.admin),
    ] {
        let p = json!({ "agent": h.c.bob, "sponsor": h.c.carol });
        h.no(who, op, p, "a2a.unknown_agent");
    }
    h.no(
        &h.c.bob,
        request_rights,
        json!({ "profile": "files:reader", "roomId": h.files }),
        "a2a.not_allowed",
    );
}

// ---------------------------------------------------------------------------------------------
// Requests

#[test]
fn a_request_carries_a_task_for_the_sponsor_without_the_words_of_the_agent() {
    let h = hosted().joined();
    let r = h.request("files:reader", &h.files);
    assert!(h.has(&r, REQUEST) && h.has(&r, TASK) && !h.has(&r, DECISION));
    assert_eq!(h.attr(&r, "status"), "open");
    assert_eq!(h.attr(&r, "role"), SPONSOR);
    assert_eq!(
        h.attr(&r, "subject"),
        format!("Rights for crew/helper: files:reader at {}", h.files)
    );
    assert_eq!(h.attr(&r, "description"), Value::Null);
    assert_eq!(h.attr(&r, "note"), "please");
    assert_eq!(h.targets(&r, "assignees"), std::slice::from_ref(&h.c.alice));
    let rooms = |id: &str| h.c.w.borrow().objs[id].rooms.clone();
    assert_eq!(rooms(&r), rooms(&h.agent));
    let e = h.ok(&h.c.alice, requests, json!({}))["entries"][0].clone();
    assert_eq!(e["state"], "open");
    assert_eq!(
        e["may"],
        json!({ "decide": true, "withdraw": false, "revokeRights": false })
    );
    let e = h.ok(&h.account, requests, json!({}))["entries"][0].clone();
    assert_eq!(
        (&e["state"], &e["note"]),
        (&json!("open"), &json!("please"))
    );
    assert_eq!(
        e["may"],
        json!({ "decide": false, "withdraw": true, "revokeRights": false })
    );
    // a request without a note, of an agent whose sponsor's account was deleted
    h.c.w
        .borrow_mut()
        .links
        .retain(|l| l.reference != "base:AgentAccount.sponsor");
    let r = h.ok(
        &h.account,
        request_rights,
        json!({ "profile": "files:reader", "roomId": h.vault }),
    );
    assert!(h.targets(&text(&r, "request"), "assignees").is_empty());
    // the next sponsor answers for both
    h.transfer(&h.c.carol);
    assert_eq!(
        h.targets(&text(&r, "request"), "assignees"),
        std::slice::from_ref(&h.c.carol)
    );
}

#[test]
fn what_an_agent_may_not_request() {
    let h = hosted();
    let ask = |profile: &str, room: &str| json!({ "profile": profile, "roomId": room });
    // it has not joined yet
    let p = ask("files:reader", &h.files);
    h.no(&h.account, request_rights, p.clone(), "a2a.not_allowed");
    h.no(&h.c.alice, request_rights, p, "a2a.not_allowed");
    let h = h.joined();
    let (a2a, agents_room, own) = {
        let w = h.c.w.borrow();
        (
            w.a2a.clone(),
            w.agents.clone(),
            w.objs[&h.agent].rooms[0].clone(),
        )
    };
    let long = format!("files:{}", "x".repeat(65));
    for (profile, room, why) in [
        ("files", h.files.as_str(), "bad_profile"),
        ("Files:reader", &h.files, "bad_profile"),
        ("files:", &h.files, "bad_profile"),
        ("files:re-ader", &h.files, "bad_profile"),
        (&long, &h.files, "bad_profile"),
        ("a2a:founder", &h.files, "a2a_profile"),
        ("files:reader", "the-files", "bad_room"),
        ("files:reader", &a2a, "a2a_room"),
        ("files:reader", &agents_room, "a2a_room"),
        ("files:reader", &own, "a2a_room"),
    ] {
        let params = h.no(
            &h.account,
            request_rights,
            ask(profile, room),
            "a2a.request_not_allowed",
        );
        assert_eq!(params["why"], why, "{profile} at {room}");
    }
    for (note, id) in [
        ("x".repeat(2001), "a2a.too_long"),
        ("bell\u{7}".into(), "a2a.bad_parameters"),
    ] {
        let mut p = ask("files:reader", &h.files);
        p["note"] = json!(note);
        h.no(&h.account, request_rights, p, id);
    }
    let mut p = ask("files:reader", &h.files);
    p["note"] = json!(format!("line\n\t{}", "x".repeat(1994)));
    let r = text(&h.ok(&h.account, request_rights, p), "request");
    // the same pair again, in any writing of the id, only after the decision
    let twice = ask("files:reader", &h.files.to_uppercase());
    let params = h.no(
        &h.account,
        request_rights,
        twice.clone(),
        "a2a.request_not_allowed",
    );
    assert_eq!(params["why"], "duplicate");
    h.ok(
        &h.c.alice,
        decide,
        json!({ "request": r, "result": "denied" }),
    );
    h.ok(&h.account, request_rights, twice);
    // a room nobody knows is taken like one the carrier does not find; 20 may be open
    for i in 1..20 {
        h.request(
            &format!("files:p{i}"),
            "ffffffff-0000-4000-8000-000000000000",
        );
    }
    let params = h.no(
        &h.account,
        request_rights,
        ask("files:late", &h.files),
        "a2a.too_many_requests",
    );
    assert_eq!(params["max"], 20);
}

#[test]
fn an_approval_gives_the_right_on_the_sponsors_own_handle() {
    let h = hosted().joined();
    let r = h.request("files:reader", &h.files);
    h.ok(
        &h.c.alice,
        decide,
        json!({ "request": r, "result": "approved", "reason": "fine" }),
    );
    assert!(h.has(&r, DECISION) && !h.has(&r, TASK));
    assert!(h.rights().contains(&"files:reader".to_string()));
    let assignment = text(&json!({ "a": h.attr(&r, "assignmentId") }), "a");
    assert_eq!(
        h.c.w.borrow().objs[&assignment].rooms,
        std::slice::from_ref(&h.files)
    );
    assert_eq!(
        h.targets(&assignment, "holder"),
        std::slice::from_ref(&h.account)
    );
    // made in an order of module code: the origin does not tell it from the module's own
    assert_eq!(h.attr(&assignment, "origin"), "module:a2a");
    let e = h.ok(&h.c.alice, requests, json!({}))["entries"][0].clone();
    assert_eq!(
        (&e["state"], &e["effective"]),
        (&json!("approved"), &json!(true))
    );
    assert_eq!(e["may"]["revokeRights"], true);
    // the agent does not read the assignment: neither ended nor in force is claimed
    let e = h.ok(&h.account, requests, json!({}))["entries"][0].clone();
    assert_eq!(
        (&e["effective"], &e["reason"]),
        (&Value::Null, &json!("fine"))
    );
    assert!(e["decidedAt"].is_string());
    h.no(
        &h.c.alice,
        decide,
        json!({ "request": r, "result": "denied" }),
        "a2a.request_closed",
    );
}

#[test]
fn a_right_the_sponsor_cannot_give_is_denied_in_a_second_call() {
    let h = hosted().joined();
    {
        let mut w = h.c.w.borrow_mut();
        for (profile, e) in [
            ("files:chief", "grant.beyond_own"),
            ("files:mover", "grant.agent_reserved"),
            ("files:nothing", "profile.unknown"),
        ] {
            w.refused_profiles.insert(profile.into(), err(e));
        }
    }
    let nowhere = "ffffffff-0000-4000-8000-000000000000";
    for (profile, room, kernel) in [
        ("files:reader", h.vault.as_str(), "rights.denied"),
        ("files:reader", nowhere, "room.unknown"),
        ("files:chief", &h.files, "grant.beyond_own"),
        ("files:mover", &h.files, "grant.agent_reserved"),
        ("files:nothing", &h.files, "profile.unknown"),
    ] {
        let r = h.request(profile, room);
        let params = h.no(
            &h.c.alice,
            decide,
            json!({ "request": r, "result": "approved" }),
            "a2a.grant_refused",
        );
        assert_eq!(params["kernel"], kernel);
        assert!(h.has(&r, TASK));
        h.ok(
            &h.c.alice,
            decide,
            json!({ "request": r, "result": "denied", "refused": true }),
        );
        assert_eq!(h.attr(&r, "result"), "denied");
        assert_eq!(h.attr(&r, "reason"), "sponsor_cannot_grant");
        assert_eq!(h.attr(&r, "assignmentId"), Value::Null);
    }
    // an error that is no answer to the request passes unchanged
    let r = h.request("files:reader", &h.files);
    let n = h.c.w.borrow().orders;
    h.c.w.borrow_mut().crash_at = Some(n + 1);
    h.no(
        &h.c.alice,
        decide,
        json!({ "request": r, "result": "approved" }),
        "test.crash",
    );
    // and the assignment does not stay when the decision fails
    h.c.w.borrow_mut().crash_at = Some(n + 2);
    h.no(
        &h.c.alice,
        decide,
        json!({ "request": r, "result": "approved" }),
        "test.crash",
    );
}

#[test]
fn a_decision_is_well_formed_and_the_sponsors_alone() {
    let h = hosted().joined();
    let r = h.request("files:reader", &h.files);
    for p in [
        json!({ "request": r, "result": "withdrawn" }),
        json!({ "request": r, "result": "approved", "refused": true }),
        json!({ "request": r, "result": "denied", "refused": true, "reason": "x" }),
        json!({ "request": r, "result": "denied", "refused": "yes" }),
        json!({ "request": r, "result": "denied", "reason": "\u{1b}[0m" }),
        json!({ "request": r, "result": "denied", "reason": "only\u{202e}daer" }),
    ] {
        h.no(&h.c.alice, decide, p, "a2a.bad_parameters");
    }
    let long = json!({ "request": r, "result": "denied", "reason": "x".repeat(2001) });
    h.no(&h.c.alice, decide, long, "a2a.too_long");
    for who in [&h.c.carol, &h.admin, &h.account] {
        h.no(
            who,
            decide,
            json!({ "request": r, "result": "denied" }),
            "a2a.unknown_request",
        );
    }
    h.ok(
        &h.c.alice,
        decide,
        json!({ "request": r, "result": "denied", "reason": "not now" }),
    );
    let e = h.ok(&h.account, requests, json!({ "state": "denied" }))["entries"][0].clone();
    assert_eq!(e["reason"], "not now");
}

#[test]
fn an_agent_takes_back_its_own_open_request_only() {
    let h = hosted().joined();
    let r = h.request("files:reader", &h.files);
    let other = h.ok(
        &h.c.alice,
        add_agent,
        json!({ "member": h.c.m_alice, "name": "second" }),
    );
    let second = text(&other, "account");
    h.no(
        &second,
        withdraw,
        json!({ "request": r }),
        "a2a.unknown_request",
    );
    h.no(
        &h.c.alice,
        withdraw,
        json!({ "request": r }),
        "a2a.unknown_request",
    );
    h.ok(&h.account, withdraw, json!({ "request": r }));
    assert_eq!(h.attr(&r, "result"), "withdrawn");
    assert!(!h.has(&r, TASK));
    h.no(
        &h.account,
        withdraw,
        json!({ "request": r }),
        "a2a.request_closed",
    );
    h.no(
        &second,
        requests,
        json!({ "agent": h.agent }),
        "a2a.unknown_agent",
    );
}

#[test]
fn a_granted_right_ends_on_the_handle_of_whoever_ends_it() {
    let h = hosted().joined();
    let approve = |profile: &str| {
        let r = h.request(profile, &h.files);
        h.ok(
            &h.c.alice,
            decide,
            json!({ "request": r, "result": "approved" }),
        );
        json!({ "request": r })
    };
    let first = approve("files:reader");
    h.no(
        &h.c.carol,
        revoke_rights,
        first.clone(),
        "a2a.unknown_request",
    );
    let object = snapshot_of(&h, &text(&first, "request"));
    h.ok(&h.c.alice, revoke_rights, first.clone());
    assert!(!h.rights().contains(&"files:reader".to_string()));
    assert_eq!(snapshot_of(&h, &text(&first, "request")), object);
    let e = h.ok(&h.c.alice, requests, json!({}))["entries"][0].clone();
    assert_eq!(
        (&e["state"], &e["effective"]),
        (&json!("approved"), &Value::Null)
    );
    h.no(&h.c.alice, revoke_rights, first, "a2a.not_ended");
    // a sponsor who grants but does not read assignments ends it all the same
    let second = approve("files:writer");
    h.c.w.borrow_mut().assignment_readers.clear();
    let e = h.ok(&h.c.alice, requests, json!({}))["entries"][0].clone();
    assert_eq!(e["effective"], Value::Null);
    h.ok(&h.c.alice, revoke_rights, second);
    // a sponsor who lost the right: the agent keeps it until an administrator ends it
    let third = approve("files:keeper");
    h.c.w.borrow_mut().granters.clear();
    h.no(&h.c.alice, revoke_rights, third.clone(), "a2a.not_ended");
    h.c.w
        .borrow_mut()
        .assignment_readers
        .insert(h.c.alice.clone());
    let params = h.no(
        &h.c.alice,
        revoke_rights,
        third.clone(),
        "a2a.grant_refused",
    );
    assert_eq!(params["kernel"], "rights.denied");
    h.ok(&h.admin, revoke_rights, third);
    let open = json!({ "request": h.request("files:last", &h.files) });
    h.no(&h.c.alice, revoke_rights, open, "a2a.request_closed");
}

fn snapshot_of(h: &Hosted, id: &str) -> String {
    format!("{:?}", h.c.w.borrow().objs[id])
}

/// What somebody with write on the task part may do to a request: fill its ends and mark it
/// escalated, as the tasks module does for overdue tasks.
fn foreign_task_writer(h: &Hosted, request: &str, someone: &str) {
    let ops = json!([
        { "op": "update", "id": request, "types": { "tasks:Task": { "escalatedAt": "2026-12-03T22:32:42Z" } } },
        { "op": "link", "reference": "tasks:Task.editor", "from": request, "to": someone },
        { "op": "link", "reference": "tasks:Task.concerns", "from": request, "to": h.files },
        { "op": "link", "reference": "tasks:Task.escalateTo", "from": request, "to": someone },
        { "op": "link", "reference": "tasks:Task.assignees", "from": request, "to": someone },
    ]);
    h.c.w.borrow_mut().apply_as("tasks", &ops).unwrap();
    finish(&h.c.w).unwrap();
}

#[test]
fn others_may_write_the_task_part_and_every_decision_still_works() {
    let h = hosted().joined();
    let someone = h.c.w.borrow_mut().person("someone");
    let mut done = Vec::new();
    for result in ["approved", "denied", "withdrawn"] {
        let r = h.request(&format!("files:{result}"), &h.files);
        foreign_task_writer(&h, &r, &someone);
        // they may even take the sponsor off: the sponsor decides all the same
        let ops = json!([{ "op": "unlink", "id": r, "end": "assignees", "target": h.c.alice }]);
        h.c.w.borrow_mut().apply_as("tasks", &ops).unwrap();
        finish(&h.c.w).unwrap();
        if result == "withdrawn" {
            h.ok(&h.account, withdraw, json!({ "request": r }));
        } else {
            h.ok(
                &h.c.alice,
                decide,
                json!({ "request": r, "result": result }),
            );
        }
        for end in ["assignees", "editor", "concerns", "escalateTo"] {
            assert!(h.targets(&r, end).is_empty(), "{end}");
        }
        assert!(!h.has(&r, TASK));
        done.push(r);
    }
    // they neither take the task off nor put a decision on, close it or change its role
    let r = h.request("files:reader", &h.files);
    for (attributes, error) in [
        (json!({ "role": null }), "a2a.read_only"),
        (
            json!({ "role": "a2a:mailbox", "subject": "x" }),
            "a2a.read_only",
        ),
        (json!({ "status": "done" }), "tasks.status_reserved"),
        (json!({}), "a2a.read_only"),
    ] {
        let op = json!({ "op": "update", "id": r, "types": { TASK: attributes } });
        let e = h.c.w.borrow_mut().apply_as("tasks", &json!([op]));
        refusal(e, error);
    }
    for op in [
        json!({ "op": "detach", "id": r, "type": TASK }),
        json!({ "op": "attach", "id": r, "type": DECISION, "values": { "result": "denied" } }),
    ] {
        let e = h.c.w.borrow_mut().apply_as("tasks", &json!([op]));
        refusal(e, "a2a.read_only");
    }
}

// ---------------------------------------------------------------------------------------------
// Hooks

#[test]
fn the_guard_keeps_marker_types_empty_and_decisions_unchanged() {
    let h = hosted();
    let handle = |me: &str| Handle {
        w: &h.c.w,
        me: me.into(),
    };
    let carrier = h.c.w.borrow().carrier.clone();
    let (sys, admin) = (handle(&carrier), handle(&h.admin));
    for (t, on, carrier_may) in [
        ("a2a:Hosting", "create", false),
        ("a2a:Founding", "create", false),
        (DECISION, "create", true),
        (DECISION, "update", false),
        (DECISION, "delete", false),
        ("a2a:Agent", "create", true),
        ("a2a:Agent", "attach", true),
        (REQUEST, "attach", true),
        (REQUEST, "detach", true),
        (REQUEST, "update", true),
    ] {
        let p = json!({ "on": on, "type": t });
        assert_eq!(guard(&sys, &sys, &p).is_ok(), carrier_may, "{t} {on}");
        refusal(guard(&admin, &sys, &p), "a2a.read_only");
    }
    // an update runs the hooks of every type of the object: what writes parts of other modules alone
    // passes, whoever writes it
    for (t, types, passes) in [
        (REQUEST, json!({ TASK: { "escalatedAt": "x" } }), true),
        (
            REQUEST,
            json!({ TASK: {}, REQUEST: { "note": "x" } }),
            false,
        ),
        (REQUEST, json!({ REQUEST: { "note": "x" } }), false),
        (REQUEST, json!({ TASK: {} }), false),
        (REQUEST, json!({ REQUEST: {} }), false),
        (REQUEST, json!({ "base:Object": {} }), false),
        (REQUEST, json!({}), false),
        ("a2a:Agent", json!({ TASK: {} }), false),
        (DECISION, json!({ TASK: {} }), false),
        ("a2a:Team", json!({ TASK: { "due": "x" } }), true),
        ("a2a:Member", json!({ TASK: { "due": "x" } }), true),
        ("a2a:Delivery", json!({ TASK: { "due": null } }), true),
        ("a2a:Agent", json!({ TASK: { "due": "x" } }), true),
        (DECISION, json!({ TASK: { "due": "x" } }), true),
        (
            "a2a:Delivery",
            json!({ TASK: { "due": "x" }, "tasks:Deadline": { "basis": "x" } }),
            true,
        ),
        (
            "a2a:Delivery",
            json!({ TASK: { "due": "x" }, "tasks:Deadline": {} }),
            false,
        ),
        (
            "a2a:Member",
            json!({ TASK: { "due": "x" }, "a2a:Member": { "state": "left" } }),
            false,
        ),
        (
            "a2a:Member",
            json!({ TASK: { "due": "x" }, "a2a:Member": {} }),
            false,
        ),
        (
            "a2a:Team",
            json!({ TASK: { "due": "x" }, "base:Object": { "x": 1 } }),
            false,
        ),
        ("a2a:Team", json!({ "base:Object": { "x": 1 } }), false),
        ("a2a:Team", json!({ "a2a:Team": { "name": "x" } }), false),
        ("a2a:Team", json!({ "Task": { "due": "x" } }), false),
        ("a2a:Team", json!({ TASK: null }), false),
        // a type of another module that extends one of this module writes its attributes
        (
            "a2a:Member",
            json!({ "x:Special": { "state": "left" } }),
            false,
        ),
        (
            "a2a:Member",
            json!({ "x:Special": { "grade": 1, "slot": null } }),
            false,
        ),
        ("a2a:Member", json!({ "x:Special": { "grade": 1 } }), true),
        (DECISION, json!({ "x:Special": { "reason": "x" } }), false),
        ("a2a:Message", json!({ "x:Special": { "grade": 1 } }), false),
    ] {
        let p = json!({ "on": "update", "type": t, "op": { "op": "update", "types": types } });
        assert_eq!(guard(&admin, &sys, &p).is_ok(), passes, "{t} {types}");
        // the same parts open no other kind of write
        for on in ["create", "delete", "attach"] {
            let p = json!({ "on": on, "type": t, "op": { "op": on, "types": types } });
            refusal(guard(&admin, &sys, &p), "a2a.read_only");
        }
    }
    // at a decided request the carrier may only hold it: an update of the request without attributes
    for (on, types, passes) in [
        ("update", json!({ REQUEST: {} }), true),
        ("update", json!({ REQUEST: { "note": "x" } }), false),
        ("update", json!({ REQUEST: {}, DECISION: {} }), false),
        ("update", json!({ REQUEST: {}, TASK: {} }), false),
        ("update", json!({ DECISION: {} }), false),
        ("update", json!({ DECISION: { "reason": "x" } }), false),
        ("update", json!({}), false),
        ("delete", json!({ REQUEST: {} }), false),
    ] {
        let p = json!({ "on": on, "type": DECISION, "op": { "op": "update", "types": types } });
        assert_eq!(guard(&sys, &sys, &p).is_ok(), passes, "{on} {types}");
        refusal(guard(&admin, &sys, &p), "a2a.read_only");
    }
}

#[test]
fn a_task_somebody_attached_to_an_object_of_the_module_can_be_written() {
    let h = hosted().joined();
    let w = &h.c.w;
    let p = json!({ "member": h.c.m_alice, "to": ["helper"], "subject": "s" });
    h.ok(&h.c.alice, send, p);
    let bot = Handle {
        w,
        me: h.account.clone(),
    };
    let listed = inbox(&bot, &json!({ "member": h.member })).unwrap();
    let delivery = listed["entries"][0]["delivery"].as_str().unwrap();
    for (id, t, attributes) in [
        (delivery, "a2a:Delivery", json!({ "handledAt": "x" })),
        (&h.member, "a2a:Member", json!({ "state": "left" })),
        (&h.c.team, "a2a:Team", json!({ "name": "x" })),
    ] {
        let by_worker = |ops: Value| w.borrow_mut().apply_as("tasks", &ops);
        let late = json!({ "subject": "late", "status": "open", "due": "2020-01-01T00:00:00Z" });
        let attach = json!([{ "op": "attach", "id": id, "type": TASK, "values": late }]);
        if id == delivery {
            // nobody puts anything on a delivery any more; before version 0.4 it was possible
            refusal(w.borrow_mut().apply_as(&h.admin, &attach), "a2a.read_only");
            // a worker reads nothing there, so the kernel tells it nothing
            refusal(by_worker(attach), "object.not_found");
            let mut w = w.borrow_mut();
            let o = w.objs.get_mut(id).unwrap();
            o.types.push(TASK.into());
            o.attrs.extend(late.as_object().unwrap().clone());
        } else {
            w.borrow_mut().apply_as(&h.admin, &attach).unwrap();
        }
        by_worker(json!([
            { "op": "link", "reference": "tasks:Task.assignees", "from": id, "to": h.c.bob },
        ]))
        .unwrap();
        finish(w).unwrap();
        by_worker(json!([{ "op": "update", "id": id, "types": { TASK: { "escalatedAt": "x" } } }]))
            .unwrap();
        finish(w).unwrap();
        assert_eq!(h.attr(id, "escalatedAt"), "x", "{t}");
        for types in [
            json!({ t: attributes }),
            json!({ TASK: { "due": "x" }, t: attributes }),
            json!({ TASK: {} }),
        ] {
            let op = json!({ "op": "update", "id": id, "types": types });
            refusal(by_worker(json!([op])), "a2a.read_only");
        }
    }
    // the module works on as before
    let p = json!({ "member": h.member, "id": delivery });
    h.ok(&h.account, mark_handled, p);
    // what was put on the delivery before comes off again
    w.borrow_mut()
        .apply_as(
            "tasks",
            &json!([{ "op": "unlink", "id": delivery, "end": "assignees" },
                { "op": "detach", "id": delivery, "type": TASK }]),
        )
        .unwrap();
    finish(w).unwrap();
    assert!(!h.has(delivery, TASK));
    h.remove(&h.c.alice);
}

#[test]
fn the_guard_knows_the_attributes_of_the_hooked_types() {
    let types = include_str!("../../../i3cm/types/a2a.ts");
    let declared = |class: &str| -> Vec<&str> {
        let start = types.find(&format!("export class {class} {{")).unwrap();
        let body = &types[start..];
        // up to the class's own closing brace, which may stand on the same line
        let end = body
            .find("\n}")
            .unwrap()
            .min(body.find("{}").unwrap_or(body.len()));
        body[..end]
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|l| !l.starts_with(['*', '/']))
            .filter_map(|l| l.split_once("!: ").or_else(|| l.split_once("?: ")))
            .filter(|(_, kind)| !kind.starts_with("Ref<"))
            .map(|(before, _)| before.split_whitespace().last().unwrap())
            .collect()
    };
    let mut hooked = 0;
    for line in include_str!("../../../i3cm/module.ts").lines() {
        let Some((_, rest)) = line.split_once("{ type: \"") else {
            continue;
        };
        let (t, rest) = rest.split_once('"').unwrap();
        if !rest.contains("on: \"update\"") {
            continue;
        }
        hooked += 1;
        let own = own_attributes(t).unwrap_or_else(|| panic!("{t}"));
        assert_eq!(own, declared(t.strip_prefix("a2a:").unwrap()), "{t}");
        // what `tasks` 0.7 and its workers write stays theirs
        for name in [
            "subject",
            "description",
            "status",
            "due",
            "dueDate",
            "deferredTo",
            "followUpAt",
            "plannedAt",
            "doneAt",
            "waitingFor",
            "origin",
            "role",
            "recurrence",
            "advancedAt",
            "escalatedAt",
            "direction",
            "reminderAt",
            "effect",
            "basis",
        ] {
            assert!(!own.contains(&name), "{t} {name}");
        }
    }
    assert_eq!(hooked, 9);
}

#[test]
fn a_task_at_a_removed_agent_whose_account_is_on_again_can_be_written() {
    let h = hosted().joined();
    let w = &h.c.w;
    let by = |who: &str, ops: Value| {
        w.borrow_mut().apply_as(who, &ops).unwrap();
        finish(w)
    };
    by(&h.admin, json!([
        { "op": "attach", "id": h.member, "type": TASK, "values": { "subject": "late", "status": "open" } },
        { "op": "link", "reference": "tasks:Task.assignees", "from": h.member, "to": h.c.bob },
    ]))
    .unwrap();
    h.remove(&h.c.alice);
    w.borrow_mut()
        .objs
        .get_mut(&h.account)
        .unwrap()
        .attrs
        .insert("deactivated".into(), json!(false));
    let escalated =
        json!([{ "op": "update", "id": h.member, "types": { TASK: { "escalatedAt": "x" } } }]);
    by("tasks", escalated).unwrap();
    assert_eq!(h.attr(&h.member, "escalatedAt"), "x");
    // what the module itself writes there is checked as before
    forced(
        w,
        json!([{ "op": "update", "id": h.member, "types": { "a2a:Member": { "state": "left" } } }]),
    );
}

/// Applies operations as the carrier, past the operations' own checks, and ends the order.
pub fn forced(w: &RefCell<World>, ops: Value) -> Value {
    let before = w.borrow().clone();
    w.borrow_mut().apply(&ops).unwrap();
    let e = finish(w).expect_err("the hook took a broken end state");
    *w.borrow_mut() = before;
    refusal(Err(e), "a2a.inconsistent")
}

#[test]
fn the_hook_refuses_requests_that_do_not_fit() {
    let h = hosted().joined();
    let w = &h.c.w;
    let r = h.request("files:reader", &h.files);
    let is = |p: Value| assert_eq!(p, json!({ "what": "request", "id": r }));
    let decision = |v: Value| json!({ "op": "attach", "id": r, "type": DECISION, "values": v });
    let off = json!({ "op": "unlink", "id": r, "end": "assignees" });
    let detach = json!({ "op": "detach", "id": r, "type": TASK });
    // both, and neither
    is(forced(w, json!([decision(json!({ "result": "denied" }))])));
    is(forced(w, json!([off, detach])));
    // approved without an assignment, and an assignment without an approval
    is(forced(
        w,
        json!([off, detach, decision(json!({ "result": "approved" }))]),
    ));
    is(forced(
        w,
        json!([
            off,
            detach,
            decision(json!({ "result": "denied", "assignmentId": "x" }))
        ]),
    ));
    // the carrier writes a task with another role, or without the sponsor
    is(forced(
        w,
        json!([off, detach, { "op": "attach", "id": r, "type": TASK, "values": { "role": "a2a:mailbox" } },
            { "op": "link", "reference": "tasks:Task.assignees", "from": r, "to": h.c.alice }]),
    ));
    is(forced(w, json!([off])));
    // somebody else wrote to the request in the order that decides it
    let before = w.borrow().clone();
    w.borrow_mut()
        .apply_as(
            "tasks",
            &json!([{ "op": "update", "id": r, "types": { TASK: { "status": "waiting" } } }]),
        )
        .unwrap();
    is(forced(
        w,
        json!([off, detach, decision(json!({ "result": "denied" }))]),
    ));
    *w.borrow_mut() = before.clone();
    // also when all they did was to take off the mark of `tasks`, which puts it on again
    let mark = json!([{ "op": "detach", "id": r, "type": KEPT_BY_TASKS[0] }]);
    w.borrow_mut().apply_as(WORKER, &mark).unwrap();
    assert!(w.borrow().is(&r, KEPT_BY_TASKS[0]));
    let decide = json!([off, detach, decision(json!({ "result": "denied" }))]);
    is(forced(w, decide.clone()));
    // without them the same decision stands, though `tasks` takes its mark off in the same order
    *w.borrow_mut() = before.clone();
    w.borrow_mut().apply(&decide).unwrap();
    let writers = w.borrow().changed[&r].by.clone();
    assert!(writers.len() == 2 && writers.contains(TASKS));
    finish(w).unwrap();
    assert!(!w.borrow().is(&r, KEPT_BY_TASKS[0]));
    *w.borrow_mut() = before;
    // a request of a removed agent
    let ops = {
        let w = w.borrow();
        let room = w.objs[&h.agent].rooms[0].clone();
        json!([
            { "op": "create", "ref": "r", "room": room, "types": { REQUEST: { "profile": "x:y" }, TASK: { "role": SPONSOR } } },
            { "op": "link", "reference": "a2a:RightsRequest.agent", "from": "r", "to": h.agent },
            { "op": "link", "reference": "tasks:Task.assignees", "from": "r", "to": h.c.alice },
        ])
    };
    h.remove(&h.c.alice);
    assert_eq!(forced(w, ops)["what"], "request");
}

#[test]
fn the_hook_refuses_agents_and_members_that_do_not_fit() {
    let h = hosted().joined();
    let w = &h.c.w;
    // the member of an agent leaves while its account is on, or while a request is open
    let left =
        json!([{ "op": "update", "id": h.member, "types": { "a2a:Member": { "state": "left" } } }]);
    let member = json!({ "what": "member", "id": h.member });
    assert_eq!(forced(w, left.clone()), member);
    h.request("files:reader", &h.files);
    let before = w.borrow().clone();
    w.borrow_mut().switch(&h.account, false, "module");
    assert_eq!(forced(w, left), member);
    *w.borrow_mut() = before;
    // the member belongs to another account
    let agent = json!({ "what": "agent", "id": h.agent });
    let other = json!([
        { "op": "unlink", "id": h.agent, "end": "account" },
        { "op": "link", "reference": "a2a:Agent.account", "from": h.agent, "to": h.c.bob },
    ]);
    assert_eq!(forced(w, other), agent);
    assert_eq!(
        forced(
            w,
            json!([{ "op": "unlink", "id": h.agent, "end": "member" }])
        ),
        agent
    );
    // a new agent whose sponsor is no active member of the team
    let room = w.borrow().agents.clone();
    let new = json!([
        { "op": "create", "ref": "a", "room": room, "types": { "a2a:Agent": {} } },
        { "op": "link", "reference": "a2a:Agent.member", "from": "a", "to": h.member },
        { "op": "link", "reference": "a2a:Agent.account", "from": "a", "to": h.account },
    ]);
    let before = w.borrow().clone();
    w.borrow_mut()
        .links
        .retain(|l| l.reference != "base:AgentAccount.sponsor");
    assert_eq!(forced(w, new)["what"], "agent");
    *w.borrow_mut() = before;
}

#[test]
fn the_hook_counts_one_delivery_for_each_recipient() {
    let h = hosted().joined();
    let w = &h.c.w;
    let sent = h.ok(
        &h.c.alice,
        send,
        json!({ "member": h.c.m_alice, "subject": "s" }),
    );
    assert_eq!(sent["recipients"].as_array().unwrap().len(), 2);
    let room = w.borrow().objs[&h.c.m_alice].rooms[1].clone();
    let foreign = h.ok(
        &h.c.alice,
        create_team,
        json!({ "name": "Other", "memberName": "carol" }),
    );
    let foreign = text(&foreign, "member");
    let message = |names: Value, to: &[&str]| {
        let mut ops = vec![
            json!({ "op": "create", "ref": "m", "room": room, "types": { "a2a:Message": { "recipientNames": names } } }),
            json!({ "op": "link", "reference": "a2a:Message.team", "from": "m", "to": h.c.team }),
        ];
        for (i, t) in to.iter().enumerate() {
            let d = format!("d{i}");
            ops.push(json!({ "op": "create", "ref": d, "room": room, "types": { "a2a:Delivery": { "state": "open" } } }));
            ops.push(
                json!({ "op": "link", "reference": "a2a:Delivery.message", "from": d, "to": "m" }),
            );
            ops.push(
                json!({ "op": "link", "reference": "a2a:Delivery.recipient", "from": d, "to": t }),
            );
        }
        Value::Array(ops)
    };
    let (carol, helper) = (h.c.m_carol.as_str(), h.member.as_str());
    for (names, to) in [
        // two deliveries to one member, one missing, another name, a member of another team
        (json!(["carol", "carol"]), vec![carol, carol]),
        (json!(["carol", "helper"]), vec![carol]),
        (json!(["carol"]), vec![helper]),
        (json!(["carol"]), vec![foreign.as_str()]),
    ] {
        assert_eq!(forced(w, message(names, &to))["what"], "message");
    }
    w.borrow_mut()
        .apply(&message(json!(["helper", "carol"]), &[carol, helper]))
        .unwrap();
    finish(w).unwrap();
}

#[test]
fn a_message_to_fifty_recipients_passes_the_hook() {
    let h = hosted().joined();
    let n = team_limit() - h.targets(&h.c.team, "members").len();
    for i in 0..n {
        let login = format!("p{i}");
        let who = h.c.w.borrow_mut().person(&login);
        let m = h.ok(
            &h.c.alice,
            invite,
            json!({ "member": h.c.m_alice, "account": login, "name": login, "mission": "m" }),
        );
        h.ok(&who, join, json!({ "member": m["member"] }));
    }
    h.ok(&h.c.bob, join, json!({ "member": h.c.m_bob }));
    let sent = h.ok(
        &h.c.alice,
        send,
        json!({ "member": h.c.m_alice, "subject": "s" }),
    );
    assert_eq!(sent["recipients"].as_array().unwrap().len(), 50);
}

// ---------------------------------------------------------------------------------------------
// Reading along, listings

#[test]
fn the_sponsor_reads_the_agents_mail_and_changes_nothing() {
    let h = hosted().joined();
    let (w, alice) = (&h.c.w, &h.c.alice);
    let sent = h.ok(
        &h.c.carol,
        send,
        json!({ "member": h.c.m_carol, "to": ["helper"], "subject": "s", "body": "b",
            "attachments": [{ "name": "f.txt", "upload": "tk_f" }] }),
    );
    let m = text(&sent, "message_id");
    let answer = h.ok(
        &h.account,
        send,
        json!({ "member": h.member, "to": ["carol"], "subject": "re", "inReplyTo": m }),
    );
    let answer = text(&answer, "message_id");
    let ask = |op: fn(&dyn Host, &Value) -> Result<Value, String>, p: Value| {
        let caller = Handle {
            w,
            me: alice.clone(),
        };
        op(&caller, &p)
    };
    for id in [&m, &answer] {
        let e = ask(message, json!({ "id": id, "body": true })).unwrap();
        assert_eq!(e["message_id"], json!(id));
    }
    let read = ask(message, json!({ "id": m })).unwrap();
    assert_eq!(read["attachments"][0]["name"], "f.txt");
    // no delivery of the agent is the sponsor's: neither listed nor handled
    let delivery = h.targets(&m, "deliveries")[0].clone();
    assert!(!w.borrow().reads(alice, &delivery));
    let inbox = ask(inbox, json!({ "member": h.c.m_alice })).unwrap();
    assert_eq!(inbox["entries"], json!([]));
    for (op, p) in [
        (mark_handled as Op, json!({ "member": h.member, "id": m })),
        (send, json!({ "member": h.member, "subject": "s" })),
        (
            set_self_image,
            json!({ "member": h.member, "selfImage": "x" }),
        ),
    ] {
        h.no(alice, op, p, "a2a.not_your_member");
    }
    // somebody else in the team reads none of it
    h.ok(&h.c.bob, join, json!({ "member": h.c.m_bob }));
    assert!(!w.borrow().reads(&h.c.bob, &m));
    // the last sponsor of a removed agent reads on until leaving the team
    h.remove(alice);
    assert!(w.borrow().reads(alice, &m));
    h.ok(alice, leave, json!({ "member": h.c.m_alice }));
    assert!(!w.borrow().reads(alice, &m) && !w.borrow().reads(alice, &answer));
}

#[test]
fn everybody_in_the_team_sees_who_reads_along() {
    let h = hosted().joined();
    h.ok(&h.c.bob, join, json!({ "member": h.c.m_bob }));
    let helper = |who: &str, member: &str| {
        let all = h.ok(who, peers, json!({ "member": member }));
        let list = all["entries"].as_array().unwrap().clone();
        let one = |name: &str| list.iter().find(|e| e["name"] == name).cloned();
        let bob = one("bob").or_else(|| one("carol")).unwrap();
        assert!(bob.get("agent").is_none() && bob.get("sponsor").is_none());
        one("helper").unwrap()
    };
    for (who, member) in [(&h.c.carol, &h.c.m_carol), (&h.c.bob, &h.c.m_bob)] {
        let e = helper(who, member);
        assert_eq!(e["agent"], true);
        assert_eq!(
            e["sponsor"],
            json!({ "member": h.c.m_alice, "name": "alice" })
        );
    }
    h.c.w.borrow_mut().switch(&h.c.alice, false, "admin");
    assert_eq!(helper(&h.c.carol, &h.c.m_carol)["sponsor"], Value::Null);
    h.c.w.borrow_mut().switch(&h.c.alice, true, "");
    h.transfer(&h.c.carol);
    assert_eq!(
        helper(&h.c.bob, &h.c.m_bob)["sponsor"]["name"],
        json!("carol")
    );
}

#[test]
fn agents_lists_what_concerns_the_caller() {
    let h = hosted().joined();
    h.request("files:reader", &h.files);
    let mine = h.ok(&h.c.alice, agents, json!({}));
    let e = &mine["entries"][0];
    assert_eq!(e["agent"], json!(h.agent));
    assert_eq!(e["name"], "helper");
    assert_eq!(e["team"], json!(h.c.team));
    assert_eq!(e["mailbox"], json!(h.c.w.borrow().objs[&h.member].rooms[1]));
    assert_eq!((&e["tokens"], &e["openRequests"]), (&json!(1), &json!(1)));
    assert!(e["redeemedAt"].is_string() && e["tokenExpires"].is_string());
    assert_eq!(
        e["sponsor"],
        json!({ "account": h.c.alice, "member": h.c.m_alice, "name": "alice" })
    );
    assert_eq!(
        e["may"],
        json!({ "issueCode": true, "removeAgent": true, "transferSponsor": false, "releaseAccount": false })
    );
    assert_eq!(mine["limit"], json!({ "max": 20, "used": 1 }));
    assert_eq!(mine["may"]["addAgent"], true);
    // somebody else sees none, and may bring none in
    let none = h.ok(&h.c.carol, agents, json!({}));
    assert_eq!(none["entries"], json!([]));
    assert_eq!(none["may"]["addAgent"], false);
    // the agent sees itself, without what the kernel says about its account
    let own = h.ok(&h.account, agents, json!({}));
    let e = own["entries"][0].as_object().unwrap();
    let mut keys: Vec<&str> = e.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "agent",
            "member",
            "name",
            "openRequests",
            "removed",
            "sponsor",
            "team"
        ]
    );
    assert!(own.get("limit").is_none());
    assert_eq!(h.ok(&h.c.bob, agents, json!({}))["entries"], json!([]));
    // an administrator: every agent, its mailbox not named
    let all = h.ok(&h.admin, agents, json!({}));
    let e = &all["entries"][0];
    assert!(e.get("mailbox").is_none());
    assert_eq!(
        e["may"],
        json!({ "issueCode": false, "removeAgent": true, "transferSponsor": true, "releaseAccount": false })
    );
    // the account of a removed agent is released by an administrator, while it is switched off
    h.remove(&h.c.alice);
    let may =
        |who: &str| h.ok(who, agents, json!({}))["entries"][0]["may"]["releaseAccount"].clone();
    assert_eq!(
        (may(&h.admin), may(&h.c.alice)),
        (json!(true), json!(false))
    );
    h.c.w.borrow_mut().switch(&h.account, true, "");
    assert_eq!(may(&h.admin), false);
}

#[test]
fn listings_come_in_windows() {
    let h = hosted().joined();
    for i in 0..4 {
        h.ok(
            &h.c.alice,
            add_agent,
            json!({ "member": h.c.m_alice, "name": format!("n{i}") }),
        );
        h.request(&format!("files:p{i}"), &h.files);
    }
    h.ok(&h.c.bob, join, json!({ "member": h.c.m_bob }));
    let names = |who: &str, p: Value| -> Vec<String> {
        h.ok(who, agents, p)["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| text(e, "name"))
            .collect()
    };
    let all = names(&h.admin, json!({}));
    assert_eq!(all.len(), 6);
    assert_eq!(all[5], "bob");
    for (team, whole) in [(None, 6), (Some(&h.c.team), 6), (Some(&h.agent), 0)] {
        let mut paged = Vec::new();
        for offset in (0..8).step_by(2) {
            paged.extend(names(
                &h.admin,
                json!({ "team": team, "offset": offset, "limit": 2 }),
            ));
        }
        assert_eq!(paged, all[..whole], "{team:?}");
    }
    assert_eq!(names(&h.c.alice, json!({ "offset": 3 })), all[3..5]);
    let profiles =
        |who: &str, p: Value| h.ok(who, requests, p)["entries"].as_array().unwrap().len();
    for who in [&h.c.alice, &h.account, &h.admin] {
        assert_eq!(profiles(who, json!({ "limit": 3 })), 3);
        assert_eq!(profiles(who, json!({ "offset": 3, "limit": 3 })), 1);
        assert_eq!(
            profiles(who, json!({ "state": "open", "agent": h.agent })),
            4
        );
        assert_eq!(profiles(who, json!({ "state": "approved" })), 0);
    }
    assert_eq!(profiles(&h.c.carol, json!({})), 0);
    h.no(&h.c.alice, agents, json!({ "limit": 0 }), "a2a.bad_window");
    h.no(
        &h.c.alice,
        requests,
        json!({ "state": "x" }),
        "a2a.bad_state",
    );
    h.no(
        &h.c.carol,
        requests,
        json!({ "agent": h.agent }),
        "a2a.unknown_agent",
    );
}

// ---------------------------------------------------------------------------------------------
// Upgrades

#[test]
fn an_upgrade_of_a_finished_tenant_writes_nothing() {
    let old = old_data(3, 2);
    upgrade(&old.w, None).unwrap();
    let (before, orders) = (snapshot(&old.w.borrow()), old.w.borrow().orders);
    upgrade(&old.w, None).unwrap();
    assert_eq!(snapshot(&old.w.borrow()), before);
    assert_eq!(old.w.borrow().orders, orders);
    // neither does it for a tenant with agents and requests
    let h = hosted().joined();
    h.request("files:reader", &h.files);
    let before = picture(&h.c.w.borrow());
    let all = snapshot(&h.c.w.borrow());
    upgrade(&h.c.w, None).unwrap();
    assert_eq!(picture(&h.c.w.borrow()), before);
    assert_eq!(snapshot(&h.c.w.borrow()), all);
}

// ---------------------------------------------------------------------------------------------
// Calls that overtake each other

/// A handle whose first write waits until another operation has been committed: the operation has
/// checked by then, and writes on a state that changed meanwhile. With `after` the other operation is
/// committed after that many reads instead, in the midst of the checks.
struct Overtaken<'a> {
    handle: Handle<'a>,
    /// What gets ahead; shared by the handles of one operation.
    ahead: &'a dyn Fn(),
    done: &'a Cell<bool>,
    after: Option<usize>,
    reads: &'a Cell<usize>,
}

impl Overtaken<'_> {
    fn first_write(&self) {
        if !self.done.replace(true) && self.after.is_none() {
            (self.ahead)();
        }
    }
    fn read<T>(&self, value: T) -> T {
        self.reads.set(self.reads.get() + 1);
        if self.after == Some(self.reads.get()) && !self.done.replace(true) {
            (self.ahead)();
        }
        value
    }
}

impl Host for Overtaken<'_> {
    fn me(&self) -> String {
        self.handle.me()
    }
    fn get(&self, id: &str) -> Result<Value, String> {
        self.read(self.handle.get(id))
    }
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        self.read(self.handle.query(t, filter))
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        self.read(self.handle.ends(id, end, offset, limit))
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.first_write();
        self.handle.order(ops)
    }
    fn text(&self, id: &str, t: &str) -> Result<String, String> {
        self.handle.text(id, t)
    }
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        self.handle.may(id, art)
    }
    fn upload(&self, ticket: &str) -> Result<Vec<u8>, String> {
        self.handle.upload(ticket)
    }
    fn content_ticket(&self, id: &str) -> Result<String, String> {
        self.handle.content_ticket(id)
    }
    fn rooms(&self) -> Result<Value, String> {
        self.handle.rooms()
    }
    fn now_ms(&self) -> Result<i64, String> {
        self.handle.now_ms()
    }
    fn create_agent_account(&self, name: &str, room: &str) -> Result<String, String> {
        self.first_write();
        self.handle.create_agent_account(name, room)
    }
    fn issue_redeem_code(&self, account: &str, ttl_minutes: u32) -> Result<Value, String> {
        self.first_write();
        self.handle.issue_redeem_code(account, ttl_minutes)
    }
    fn deactivate_account(&self, account: &str) -> Result<(), String> {
        self.first_write();
        self.handle.deactivate_account(account)
    }
    fn revoke_tokens(&self, account: &str) -> Result<u32, String> {
        self.first_write();
        self.handle.revoke_tokens(account)
    }
    fn account_info(&self, account: &str) -> Result<Value, String> {
        self.read(self.handle.account_info(account))
    }
    fn set_sponsor(&self, account: &str, sponsor: &str) -> Result<(), String> {
        self.first_write();
        self.handle.set_sponsor(account, sponsor)
    }
}

/// Runs an operation that is overtaken between its checks and its first write.
pub fn overtaken(
    w: &RefCell<World>,
    account: &str,
    op: Op,
    p: Value,
    ahead: &dyn Fn(),
) -> Result<Value, String> {
    overtaken_at(w, account, op, p, ahead, None).expect("the operation wrote nothing")
}

/// Runs an operation that is overtaken before its first write, or after its n-th read; `None` when it
/// came to its first write or its end with fewer reads.
pub fn overtaken_at(
    w: &RefCell<World>,
    account: &str,
    op: Op,
    p: Value,
    ahead: &dyn Fn(),
    n: Option<usize>,
) -> Option<Result<Value, String>> {
    let after = RefCell::new(None);
    let done = Cell::new(false);
    let reads = Cell::new(0);
    let ahead = || {
        ahead();
        w.borrow_mut().requester = account.into();
        *after.borrow_mut() = Some(w.borrow().clone());
    };
    let handle = |me: &str| Overtaken {
        handle: Handle { w, me: me.into() },
        ahead: &ahead,
        done: &done,
        after: n,
        reads: &reads,
    };
    let carrier = w.borrow().carrier.clone();
    let r = op(&handle(account), &handle(&carrier), &p).and_then(|v| finish(w).map(|_| v));
    let after = after.take()?;
    if r.is_err() {
        *w.borrow_mut() = after;
    }
    Some(r)
}

/// Runs `case` with 1, 2, 3 and so on, until its operation has no more reads before its first write;
/// answers how many there are.
pub fn overtaken_anywhere(case: impl Fn(usize) -> Option<()>) -> usize {
    (1..).take_while(|n| case(*n).is_some()).last().unwrap_or(0)
}

#[test]
fn whenever_an_operation_at_an_agent_is_overtaken_nothing_is_inconsistent() {
    // about an agent that has joined, with an open request
    type Call = (
        &'static str,
        fn(&Hosted) -> String,
        Op,
        fn(&Hosted, &str) -> Value,
    );
    let sponsor: fn(&Hosted) -> String = |h| h.c.alice.clone();
    let agent: fn(&Hosted) -> String = |h| h.account.clone();
    let calls: [Call; 9] = [
        (
            "removal",
            sponsor,
            remove_agent,
            |h, _| json!({ "agent": h.agent }),
        ),
        (
            "transfer",
            |h| h.admin.clone(),
            transfer_sponsor,
            |h, _| json!({ "agent": h.agent, "sponsor": h.c.carol }),
        ),
        (
            "request",
            agent,
            request_rights,
            |h, _| json!({ "profile": "files:writer", "roomId": h.files }),
        ),
        (
            "approval",
            sponsor,
            decide,
            |_, r| json!({ "request": r, "result": "approved" }),
        ),
        (
            "refusal",
            sponsor,
            decide,
            |_, r| json!({ "request": r, "result": "denied" }),
        ),
        (
            "withdrawal",
            agent,
            withdraw,
            |_, r| json!({ "request": r }),
        ),
        (
            "new agent",
            sponsor,
            add_agent,
            |h, _| json!({ "member": h.c.m_alice, "name": "late" }),
        ),
        (
            "leaving",
            |h| h.c.carol.clone(),
            leave,
            |h, _| json!({ "member": h.c.m_carol }),
        ),
        (
            "joining",
            |h| h.c.bob.clone(),
            join,
            |h, _| json!({ "member": h.c.m_bob }),
        ),
    ];
    for (name, who, op, p) in calls {
        for (ahead, who2, op2, p2) in calls {
            overtaken_anywhere(|n| {
                let h = hosted().joined();
                let r = h.request("files:reader", &h.files);
                // some exclude each other also one after the other: then nothing got ahead
                let other = || {
                    let _ = run(&h.c.w, &who2(&h), op2, p2(&h, &r));
                };
                let r = overtaken_at(&h.c.w, &who(&h), op, p(&h, &r), &other, Some(n))?;
                // a removed agent is switched off and asks for nothing; any other has a sponsor in its team
                let removed = h.attr(&h.member, "state") == "left";
                assert_eq!(h.c.w.borrow().active(&h.account), !removed);
                if removed {
                    for r in h.targets(&h.agent, "requests") {
                        assert!(!h.has(&r, TASK), "{name}, {ahead}, read {n}");
                    }
                } else {
                    let sponsor = h.c.w.borrow().sponsor(&h.account).unwrap();
                    let member = if sponsor == h.c.alice {
                        &h.c.m_alice
                    } else {
                        &h.c.m_carol
                    };
                    assert_eq!(h.attr(member, "state"), "active");
                }
                if let Err(e) = r {
                    let e = kernel_error_id(&e).unwrap_or(e);
                    // what a list named may be gone when it is read: the kernel's own refusal
                    let gone = ["object.not_found", "reference.unknown_end"];
                    assert_ne!(e, "a2a.inconsistent", "{name}, {ahead}, read {n}");
                    assert!(
                        e.starts_with("a2a.") || gone.contains(&e.as_str()),
                        "{name}, {ahead}, read {n}: {e}"
                    );
                }
                Some(())
            });
        }
    }
}

#[test]
fn a_transfer_overtaken_by_the_new_sponsor_leaving_or_the_removal_fails() {
    for removal in [false, true] {
        let h = hosted().joined();
        let ahead = || {
            if removal {
                h.remove(&h.c.alice);
            } else {
                h.ok(&h.c.carol, leave, json!({ "member": h.c.m_carol }));
            }
        };
        let p = json!({ "agent": h.agent, "sponsor": h.c.carol });
        let r = overtaken(&h.c.w, &h.admin, transfer_sponsor, p, &ahead);
        refusal(r, "a2a.changed");
        assert_eq!(h.c.w.borrow().sponsor(&h.account), Some(h.c.alice.clone()));
    }
    // the other way round: the new sponsor leaves while the transfer gets ahead
    let h = hosted().joined();
    let p = json!({ "member": h.c.m_carol });
    let r = overtaken(&h.c.w, &h.c.carol, leave, p.clone(), &|| {
        h.transfer(&h.c.carol)
    });
    refusal(r, "a2a.changed");
    h.no(&h.c.carol, leave, p, "a2a.sponsor_has_agents");
    assert_eq!(h.attr(&h.c.m_carol, "state"), "active");
}

#[test]
fn a_new_agent_never_has_a_sponsor_who_left() {
    let h = hosted();
    h.transfer(&h.c.carol);
    let add = json!({ "member": h.c.m_alice, "name": "late" });
    let r = overtaken(&h.c.w, &h.c.alice, add_agent, add.clone(), &|| {
        h.ok(&h.c.alice, leave, json!({ "member": h.c.m_alice }));
    });
    refusal(r, "a2a.changed");
    let h = hosted();
    h.transfer(&h.c.carol);
    let p = json!({ "member": h.c.m_alice });
    let add = json!({ "member": h.c.m_alice, "name": "late" });
    let r = overtaken(&h.c.w, &h.c.alice, leave, p.clone(), &|| {
        h.ok(&h.c.alice, add_agent, add.clone());
    });
    refusal(r, "a2a.changed");
    h.no(&h.c.alice, leave, p, "a2a.sponsor_has_agents");
}

#[test]
fn a_request_and_a_removal_leave_nothing_open() {
    let h = hosted().joined();
    let p = json!({ "profile": "files:reader", "roomId": h.files });
    let r = overtaken(&h.c.w, &h.account, request_rights, p, &|| {
        h.remove(&h.c.alice)
    });
    refusal(r, "a2a.changed");
    // the request gets ahead and writes the member: the removal is refused and works when repeated
    let h = hosted().joined();
    let p = json!({ "agent": h.agent });
    let made = RefCell::new(String::new());
    let r = overtaken(&h.c.w, &h.c.alice, remove_agent, p, &|| {
        *made.borrow_mut() = h.request("files:reader", &h.files);
    });
    refusal(r, "a2a.changed");
    h.remove(&h.c.alice);
    assert_eq!(h.attr(&made.borrow(), "result"), "withdrawn");
}

#[test]
fn joining_and_removing_or_leaving_do_not_overtake_each_other() {
    let redeemed = || {
        let h = hosted();
        h.c.w.borrow_mut().redeem(&h.account, &h.code);
        h
    };
    // the agent joins while it is removed: the removal knows nothing of its membership
    let h = redeemed();
    let p = json!({ "agent": h.agent });
    let r = overtaken(&h.c.w, &h.c.alice, remove_agent, p, &|| {
        h.ok(&h.account, join, json!({ "member": h.member }));
    });
    refusal(r, "a2a.changed");
    assert!(h.c.w.borrow().active(&h.account));
    h.remove(&h.c.alice);
    assert!(h.targets(&h.account, "groupMemberships").is_empty());
    // the agent is removed while it joins: it stays removed
    let h = redeemed();
    let p = json!({ "member": h.member });
    let r = overtaken(&h.c.w, &h.account, join, p, &|| h.remove(&h.c.alice));
    refusal(r, "a2a.changed");
    assert_eq!(h.attr(&h.member, "state"), "left");
    assert!(h.targets(&h.account, "groupMemberships").is_empty());
    // the same for a person who joins and declines at once
    for joins_first in [true, false] {
        let h = hosted();
        let dora = h.c.w.borrow_mut().person("dora");
        let p = json!({ "member": h.c.m_alice, "account": "dora", "name": "dora", "mission": "m" });
        let m = text(&h.ok(&h.c.alice, invite, p), "member");
        let p = json!({ "member": m });
        let (op, ahead): (Op, Op) = if joins_first {
            (leave, join)
        } else {
            (join, leave)
        };
        let r = overtaken(&h.c.w, &dora, op, p.clone(), &|| {
            h.ok(&dora, ahead, p.clone());
        });
        refusal(r, "a2a.changed");
        let state = if joins_first { "active" } else { "left" };
        assert_eq!(h.attr(&m, "state"), state);
        h.ok(&dora, leave, p);
        assert!(h.targets(&dora, "groupMemberships").is_empty());
    }
}

#[test]
fn an_open_request_of_a_removed_agent_is_only_withdrawn() {
    let h = hosted().joined();
    let r = h.request("files:reader", &h.files);
    // as if the request had slipped through beside a removal
    {
        let mut w = h.c.w.borrow_mut();
        w.switch(&h.account, false, "module");
        let m = w.objs.get_mut(&h.member).unwrap();
        m.attrs.insert("state".into(), json!("left"));
    }
    let p = json!({ "request": r, "result": "denied" });
    h.no(&h.c.alice, decide, p, "a2a.agent_removed");
    let e = h.ok(&h.c.alice, requests, json!({}))["entries"][0].clone();
    assert_eq!(e["may"]["decide"], false);
    h.remove(&h.c.alice);
    assert_eq!(h.attr(&r, "result"), "withdrawn");
}

#[test]
fn a_request_is_decided_once_when_two_calls_race() {
    // whoever comes second learns that the request changed, whatever it wanted to do
    for (result, second) in [("withdrawn", "approved"), ("withdrawn", "denied")] {
        let h = hosted().joined();
        let r = h.request("files:reader", &h.files);
        let p = json!({ "request": r, "result": second });
        let e = overtaken(&h.c.w, &h.c.alice, decide, p.clone(), &|| {
            h.ok(&h.account, withdraw, json!({ "request": r }));
        });
        refusal(e, "a2a.changed");
        assert_eq!(h.attr(&r, "result"), result);
        assert_eq!(h.attr(&r, "assignmentId"), Value::Null);
        assert!(!h.rights().contains(&"files:reader".to_string()));
        h.no(&h.c.alice, decide, p, "a2a.request_closed");
    }
    let denied = |h: &Hosted, r: &str| {
        let p = json!({ "request": r, "result": "denied" });
        h.ok(&h.c.alice, decide, p);
    };
    let h = hosted().joined();
    let r = h.request("files:reader", &h.files);
    let p = json!({ "request": r });
    let e = overtaken(&h.c.w, &h.account, withdraw, p, &|| denied(&h, &r));
    refusal(e, "a2a.changed");
    assert_eq!(h.attr(&r, "result"), "denied");
    // the agent is removed: it stays until the call is repeated
    let p = json!({ "agent": h.agent });
    let r = h.request("files:reader", &h.files);
    let e = overtaken(&h.c.w, &h.c.alice, remove_agent, p, &|| denied(&h, &r));
    refusal(e, "a2a.changed");
    assert_eq!(h.attr(&r, "result"), "denied");
    assert!(h.c.w.borrow().active(&h.account));
    h.remove(&h.c.alice);
    assert_eq!(h.attr(&r, "result"), "denied");
}

#[test]
fn a_transfer_holds_every_open_request() {
    // one request the transfer passes on, and one that names the new sponsor alone already
    for passed_on in [true, false] {
        let h = hosted().joined();
        let r = h.request("files:reader", &h.files);
        if !passed_on {
            let ops = json!([
                { "op": "unlink", "id": r, "end": "assignees", "target": h.c.alice },
                { "op": "link", "reference": "tasks:Task.assignees", "from": r, "to": h.c.carol },
            ]);
            h.c.w.borrow_mut().apply_as("tasks", &ops).unwrap();
            finish(&h.c.w).unwrap();
        }
        let p = json!({ "agent": h.agent, "sponsor": h.c.carol });
        let e = overtaken(&h.c.w, &h.admin, transfer_sponsor, p, &|| {
            let p = json!({ "request": r, "result": "denied" });
            h.ok(&h.c.alice, decide, p);
        });
        refusal(e, "a2a.changed");
        assert_eq!(h.attr(&r, "result"), "denied");
        assert_eq!(h.c.w.borrow().sponsor(&h.account), Some(h.c.alice.clone()));
        h.transfer(&h.c.carol);
    }
}

#[test]
fn a_request_made_during_a_transfer_goes_to_the_new_sponsor() {
    let h = hosted().joined();
    let p = json!({ "profile": "files:reader", "roomId": h.files });
    let r = overtaken(&h.c.w, &h.account, request_rights, p.clone(), &|| {
        h.transfer(&h.c.carol)
    });
    // the transfer wrote the agent's member as well
    refusal(r, "a2a.changed");
    let r = text(&h.ok(&h.account, request_rights, p), "request");
    h.ok(
        &h.c.carol,
        decide,
        json!({ "request": r, "result": "denied" }),
    );
}
