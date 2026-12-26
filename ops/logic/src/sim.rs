//! A small simulation of a tenant for the tests: objects in rooms, links, assignments at rooms,
//! group memberships, freezing at the end of an operation, and reading by rights. It knows only
//! what the module uses, and decides reads the way the kernel's rules describe them: a right of a
//! profile assigned at room R covers what lies in R or below; a part lies where its whole lies.
//!
//! Agent accounts follow the kernel's documentation of the functions for them: who may ask, what a
//! failed one does to the operation, what a change of the sponsor or a new code ends.
//! [`finish`] ends an operation as the kernel does, with the module's transaction hook.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use crate::Host;

#[derive(Clone, Debug, Default)]
pub struct Obj {
    pub types: Vec<String>,
    pub attrs: Map<String, Value>,
    pub rooms: Vec<String>,
    pub frozen: bool,
    pub content: Option<i64>,
    pub text: Option<String>,
    /// The number of the operation that last changed the object (a placement does not).
    pub version: u64,
}

/// What the kernel knows about an agent account the module made.
#[derive(Clone, Debug, Default)]
pub struct Account {
    /// The open redemption code.
    pub code: Option<String>,
    pub redeemed: bool,
    /// Valid tokens.
    pub tokens: u32,
}

/// What an operation did to an object, as the transaction hook is told.
#[derive(Clone, Debug, Default)]
pub struct Change {
    pub kinds: BTreeSet<&'static str>,
    pub by: BTreeSet<String>,
    pub attached: BTreeSet<String>,
    pub detached: BTreeSet<String>,
    pub deleted: bool,
    /// The types a deleted object carried.
    pub carried: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Link {
    pub reference: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Default)]
pub struct World {
    pub objs: BTreeMap<String, Obj>,
    pub links: Vec<Link>,
    /// Deleted objects. Links to them stay, as in the kernel; nobody reads through them.
    pub gone: BTreeSet<String>,
    pub next: u64,
    pub carrier: String,
    pub a2a: String,
    /// The declared room `a2a/agents`.
    pub agents: String,
    pub root: String,
    /// Objects marked for freezing at the end of the running operation.
    pub to_freeze: BTreeSet<String>,
    /// Orders so far; with `crash_at`, the order with this number fails.
    pub orders: usize,
    pub crash_at: Option<usize>,
    /// The error (as the kernel answers it) of the order `crash_at` names (`test.crash` when none
    /// is given).
    pub crash_with: Option<String>,
    /// Local names of the open order: like the kernel, they hold across every call of `order`
    /// in one operation, and a name created twice refuses the order (`order.duplicate_ref`).
    pub local: BTreeMap<String, String>,
    /// Pickup tickets attached so far: a ticket is attached once (`ticket.invalid` after).
    pub used_tickets: BTreeSet<String>,
    /// Accounts the kernel gives no rights (accounts delegated to an agent of a person): linking
    /// one as the holder of an assignment or the member of a membership fails with this error
    /// (as the kernel answers it).
    pub refused: BTreeMap<String, String>,
    /// Accounts that may write every account (tenant administrators).
    pub admins: BTreeSet<String>,
    /// Accounts that may write every account, but no type another module attached to one.
    pub account_writers: BTreeSet<String>,
    /// Accounts the running order deleted, which `get` goes on answering in it.
    pub deleted_here: BTreeSet<String>,
    /// Accounts with the guardian role.
    pub guardians: BTreeSet<String>,
    /// The person who asked for the running operation, and whether through a browser session.
    pub requester: String,
    pub browser: bool,
    /// The agent accounts the module made.
    pub accounts: BTreeMap<String, Account>,
    /// Who may give and end assignments at a room (administrators may everywhere).
    pub granters: BTreeSet<(String, String)>,
    /// Accounts that read assignments outside the module's rooms (administrators do as well).
    pub assignment_readers: BTreeSet<String>,
    /// Objects of other modules an account may read.
    pub readable: BTreeSet<(String, String)>,
    /// The time operations read; it moves on with every reading.
    pub clock: std::cell::Cell<i64>,
    /// Profiles the kernel refuses to assign, with its error (`grant.beyond_own` and the like).
    pub refused_profiles: BTreeMap<String, String>,
    /// The writing host function that fails, with its error.
    pub fail: Option<(&'static str, String)>,
    /// The first error of an order or writing host function: the operation cannot succeed any
    /// more, even if the module goes on.
    pub failed: Option<String>,
    /// Whether the running order comes from module code: the kernel then marks every assignment it
    /// creates with `origin`, also one made on the caller's own handle.
    pub module_code: bool,
    /// The number of the running operation; every object it writes gets it as version.
    pub txn: u64,
    pub changed: BTreeMap<String, Change>,
    /// The objects the running operation has given a new version.
    pub locked: BTreeSet<String>,
    /// The module `tasks` before 0.8: it keeps no mark on open tasks and checks a task at the end of the
    /// operation with the rights of the account that called it (see [`finish`]).
    pub old_tasks: bool,
}

/// The account of the module `tasks`.
pub const TASKS: &str = "tasks-system";
/// An account with the profile `tasks:worker` at the root room.
pub const WORKER: &str = "tasks";
const TASK: &str = "tasks:Task";
const OPEN: &str = "tasks:Open";

/// The opposite end of a reference, seen from its target.
fn reverse(reference: &str) -> &'static str {
    match reference {
        "a2a:Member.team" => "members",
        "a2a:Member.account" => "a2aMembers",
        "a2a:Message.team" => "messages",
        "a2a:Message.sender" => "sent",
        "a2a:Message.senderAccount" => "a2aSent",
        "a2a:Message.inReplyTo" => "replies",
        "a2a:Delivery.message" => "deliveries",
        "a2a:Delivery.recipient" => "deliveries",
        "a2a:Delivery.account" => "a2aDeliveries",
        "a2a:Attachment.message" => "attachments",
        "a2a:Attachment.ref" => "referencedBy",
        "a2a:Message.replaces" => "replacedBy",
        "a2a:Card.copyTo" => "cardCopies",
        "a2a:CardQuestion.message" => "questions",
        "a2a:Answer.message" | "a2a:Answer.question" => "answers",
        "base:GroupMembership.group" => "memberships",
        "base:GroupMembership.member" => "groupMemberships",
        "base:Assignment.holder" => "assignments",
        "base:AgentAccount.sponsor" => "sponsored",
        "a2a:Agent.member" => "agent",
        "a2a:Agent.account" => "a2aAgent",
        "a2a:RightsRequest.agent" => "requests",
        "tasks:Task.assignees" => "assignedTasks",
        "tasks:Task.editor" => "taskEdits",
        "tasks:Task.concerns" => "relatedTasks",
        "tasks:Task.escalateTo" => "escalationTasks",
        other => panic!("unknown reference {other}"),
    }
}

/// The types that know an end. The kernel refuses to list any other end of an object
/// (`reference.unknown_end`), instead of answering an empty list.
fn knows_end(o: &Obj, end: &str) -> bool {
    let types: &[&str] = match end {
        "team" => &["a2a:Member", "a2a:Message"],
        "account" => &["a2a:Member", "a2a:Delivery", "a2a:Agent"],
        "sender" | "senderAccount" | "inReplyTo" | "replies" | "attachments" | "referencedBy"
        | "replaces" | "replacedBy" | "questions" => &["a2a:Message"],
        "message" => &[
            "a2a:Delivery",
            "a2a:Attachment",
            "a2a:CardQuestion",
            "a2a:Answer",
        ],
        "copyTo" => &["a2a:Card"],
        "cardCopies" => &["a2a:Member"],
        "answers" => &["a2a:Message", "a2a:CardQuestion"],
        "question" => &["a2a:Answer"],
        "recipient" => &["a2a:Delivery"],
        "ref" => &["a2a:Attachment"],
        "members" | "messages" => &["a2a:Team"],
        "sent" | "agent" if o.types.iter().any(|t| t == "a2a:Member") => return true,
        "agent" => &["a2a:RightsRequest"],
        "member" => &["a2a:Agent", "base:GroupMembership"],
        "deliveries" => &["a2a:Message", "a2a:Member"],
        "requests" => &["a2a:Agent"],
        "group" => &["base:GroupMembership"],
        "memberships" => &["base:Group"],
        "holder" => &["base:Assignment"],
        "sponsored" => &["base:PersonAccount"],
        "sponsor" | "a2aAgent" => &["base:AgentAccount"],
        "assignees" | "editor" | "concerns" | "escalateTo" => &["tasks:Task"],
        "a2aMembers" | "a2aSent" | "a2aDeliveries" | "groupMemberships" | "assignments" => {
            return o.types.iter().any(|t| t.ends_with("Account"))
                || (end == "assignments" && o.types.iter().any(|t| t == "base:Group"));
        }
        other => panic!("end not simulated: {other}"),
    };
    o.types.iter().any(|t| types.contains(&t.as_str()))
}

fn forward(reference: &str) -> &str {
    reference.rsplit('.').next().unwrap_or(reference)
}

/// Types each profile reads.
fn profile_reads(name: &str) -> &'static [&'static str] {
    match name {
        "a2a:teamReader" => &["a2a:Team", "a2a:Member"],
        "a2a:mailbox" => &[
            "a2a:Member",
            "a2a:Message",
            "a2a:Delivery",
            "a2a:Attachment",
            "a2a:Card",
            "a2a:CardQuestion",
            "a2a:Answer",
            "tasks:Task",
        ],
        "tasks:reader" | "tasks:worker" => &["tasks:Task"],
        "a2a:sponsor" => &[
            "a2a:Agent",
            "a2a:RightsRequest",
            "a2a:Decision",
            "tasks:Task",
            "base:AgentAccount",
        ],
        "a2a:agentSelf" => &["a2a:Agent", "a2a:RightsRequest", "a2a:Decision"],
        "a2a:sponsorReader" => &[
            "a2a:Message",
            "a2a:Attachment",
            "a2a:Card",
            "a2a:CardQuestion",
            "a2a:Answer",
        ],
        _ => &[],
    }
}

pub fn err(id: &str) -> String {
    json!({ "error_id": id, "description": id }).to_string()
}

/// An error of the kernel with a reason in its parameters.
pub fn err_reason(id: &str, reason: &str) -> String {
    json!({ "error_id": id, "description": id, "params": { "reason": reason } }).to_string()
}

/// The attributes of a type that comes off or goes onto an object.
fn attributes_of(t: &str) -> &'static [&'static str] {
    match t {
        "tasks:Task" => &["subject", "status", "role", "due", "escalatedAt"],
        "a2a:Decision" => &["result", "decidedAt", "reason", "assignmentId"],
        "tasks:Deadline" => &["direction"],
        OPEN | "tasks:Escalation" => &[],
        "a2a:Card" => &["key", "kind", "topics", "rank"],
        other => panic!("type not attached in the simulation: {other}"),
    }
}

impl World {
    pub fn new() -> World {
        let mut w = World {
            txn: 1,
            ..World::default()
        };
        w.root = w.add("base:Room", json!({ "name": "root" }), &[]);
        let root = w.root.clone();
        w.a2a = w.add("base:Room", json!({ "name": "a2a" }), &[&root]);
        let a2a = w.a2a.clone();
        w.agents = w.add("base:Room", json!({ "name": "agents" }), &[&a2a]);
        w.carrier = w.add(
            "base:AgentAccount",
            json!({ "login": "a2a-system" }),
            &[&root],
        );
        w
    }

    pub fn id(&mut self) -> String {
        self.next += 1;
        format!("{:08}-0000-4000-8000-000000000000", self.next)
    }

    pub fn add(&mut self, t: &str, attrs: Value, rooms: &[&str]) -> String {
        let id = self.id();
        self.objs.insert(
            id.clone(),
            Obj {
                types: vec![t.to_string()],
                attrs: attrs.as_object().cloned().unwrap_or_default(),
                rooms: rooms.iter().map(|r| r.to_string()).collect(),
                version: self.txn,
                ..Obj::default()
            },
        );
        id
    }

    pub fn link(&mut self, reference: &str, from: &str, to: &str) {
        self.links.push(Link {
            reference: reference.into(),
            from: from.into(),
            to: to.into(),
        });
    }

    pub fn person(&mut self, login: &str) -> String {
        let root = self.root.clone();
        self.add("base:PersonAccount", json!({ "login": login }), &[&root])
    }

    pub fn agent(&mut self, login: &str) -> String {
        let root = self.root.clone();
        self.add("base:AgentAccount", json!({ "login": login }), &[&root])
    }

    /// Assigns a profile by name (as a tenant administrator would) at the root.
    pub fn assign(&mut self, profile: &str, holder: &str) {
        let root = self.root.clone();
        let a = self.add("base:Assignment", json!({ "profile": profile }), &[&root]);
        self.link("base:Assignment.holder", &a, holder);
    }

    /// The profile an assignment names.
    pub fn profile_of(&self, assignment: &str) -> String {
        self.objs
            .get(assignment)
            .and_then(|o| o.attrs.get("profile"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    }

    pub fn is(&self, id: &str, t: &str) -> bool {
        self.objs
            .get(id)
            .is_some_and(|o| o.types.iter().any(|x| x == t))
    }

    pub fn targets(&self, id: &str, end: &str) -> Vec<String> {
        let mut out = Vec::new();
        for l in self.links.iter().filter(|l| !self.gone.contains(&l.to)) {
            if l.from == id && forward(&l.reference) == end {
                out.push(l.to.clone());
            }
            if l.to == id && reverse(&l.reference) == end {
                out.push(l.from.clone());
            }
        }
        out
    }

    fn parent(&self, room: &str) -> Option<String> {
        self.objs.get(room).and_then(|o| o.rooms.first().cloned())
    }

    /// The room and every room above it.
    fn up(&self, room: &str) -> Vec<String> {
        let mut out = vec![room.to_string()];
        let mut r = room.to_string();
        while let Some(p) = self.parent(&r) {
            if out.contains(&p) {
                break;
            }
            out.push(p.clone());
            r = p;
        }
        out
    }

    /// Whether an object is a part of a message.
    fn is_part(&self, id: &str) -> bool {
        ["a2a:Attachment", "a2a:CardQuestion", "a2a:Answer"]
            .iter()
            .any(|t| self.is(id, t))
    }

    /// The rooms an object lies in, its whole's included.
    pub fn placements(&self, id: &str) -> Vec<String> {
        let mut out = self
            .objs
            .get(id)
            .map(|o| o.rooms.clone())
            .unwrap_or_default();
        if self.is_part(id) {
            for m in self.targets(id, "message") {
                out.extend(self.placements(&m));
            }
        }
        out
    }

    fn holders(&self, account: &str) -> Vec<String> {
        let mut h = vec![account.to_string()];
        for gm in self.targets(account, "groupMemberships") {
            h.extend(self.targets(&gm, "group"));
        }
        h
    }

    pub fn holds(&self, account: &str, profile: &str) -> bool {
        self.holders(account).iter().any(|h| {
            self.targets(h, "assignments")
                .iter()
                .any(|a| self.profile_of(a) == profile)
        })
    }

    /// Whether a room is `top` or lies below it.
    pub fn below(&self, room: &str, top: &str) -> bool {
        self.up(room).iter().any(|r| r == top)
    }

    pub fn reads(&self, account: &str, id: &str) -> bool {
        !self.read_types(account, id).is_empty()
    }

    /// The types of an object an account reads: rights go by type.
    fn read_types(&self, account: &str, id: &str) -> Vec<String> {
        let Some(o) = self.objs.get(id) else {
            return Vec::new();
        };
        o.types
            .iter()
            .filter(|t| self.reads_type(account, id, o, t))
            .cloned()
            .collect()
    }

    fn reads_type(&self, account: &str, id: &str, o: &Obj, t: &str) -> bool {
        if t == "base:Assignment" {
            // the carrier reads those in the module's rooms only
            let own = account == self.carrier && self.below(&o.rooms[0], &self.a2a);
            return own
                || self.admins.contains(account)
                || self.assignment_readers.contains(account);
        }
        if account == self.carrier {
            return true;
        }
        if t.starts_with("base:") {
            // accounts, rooms, groups: what the module asks the kernel for runs as the carrier
            return id == account;
        }
        let places: Vec<String> = self
            .placements(id)
            .iter()
            .flat_map(|r| self.up(r))
            .collect();
        for h in self.holders(account) {
            for a in self.targets(&h, "assignments") {
                let pname = self.profile_of(&a);
                let at = self.objs[&a].rooms.first().cloned().unwrap_or_default();
                if profile_reads(&pname).contains(&t) && places.contains(&at) {
                    return true;
                }
            }
        }
        false
    }

    pub fn view(&self, account: &str, id: &str) -> Option<Value> {
        let types = self.read_types(account, id);
        if types.is_empty() {
            return None;
        }
        let o = &self.objs[id];
        let mut references = Map::new();
        if self.is(id, "base:Room") && !o.rooms.is_empty() {
            references.insert("parent".into(), json!(o.rooms));
        }
        for l in self.links.iter().filter(|l| !self.gone.contains(&l.to)) {
            let (end, other) = if l.from == id {
                (forward(&l.reference).to_string(), &l.to)
            } else if l.to == id {
                (reverse(&l.reference).to_string(), &l.from)
            } else {
                continue;
            };
            if self.reads(account, other) || other == account || account == self.carrier {
                references
                    .entry(end)
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap()
                    .push(json!(other));
            }
        }
        // the parts of an account include that of its supertype
        let accounts = types.iter().any(|t| t.ends_with("Account"));
        let parts = types
            .iter()
            .map(String::as_str)
            .chain(accounts.then_some("base:Account"))
            .map(|t| json!({ "type": t, "attributes": o.attrs }));
        Some(json!({
            "id": id,
            "_version": o.version,
            "types": types.iter().map(|t| json!({ "type": t })).collect::<Vec<_>>(),
            "parts": parts.collect::<Vec<_>>(),
            "references": references,
            "rooms": o.rooms,
            "frozen": o.frozen,
            "content": o.content.map(|s| json!({ "size": s, "mediaType": "text/plain" })),
        }))
    }

    fn resolve(&self, local: &BTreeMap<String, String>, r: &str) -> String {
        if let Some(id) = local.get(r) {
            return id.clone();
        }
        if r == "a2a" {
            return self.a2a.clone();
        }
        r.to_string()
    }

    fn frozen_check(&self, id: &str) -> Result<(), String> {
        let frozen = self.objs.get(id).is_some_and(|o| o.frozen)
            || (self.is_part(id)
                && self
                    .targets(id, "message")
                    .iter()
                    .any(|m| self.objs[m].frozen));
        if frozen {
            return Err(err("object.frozen"));
        }
        Ok(())
    }

    /// An order of the module's carrier.
    pub fn apply(&mut self, ops: &Value) -> Result<Value, String> {
        let carrier = self.carrier.clone();
        self.apply_as(&carrier, ops)
    }

    /// An order of an account: a list of operations, or `{ops, expectVersions}`.
    pub fn apply_as(&mut self, by: &str, order: &Value) -> Result<Value, String> {
        self.orders += 1;
        if self.crash_at == Some(self.orders) {
            return Err(self.crash_with.clone().unwrap_or_else(|| err("test.crash")));
        }
        let (ops, expected) = match order.get("ops") {
            Some(ops) => (ops, order["expectVersions"].as_object().cloned()),
            None => (order, None),
        };
        let versions: BTreeMap<String, u64> = self
            .objs
            .iter()
            .map(|(id, o)| (id.clone(), o.version))
            .collect();
        let mut local = std::mem::take(&mut self.local);
        let mut created = BTreeMap::new();
        let mut written = BTreeSet::new();
        let expected = expected.unwrap_or_default();
        // like the kernel: what an earlier order of the operation wrote is compared at once
        let differs = |(id, v): (&String, &Value)| versions.get(id).copied() != v.as_u64();
        let stale = |of: &BTreeSet<String>| -> Vec<(String, Value)> {
            let mut all = expected.clone().into_iter().collect::<Vec<_>>();
            all.retain(|(id, v)| of.contains(id) && differs((id, v)));
            all
        };
        let found = stale(&self.locked);
        if !found.is_empty() {
            return Err(self.version_changed(by, &versions, &found));
        }
        let mut r = Ok(());
        for op in ops.as_array().into_iter().flatten() {
            r = self.apply_ops(by, &json!([op]), &mut local, &mut created, &mut written);
            // like the kernel: only the versions of objects this order writes are compared, each
            // by the first operation that locks the object, before that operation can fail at it
            let found = stale(&written);
            if !found.is_empty() {
                r = Err(self.version_changed(by, &versions, &found));
            }
            if r.is_err() {
                break;
            }
        }
        self.local = local;
        r?;
        Ok(Value::Object(
            created.into_iter().map(|(k, v)| (k, json!(v))).collect(),
        ))
    }

    /// Like the kernel: with the state of the objects as the writing account reads them.
    fn version_changed(
        &self,
        by: &str,
        versions: &BTreeMap<String, u64>,
        found: &[(String, Value)],
    ) -> String {
        let objects: Vec<Value> = found
            .iter()
            .map(|(id, v)| json!({ "id": id, "expected": v, "current": versions.get(id), "object": self.view(by, id) }))
            .collect();
        let (id, expected) = &found[0];
        json!({ "error_id": "version.changed", "description": "version.changed", "params": {
            "id": id, "expected": expected.to_string(), "current": objects[0]["current"].to_string(), "objects": objects,
        } })
        .to_string()
    }

    /// Records a change for the transaction hook.
    fn note(&mut self, by: &str, id: &str, kind: &'static str) {
        let c = self.changed.entry(id.to_string()).or_default();
        c.kinds.insert(kind);
        c.by.insert(by.to_string());
    }

    /// Locks an object and gives it a new version.
    fn lock(&mut self, id: &str, written: &mut BTreeSet<String>) {
        written.insert(id.to_string());
        self.locked.insert(id.to_string());
        if let Some(o) = self.objs.get_mut(id) {
            o.version = self.txn;
        }
    }

    /// Both, for a change of the object's own data.
    fn wrote(&mut self, by: &str, id: &str, kind: &'static str, written: &mut BTreeSet<String>) {
        self.note(by, id, kind);
        self.lock(id, written);
    }

    /// Whether an account may give or end an assignment at a room.
    fn may_grant(&self, account: &str, room: &str) -> bool {
        if account == self.carrier {
            return self.below(room, &self.a2a);
        }
        self.admins.contains(account)
            || self
                .granters
                .contains(&(account.to_string(), room.to_string()))
    }

    /// Like the kernel, before rights, hooks and the state of an object: who does not read it gets the
    /// answer for an unknown id. An administrator reads everything, whoever may end an assignment may
    /// name it, an object made in the same order is the caller's, and the account of `tasks` its tasks, and a
    /// worker, of the module's objects, what carries a task.
    fn found(&self, by: &str, id: &str, local: &BTreeMap<String, String>) -> Result<(), String> {
        let grants = |id: &str| {
            self.is(id, "base:Assignment") && self.may_grant(by, &self.objs[id].rooms[0])
        };
        let all = by == self.carrier || by == TASKS || self.admins.contains(by);
        let ours = |o: &Obj| o.types.iter().any(|t| t.starts_with("a2a:"));
        let task = by == WORKER && (self.is(id, TASK) || !self.objs.get(id).is_some_and(ours));
        let named =
            all || task || local.values().any(|x| x == id) || grants(id) || self.reads(by, id);
        if !self.objs.contains_key(id) || !named {
            return Err(err("object.not_found"));
        }
        Ok(())
    }

    /// What the module's before-hook and the kernel's rights refuse at the module's types and at
    /// assignments; the task part of a request is open to others.
    fn refuse(&self, by: &str, op: &str, t: &str, id: &str) -> Result<(), String> {
        if matches!(op, "attach" | "detach") && crate::KEPT_BY_TASKS.contains(&t) {
            let let_through = ["a2a:Delivery", "a2a:RightsRequest", "a2a:Agent"]
                .iter()
                .filter(|of| self.is(id, of))
                .all(|of| crate::marks_a_task(&json!({ "on": op, "type": of, "typeName": t })));
            // like the kernel with the profiles of `tasks`: its own account puts them on and takes them off, a
            // worker (and an administrator, who may everything) takes them off
            let may = by == TASKS
                || self.admins.contains(by)
                || (op == "detach" && by == WORKER && t == OPEN);
            return match (let_through, may) {
                (false, _) => Err(err("a2a.read_only")),
                (_, false) => Err(err("rights.denied")),
                _ => Ok(()),
            };
        }
        // a hook that `module.ts` does not declare refuses nothing
        let at_object = |on: &str| {
            let types = self.objs.get(id).map(|o| o.types.as_slice());
            types.unwrap_or_default().iter().any(|x| hooked(x, on))
        };
        let runs = match op {
            "attach" => hooked(t, "create") || at_object("attach"),
            "detach" => hooked(t, "delete") || at_object("detach"),
            _ => hooked(t, op),
        };
        if !runs {
            return Ok(());
        }
        let never = t == "a2a:Founding"
            || t == "a2a:Hosting"
            || (t == "a2a:Decision" && op != "create" && op != "attach");
        // the before-hook itself decides at a delivery
        if op == "detach" && self.is(id, "a2a:Delivery") && !t.starts_with("a2a:") {
            let of_card = self
                .targets(id, "message")
                .iter()
                .any(|m| self.is(m, "a2a:Card"));
            return if of_card && by != self.carrier {
                Err(err("a2a.read_only"))
            } else {
                Ok(())
            };
        }
        let guarded = ["a2a:Agent", "a2a:RightsRequest", "a2a:Delivery"];
        let of_module = t.starts_with("a2a:")
            || (matches!(op, "attach" | "detach") && guarded.iter().any(|g| self.is(id, g)));
        if never || (of_module && by != self.carrier) {
            return Err(err("a2a.read_only"));
        }
        Ok(())
    }

    /// What the module `tasks` refuses at the task of another module's object: anybody else writing
    /// its role, and closing it while it has one.
    fn refuse_task(&self, by: &str, op: &Value, id: &str) -> Result<(), String> {
        let written = &op["types"]["tasks:Task"];
        if written.get("role").is_some() && by != self.carrier {
            return Err(err("tasks.role_reserved"));
        }
        let has_role = self
            .objs
            .get(id)
            .is_some_and(|o| o.attrs.contains_key("role"));
        if has_role && matches!(written["status"].as_str(), Some("done" | "cancelled")) {
            return Err(err("tasks.status_reserved"));
        }
        Ok(())
    }

    /// What the module `tasks` does after each step at a task: it keeps its mark on it while it is open
    /// or has a role, and takes the mark off with the task.
    fn mark(&mut self, id: &str, written: &mut BTreeSet<String>) -> Result<(), String> {
        let Some(o) = self.objs.get(id).filter(|_| !self.old_tasks) else {
            return Ok(());
        };
        let closed = matches!(
            o.attrs.get("status").and_then(Value::as_str),
            Some("done" | "cancelled")
        );
        let wanted = self.is(id, TASK) && (!closed || o.attrs.contains_key("role"));
        let op = match (wanted, self.is(id, OPEN)) {
            (true, false) => "attach",
            (false, true) => "detach",
            _ => return Ok(()),
        };
        let ops = json!([{ "op": op, "id": id, "type": OPEN }]);
        self.apply_ops(
            TASKS,
            &ops,
            &mut BTreeMap::new(),
            &mut BTreeMap::new(),
            written,
        )
    }

    fn apply_ops(
        &mut self,
        by: &str,
        ops: &Value,
        local: &mut BTreeMap<String, String>,
        created: &mut BTreeMap<String, String>,
        written: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        let list = ops.as_array().cloned().unwrap_or_default();
        for op in &list {
            let s = |k: &str| {
                op.get(k)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            match s("op").as_str() {
                "create" => {
                    let room = self.resolve(local, &s("room"));
                    if !self.objs.contains_key(&room) {
                        return Err(err("room.unknown"));
                    }
                    let types = op["types"].as_object().unwrap();
                    let mut all = Map::new();
                    for (t, attrs) in types {
                        self.refuse(by, "create", t, "")?;
                        // like the kernel: an assignment names its profile and carries no other type
                        if t == "base:Assignment" {
                            let Some(profile) = attrs.get("profile").and_then(Value::as_str) else {
                                return Err(err("value.required"));
                            };
                            if types.len() > 1 {
                                return Err(err("assignment.alone"));
                            }
                            if !self.may_grant(by, &room) {
                                return Err(err("rights.denied"));
                            }
                            if let Some(e) = self.refused_profiles.get(profile) {
                                return Err(e.clone());
                            }
                        }
                        all.extend(attrs.as_object().cloned().unwrap_or_default());
                    }
                    if self.module_code && types.contains_key("base:Assignment") {
                        all.insert("origin".into(), json!("module:a2a"));
                    }
                    self.unique(&all, "")?;
                    let id = self.add("", Value::Object(all), &[&room]);
                    self.objs.get_mut(&id).unwrap().types = types.keys().cloned().collect();
                    if types.contains_key("a2a:Message") {
                        self.to_freeze.insert(id.clone());
                    }
                    self.wrote(by, &id, "create", written);
                    self.mark(&id, written)?;
                    if let Some(r) = op.get("ref").and_then(Value::as_str) {
                        if local.contains_key(r) {
                            return Err(err("order.duplicate_ref"));
                        }
                        local.insert(r.into(), id.clone());
                        created.insert(r.into(), id);
                    }
                }
                "update" => {
                    let id = self.resolve(local, &s("id"));
                    self.found(by, &id, local)?;
                    self.frozen_check(&id)?;
                    // like the kernel: an update runs the hooks of every type of the object
                    let types = self.objs.get(&id).map(|o| o.types.clone());
                    for t in types.unwrap_or_default() {
                        let p = json!({ "type": t, "op": op });
                        let holds = by == self.carrier && crate::writes_nothing(&p);
                        if !holds && !crate::writes_foreign_parts_only(&p) {
                            self.refuse(by, "update", &t, &id)?;
                        }
                    }
                    self.refuse_task(by, op, &id)?;
                    for (t, attrs) in op["types"].as_object().unwrap() {
                        self.refuse(by, "update", t, &id)?;
                        let attrs = attrs.as_object().unwrap();
                        self.unique(attrs, &id)?;
                        let o = self
                            .objs
                            .get_mut(&id)
                            .ok_or_else(|| err("object.not_found"))?;
                        for (k, v) in attrs {
                            o.attrs.insert(k.clone(), v.clone());
                        }
                    }
                    self.wrote(by, &id, "update", written);
                    self.mark(&id, written)?;
                }
                "attach" => {
                    let id = self.resolve(local, &s("id"));
                    let t = s("type");
                    self.found(by, &id, local)?;
                    self.refuse(by, "attach", &t, &id)?;
                    self.frozen_check(&id)?;
                    let o = self
                        .objs
                        .get_mut(&id)
                        .ok_or_else(|| err("object.not_found"))?;
                    if o.types.contains(&t) {
                        return Err(err("type.already_attached"));
                    }
                    attributes_of(&t);
                    o.types.push(t.clone());
                    o.attrs
                        .extend(op["values"].as_object().cloned().unwrap_or_default());
                    self.wrote(by, &id, "attach", written);
                    self.changed.get_mut(&id).unwrap().attached.insert(t);
                    self.mark(&id, written)?;
                }
                "detach" => {
                    let id = self.resolve(local, &s("id"));
                    let t = s("type");
                    self.found(by, &id, local)?;
                    self.refuse(by, "detach", &t, &id)?;
                    self.frozen_check(&id)?;
                    // like the kernel: a type whose ends still hold links does not come off
                    let prefix = format!("{t}.");
                    if self
                        .links
                        .iter()
                        .any(|l| l.from == id && l.reference.starts_with(&prefix))
                    {
                        return Err(err("integrity.violated"));
                    }
                    let o = self
                        .objs
                        .get_mut(&id)
                        .ok_or_else(|| err("object.not_found"))?;
                    if !o.types.contains(&t) {
                        return Err(err("type.not_attached"));
                    }
                    o.types.retain(|x| *x != t);
                    for a in attributes_of(&t) {
                        o.attrs.remove(*a);
                    }
                    self.wrote(by, &id, "detach", written);
                    self.changed.get_mut(&id).unwrap().detached.insert(t);
                    self.mark(&id, written)?;
                }
                "text" => {
                    let id = self.resolve(local, &s("id"));
                    self.found(by, &id, local)?;
                    self.frozen_check(&id)?;
                    self.objs.get_mut(&id).unwrap().text = Some(s("content"));
                }
                "content" => {
                    let id = self.resolve(local, &s("id"));
                    self.found(by, &id, local)?;
                    self.frozen_check(&id)?;
                    let t = s("ticket");
                    if !t.starts_with("tk_") || self.used_tickets.contains(&t) {
                        return Err(err("ticket.invalid"));
                    }
                    self.used_tickets.insert(t.clone());
                    self.objs.get_mut(&id).unwrap().content = Some(t.len() as i64);
                }
                "place" | "remove" | "move" => {
                    // Stricter than the kernel on purpose. The kernel (0.12.6 to 0.12.8) looks room
                    // names up only when some `room` of the call is a name; a call with ids in
                    // every `room` and a name in `from` ends in `order.unknown_ref`. The module
                    // therefore names its room only in `create` and as the target of `move`.
                    let named = |r: &str| r == crate::rooms::MODULE_ROOM && !local.contains_key(r);
                    if (s("op") != "move" && named(&s("room")))
                        || op.get("from").and_then(Value::as_str).is_some_and(named)
                    {
                        return Err(err("order.unknown_ref"));
                    }
                    let id = self.resolve(local, &s("id"));
                    self.found(by, &id, local)?;
                    let room = self.resolve(local, &s("room"));
                    let from = op
                        .get("from")
                        .and_then(Value::as_str)
                        .map(|f| self.resolve(local, f));
                    let o = self
                        .objs
                        .get_mut(&id)
                        .ok_or_else(|| err("object.not_found"))?;
                    match s("op").as_str() {
                        "place" => {
                            if !o.rooms.contains(&room) {
                                o.rooms.push(room);
                            }
                        }
                        "remove" => {
                            if !o.rooms.contains(&room) {
                                return Err(err("object.not_in_room"));
                            }
                            if o.rooms.len() == 1 {
                                return Err(err("object.last_room"));
                            }
                            o.rooms.retain(|r| *r != room);
                        }
                        _ => {
                            let from = from.ok_or_else(|| err("move.from_required"))?;
                            if !o.rooms.contains(&from) {
                                return Err(err("object.not_in_room"));
                            }
                            if !o.rooms.contains(&room) {
                                o.rooms.push(room.clone());
                            }
                            if from != room {
                                o.rooms.retain(|r| *r != from);
                            }
                        }
                    }
                }
                "link" => {
                    let from = self.resolve(local, &s("from"));
                    let to = self.resolve(local, &s("to"));
                    let reference = s("reference");
                    self.found(by, &from, local)?;
                    if self.gone.contains(&to) {
                        return Err(err("object.deleted"));
                    }
                    // not at the account an assignment is for
                    if reference != "base:Assignment.holder" {
                        self.found(by, &to, local)?;
                    }
                    if reference.starts_with("a2a:") {
                        self.frozen_check(&from)?;
                    }
                    let t = reference.split('.').next().unwrap_or_default();
                    self.refuse(by, "link", t, &from)?;
                    if !self.objs.contains_key(&from) || !self.objs.contains_key(&to) {
                        return Err(err("object.not_found"));
                    }
                    let end = reverse(&reference);
                    // a part hangs at its whole as data of both, so a frozen whole takes no more
                    if self.is_part(&from) && forward(&reference) == "message" {
                        self.frozen_check(&to)?;
                    }
                    if end == "replacedBy" && !self.targets(&to, end).is_empty() {
                        return Err(err("integrity.violated"));
                    }
                    if (reference == "base:Assignment.holder"
                        || reference == "base:GroupMembership.member")
                        && let Some(e) = self.refused.get(&to)
                    {
                        return Err(e.clone());
                    }
                    self.link(&reference, &from, &to);
                    // the hook hears of both ends; the link is data of the holder alone
                    self.wrote(by, &from, "link", written);
                    self.note(by, &to, "link");
                }
                "unlink" => {
                    let id = self.resolve(local, &s("id"));
                    self.found(by, &id, local)?;
                    self.frozen_check(&id)?;
                    let end = s("end");
                    let o = self.objs.get(&id).ok_or_else(|| err("object.not_found"))?;
                    if !knows_end(o, &end) {
                        return Err(err("reference.unknown_end"));
                    }
                    let target = op
                        .get("target")
                        .and_then(Value::as_str)
                        .map(|t| self.resolve(local, t));
                    let ends = |l: &Link| {
                        l.from == id
                            && forward(&l.reference) == end
                            && target.as_ref().is_none_or(|t| *t == l.to)
                    };
                    for l in self.links.iter().filter(|l| ends(l)) {
                        let t = l.reference.split('.').next().unwrap_or_default();
                        self.refuse(by, "unlink", t, &id)?;
                    }
                    // locked also when there is nothing to end
                    self.lock(&id, written);
                    let (ended, kept) = std::mem::take(&mut self.links).into_iter().partition(ends);
                    self.links = kept;
                    let ended: Vec<Link> = ended;
                    if ended.is_empty() && target.is_some() {
                        return Err(err("reference.not_found"));
                    }
                    for l in &ended {
                        self.note(by, &id, "unlink");
                        self.note(by, &l.to, "unlink");
                    }
                }
                "delete" => {
                    let id = self.resolve(local, &s("id"));
                    self.found(by, &id, local)?;
                    let o = &self.objs[&id];
                    if self.is(&id, "base:Assignment") && !self.may_grant(by, &o.rooms[0]) {
                        return Err(err("rights.denied"));
                    }
                    for t in o.types.clone() {
                        self.refuse(by, "delete", &t, &id)?;
                    }
                    // like the kernel: a frozen object goes as a whole with its parts, a part of a
                    // frozen whole not on its own
                    if self.is_part(&id) {
                        self.frozen_check(&id)?;
                    }
                    let parts: Vec<String> = self
                        .links
                        .iter()
                        .filter(|l| l.to == id && self.is_part(&l.from))
                        .filter(|l| forward(&l.reference) == "message")
                        .map(|l| l.from.clone())
                        .collect();
                    for p in &parts {
                        self.objs.remove(p);
                        self.gone.insert(p.clone());
                        self.links.retain(|l| l.from != *p);
                    }
                    self.wrote(by, &id, "delete", written);
                    let types = self.objs.remove(&id).unwrap().types;
                    let c = self.changed.get_mut(&id).unwrap();
                    c.deleted = true;
                    c.carried = types;
                    // like the kernel: the links to it stay, only the records of rights end with it, and no
                    // hook hears of it at the other ends
                    self.links.retain(|l| {
                        l.from != id && !(l.to == id && ends_with_target(&l.reference))
                    });
                    self.gone.insert(id);
                }
                "freeze" => {
                    let id = self.resolve(local, &s("id"));
                    self.found(by, &id, local)?;
                    let o = &self.objs[&id];
                    for t in &o.types {
                        self.refuse(by, "freeze", t, &id)?;
                    }
                    self.to_freeze.insert(id);
                }
                other => panic!("unknown operation {other}"),
            }
        }
        Ok(())
    }

    /// Refuses a value of a unique attribute another object holds.
    fn unique(&self, attrs: &Map<String, Value>, id: &str) -> Result<(), String> {
        let Some(slot) = attrs.get("slot") else {
            return Ok(());
        };
        let taken = self
            .objs
            .iter()
            .any(|(other, o)| other != id && o.attrs.get("slot") == Some(slot));
        if taken {
            return Err(err("value.not_unique"));
        }
        Ok(())
    }

    /// Fails like the kernel for a writing function of the agent accounts: the person who asks
    /// has a token of their own, and a failure ends the operation.
    fn host_function(&mut self, name: &'static str, asks: bool) -> Result<(), String> {
        let e = match &self.fail {
            Some((f, e)) if *f == name => Some(e.clone()),
            _ if asks && self.browser => Some(err("agent.token_required")),
            _ => None,
        };
        match e {
            Some(e) => Err(self.fails(e)),
            None => Ok(()),
        }
    }

    fn fails(&mut self, e: String) -> String {
        self.failed.get_or_insert(e.clone());
        e
    }

    /// Whether a live object still points at a deleted one. A frozen one does not count, nor does the
    /// sponsor of an agent account, whom the kernel goes on naming.
    fn referenced(&self) -> bool {
        self.links.iter().any(|l| {
            self.gone.contains(&l.to)
                && l.reference != "base:AgentAccount.sponsor"
                && self.objs.get(&l.from).is_some_and(|o| !o.frozen)
        })
    }

    pub fn sponsor(&self, account: &str) -> Option<String> {
        self.links
            .iter()
            .find(|l| l.from == account && l.reference == "base:AgentAccount.sponsor")
            .map(|l| l.to.clone())
    }

    pub fn active(&self, account: &str) -> bool {
        self.objs[account].attrs.get("deactivated") != Some(&json!(true))
    }

    /// The agent redeems its code: it has a token from then on.
    pub fn redeem(&mut self, account: &str, code: &str) {
        let a = self.accounts.get_mut(account).unwrap();
        assert_eq!(a.code.as_deref(), Some(code), "the code is not valid");
        a.code = None;
        a.redeemed = true;
        a.tokens += 1;
    }

    /// Switches an account off or on, as `by` (`module`, `sponsor` or `admin`).
    pub fn switch(&mut self, account: &str, on: bool, by: &str) {
        let o = self.objs.get_mut(account).unwrap();
        o.attrs.insert("deactivated".into(), json!(!on));
        if on {
            o.attrs.remove("deactivatedBy");
        } else {
            o.attrs.insert("deactivatedBy".into(), json!(by));
        }
    }

    /// The end of a module operation (the open order): what was marked is frozen, local names
    /// end.
    pub fn commit(&mut self) {
        self.local.clear();
        self.changed.clear();
        self.locked.clear();
        self.txn += 1;
        for id in std::mem::take(&mut self.to_freeze) {
            if let Some(o) = self.objs.get_mut(&id) {
                o.frozen = true;
            }
        }
    }

    pub fn of_type(&self, t: &str) -> Vec<String> {
        self.objs
            .iter()
            .filter(|(_, o)| o.types.iter().any(|x| x == t))
            .map(|(id, _)| id.clone())
            .collect()
    }
}

/// A hook `module.ts` declares.
pub struct Hook {
    pub of: String,
    pub on: Vec<String>,
    pub end: Option<String>,
    pub phase: String,
    pub op: String,
}

/// The hooks at types, read from `module.ts` once.
pub fn hooks(phase: &str) -> impl Iterator<Item = &'static Hook> {
    static HOOKS: std::sync::OnceLock<Vec<Hook>> = std::sync::OnceLock::new();
    let all = HOOKS.get_or_init(|| {
        let field = |line: &str, name: &str| -> Vec<String> {
            let Some((_, rest)) = line.split_once(&format!(" {name}: ")) else {
                return Vec::new();
            };
            let list = match rest.strip_prefix('[') {
                Some(l) => l.split(']').next().unwrap(),
                None => rest.split(',').next().unwrap(),
            };
            let quoted = list.split('"').skip(1).step_by(2);
            quoted.map(String::from).collect()
        };
        let lines = include_str!("../../../i3cm/module.ts").lines();
        lines
            .filter(|l| l.starts_with("  { type: \""))
            .map(|l| Hook {
                of: field(l, "type").remove(0),
                on: field(l, "on"),
                end: field(l, "end").pop(),
                phase: field(l, "phase").remove(0),
                op: field(l, "op").remove(0),
            })
            .collect()
    });
    let phase = phase.to_string();
    all.iter().filter(move |h| h.phase == phase)
}

/// Whether `t` is `base:Account` and the type one of its subtypes.
fn is_account(of: &str, t: &str) -> bool {
    t == "base:Account" && of.starts_with("base:") && of.ends_with("Account")
}

/// The references of the kernel's records of rights, which end with the account or group.
fn ends_with_target(reference: &str) -> bool {
    matches!(
        reference,
        "base:Assignment.holder" | "base:GroupMembership.group" | "base:GroupMembership.member"
    )
}

/// Whether the module's before-hook runs at a type.
fn hooked(t: &str, on: &str) -> bool {
    hooks("before").any(|h| h.of == t && h.on.iter().any(|o| o == on))
}

/// Ends an operation as the kernel does: an error of an order or host function the module caught
/// still refuses it, then the transaction hook checks the end state, then it is committed. The
/// types and kinds are those `module.ts` declares. After the transaction hooks the kernel refuses an order that
/// deleted what a live object still points at.
///
/// Before that, the hooks of the phase `commit` run, and other than the transaction hooks they run as the
/// account that called the operation, whoever wrote the object. `tasks` before 0.8 has one that reads each
/// task written: it refuses a task the caller reads nothing of.
pub fn finish(w: &RefCell<World>) -> Result<(), String> {
    if let Some(e) = &w.borrow().failed {
        return Err(e.clone());
    }
    let changed = w.borrow().changed.clone();
    if w.borrow().old_tasks {
        let w = w.borrow();
        for (id, c) in changed.iter().filter(|(_, c)| !c.deleted) {
            let task = w.is(id, TASK) || c.detached.contains(TASK);
            let written = ["create", "update", "attach"];
            if task && written.iter().any(|k| c.kinds.contains(k)) && !w.reads(&w.requester, id) {
                return Err(err("object.not_found"));
            }
        }
    }
    let sys = Handle {
        w,
        me: w.borrow().carrier.clone(),
    };
    for Hook { of, on, .. } in hooks("transaction") {
        let t = of.as_str();
        let list: Vec<Value> = changed
            .iter()
            .filter(|(id, c)| {
                // a hook at a type also runs for its subtypes
                let w = w.borrow();
                let types = w.objs.get(*id).map_or(&c.carried, |o| &o.types);
                let of = types.iter().any(|x| x == t || is_account(x, t));
                of && on.iter().any(|k| c.kinds.contains(k.as_str()))
            })
            .map(|(id, c)| {
                let by: Vec<&String> = c.by.iter().collect();
                let by = if by.len() == 1 {
                    json!(by[0])
                } else {
                    json!(by)
                };
                let mut e = json!({ "id": id, "kinds": c.kinds, "deleted": c.deleted, "by": by });
                for (k, types) in [("attached", &c.attached), ("detached", &c.detached)] {
                    if !types.is_empty() {
                        e[k] = json!(types);
                    }
                }
                e
            })
            .collect();
        let pages = list.len().div_ceil(100);
        for (page, part) in list.chunks(100).enumerate() {
            crate::check::check(
                &sys,
                &json!({ "phase": "transaction", "type": t, "changed": part, "page": page + 1, "pages": pages }),
            )?;
        }
    }
    if w.borrow().referenced() {
        return Err(err("object.referenced"));
    }
    w.borrow_mut().commit();
    Ok(())
}

/// A handle on the world as one account.
pub struct Handle<'a> {
    pub w: &'a RefCell<World>,
    pub me: String,
}

impl Handle<'_> {
    fn matches(&self, id: &str, o: &Obj, filter: &str) -> bool {
        match filter {
            "key.exists()" => o.attrs.contains_key("key"),
            "sentAt.exists()" => o.attrs.contains_key("sentAt"),
            "_frozen = false" => !o.frozen,
            "" => true,
            "state = 'open'" => o.attrs.get("state") == Some(&json!("open")),
            "state = 'active'" => o.attrs.get("state") == Some(&json!("active")),
            // only a named filter follows a reference: the kernel refuses `empty()` at one in a free
            // expression (`query.path_not_allowed`), and here it is not known
            "@a2a:unbound" => {
                o.attrs.get("state") != Some(&json!("left"))
                    && self.w.borrow().targets(id, "account").is_empty()
            }
            "@a2a:released" => self.w.borrow().targets(id, "account").is_empty(),
            "account = %me" => self.w.borrow().targets(id, "account").contains(&self.me),
            f if f.starts_with("login = '") => {
                o.attrs.get("login").and_then(Value::as_str)
                    == f.strip_prefix("login = '")
                        .and_then(|x| x.strip_suffix('\''))
            }
            f if f.starts_with("role = '") || f.starts_with("profile = '") => {
                let (name, value) = f.split_once(" = ").unwrap();
                o.attrs.get(name).and_then(Value::as_str) == Some(value.trim_matches('\''))
            }
            other => panic!("filter not simulated: {other}"),
        }
    }
}

impl Host for Handle<'_> {
    fn me(&self) -> String {
        self.me.clone()
    }
    fn get(&self, id: &str) -> Result<Value, String> {
        let w = self.w.borrow();
        if w.deleted_here.contains(id) {
            return Ok(
                json!({ "id": id, "types": [{ "type": "base:PersonAccount" }], "deleted": true }),
            );
        }
        w.view(&self.me, id).ok_or_else(|| err("object.not_found"))
    }
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        let w = self.w.borrow();
        let sub = |o: &Obj| {
            o.types.iter().any(|x| x == t)
                || is_account(&o.types[0], t)
                || (t == "base:AgentAccount" && o.types[0] == "base:DroneAccount")
        };
        if let Some(eq) = filter.get("equals").and_then(Value::as_object) {
            let items: Vec<Value> = w
                .objs
                .iter()
                .filter(|(id, o)| sub(o) && w.reads(&self.me, id))
                .filter(|(_, o)| eq.iter().all(|(k, v)| o.attrs.get(k) == Some(v)))
                .filter_map(|(id, _)| w.view(&self.me, id))
                .collect();
            return Ok(json!(items));
        }
        let wh = filter.get("where").and_then(Value::as_str).unwrap_or("");
        let after = filter
            .get("after")
            .and_then(Value::as_str)
            .map(String::from);
        let limit = filter.get("limit").and_then(Value::as_u64).unwrap_or(100) as usize;
        let all: Vec<String> = w
            .objs
            .iter()
            .filter(|(id, o)| sub(o) && w.reads(&self.me, id))
            .filter(|(id, _)| after.as_ref().is_none_or(|a| id.as_str() > a.as_str()))
            .filter(|(id, o)| self.matches(id, o, wh))
            .map(|(id, _)| id.clone())
            .collect();
        let page: Vec<Value> = all
            .iter()
            .take(limit)
            .filter_map(|id| w.view(&self.me, id))
            .collect();
        let next = (all.len() > limit).then(|| all[limit - 1].clone());
        Ok(json!({ "items": page, "next": next }))
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        let w = self.w.borrow();
        if !w.reads(&self.me, id) && id != self.me {
            return Err(err("object.not_found"));
        }
        if !knows_end(&w.objs[id], end) {
            return Err(err("reference.unknown_end"));
        }
        Ok(w.targets(id, end)
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .filter(|x| w.reads(&self.me, x))
            .collect())
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        let mut w = self.w.borrow_mut();
        w.module_code = true;
        let r = w.apply_as(&self.me, ops);
        w.module_code = false;
        // as the component does it
        r.map_err(|e| crate::order_error(w.fails(e)))
    }
    fn text(&self, id: &str, _: &str) -> Result<String, String> {
        let w = self.w.borrow();
        if !w.reads(&self.me, id) {
            return Err(err("object.not_found"));
        }
        Ok(w.objs[id].text.clone().unwrap_or_default())
    }
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        let w = self.w.borrow();
        Ok(match art {
            "create@a2a:Founding" => id == w.a2a && w.holds(&self.me, "a2a:founder"),
            "create@a2a:Hosting" => id == w.a2a && w.holds(&self.me, "a2a:agentHost"),
            "create@base:GroupMembership" => id == w.root && w.admins.contains(&self.me),
            "read" => w.readable.contains(&(self.me.clone(), id.into())) || w.reads(&self.me, id),
            // for each type of the object, and for the one named
            "write" => w.objs.get(id).is_some_and(|o| {
                let account = |t: &String| is_account(t, "base:Account");
                w.admins.contains(&self.me)
                    || (w.account_writers.contains(&self.me) && o.types.iter().all(account))
            }),
            "write@base:AgentAccount" | "write@base:PersonAccount" => {
                let named = art.trim_start_matches("write@");
                w.objs
                    .get(id)
                    .is_some_and(|o| o.types.iter().any(|t| t == named))
                    && (w.admins.contains(&self.me) || w.account_writers.contains(&self.me))
            }
            // like the kernel, which takes no question about the right `grant`
            _ => return Err(err("module.bad_art")),
        })
    }
    fn upload(&self, ticket: &str) -> Result<Vec<u8>, String> {
        if ticket.starts_with("tk_") && !self.w.borrow().used_tickets.contains(ticket) {
            Ok(b"from a ticket".to_vec())
        } else {
            Err(err("ticket.invalid"))
        }
    }
    fn content_ticket(&self, id: &str) -> Result<String, String> {
        let w = self.w.borrow();
        if w.reads(&self.me, id) && w.objs[id].content.is_some() {
            Ok(format!("tk_copy_{id}"))
        } else {
            Err(err("object.not_found"))
        }
    }
    fn rooms(&self) -> Result<Value, String> {
        let w = self.w.borrow();
        Ok(json!({ "a2a": w.a2a, "a2a/agents": w.agents }))
    }
    fn now_ms(&self) -> Result<i64, String> {
        // every message has a time of its own, one second after the last
        let clock = &self.w.borrow().clock;
        clock.set(clock.get() + 1000);
        Ok(1_796_337_161_506 + clock.get())
    }
    fn create_agent_account(&self, name: &str, room: &str) -> Result<String, String> {
        let mut w = self.w.borrow_mut();
        w.host_function("create-agent-account", true)?;
        let person = w.requester.clone();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(w.fails(err("agent.bad_name")));
        }
        if !w.objs.contains_key(room) || !w.below(room, &w.a2a) {
            return Err(w.fails(err("agent.bad_room")));
        }
        if w.targets(&person, "sponsored").len() >= 20 {
            return Err(w.fails(err("agent.module_limit")));
        }
        let login = format!("agent:{}", w.next);
        let id = w.add(
            "base:AgentAccount",
            json!({ "login": login, "purpose": name, "origin": "module:a2a" }),
            &[room],
        );
        w.link("base:AgentAccount.sponsor", &id, &person);
        w.accounts.insert(id.clone(), Account::default());
        Ok(id)
    }
    fn issue_redeem_code(&self, account: &str, ttl_minutes: u32) -> Result<Value, String> {
        let mut w = self.w.borrow_mut();
        w.host_function("issue-redeem-code", true)?;
        assert!((1..=60).contains(&ttl_minutes));
        if w.sponsor(account).as_ref() != Some(&w.requester) {
            return Err(w.fails(err("agent.not_sponsor")));
        }
        if !w.active(account) {
            return Err(w.fails(err("agent.inactive")));
        }
        let secret = format!("secret-{}", w.id());
        w.accounts.get_mut(account).unwrap().code = Some(secret.clone());
        Ok(
            json!({ "invitation": "i", "secret": secret, "expires": format!("in {ttl_minutes} minutes") }),
        )
    }
    fn deactivate_account(&self, account: &str) -> Result<(), String> {
        let mut w = self.w.borrow_mut();
        w.host_function("deactivate-account", false)?;
        if w.active(account) {
            w.switch(account, false, "module");
        }
        Ok(())
    }
    fn revoke_tokens(&self, account: &str) -> Result<u32, String> {
        let mut w = self.w.borrow_mut();
        w.host_function("revoke-tokens", false)?;
        let a = w.accounts.get_mut(account).unwrap();
        a.code = None;
        Ok(std::mem::take(&mut a.tokens))
    }
    fn account_info(&self, account: &str) -> Result<Value, String> {
        let w = self.w.borrow();
        let a = w
            .accounts
            .get(account)
            .ok_or_else(|| err("agent.not_found"))?;
        Ok(json!({
            "account": account, "active": w.active(account), "sponsor": w.sponsor(account),
            "redeemedAt": a.redeemed.then_some("2026-12-03T22:32:42Z"), "attemptsAfterUse": 0,
            "tokens": a.tokens, "tokenExpires": (a.tokens > 0).then_some("2027-03-03T22:32:42Z"), "lastUsed": null,
        }))
    }
    fn set_sponsor(&self, account: &str, sponsor: &str) -> Result<(), String> {
        let mut w = self.w.borrow_mut();
        w.host_function("set-sponsor", true)?;
        if !w.guardians.contains(&w.requester) {
            return Err(w.fails(err_reason("rights.denied", "guardian")));
        }
        if !w.is(sponsor, "base:PersonAccount") || !w.active(sponsor) {
            return Err(w.fails(err("agent.bad_sponsor")));
        }
        w.links
            .retain(|l| !(l.from == account && l.reference == "base:AgentAccount.sponsor"));
        w.link("base:AgentAccount.sponsor", account, sponsor);
        w.accounts.get_mut(account).unwrap().code = None;
        Ok(())
    }
}
