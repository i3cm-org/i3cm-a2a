//! The upgrade from version 0.1 (everything in the room `a2a`, reading through conditions) to
//! team and mailbox rooms. Runs as the `upgrade` hook, as the module's carrier, in sections: each
//! call is one order of the kernel that writes at most [`SECTION_WEIGHT`] placements and looks at
//! a bounded number of objects, and answers `{"more": true, "state": …}` until it is done.
//!
//! Every step can be repeated: after a restart without `state` the hook begins again and skips
//! what is done, recognised by where an object lies, never by a record of its own:
//!
//! 1. Teams: a team still in `a2a` gets its team room, the group of its active members and the
//!    assignment `a2a:teamReader`; team and members move there, members get `teamName`.
//! 2. Members: a member that lies only in its team room gets its mailbox room (the member is
//!    placed there too) and the assignment `a2a:mailbox`. A member without an account (which
//!    0.1 never left) gets its mailbox room without an assignment and is counted as `orphans`.
//! 3. Messages: the links `senderAccount` and `Delivery.account` are ended, each delivery moves
//!    into its recipient's mailbox and the message is placed there; last, in one order, the
//!    message is placed in the sender's mailbox and taken out of `a2a`, and its attachments move
//!    their own placement from `a2a` into the sender's mailbox. A message counts as done
//!    when it lies in the sender's mailbox and no longer in `a2a` (the marker); one that lies in
//!    both is taken out of `a2a`. Large messages are split by recipient across sections.
//! 4. Freeze: when every message is done, each message not frozen yet is frozen with its parts.

use serde_json::{Value, json};

use crate::rooms::{self, MAILBOX, MODULE_ROOM, SECTION_WEIGHT, TEAM_READER};
use crate::{Host, all_ends, attr, first_ref, refs};

/// Objects one section looks at, at most (reads count against the order's deadline as well).
pub const OBJECTS_PER_SECTION: usize = 200;
/// Objects asked for per query page.
const PAGE: usize = 50;

const STEPS: [&str; 4] = ["teams", "members", "messages", "freeze"];

/// Where a run stands between sections.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    /// Index into the steps: teams, members, messages, freeze.
    pub step: usize,
    /// The last object of the step that is done; the next section goes on after it.
    pub after: Option<String>,
    /// A message done in part, and the index of the next delivery to move.
    pub message: Option<(String, usize)>,
    /// What the run did so far.
    pub stats: Stats,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stats {
    pub teams: u64,
    pub members: u64,
    pub messages: u64,
    pub cleaned: u64,
    pub frozen: u64,
    /// Members without an account: mailbox room without assignment.
    pub orphans: u64,
}

impl State {
    pub fn from_json(v: Option<&Value>) -> State {
        let Some(v) = v.filter(|v| v.is_object()) else {
            return State::default();
        };
        let n = |k: &str| {
            v.pointer(&format!("/stats/{k}"))
                .and_then(Value::as_u64)
                .unwrap_or(0)
        };
        State {
            step: v
                .get("step")
                .and_then(Value::as_str)
                .and_then(|s| STEPS.iter().position(|x| *x == s))
                .unwrap_or(0),
            after: v.get("after").and_then(Value::as_str).map(String::from),
            message: v.get("message").and_then(Value::as_str).map(|m| {
                (
                    m.to_string(),
                    v.get("next").and_then(Value::as_u64).unwrap_or(0) as usize,
                )
            }),
            stats: Stats {
                teams: n("teams"),
                members: n("members"),
                messages: n("messages"),
                cleaned: n("cleaned"),
                frozen: n("frozen"),
                orphans: n("orphans"),
            },
        }
    }

    pub fn to_json(&self) -> Value {
        let s = &self.stats;
        let mut v = json!({
            "step": STEPS.get(self.step).copied().unwrap_or("done"),
            "after": self.after,
            "stats": { "teams": s.teams, "members": s.members, "messages": s.messages, "cleaned": s.cleaned, "frozen": s.frozen, "orphans": s.orphans },
        });
        if let Some((m, next)) = &self.message {
            v["message"] = json!(m);
            v["next"] = json!(next);
        }
        v
    }
}

/// What one section may still do, and the local names given in its order so far. A section is
/// one order of the kernel: its local names hold across every call of `order`, so each one is
/// new.
struct Budget {
    weight: usize,
    objects: usize,
    names: usize,
}

impl Budget {
    fn new() -> Self {
        Budget {
            weight: 0,
            objects: 0,
            names: 0,
        }
    }
    /// A local name not used before in this section's order.
    fn name(&mut self, prefix: &str) -> String {
        self.names += 1;
        format!("{prefix}{}", self.names)
    }
    /// Whether `w` more placements fit. The first piece of work of a section always fits, so
    /// that a message heavier than a section still goes on.
    fn fits(&self, w: usize) -> bool {
        self.weight == 0 || self.weight + w <= SECTION_WEIGHT
    }
    fn full(&self) -> bool {
        self.weight >= SECTION_WEIGHT || self.objects >= OBJECTS_PER_SECTION
    }
}

/// One section of the upgrade. `p.state` is what the previous section answered (absent at the
/// start and after a restart).
pub fn migrate(sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let mut st = State::from_json(p.get("state"));
    let a2a = sys
        .rooms()?
        .get(MODULE_ROOM)
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or("the module's room a2a is missing in this tenant")?;
    let mut b = Budget::new();
    while st.step < STEPS.len() {
        let finished = match st.step {
            0 => teams(sys, &a2a, &mut st, &mut b)?,
            1 => members(sys, &a2a, &mut st, &mut b)?,
            2 => messages(sys, &a2a, &mut st, &mut b)?,
            _ => freeze(sys, &mut st, &mut b)?,
        };
        if !finished {
            return Ok(json!({ "more": true, "state": st.to_json() }));
        }
        st.step += 1;
        st.after = None;
        st.message = None;
        if b.full() {
            return Ok(json!({ "more": true, "state": st.to_json() }));
        }
    }
    Ok(json!({ "done": true, "stats": st.to_json()["stats"] }))
}

/// The next page of objects of a type after `after`, with their references.
fn page(
    sys: &dyn Host,
    t: &str,
    filter: &str,
    after: &Option<String>,
) -> Result<Vec<Value>, String> {
    let mut f = json!({ "where": filter, "references": true, "limit": PAGE });
    if let Some(a) = after {
        f["after"] = json!(a);
    }
    Ok(sys
        .query(t, &f)?
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}

fn id_of(o: &Value) -> String {
    o.get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn profile(sys: &dyn Host, name: &str) -> Result<String, String> {
    sys.query("base:Profile", &json!({ "equals": { "name": name } }))?
        .as_array()
        .and_then(|a| a.first())
        .and_then(|p| p.get("id"))
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| format!("profile {name} is missing in this tenant"))
}

/// Step 1. Answers whether the step is finished.
fn teams(sys: &dyn Host, a2a: &str, st: &mut State, b: &mut Budget) -> Result<bool, String> {
    let mut reader: Option<String> = None;
    loop {
        let items = page(sys, "a2a:Team", "key.exists()", &st.after)?;
        if items.is_empty() {
            return Ok(true);
        }
        for t in items {
            if b.full() {
                return Ok(false);
            }
            b.objects += 1;
            let id = id_of(&t);
            let full = sys.get(&id)?;
            if !rooms::rooms_of(&full).iter().any(|r| r == a2a) {
                st.after = Some(id);
                continue;
            }
            let members = all_ends(sys, &id, "members")?;
            let w = 1 + members.len();
            if !b.fits(w) {
                return Ok(false);
            }
            let reader = match &reader {
                Some(r) => r.clone(),
                None => {
                    let r = profile(sys, TEAM_READER)?;
                    reader = Some(r.clone());
                    r
                }
            };
            let key = attr(&full, "a2a:Team", "key")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let name = attr(&full, "a2a:Team", "name")
                .cloned()
                .unwrap_or(json!(key));
            let (tr, g, ar) = (b.name("tr"), b.name("g"), b.name("ar"));
            let mut ops = vec![
                rooms::room_op(&tr, &key, MODULE_ROOM),
                rooms::group_op(&g, &rooms::group_name(&key), &tr),
                json!({ "op": "move", "id": id, "room": tr, "from": MODULE_ROOM }),
            ];
            for m in &members {
                let mo = sys.get(m)?;
                b.objects += 1;
                ops.push(json!({ "op": "move", "id": m, "room": tr, "from": MODULE_ROOM }));
                ops.push(json!({ "op": "update", "id": m, "types": { "a2a:Member": { "teamName": name } } }));
                let active =
                    attr(&mo, "a2a:Member", "state").and_then(Value::as_str) == Some("active");
                if let (true, Some(acc)) = (active, first_ref(&mo, "account")) {
                    let gm = b.name("gm");
                    ops.extend(rooms::membership_ops(&gm, &g, &acc, &tr));
                }
            }
            ops.extend(rooms::assignment_ops(&ar, &reader, &g, &tr));
            sys.order(&Value::Array(ops))?;
            b.weight += w;
            st.stats.teams += 1;
            st.after = Some(id);
        }
    }
}

/// Step 2.
fn members(sys: &dyn Host, a2a: &str, st: &mut State, b: &mut Budget) -> Result<bool, String> {
    let mut mailbox: Option<String> = None;
    loop {
        let items = page(sys, "a2a:Member", "key.exists()", &st.after)?;
        if items.is_empty() {
            return Ok(true);
        }
        for m in items {
            if b.full() {
                return Ok(false);
            }
            b.objects += 1;
            let id = id_of(&m);
            let full = sys.get(&id)?;
            let here = rooms::rooms_of(&full);
            if here.len() != 1 {
                // in its team room and its mailbox already
                st.after = Some(id);
                continue;
            }
            if here.first().map(String::as_str) == Some(a2a) {
                return Err(format!("member {id} was not moved into its team room"));
            }
            if !b.fits(1) {
                return Ok(false);
            }
            let profile_id = match &mailbox {
                Some(p) => p.clone(),
                None => {
                    let p = profile(sys, MAILBOX)?;
                    mailbox = Some(p.clone());
                    p
                }
            };
            let key = attr(&full, "a2a:Member", "key")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let (mb, am) = (b.name("mb"), b.name("am"));
            let mut ops = vec![
                rooms::room_op(&mb, &key, &here[0]),
                json!({ "op": "place", "id": id, "room": mb }),
            ];
            // 0.1 always bound a member to an account; one without is kept and counted, so that
            // its messages still find a mailbox, but nobody reads that mailbox
            match first_ref(&full, "account") {
                Some(account) => ops.extend(rooms::assignment_ops(&am, &profile_id, &account, &mb)),
                None => st.stats.orphans += 1,
            }
            sys.order(&Value::Array(ops))?;
            b.weight += 1;
            st.stats.members += 1;
            st.after = Some(id);
        }
    }
}

/// The mailbox room of a member: the one room below its team room it lies in.
fn mailbox_of(sys: &dyn Host, member: &str) -> Result<String, String> {
    let m = sys.get(member)?;
    let team = first_ref(&m, "team").ok_or_else(|| format!("member {member} has no team"))?;
    let team_room = rooms::only_room(&sys.get(&team)?, &team)?;
    rooms::mailbox_below(sys, &m, member, &team_room)
}

/// Step 3.
fn messages(sys: &dyn Host, a2a: &str, st: &mut State, b: &mut Budget) -> Result<bool, String> {
    // a message done in part in the previous section comes first
    if let Some((id, next)) = st.message.clone()
        && !one_message(sys, a2a, &id, next, st, b)?
    {
        return Ok(false);
    }
    loop {
        let items = page(sys, "a2a:Message", "sentAt.exists()", &st.after)?;
        if items.is_empty() {
            return Ok(true);
        }
        for m in items {
            if b.full() {
                return Ok(false);
            }
            let id = id_of(&m);
            if !one_message(sys, a2a, &id, 0, st, b)? {
                return Ok(false);
            }
        }
    }
}

/// Moves one message from delivery `from` on; answers whether the message is done. When the
/// section is full, `st.message` names where to go on.
fn one_message(
    sys: &dyn Host,
    a2a: &str,
    id: &str,
    from: usize,
    st: &mut State,
    b: &mut Budget,
) -> Result<bool, String> {
    b.objects += 1;
    let m = sys.get(id)?;
    let here = rooms::rooms_of(&m);
    let sender = first_ref(&m, "sender").ok_or_else(|| format!("message {id} has no sender"))?;
    let own_box = mailbox_of(sys, &sender)?;
    let in_a2a = here.iter().any(|r| r == a2a);
    let in_sender = here.contains(&own_box);
    let done = |st: &mut State| {
        st.after = Some(id.to_string());
        st.message = None;
        Ok(true)
    };
    if in_sender && !in_a2a {
        return done(st);
    }
    if in_sender {
        // left by an interrupted run of an earlier version of this hook
        let mut ops = attachments_out_of_a2a(sys, a2a, &m, &own_box, b)?;
        ops.push(json!({ "op": "remove", "id": id, "room": MODULE_ROOM }));
        sys.order(&Value::Array(ops))?;
        b.weight += 1;
        st.stats.cleaned += 1;
        return done(st);
    }
    let parts = refs(&m, "attachments").len();
    let deliveries = all_ends(sys, id, "deliveries")?;
    let step = 1 + parts;
    let mut ops = Vec::new();
    if from == 0 && !refs(&m, "senderAccount").is_empty() {
        ops.push(json!({ "op": "unlink", "id": id, "end": "senderAccount" }));
    }
    let mut spent = 0;
    // the first piece of a section always fits, so that a message heavier than a section goes on
    let fits = |b: &Budget, spent: usize, w: usize| {
        (b.weight == 0 && spent == 0) || b.weight + w <= SECTION_WEIGHT
    };
    for (i, d) in deliveries.iter().enumerate().skip(from) {
        if !fits(b, spent, spent + step) {
            if !ops.is_empty() {
                sys.order(&Value::Array(ops))?;
            }
            b.weight += spent;
            st.message = Some((id.to_string(), i));
            return Ok(false);
        }
        let dobj = sys.get(d)?;
        b.objects += 1;
        let recipient = first_ref(&dobj, "recipient")
            .ok_or_else(|| format!("delivery {d} has no recipient"))?;
        let rbox = mailbox_of(sys, &recipient)?;
        if !refs(&dobj, "account").is_empty() {
            ops.push(json!({ "op": "unlink", "id": d, "end": "account" }));
        }
        let drooms = rooms::rooms_of(&dobj);
        if drooms.iter().any(|r| r == a2a) {
            ops.push(json!({ "op": "move", "id": d, "room": rbox, "from": MODULE_ROOM }));
        } else if !drooms.contains(&rbox) {
            ops.push(json!({ "op": "place", "id": d, "room": rbox }));
        }
        if !here.contains(&rbox) {
            ops.push(json!({ "op": "place", "id": id, "room": rbox }));
        }
        spent += step;
    }
    if !fits(b, spent, spent + step) {
        if !ops.is_empty() {
            sys.order(&Value::Array(ops))?;
        }
        b.weight += spent;
        st.message = Some((id.to_string(), deliveries.len()));
        return Ok(false);
    }
    // the attachments of 0.1 lie in `a2a` of their own: that placement moves into the sender's
    // mailbox, as new attachments have it
    ops.extend(attachments_out_of_a2a(sys, a2a, &m, &own_box, b)?);
    // the marker: in the sender's mailbox and out of `a2a`, in the same order
    ops.push(json!({ "op": "place", "id": id, "room": own_box }));
    ops.push(json!({ "op": "remove", "id": id, "room": MODULE_ROOM }));
    sys.order(&Value::Array(ops))?;
    b.weight += spent + step;
    st.stats.messages += 1;
    done(st)
}

/// Moves for the attachments of a message that lie in `a2a`: into the sender's mailbox. An
/// attachment not in `a2a` (moved before, or never there) is left as it is.
fn attachments_out_of_a2a(
    sys: &dyn Host,
    a2a: &str,
    m: &Value,
    own_box: &str,
    b: &mut Budget,
) -> Result<Vec<Value>, String> {
    let mut ops = Vec::new();
    for a in refs(m, "attachments") {
        b.objects += 1;
        if rooms::rooms_of(&sys.get(&a)?).iter().any(|r| r == a2a) {
            ops.push(json!({ "op": "move", "id": a, "room": own_box, "from": MODULE_ROOM }));
        }
    }
    Ok(ops)
}

/// Step 4: every message lies in its mailboxes now; freeze those not frozen yet. Freezing takes
/// effect at the end of the order, so within a section the cursor keeps a message from coming
/// twice; after a restart the frozen ones are out of the filter.
fn freeze(sys: &dyn Host, st: &mut State, b: &mut Budget) -> Result<bool, String> {
    loop {
        let items = page(sys, "a2a:Message", "_frozen = false", &st.after)?;
        if items.is_empty() {
            return Ok(true);
        }
        let mut ops = Vec::new();
        let mut last = None;
        for m in &items {
            if b.full() {
                break;
            }
            b.objects += 1;
            b.weight += 1;
            let id = id_of(m);
            ops.push(json!({ "op": "freeze", "id": id }));
            last = Some(id);
        }
        if !ops.is_empty() {
            st.stats.frozen += ops.len() as u64;
            sys.order(&Value::Array(ops))?;
            st.after = last;
        }
        if b.full() {
            return Ok(false);
        }
    }
}
