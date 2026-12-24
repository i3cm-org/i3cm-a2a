//! A small simulation of a tenant for the tests: objects in rooms, links, assignments at rooms,
//! group memberships, freezing at the end of an operation, and reading by rights. It knows only
//! what the module uses, and decides reads the way the kernel's rules describe them: a right of a
//! profile assigned at room R covers what lies in R or below; a part lies where its whole lies.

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
    pub next: u64,
    pub carrier: String,
    pub a2a: String,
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
}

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
        "base:GroupMembership.group" => "memberships",
        "base:GroupMembership.member" => "groupMemberships",
        "base:Assignment.holder" => "assignments",
        other => panic!("unknown reference {other}"),
    }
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

impl World {
    pub fn new() -> World {
        let mut w = World::default();
        w.root = w.add("base:Room", json!({ "name": "root" }), &[]);
        let root = w.root.clone();
        w.a2a = w.add("base:Room", json!({ "name": "a2a" }), &[&root]);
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
        for l in &self.links {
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

    /// The rooms an object lies in, its whole's included.
    pub fn placements(&self, id: &str) -> Vec<String> {
        let mut out = self
            .objs
            .get(id)
            .map(|o| o.rooms.clone())
            .unwrap_or_default();
        if self.is(id, "a2a:Attachment") {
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

    pub fn reads(&self, account: &str, id: &str) -> bool {
        if account == self.carrier {
            return self.objs.contains_key(id);
        }
        let Some(o) = self.objs.get(id) else {
            return false;
        };
        if o.types[0].starts_with("base:") {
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
                if profile_reads(&pname).contains(&o.types[0].as_str()) && places.contains(&at) {
                    return true;
                }
            }
        }
        false
    }

    pub fn view(&self, account: &str, id: &str) -> Option<Value> {
        if !self.reads(account, id) {
            return None;
        }
        let o = &self.objs[id];
        let mut references = Map::new();
        for l in &self.links {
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
        Some(json!({
            "id": id,
            "types": o.types.iter().map(|t| json!({ "type": t })).collect::<Vec<_>>(),
            "parts": o.types.iter().map(|t| json!({ "type": t, "attributes": o.attrs })).collect::<Vec<_>>(),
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
            || (self.is(id, "a2a:Attachment")
                && self
                    .targets(id, "message")
                    .iter()
                    .any(|m| self.objs[m].frozen));
        if frozen {
            return Err(err("object.frozen"));
        }
        Ok(())
    }

    pub fn apply(&mut self, ops: &Value) -> Result<Value, String> {
        self.orders += 1;
        if self.crash_at == Some(self.orders) {
            return Err(self.crash_with.clone().unwrap_or_else(|| err("test.crash")));
        }
        let mut local = std::mem::take(&mut self.local);
        let mut created = BTreeMap::new();
        let r = self.apply_ops(ops, &mut local, &mut created);
        self.local = local;
        r.map(|_| Value::Object(created.into_iter().map(|(k, v)| (k, json!(v))).collect()))
    }

    fn apply_ops(
        &mut self,
        ops: &Value,
        local: &mut BTreeMap<String, String>,
        created: &mut BTreeMap<String, String>,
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
                    let (t, attrs) = types.iter().next().unwrap();
                    if t == "a2a:Founding" {
                        return Err(err("a2a.read_only"));
                    }
                    // like the kernel: an assignment names its profile and carries no other type
                    if t == "base:Assignment"
                        && (types.len() > 1 || !attrs.get("profile").is_some_and(Value::is_string))
                    {
                        return Err(err("value.required"));
                    }
                    let id = self.add(t, attrs.clone(), &[&room]);
                    if t == "a2a:Message" {
                        self.to_freeze.insert(id.clone());
                    }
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
                    self.frozen_check(&id)?;
                    let o = self
                        .objs
                        .get_mut(&id)
                        .ok_or_else(|| err("object.not_found"))?;
                    for (_, attrs) in op["types"].as_object().unwrap() {
                        for (k, v) in attrs.as_object().unwrap() {
                            o.attrs.insert(k.clone(), v.clone());
                        }
                    }
                }
                "text" => {
                    let id = self.resolve(local, &s("id"));
                    self.frozen_check(&id)?;
                    self.objs.get_mut(&id).unwrap().text = Some(s("content"));
                }
                "content" => {
                    let id = self.resolve(local, &s("id"));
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
                    if reference.starts_with("a2a:") {
                        self.frozen_check(&from)?;
                    }
                    reverse(&reference);
                    if (reference == "base:Assignment.holder"
                        || reference == "base:GroupMembership.member")
                        && let Some(e) = self.refused.get(&to)
                    {
                        return Err(e.clone());
                    }
                    self.link(&reference, &from, &to);
                }
                "unlink" => {
                    let id = self.resolve(local, &s("id"));
                    self.frozen_check(&id)?;
                    let end = s("end");
                    self.links
                        .retain(|l| !(l.from == id && forward(&l.reference) == end));
                }
                "delete" => {
                    let id = self.resolve(local, &s("id"));
                    self.frozen_check(&id)?;
                    self.objs.remove(&id);
                    self.links.retain(|l| l.from != id && l.to != id);
                }
                "freeze" => {
                    let id = self.resolve(local, &s("id"));
                    self.to_freeze.insert(id);
                }
                other => panic!("unknown operation {other}"),
            }
        }
        Ok(())
    }

    /// The end of a module operation (the open order): what was marked is frozen, local names
    /// end.
    pub fn commit(&mut self) {
        self.local.clear();
        for id in std::mem::take(&mut self.to_freeze) {
            if let Some(o) = self.objs.get_mut(&id) {
                o.frozen = true;
            }
        }
    }

    pub fn of_type(&self, t: &str) -> Vec<String> {
        self.objs
            .iter()
            .filter(|(_, o)| o.types[0] == t)
            .map(|(id, _)| id.clone())
            .collect()
    }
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
            "state = 'open'" => o.attrs.get("state") == Some(&json!("open")),
            "account = %me" => self.w.borrow().targets(id, "account").contains(&self.me),
            f if f.starts_with("login = '") => {
                o.attrs.get("login").and_then(Value::as_str)
                    == f.strip_prefix("login = '")
                        .and_then(|x| x.strip_suffix('\''))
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
        self.w
            .borrow()
            .view(&self.me, id)
            .ok_or_else(|| err("object.not_found"))
    }
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        let w = self.w.borrow();
        let sub = |o: &Obj| {
            o.types[0] == t
                || (t == "base:Account" && o.types[0].ends_with("Account"))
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
        Ok(w.targets(id, end)
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .filter(|x| w.reads(&self.me, x))
            .collect())
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.w.borrow_mut().apply(ops)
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
            "write" => w.admins.contains(&self.me) && w.objs.contains_key(id),
            _ => false,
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
        Ok(json!({ "a2a": self.w.borrow().a2a }))
    }
    fn now_ms(&self) -> Result<i64, String> {
        Ok(1_796_337_162_506)
    }
}
