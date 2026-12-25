//! Cards: messages that put structured questions, or a piece of information, to one person, and the
//! answers to them.
//!
//! A card is a message that also carries `a2a:Card`; its questions are parts of the message, and an
//! answer is a part of the message that answers. All of them freeze when they are sent, so no state
//! is written at them: a question is answered once an answer points at it, a card is replaced once
//! another card does. While a question is open, the recipient's delivery carries a task of the module
//! `tasks`. Every operation that changes this writes the delivery, and first the recipient's member,
//! with the versions it has read: of two at the same time one is refused. What such an operation relies
//! on it reads after those versions, the member first, then the delivery, then the rest: whatever
//! changes later gives them other versions, and the order is refused with `a2a.changed`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use crate::requests::{self, TASK};
use crate::rooms::{self, MAILBOX};
use crate::rules::{self, Limits, Peer};
use crate::{
    ACTIVE, Deliver, Draft, Host, LEFT, Me, Part, active_member, active_peers, agents, all_ends,
    attr, attr_str, bad, error, first_ref, has_type, members_of, now, own_member, param_str,
    query_all, readable_own_member, recipients, refs, required, text_param,
};

pub const CARD: &str = "a2a:Card";
pub const QUESTION: &str = "a2a:CardQuestion";
pub const ANSWER: &str = "a2a:Answer";
pub const DELIVERY: &str = "a2a:Delivery";
const MESSAGE: &str = "a2a:Message";

/// Kinds of a card.
pub const ASKS: &str = "question";
pub const INFO: &str = "info";

const KEY_CHARS: usize = 64;
const TOPICS: usize = 10;
const TOPIC_CHARS: usize = 64;
const RANK_MAX: u64 = 100;
const BLOCKS_CHARS: usize = 500;
const REVIEWED_BY_CHARS: usize = 100;
const COPIES: usize = 10;
const QUESTIONS: usize = 20;
const QUESTION_KEY_CHARS: usize = 16;
const QUESTION_CHARS: usize = 500;
const BACKGROUND_CHARS: usize = 4000;
const EXAMPLE_CHARS: usize = 2000;
const OPTIONS_MIN: usize = 2;
const OPTIONS_MAX: usize = 8;
const OPTION_CHARS: usize = 1000;
const ANSWER_CHARS: usize = 4000;

// ---------------------------------------------------------------------------------------------
// Errors and warnings

fn bad_card(field: &str, question: Option<usize>, why: &str) -> String {
    let mut params = json!({ "field": field, "why": why });
    if let Some(q) = question {
        params["question"] = json!(q);
    }
    error(
        "a2a.bad_card",
        422,
        "the card does not have the required form",
        "params names the field, the question (counted from 1) and what is wrong with it; nothing was sent.",
        params,
    )
}

fn wrong_recipient(why: &str) -> String {
    error(
        "a2a.card_recipient",
        422,
        "this card cannot go to this recipient",
        "A card goes to one other active member of your team that is a person; one that replaces another goes to the same person.",
        json!({ "why": why }),
    )
}

fn unknown_card(id: &str) -> String {
    error(
        "a2a.unknown_card",
        404,
        "no card with this id that you may handle",
        "Call a2a:cards for the cards you received or sent.",
        json!({ "card": id }),
    )
}

fn card_replaced(card: &str, by: &str) -> String {
    error(
        "a2a.card_replaced",
        409,
        "this card was replaced or withdrawn",
        "params.replaced_by names the card that took its place.",
        json!({ "card": card, "replaced_by": by }),
    )
}

fn bad_answer(question: Option<&str>, why: &str) -> String {
    let mut params = json!({ "why": why });
    if let Some(q) = question {
        params["question"] = json!(q);
    }
    let hint = if why == "empty" {
        "Give a choice or a text. To ask back instead of answering, send a message with query: true."
    } else {
        "Call a2a:card for the questions and their options; nothing was sent."
    };
    error(
        "a2a.bad_answer",
        422,
        "the answer does not fit the card",
        hint,
        params,
    )
}

fn warning(id: &str, description: &str, hint: &str) -> Value {
    json!({ "warning_id": id, "description": description, "hint": hint })
}

fn asker_left() -> Value {
    warning(
        "a2a.asker_left",
        "whoever sent the card has left the team and does not get this message",
        "What you wrote is kept with the card.",
    )
}

fn copy_reader_left(name: &str) -> Value {
    warning(
        "a2a.copy_reader_left",
        &format!("{name} was to get the answers as well, but has left the team"),
        "Send the answer to somebody else if it matters.",
    )
}

fn recipient_left() -> Value {
    warning(
        "a2a.recipient_left",
        "the recipient has left the team: the card is recorded, but reaches nobody",
        "Ask somebody else with a new card.",
    )
}

// ---------------------------------------------------------------------------------------------
// Cards as the carrier reads them

/// The delivery of a card.
pub struct Delivered {
    pub id: String,
    pub recipient: String,
    pub state: String,
    /// Whether it carries the task of the open card.
    pub task: bool,
    /// Every type it carries.
    pub types: Vec<String>,
    pub version: Value,
}

impl Delivered {
    fn of(id: &str, d: &Value) -> Delivered {
        Delivered {
            id: id.to_string(),
            recipient: first_ref(d, "recipient").unwrap_or_default(),
            state: attr_str(d, DELIVERY, "state"),
            task: has_type(d, TASK) && attr_str(d, TASK, "role") == MAILBOX,
            types: d["types"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| t["type"].as_str().map(String::from))
                .collect(),
            version: d["_version"].clone(),
        }
    }

    /// The operations that write the delivery: with `handled_at` an open one becomes handled,
    /// without only its version changes; `task_off` takes its task off.
    pub fn update_ops(&self, handled_at: Option<&str>, task_off: bool) -> Vec<Value> {
        let values = match handled_at {
            Some(at) if self.state == "open" => json!({ "state": "handled", "handledAt": at }),
            _ => json!({}),
        };
        let mut ops = vec![json!({ "op": "update", "id": self.id, "types": { DELIVERY: values } })];
        if task_off && self.task {
            ops.extend(requests::task_off(&self.id));
        }
        ops
    }
}

/// A question of a card.
pub struct Question {
    pub id: String,
    pub key: String,
    pub position: i64,
    pub question: String,
    pub options: Vec<String>,
    pub recommendation: String,
    /// Background and example are there.
    pub explained: bool,
    pub answered: bool,
}

/// A card with what the objects around it say about its state.
pub struct Card {
    pub id: String,
    pub message: Value,
    pub key: String,
    pub kind: String,
    pub subject: String,
    pub team: String,
    pub sender: String,
    pub copy_to: Vec<String>,
    pub replaces: Option<String>,
    pub replaced_by: Option<String>,
    /// In their order in the card.
    pub questions: Vec<Question>,
    /// Every delivery; a card has one, or none when its recipient had left before.
    pub deliveries: Vec<Delivered>,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect()
}

/// Reads a card as the carrier; `None` for anything that is no card. The deliveries come first, with
/// their versions, and what may change beside them only then: whether another card took its place, and
/// which questions are answered. The rest of a message is frozen.
pub fn load(sys: &dyn Host, id: &str) -> Result<Option<Card>, String> {
    let Some(m) = sys.get(id).ok().filter(|o| has_type(o, CARD)) else {
        return Ok(None);
    };
    let mut deliveries = Vec::new();
    for d in refs(&m, "deliveries") {
        deliveries.push(Delivered::of(&d, &sys.get(&d)?));
    }
    let replaced_by = sys.ends(id, "replacedBy", 0, 1)?.into_iter().next();
    let mut questions = Vec::new();
    for q in refs(&m, "questions") {
        let o = sys.get(&q)?;
        let text = |name: &str| attr_str(&o, QUESTION, name);
        questions.push(Question {
            answered: !sys.ends(&q, "answers", 0, 1)?.is_empty(),
            key: text("key"),
            position: attr(&o, QUESTION, "position")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            question: text("question"),
            options: strings(attr(&o, QUESTION, "options")),
            recommendation: text("recommendation"),
            explained: !text("background").is_empty() && !text("example").is_empty(),
            id: q,
        });
    }
    questions.sort_by_key(|q| q.position);
    Ok(Some(Card {
        id: id.to_string(),
        key: attr_str(&m, CARD, "key"),
        kind: attr_str(&m, CARD, "kind"),
        subject: attr_str(&m, MESSAGE, "subject"),
        team: first_ref(&m, "team").unwrap_or_default(),
        sender: first_ref(&m, "sender").unwrap_or_default(),
        copy_to: refs(&m, "copyTo"),
        replaces: first_ref(&m, "replaces"),
        replaced_by,
        questions,
        deliveries,
        message: m,
    }))
}

impl Card {
    /// The delivery of a card that has exactly one.
    pub fn delivery(&self) -> Option<&Delivered> {
        match self.deliveries.as_slice() {
            [d] => Some(d),
            _ => None,
        }
    }

    fn open(&self) -> impl Iterator<Item = &Question> {
        self.questions.iter().filter(|q| !q.answered)
    }

    /// Whether questions wait for an answer: asked, not replaced, and one of them open.
    pub fn is_open(&self) -> bool {
        self.kind == ASKS && self.replaced_by.is_none() && self.open().next().is_some()
    }

    /// The state everybody who reads the card may know. A piece of information has none here: that
    /// its recipient has dealt with it is for the recipient alone.
    fn state(&self, sys: &dyn Host) -> Result<Option<&'static str>, String> {
        if let Some(by) = &self.replaced_by {
            let info = attr_str(&sys.get(by)?, CARD, "kind") == INFO;
            return Ok(Some(if info && self.kind == ASKS {
                "withdrawn"
            } else {
                "replaced"
            }));
        }
        Ok((self.kind == ASKS).then_some(if self.is_open() { "open" } else { "answered" }))
    }

    /// Puts the updates at the recipient's member and at the card's delivery in front of a message
    /// of the recipient. With `done` no question is left: the task comes off, and the card is handled.
    pub(crate) fn settle(&self, draft: &mut Draft, done: bool) -> Result<(), String> {
        let d = self.delivery().ok_or_else(|| unknown_card(&self.id))?;
        let me = draft.me;
        draft.first.push(agents::touch(&me.id, ACTIVE));
        draft
            .first
            .extend(d.update_ops(done.then_some(draft.sent_at), done));
        draft.expected.push((me.id.clone(), me.version.clone()));
        draft.expected.push((d.id.clone(), d.version.clone()));
        Ok(())
    }
}

/// The deliveries of a member that carry the task of an open card, in the order of their ids. Asked by
/// the role, so the cost follows what is open.
pub fn open_tasks_of(sys: &dyn Host, member: &str) -> Result<Vec<Delivered>, String> {
    let mut out: Vec<Delivered> = open_tasks(sys)?
        .iter()
        .filter(|d| first_ref(d, "recipient").as_deref() == Some(member))
        .map(|d| Delivered::of(param_str(d, "id").unwrap_or_default(), d))
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// The deliveries with the task of an open card, as far as the handle reads them.
fn open_tasks(h: &dyn Host) -> Result<Vec<Value>, String> {
    query_all(
        h,
        TASK,
        json!({ "where": format!("role = '{MAILBOX}'"), "references": true, "limit": 500 }),
    )
}

// ---------------------------------------------------------------------------------------------
// The form of a card

/// A question as sent.
struct Asked {
    key: String,
    question: String,
    background: String,
    example: String,
    options: Vec<String>,
    recommendation: String,
}

/// What a card says, checked.
struct Content {
    subject: String,
    /// The text the sender gave, without the generated rest.
    body: String,
    key: String,
    kind: String,
    topics: Vec<String>,
    rank: u64,
    blocks: Option<String>,
    reviewed_by: Option<String>,
    document_id: Option<String>,
    copy_to: Vec<Peer>,
    questions: Vec<Asked>,
}

/// A text field: absent or blank is `None`.
fn card_field(
    o: &Value,
    field: &str,
    question: Option<usize>,
    max: usize,
    one_line: bool,
) -> Result<Option<String>, String> {
    match o.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => {
            rules::card_text(s, max, one_line).map_err(|why| bad_card(field, question, why))?;
            Ok(Some(s.clone()))
        }
        Some(_) => Err(bad_card(field, question, "bad_format")),
    }
}

/// A list of one-line texts, each of them once.
fn card_list(
    o: &Value,
    field: &str,
    question: Option<usize>,
    max: usize,
    max_chars: usize,
) -> Result<Vec<String>, String> {
    let wrong = |why: &str| bad_card(field, question, why);
    let list = match o.get(field) {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(a)) => a,
        Some(_) => return Err(wrong("bad_format")),
    };
    if list.len() > max {
        return Err(wrong("too_many"));
    }
    let mut out: Vec<String> = Vec::new();
    for v in list {
        let s = v.as_str().ok_or_else(|| wrong("bad_format"))?;
        if s.trim().is_empty() {
            return Err(wrong("missing"));
        }
        rules::card_text(s, max_chars, true).map_err(wrong)?;
        if out.iter().any(|x| x == s) {
            return Err(wrong("duplicate"));
        }
        out.push(s.to_string());
    }
    Ok(out)
}

fn card_key(o: &Value, question: Option<usize>, max: usize) -> Result<Option<String>, String> {
    let key = card_field(o, "key", question, max, true)?;
    if key.as_deref().is_some_and(|k| !rules::is_card_key(k)) {
        return Err(bad_card("key", question, "bad_format"));
    }
    Ok(key)
}

fn asked(p: &Value, kind: &str) -> Result<Vec<Asked>, String> {
    let wrong = |why: &str| bad_card("questions", None, why);
    let list = match p.get("questions") {
        None | Some(Value::Null) => &Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => return Err(wrong("bad_format")),
    };
    if kind == INFO {
        return if list.is_empty() {
            Ok(Vec::new())
        } else {
            Err(wrong("not_for_info"))
        };
    }
    if list.is_empty() {
        return Err(wrong("too_few"));
    }
    if list.len() > QUESTIONS {
        return Err(wrong("too_many"));
    }
    let mut out: Vec<Asked> = Vec::new();
    for (i, q) in list.iter().enumerate() {
        let n = i + 1;
        if !q.is_object() {
            return Err(bad_card("questions", Some(n), "bad_format"));
        }
        let needed = |field: &str, max: usize, one_line: bool| {
            card_field(q, field, Some(n), max, one_line)?
                .ok_or_else(|| bad_card(field, Some(n), "missing"))
        };
        let key = card_key(q, Some(n), QUESTION_KEY_CHARS)?.unwrap_or_else(|| n.to_string());
        if out.iter().any(|x| x.key == key) {
            return Err(bad_card("key", Some(n), "duplicate"));
        }
        let question = needed("question", QUESTION_CHARS, true)?;
        let background = needed("background", BACKGROUND_CHARS, false)?;
        let example = needed("example", EXAMPLE_CHARS, false)?;
        let options = card_list(q, "options", Some(n), OPTIONS_MAX, OPTION_CHARS)?;
        if options.len() < OPTIONS_MIN {
            return Err(bad_card("options", Some(n), "too_few"));
        }
        let recommendation = needed("recommendation", OPTION_CHARS, true)?;
        if !options.contains(&recommendation) {
            return Err(bad_card("recommendation", Some(n), "not_an_option"));
        }
        out.push(Asked {
            key,
            question,
            background,
            example,
            options,
            recommendation,
        });
    }
    Ok(out)
}

/// Reads and checks the fields of a card. `recipient` is the member it goes to.
fn content(
    caller: &dyn Host,
    p: &Value,
    me: &str,
    recipient: &str,
    members: &[Peer],
) -> Result<Content, String> {
    let limits = Limits::default();
    let key = card_key(p, None, KEY_CHARS)?.ok_or_else(|| bad_card("key", None, "missing"))?;
    let kind = match p.get("kind") {
        None | Some(Value::Null) => return Err(bad_card("kind", None, "missing")),
        Some(k) => k
            .as_str()
            .filter(|k| [ASKS, INFO].contains(k))
            .ok_or_else(|| bad_card("kind", None, "bad_format"))?
            .to_string(),
    };
    let subject = rules::subject(required(p, "subject")?, &limits)?;
    let body = text_param(caller, p, "body", "bodyUpload", limits.body_bytes)?.unwrap_or_default();
    rules::body(&body, &limits)?;
    if kind == INFO && body.trim().is_empty() {
        return Err(bad_card("body", None, "missing"));
    }
    let topics = card_list(p, "topics", None, TOPICS, TOPIC_CHARS)?;
    let rank = match p.get("rank") {
        None | Some(Value::Null) => 0,
        Some(r) => r
            .as_u64()
            .filter(|r| *r <= RANK_MAX)
            .ok_or_else(|| bad_card("rank", None, "bad_format"))?,
    };
    let blocks = card_field(p, "blocks", None, BLOCKS_CHARS, false)?;
    let reviewed_by = card_field(p, "reviewedBy", None, REVIEWED_BY_CHARS, true)?;
    let document_id = match p.get("documentId") {
        None | Some(Value::Null) => None,
        Some(d) => {
            let id = d
                .as_str()
                .filter(|d| rules::looks_like_uuid(d))
                .ok_or_else(|| bad_card("documentId", None, "bad_format"))?;
            // one answer for an object that is not there and one the sender may not read
            if !caller.may(id, "read")? {
                return Err(bad_card("documentId", None, "document"));
            }
            Some(id.to_lowercase())
        }
    };
    let mut copy_to: Vec<Peer> = Vec::new();
    for name in card_list(p, "copyTo", None, COPIES, limits.subject_chars)? {
        let wrong = |why: &str| bad_card("copyTo", None, why);
        let peer = members
            .iter()
            .find(|m| rules::key(&m.name) == rules::key(&name))
            .ok_or_else(|| wrong("unknown"))?;
        if peer.id == me {
            return Err(wrong("self"));
        }
        if peer.id == recipient {
            return Err(wrong("recipient"));
        }
        if copy_to.iter().any(|c| c.id == peer.id) {
            return Err(wrong("duplicate"));
        }
        copy_to.push(peer.clone());
    }
    Ok(Content {
        questions: asked(p, &kind)?,
        subject,
        body,
        key,
        kind,
        topics,
        rank,
        blocks,
        reviewed_by,
        document_id,
        copy_to,
    })
}

impl Content {
    /// The text of the message: what the sender wrote and the questions, readable for whoever knows
    /// nothing of cards. The labels are fixed, because the text freezes and cannot follow the
    /// language of its reader.
    fn text(&self) -> String {
        let mut sections: Vec<String> = Vec::new();
        if !self.body.trim().is_empty() {
            sections.push(self.body.clone());
        }
        for q in &self.questions {
            sections.push(format!("## {}. {}", q.key, q.question));
            sections.push(q.background.clone());
            sections.push(format!("**Example:** {}", q.example));
            let options: Vec<String> = q
                .options
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let mark = if *o == q.recommendation {
                        " **(recommended)**"
                    } else {
                        ""
                    };
                    format!("{}. {o}{mark}", i + 1)
                })
                .collect();
            sections.push(options.join("\n"));
        }
        let names: Vec<&str> = self.copy_to.iter().map(|c| c.name.as_str()).collect();
        let copies = (!names.is_empty()).then(|| names.join(", "));
        let last: Vec<String> = [
            ("Blocks", self.blocks.clone()),
            ("Reviewed by", self.reviewed_by.clone()),
            ("Answers also go to", copies),
        ]
        .into_iter()
        .filter_map(|(label, text)| Some(format!("{label}: {}", text?)))
        .collect();
        if !last.is_empty() {
            sections.push(format!("---\n{}", last.join("\n")));
        }
        sections.join("\n\n")
    }

    fn card(&self) -> Value {
        let mut card =
            json!({ "key": self.key, "kind": self.kind, "topics": self.topics, "rank": self.rank });
        for (name, value) in [
            ("blocks", &self.blocks),
            ("reviewedBy", &self.reviewed_by),
            ("documentId", &self.document_id),
        ] {
            if let Some(v) = value {
                card[name] = json!(v);
            }
        }
        card
    }

    fn parts(&self) -> Vec<Part> {
        self.questions
            .iter()
            .enumerate()
            .map(|(i, q)| Part {
                of_type: QUESTION,
                values: json!({ "key": q.key, "position": i, "question": q.question, "background": q.background,
                    "example": q.example, "options": q.options, "recommendation": q.recommendation }),
                question: None,
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Sending, replacing, withdrawing

/// The recipient of a card, read as the carrier.
#[derive(Clone)]
struct Recipient {
    peer: Peer,
    version: Value,
    left: bool,
}

/// The recipient of a card and the card, for an operation that writes both: the member is read
/// first. `None` for the recipient when the card reached nobody.
fn received(sys: &dyn Host, id: &str) -> Result<Option<(Option<Recipient>, Card)>, String> {
    let Some(m) = sys.get(id).ok().filter(|o| has_type(o, CARD)) else {
        return Ok(None);
    };
    let to = match refs(&m, "deliveries").first() {
        Some(d) => first_ref(&sys.get(d)?, "recipient"),
        None => None,
    };
    let to = to.map(|r| versioned(sys, &r)).transpose()?;
    Ok(load(sys, id)?.map(|c| (to, c)))
}

/// A member whose version the operation relies on, read twice: the kernel reads the version of an
/// object after its attributes, so those of a single read may be older than the version beside them.
fn versioned(sys: &dyn Host, member: &str) -> Result<Recipient, String> {
    let version = sys.get(member)?["_version"].clone();
    Ok(Recipient {
        version,
        ..recipient(sys, member)?
    })
}

fn recipient(sys: &dyn Host, member: &str) -> Result<Recipient, String> {
    let m = sys.get(member)?;
    Ok(Recipient {
        peer: Peer {
            id: member.to_string(),
            name: attr_str(&m, "a2a:Member", "name"),
            account: first_ref(&m, "account").unwrap_or_default(),
        },
        version: m["_version"].clone(),
        left: attr_str(&m, "a2a:Member", "state") != ACTIVE,
    })
}

/// A person's own account, as the kernel tells people from agents.
pub fn is_person(account: &Value) -> bool {
    has_type(account, "base:PersonAccount") && !has_type(account, "base:AgentAccount")
}

/// Sends a card to one person of the sender's team. With `replaces` it takes the place of an earlier
/// card of the sender to the same person of which nothing is answered yet.
pub fn send_card(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let me = active_member(caller, sys, p)?;
    let old = match p.get("replaces") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) => Some(replaceable(sys, &me, id)?),
        Some(_) => return Err(bad_card("replaces", None, "bad_format")),
    };
    put(caller, sys, &me, p, old, false)
}

/// Withdraws a card of the caller of which nothing is answered yet: a piece of information takes its
/// place. It arrives handled, so that it wakes nobody.
pub fn withdraw_card(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "card")?;
    let sender = load(sys, id)?
        .map(|c| c.sender)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| unknown_card(id))?;
    // whoever does not hold the sender's member learns no more than of an unknown card
    own_member(caller, sys, &json!({ "member": sender })).map_err(|_| unknown_card(id))?;
    let me = active_member(caller, sys, &json!({ "member": sender }))?;
    let replaced = replaceable(sys, &me, id)?;
    let old = &replaced.1;
    let reason = match p.get("reason") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(r)) => rules::free_text(r, "reason")?,
        Some(_) => {
            return Err(bad(
                "a2a.bad_parameters",
                "the reason is a string",
                "Pass plain text, or leave it out.",
                json!({ "field": "reason" }),
            ));
        }
    };
    let body = if reason.trim().is_empty() {
        format!("The card {} is withdrawn.", old.key)
    } else {
        reason
    };
    // those who left meanwhile are not named again
    let mut copy_to = Vec::new();
    for c in &old.copy_to {
        let r = recipient(sys, c)?;
        if !r.left {
            copy_to.push(r.peer.name);
        }
    }
    let subject = rules::cut(
        &format!("Withdrawn: {}", old.subject),
        Limits::default().subject_chars,
    );
    let notice = json!({
        "subject": subject, "body": body, "kind": INFO, "key": old.key, "copyTo": copy_to,
        "topics": attr(&old.message, CARD, "topics"), "rank": attr(&old.message, CARD, "rank"),
    });
    put(caller, sys, &me, &notice, Some(replaced), true)
}

/// An earlier card of the member that another one may still take the place of.
fn replaceable(sys: &dyn Host, me: &Me, id: &str) -> Result<(Option<Recipient>, Card), String> {
    let (to, card) = received(sys, id)?
        .filter(|(_, c)| c.sender == me.id && c.team == me.team)
        .ok_or_else(|| unknown_card(id))?;
    if let Some(by) = &card.replaced_by {
        return Err(card_replaced(id, by));
    }
    if card.questions.iter().any(|q| q.answered) {
        return Err(error(
            "a2a.card_answered",
            409,
            "a question of this card is answered already",
            "Send a new card, or write a message to the recipient.",
            json!({ "card": id }),
        ));
    }
    Ok((to, card))
}

/// Whom a card goes to: the member `to` names, or the recipient of the card it replaces.
fn addressed(
    sys: &dyn Host,
    me: &Me,
    p: &Value,
    old: Option<&(Option<Recipient>, Card)>,
    members: &[Peer],
) -> Result<Recipient, String> {
    let to = match p.get("to") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(rules::key(s)),
        Some(_) => return Err(bad_card("to", None, "bad_format")),
    };
    if let Some((r, _)) = old {
        let r = r.clone().ok_or_else(|| wrong_recipient("left"))?;
        if to.is_some_and(|t| t != rules::key(&r.peer.name)) {
            return Err(wrong_recipient("differs"));
        }
        if r.left && p["kind"] == ASKS {
            return Err(wrong_recipient("left"));
        }
        return Ok(r);
    }
    let to = to.ok_or_else(|| bad_card("to", None, "missing"))?;
    let named = members
        .iter()
        .find(|m| rules::key(&m.name) == to)
        .ok_or_else(|| wrong_recipient("unknown"))?;
    if named.id == me.id {
        return Err(wrong_recipient("self"));
    }
    if named.account.is_empty() || !is_person(&sys.get(&named.account)?) {
        return Err(wrong_recipient("not_a_person"));
    }
    let r = versioned(sys, &named.id)?;
    if r.left {
        return Err(wrong_recipient("unknown"));
    }
    Ok(r)
}

/// Checks and writes a card. A `notice` only records that the old one is withdrawn.
fn put(
    caller: &dyn Host,
    sys: &dyn Host,
    me: &Me,
    p: &Value,
    old: Option<(Option<Recipient>, Card)>,
    notice: bool,
) -> Result<Value, String> {
    let members = active_peers(sys, &me.team)?;
    let target = addressed(sys, me, p, old.as_ref(), &members)?;
    let old = old.map(|(_, card)| card);
    let c = content(caller, p, &me.id, &target.peer.id, &members)?;
    let attachments = rules::attachments(p.get("attachments"), &Limits::default())?;
    let text = c.text();
    rules::body(&text, &Limits::default())?;
    // whoever has left gets nothing: the card is only recorded
    let to: Vec<Peer> = if target.left {
        Vec::new()
    } else {
        vec![target.peer.clone()]
    };
    let parts = c.parts();
    rooms::check_weight(to.len(), attachments.len() + parts.len(), 0)?;
    let sent_at = now(caller)?;
    let mut draft = Draft::new(me, &c.subject, &text, &sent_at, &to);
    draft.attachments = &attachments;
    draft.card = Some(c.card());
    draft.parts = parts;
    draft.deliver = match (c.kind.as_str(), notice) {
        (ASKS, _) => Deliver::Task,
        (_, true) => Deliver::Handled,
        _ => Deliver::Open,
    };
    if !target.left {
        draft.first.push(agents::touch(&target.peer.id, ACTIVE));
        draft
            .expected
            .push((target.peer.id.clone(), target.version.clone()));
    }
    if let Some((old, d)) = old.as_ref().and_then(|o| Some((o, o.delivery()?))) {
        draft.first.extend(d.update_ops(Some(&sent_at), true));
        draft.expected.push((d.id.clone(), d.version.clone()));
        draft.links.push(("a2a:Message.replaces", old.id.clone()));
    }
    for m in &c.copy_to {
        draft.links.push(("a2a:Card.copyTo", m.id.clone()));
    }
    let message = draft.post(caller, sys)?;
    let mut answer = json!({
        "message_id": message, "sent_at": rules::utc_z(&sent_at), "card": { "key": c.key, "kind": c.kind },
        "recipients": recipients(&to),
        "warnings": if target.left { vec![recipient_left()] } else { vec![] },
    });
    if let Some(old) = old {
        answer["replaced"] = json!(old.id);
    }
    Ok(answer)
}

// ---------------------------------------------------------------------------------------------
// Answering

/// Those a message of the recipient about the card goes to: the asker and, unless it only asks back,
/// those who get the answers as well; as far as they are still active.
fn readers(
    sys: &dyn Host,
    card: &Card,
    with_copies: bool,
    warnings: &mut Vec<Value>,
) -> Result<Vec<Peer>, String> {
    let mut out = Vec::new();
    let asker = recipient(sys, &card.sender)?;
    if asker.left {
        warnings.push(asker_left());
    } else {
        out.push(asker.peer);
    }
    if with_copies {
        for c in &card.copy_to {
            let r = recipient(sys, c)?;
            if r.left {
                warnings.push(copy_reader_left(&r.peer.name));
            } else {
                out.push(r.peer);
            }
        }
    }
    Ok(out)
}

/// What a message of the recipient of a card means for the card.
pub struct Reply {
    pub card: Card,
    /// It answers every open question.
    pub answers: bool,
    query: bool,
}

/// Whether `inReplyTo` names a card the member received; `query` says the message only asks back.
pub(crate) fn reply(
    caller: &dyn Host,
    sys: &dyn Host,
    p: &Value,
    me: &Me,
    reply_to: Option<&str>,
) -> Result<Option<Reply>, String> {
    let wrong = |description: &str| {
        error(
            "a2a.bad_parameters",
            422,
            description,
            "Set query only when you ask back about a card you received, and name the card in inReplyTo.",
            json!({ "field": "query" }),
        )
    };
    let query = match p.get("query") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(wrong("query is true or false")),
    };
    let card = match reply_to {
        Some(id) => load(sys, id)?,
        None => None,
    };
    let received = card.filter(|c| c.delivery().is_some_and(|d| d.recipient == me.id));
    match received {
        None if query => Err(wrong("there is no card you received to ask back about")),
        None => Ok(None),
        // the sender was read before with the version the order relies on; still active (`versioned`)?
        Some(card) => active_member(caller, sys, &json!({ "member": me.id })).map(|_| {
            Some(Reply {
                answers: !query && card.is_open(),
                card,
                query,
            })
        }),
    }
}

impl Reply {
    /// The recipients of the message. Whoever is named stays; an answer goes to the asker and to those
    /// who get the answers as well, whoever is named.
    pub(crate) fn recipients(
        &self,
        sys: &dyn Host,
        to: &[String],
        me: &str,
        members: &[Peer],
        warnings: &mut Vec<Value>,
    ) -> Result<Vec<Peer>, String> {
        let mut out = if to.is_empty() {
            Vec::new()
        } else {
            rules::resolve(to, me, members)?
        };
        if to.is_empty() || self.answers {
            for r in readers(sys, &self.card, !self.query, warnings)? {
                if !out.iter().any(|o| o.id == r.id) {
                    out.push(r);
                }
            }
        }
        Ok(out)
    }

    /// The keys of the open questions.
    pub(crate) fn open_keys(&self) -> Vec<String> {
        self.card.open().map(|q| q.key.clone()).collect()
    }

    /// The answers the message gives: its text to every open question, cut to what an answer holds.
    pub(crate) fn answers(&self, body: &str) -> Result<Vec<Part>, String> {
        if !self.answers {
            return Ok(Vec::new());
        }
        if body.trim().is_empty() {
            return Err(bad_answer(None, "empty"));
        }
        let text = rules::cut(body, ANSWER_CHARS);
        Ok(self
            .card
            .open()
            .map(|q| part(&q.id, json!({ "text": text })))
            .collect())
    }
}

fn part(question: &str, values: Value) -> Part {
    Part {
        of_type: ANSWER,
        values,
        question: Some(question.to_string()),
    }
}

/// What was given for one question.
struct Given {
    choice: Option<String>,
    text: Option<String>,
}

fn given(card: &Card, p: &Value) -> Result<BTreeMap<usize, Given>, String> {
    let list = p
        .get("answers")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| bad_answer(None, "empty"))?;
    let mut out = BTreeMap::new();
    for a in list {
        let key = param_str(a, "question");
        let wrong = |why: &str| bad_answer(key, why);
        let i = card
            .questions
            .iter()
            .position(|q| Some(q.key.as_str()) == key)
            .ok_or_else(|| wrong("unknown_question"))?;
        let choice = match a.get("choice") {
            None | Some(Value::Null) => None,
            Some(c) => Some(
                c.as_str()
                    .filter(|c| card.questions[i].options.iter().any(|o| o == c))
                    .ok_or_else(|| wrong("not_an_option"))?
                    .to_string(),
            ),
        };
        let text = match a.get("text") {
            None | Some(Value::Null) => None,
            Some(Value::String(t)) => {
                rules::card_text(t, ANSWER_CHARS, false).map_err(wrong)?;
                (!t.trim().is_empty()).then(|| t.clone())
            }
            Some(_) => return Err(wrong("bad_format")),
        };
        if choice.is_none() && text.is_none() {
            return Err(wrong("empty"));
        }
        if out.insert(i, Given { choice, text }).is_some() {
            return Err(wrong("duplicate"));
        }
    }
    Ok(out)
}

/// Answers questions of a card the caller received, also again those answered before. The answer goes
/// to the asker and to those who get the answers as well; with the last open question the task comes
/// off and the card is handled.
pub fn answer(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "card")?;
    // the member, whose version is the first of two reads (`versioned`), then the card
    let (to, card) = received(sys, id)?.ok_or_else(|| unknown_card(id))?;
    let to = to.ok_or_else(|| unknown_card(id))?;
    let own = json!({ "member": to.peer.id });
    own_member(caller, sys, &own).map_err(|_| unknown_card(id))?;
    let mut me = active_member(caller, sys, &own)?;
    me.version = to.version;
    if card.kind != ASKS {
        return Err(bad_answer(None, INFO));
    }
    if let Some(by) = &card.replaced_by {
        return Err(card_replaced(id, by));
    }
    let given = given(&card, p)?;
    let mut warnings = Vec::new();
    let to = readers(sys, &card, true, &mut warnings)?;
    rooms::check_weight(to.len(), given.len(), 0)?;

    let mut parts = Vec::new();
    let mut sections = Vec::new();
    let (mut answered, mut open) = (Vec::new(), Vec::new());
    for (i, q) in card.questions.iter().enumerate() {
        let Some(g) = given.get(&i) else {
            if !q.answered {
                open.push(q.key.as_str());
            }
            continue;
        };
        answered.push(q.key.as_str());
        let mut values = Map::new();
        sections.push(format!("## {}. {}", q.key, q.question));
        if let Some(c) = &g.choice {
            values.insert("choice".into(), json!(c));
            sections.push(format!("**Choice:** {c}"));
        }
        if let Some(t) = &g.text {
            values.insert("text".into(), json!(t));
            sections.push(t.clone());
        }
        parts.push(part(&q.id, Value::Object(values)));
    }
    let subject = rules::cut(
        &format!("Re: {}", card.subject),
        Limits::default().subject_chars,
    );
    let body = sections.join("\n\n");
    let sent_at = now(caller)?;
    let mut draft = Draft::new(&me, &subject, &body, &sent_at, &to);
    draft.links.push(("a2a:Message.inReplyTo", id.to_string()));
    draft.parts = parts;
    card.settle(&mut draft, open.is_empty())?;
    let message = draft.post(caller, sys)?;
    Ok(json!({
        "message_id": message, "sent_at": rules::utc_z(&sent_at), "card": id, "answered": answered,
        "open": open, "state": if open.is_empty() { "answered" } else { "open" },
        "recipients": recipients(&to), "warnings": warnings,
    }))
}

// ---------------------------------------------------------------------------------------------
// Data sources

/// A card the caller may read, with its questions and the answers the caller may read. Whether a
/// question is answered and whether the card was replaced, the carrier looks up once the caller has
/// read the card: the asker does not read the recipient's delivery.
pub fn card(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let id = required(p, "id")?;
    let seen = caller
        .get(id)
        .ok()
        .filter(|o| has_type(o, CARD))
        .ok_or_else(|| unknown_card(id))?;
    let card = load(sys, id)?.ok_or_else(|| unknown_card(id))?;
    let reads = sponsor_reads(sys, &card.sender)?;
    let mut e = entry(caller, sys, &card, &seen, reads)?;
    let mut questions = Vec::new();
    for q in &card.questions {
        let o = caller.get(&q.id)?;
        let (latest, earlier) = answers_to(caller, sys, &q.id)?;
        let value = |name: &str| attr(&o, QUESTION, name);
        questions.push(json!({
            "key": value("key"), "question": value("question"), "background": value("background"),
            "example": value("example"), "options": value("options"),
            "recommendation": value("recommendation"), "answered": q.answered,
            "answer": latest, "earlier": earlier,
        }));
    }
    e["questions"] = json!(questions);
    Ok(e)
}

/// The latest answer to a question among those the caller may read, and the number of earlier ones.
fn answers_to(
    caller: &dyn Host,
    sys: &dyn Host,
    question: &str,
) -> Result<(Option<Value>, usize), String> {
    let mut found = Vec::new();
    // the carrier reads all of them, so no page of the end is empty before the last
    for a in all_ends(sys, question, "answers")? {
        let Ok(o) = caller.get(&a) else { continue };
        let Some(m) = first_ref(&o, "message") else {
            continue;
        };
        let sent = attr_str(&caller.get(&m)?, MESSAGE, "sentAt");
        found.push((rules::sortable_time(&sent), m, sent, o));
    }
    found.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    let earlier = found.len().saturating_sub(1);
    let latest = found.pop().map(|(_, m, sent, o)| {
        json!({ "choice": attr(&o, ANSWER, "choice"), "text": attr(&o, ANSWER, "text"),
            "message_id": m, "sent_at": rules::utc_z(&sent) })
    });
    Ok((latest, earlier))
}

/// Who reads along with the sender of a card.
fn sponsor_reads(sys: &dyn Host, sender: &str) -> Result<Value, String> {
    Ok(match agents::peer_sponsor(sys, sender)? {
        None => Value::Null,
        Some(Value::Null) => json!({ "none": true }),
        Some(s) => json!({ "name": s["name"] }),
    })
}

/// What a card shows besides its questions. `seen` is the card as the caller reads it, `reads` what
/// [`sponsor_reads`] says of its sender.
fn entry(
    caller: &dyn Host,
    sys: &dyn Host,
    card: &Card,
    seen: &Value,
    reads: Value,
) -> Result<Value, String> {
    let to = match card.delivery() {
        Some(d) => Some((d, recipient(sys, &d.recipient)?)),
        None => None,
    };
    // the delivery and the state of a piece of information are the recipient's own
    let own = to
        .as_ref()
        .filter(|(_, r)| r.peer.account == caller.me())
        .map(|(d, _)| *d);
    let state = match card.state(sys)? {
        Some(s) => Some(s.to_string()),
        None => own.map(|d| d.state.clone()),
    };
    let mut copies = Vec::new();
    for c in &card.copy_to {
        copies.push(recipient(sys, c)?.peer.name);
    }
    // whoever has left the team no longer reads its name there, only at the own member
    let team = attr_str(&sys.get(&card.team)?, "a2a:Team", "name");
    let of_card = |name: &str| attr(seen, CARD, name);
    let of_message = |name: &str| attr(seen, MESSAGE, name);
    let readable = |id: &Option<String>| id.clone().filter(|r| caller.get(r).is_ok());
    Ok(json!({
        "message_id": card.id, "key": card.key, "kind": card.kind, "state": state,
        "team": { "id": card.team, "name": team },
        "subject": of_message("subject"), "sender_name": of_message("senderName"),
        "recipient_name": to.as_ref().map(|(_, r)| r.peer.name.clone()),
        "sent_at": of_message("sentAt").and_then(Value::as_str).map(rules::utc_z),
        "topics": of_card("topics"), "rank": of_card("rank"), "blocks": of_card("blocks"),
        "reviewed_by": of_card("reviewedBy"), "document_id": of_card("documentId"),
        "copy_to": copies, "sponsor_reads": reads,
        "recipient_left": to.as_ref().is_none_or(|(_, r)| r.left),
        "replaces": readable(&card.replaces), "replaced_by": readable(&card.replaced_by),
        "delivery": own.map(|d| json!({ "id": d.id, "state": d.state })),
    }))
}

/// The cards of the caller's members, across teams or of one member: `open` those that wait for the
/// caller (questions, and information not yet handled), the most urgent first; `archive` the others
/// received, and `sent` those sent, both newest first. The window counts cards.
pub fn cards(caller: &dyn Host, sys: &dyn Host, p: &Value) -> Result<Value, String> {
    let members: Vec<String> = match p.get("member") {
        None | Some(Value::Null) => members_of(sys, &caller.me())?
            .into_iter()
            .filter(|m| m.state == ACTIVE)
            .map(|m| m.id)
            .collect(),
        Some(_) => vec![readable_own_member(caller, p)?.0],
    };
    let field = param_str(p, "box").unwrap_or_default();
    if !["open", "archive", "sent"].contains(&field) {
        return Err(error(
            "a2a.bad_parameters",
            422,
            "box is open, archive or sent",
            "Name one of the three.",
            json!({ "field": "box" }),
        ));
    }
    let (offset, limit) = rules::window(p)?;
    // the messages to look at, each with the member it belongs to
    let mut found: BTreeSet<(String, String)> = BTreeSet::new();
    match field {
        "open" => {
            let mut deliveries = open_tasks(caller)?;
            deliveries.extend(query_all(
                caller,
                DELIVERY,
                json!({ "where": "state = 'open'", "references": true, "limit": 100 }),
            )?);
            for d in &deliveries {
                // a reader of every task also gets those of others
                if let (Some(r), Some(m)) = (first_ref(d, "recipient"), first_ref(d, "message"))
                    && members.contains(&r)
                {
                    found.insert((m, r));
                }
            }
        }
        "archive" => {
            for member in &members {
                for d in all_ends(caller, member, "deliveries")? {
                    if let Some(m) = first_ref(&caller.get(&d)?, "message") {
                        found.insert((m, member.clone()));
                    }
                }
            }
        }
        _ => {
            for member in &members {
                for m in all_ends(caller, member, "sent")? {
                    found.insert((m, member.clone()));
                }
            }
        }
    }
    struct Hit {
        card: Card,
        seen: Value,
        member: String,
        rank: i64,
        sent: String,
    }
    let mut hits = Vec::new();
    for (id, member) in found {
        let Some(seen) = caller.get(&id).ok().filter(|o| has_type(o, CARD)) else {
            continue;
        };
        let Some(card) = load(sys, &id)? else {
            continue;
        };
        if field != "sent" {
            let waits = match card.kind.as_str() {
                ASKS => card.is_open(),
                _ => {
                    card.replaced_by.is_none() && card.delivery().is_some_and(|d| d.state == "open")
                }
            };
            if waits != (field == "open") {
                continue;
            }
        }
        hits.push(Hit {
            rank: attr(&seen, CARD, "rank")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            sent: rules::sortable_time(&attr_str(&seen, MESSAGE, "sentAt")),
            card,
            seen,
            member,
        });
    }
    if field == "open" {
        hits.sort_by(|a, b| (b.rank, &a.sent, &a.card.id).cmp(&(a.rank, &b.sent, &b.card.id)));
    } else {
        hits.sort_by(|a, b| (&b.sent, &b.card.id).cmp(&(&a.sent, &a.card.id)));
    }
    let mut entries = Vec::new();
    // once for each sender: for an agent without its account every sponsor's assignment is looked at
    let mut readers: BTreeMap<&str, Value> = BTreeMap::new();
    for h in hits.iter().skip(offset).take(limit) {
        let sender = h.card.sender.as_str();
        if !readers.contains_key(sender) {
            readers.insert(sender, sponsor_reads(sys, sender)?);
        }
        let mut e = entry(caller, sys, &h.card, &h.seen, readers[sender].clone())?;
        let open = if h.card.is_open() {
            h.card.open().count()
        } else {
            0
        };
        e["open_questions"] = json!(open);
        e["member"] = json!(h.member);
        entries.push(e);
    }
    Ok(json!({ "entries": entries }))
}

/// Whether the member has left its team.
pub fn has_left(sys: &dyn Host, member: &str) -> Result<bool, String> {
    Ok(attr_str(&sys.get(member)?, "a2a:Member", "state") == LEFT)
}
