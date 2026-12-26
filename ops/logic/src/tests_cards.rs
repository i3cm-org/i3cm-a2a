//! Tests of cards: sending, answering, replacing, their task, their state for each reader, two
//! operations at the same time, and what the hooks refuse, on the simulated tenant.

use serde_json::{Value, json};

use crate::agents::remove_agent;
use crate::cards::*;
use crate::requests::TASK;
use crate::rooms::MAILBOX;
use crate::sim::{Handle, WORKER, err, finish, hooks};
use crate::tests_agents::{
    Hosted, forced, hosted, overtaken, overtaken_anywhere, overtaken_at, refusal, snapshot, text,
};
use crate::tests_rooms::Op;
use crate::*;

/// The crew with everybody active: the people Alice and Carol, the agent "helper", whose sponsor is
/// Alice, and the agent Bob, who has nothing to do with the cards.
fn desk() -> Hosted {
    let h = hosted().joined();
    h.ok(&h.c.bob, join, json!({ "member": h.c.m_bob }));
    h
}

fn question(n: usize) -> Value {
    json!({ "question": format!("Question {n}?"), "background": format!("Background {n}"),
        "example": format!("Example {n}"), "options": ["yes", "no"], "recommendation": "yes" })
}

/// The parameters of a card of the helper with that many questions.
fn asking(h: &Hosted, to: &str, questions: usize) -> Value {
    json!({ "member": h.member, "to": to, "subject": "Discount", "body": "It is about 12 %.",
        "key": "ANG-12", "kind": "question", "rank": 60, "topics": ["offers"],
        "questions": (1..=questions).map(question).collect::<Vec<_>>() })
}

fn telling(h: &Hosted, to: &str) -> Value {
    json!({ "member": h.member, "to": to, "subject": "Done", "body": "It is done.", "key": "I-1", "kind": "info" })
}

fn with(mut p: Value, more: Value) -> Value {
    for (k, v) in more.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

impl Hosted {
    /// A card of the helper; its id.
    fn card(&self, p: Value) -> String {
        text(&self.ok(&self.account, send_card, p), "message_id")
    }

    fn see(&self, who: &str, id: &str) -> Value {
        self.source(who, cards::card, json!({ "id": id })).unwrap()
    }

    fn source(&self, who: &str, op: Op, p: Value) -> Result<Value, String> {
        let before = snapshot(&self.c.w.borrow());
        let sys = self.c.w.borrow().carrier.clone();
        let handle = |me: &str| Handle {
            w: &self.c.w,
            me: me.into(),
        };
        let r = op(&handle(who), &handle(&sys), &p);
        assert_eq!(snapshot(&self.c.w.borrow()), before);
        r
    }

    fn listed(&self, who: &str, p: Value) -> Vec<String> {
        self.source(who, cards::cards, p).unwrap()["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| text(e, "message_id"))
            .collect()
    }

    /// The only delivery of a message.
    fn delivery(&self, id: &str) -> String {
        let d = self.targets(id, "deliveries");
        assert_eq!(d.len(), 1);
        d[0].clone()
    }

    /// The names of those a message was delivered to.
    fn reached(&self, id: &str) -> Vec<String> {
        let w = self.c.w.borrow();
        let mut out: Vec<String> = w
            .targets(id, "deliveries")
            .iter()
            .flat_map(|d| w.targets(d, "recipient"))
            .map(|m| w.objs[&m].attrs["name"].as_str().unwrap().to_string())
            .collect();
        out.sort();
        out
    }

    /// The deliveries that carry the task of a card.
    fn tasks(&self) -> Vec<String> {
        let w = self.c.w.borrow();
        w.of_type(TASK)
            .into_iter()
            .filter(|t| w.objs[t].attrs["role"] == MAILBOX)
            .collect()
    }

    fn reply(&self, who: &str, member: &str, card: &str, more: Value) -> Value {
        let p = json!({ "member": member, "inReplyTo": card, "subject": "Re", "body": "With care", "to": [] });
        self.ok(who, send, with(p, more))
    }

    /// The task of every card is there exactly while it waits for an active recipient.
    fn sound(&self) {
        let sys = Handle {
            w: &self.c.w,
            me: self.c.w.borrow().carrier.clone(),
        };
        let all = self.c.w.borrow().of_type(CARD);
        for id in all {
            let card = load(&sys, &id).unwrap().unwrap();
            for d in &card.deliveries {
                let active = !has_left(&sys, &d.recipient).unwrap();
                assert_eq!(d.task, card.is_open() && active, "card {id}");
            }
            let answered = card.questions.iter().any(|q| q.answered);
            assert!(!(answered && card.replaced_by.is_some()), "card {id}");
        }
    }
}

fn names(list: &[&str]) -> Value {
    json!(
        list.iter()
            .map(|n| json!({ "kind": "peer", "name": n }))
            .collect::<Vec<_>>()
    )
}

fn ids_of(warnings: &Value) -> Vec<String> {
    warnings
        .as_array()
        .unwrap()
        .iter()
        .map(|w| text(w, "warning_id"))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Sending

#[test]
fn a_card_lies_with_its_questions_in_both_mailboxes_and_is_a_task_of_the_person() {
    let h = desk();
    let sent = h.ok(&h.account, send_card, asking(&h, "Alice", 2));
    assert_eq!(sent["card"], json!({ "key": "ANG-12", "kind": "question" }));
    assert_eq!(sent["recipients"], names(&["alice"]));
    assert_eq!(sent["warnings"], json!([]));
    assert!(sent.get("replaced").is_none());
    let id = text(&sent, "message_id");
    let d = h.delivery(&id);
    let w = h.c.w.borrow();
    assert_eq!(w.objs[&id].types, ["a2a:Card", "a2a:Message"]);
    assert!(w.objs[&id].frozen);
    assert_eq!(w.objs[&id].rooms.len(), 2);
    let questions = w.targets(&id, "questions");
    assert_eq!(questions.len(), 2);
    for (i, q) in questions.iter().enumerate() {
        assert_eq!(w.objs[q].attrs["position"], i);
        assert_eq!(w.objs[q].attrs["key"], (i + 1).to_string());
        assert!(w.reads(&h.c.alice, q) && w.reads(&h.account, q));
        assert!(!w.reads(&h.c.bob, q) && !w.reads(&h.c.carol, q));
    }
    let task = &w.objs[&d];
    assert_eq!(task.types, ["a2a:Delivery", TASK, KEPT_BY_TASKS[0]]);
    assert_eq!(task.attrs["state"], "open");
    assert_eq!(task.attrs["status"], "open");
    assert_eq!(task.attrs["role"], MAILBOX);
    assert_eq!(task.attrs["subject"], "Discount");
    assert_eq!(w.targets(&d, "assignees"), std::slice::from_ref(&h.c.alice));
    assert!(!w.reads(&h.account, &d) && !w.reads(&h.c.carol, &d));
}

/// The asker reads nothing of the delivery its card makes. `tasks` before 0.8 checks a new task at the end of
/// the operation as the account that called it, and so refuses every card with questions; later versions
/// check as their own account, and keep a mark at the task.
#[test]
fn a_card_with_questions_needs_a_tasks_that_checks_as_its_own_account() {
    let h = desk();
    h.c.w.borrow_mut().old_tasks = true;
    h.no(
        &h.account,
        send_card,
        asking(&h, "alice", 1),
        "object.not_found",
    );
    h.card(telling(&h, "alice"));
    // the agent reads its own request
    let p = json!({ "profile": "files:reader", "roomId": h.files });
    h.ok(&h.account, requests::request_rights, p);
    h.c.w.borrow_mut().old_tasks = false;

    let id = h.card(asking(&h, "alice", 1));
    let d = h.delivery(&id);
    assert!(h.has(&d, KEPT_BY_TASKS[0]));
    h.ok(&h.account, withdraw_card, json!({ "card": id }));
    assert!(!h.has(&d, TASK) && !h.has(&d, KEPT_BY_TASKS[0]));
}

#[test]
fn the_text_of_a_card_reads_without_knowing_cards() {
    let h = desk();
    let two = json!([
        question(1),
        { "key": "P-2", "question": "Which?", "background": "B", "example": "E", "options": ["a", "b", "c"], "recommendation": "b" },
    ]);
    let id = h.card(with(asking(&h, "alice", 0), json!({ "questions": two })));
    let plain = "It is about 12 %.\n\n## 1. Question 1?\n\nBackground 1\n\n**Example:** Example 1\n\n1. yes **(recommended)**\n2. no\n\n## P-2. Which?\n\nB\n\n**Example:** E\n\n1. a\n2. b **(recommended)**\n3. c";
    let body = |id: &str| h.c.w.borrow().objs[id].text.clone().unwrap();
    assert_eq!(body(&id), plain);
    assert_eq!(h.attr(&id, "bodySize"), plain.len());
    assert_eq!(h.attr(&id, "totalSize"), plain.len());
    let more = json!({ "questions": two, "blocks": "The offer", "reviewedBy": "bob", "copyTo": ["Carol", "bob"] });
    let id = h.card(with(asking(&h, "alice", 0), more));
    assert_eq!(
        body(&id),
        format!(
            "{plain}\n\n---\nBlocks: The offer\nReviewed by: bob\nAnswers also go to: carol, bob"
        )
    );
    let id = h.card(telling(&h, "alice"));
    assert_eq!(body(&id), "It is done.");
}

#[test]
fn the_form_of_a_card_is_checked_before_anything_is_written() {
    let h = desk();
    let wrong = |p: Value, field: &str, question: Value, why: &str| {
        let e = h.no(&h.account, send_card, p, "a2a.bad_card");
        assert_eq!(e["field"], field, "{e}");
        assert_eq!(e["why"], why, "{e}");
        assert_eq!(e.get("question").cloned().unwrap_or_default(), question);
    };
    let base = || asking(&h, "alice", 2);
    let second = |more: Value| {
        with(
            base(),
            json!({ "questions": [question(1), with(question(2), more)] }),
        )
    };
    let long = |n: usize| "x".repeat(n);
    for (more, field, why) in [
        (json!({ "background": null }), "background", "missing"),
        (json!({ "background": " \n" }), "background", "missing"),
        (
            json!({ "background": "a\u{200b}b" }),
            "background",
            "bad_format",
        ),
        (
            json!({ "background": long(4001) }),
            "background",
            "too_long",
        ),
        (json!({ "example": "" }), "example", "missing"),
        (json!({ "example": long(2001) }), "example", "too_long"),
        (json!({ "question": "a\nb" }), "question", "bad_format"),
        (json!({ "question": long(501) }), "question", "too_long"),
        (json!({ "options": ["yes"] }), "options", "too_few"),
        (json!({ "options": ["yes", "yes"] }), "options", "duplicate"),
        (
            json!({ "options": ["yes", "a\nb"] }),
            "options",
            "bad_format",
        ),
        (
            json!({ "options": ["yes", long(1001)] }),
            "options",
            "too_long",
        ),
        (json!({ "options": "yes" }), "options", "bad_format"),
        (
            json!({ "options": ["1", "2", "3", "4", "5", "6", "7", "8", "9"] }),
            "options",
            "too_many",
        ),
        (
            json!({ "recommendation": "Yes" }),
            "recommendation",
            "not_an_option",
        ),
        (json!({ "key": "1" }), "key", "duplicate"),
        (json!({ "key": "a b" }), "key", "bad_format"),
        (json!({ "key": long(17) }), "key", "too_long"),
    ] {
        wrong(second(more), field, json!(2), why);
    }
    for (more, field, why) in [
        (
            json!({ "questions": (1..=21).map(question).collect::<Vec<_>>() }),
            "questions",
            "too_many",
        ),
        (json!({ "questions": [] }), "questions", "too_few"),
        (json!({ "questions": "?" }), "questions", "bad_format"),
        (json!({ "kind": "info" }), "questions", "not_for_info"),
        (
            json!({ "kind": "info", "questions": [], "body": " " }),
            "body",
            "missing",
        ),
        (json!({ "kind": null }), "kind", "missing"),
        (json!({ "kind": "poll" }), "kind", "bad_format"),
        (json!({ "key": "" }), "key", "missing"),
        (json!({ "key": "-a" }), "key", "bad_format"),
        (json!({ "key": long(65) }), "key", "too_long"),
        (json!({ "rank": 101 }), "rank", "bad_format"),
        (json!({ "rank": -1 }), "rank", "bad_format"),
        (json!({ "rank": "high" }), "rank", "bad_format"),
        (json!({ "topics": ["a", "a"] }), "topics", "duplicate"),
        (json!({ "topics": [long(65)] }), "topics", "too_long"),
        (
            json!({ "topics": (0..11).map(|i| i.to_string()).collect::<Vec<_>>() }),
            "topics",
            "too_many",
        ),
        (json!({ "blocks": long(501) }), "blocks", "too_long"),
        (json!({ "reviewedBy": "a\tb" }), "reviewedBy", "bad_format"),
        (json!({ "to": ["alice"] }), "to", "bad_format"),
        (json!({ "to": null }), "to", "missing"),
        (json!({ "replaces": 1 }), "replaces", "bad_format"),
        (json!({ "documentId": "x" }), "documentId", "bad_format"),
    ] {
        wrong(with(base(), more), field, Value::Null, why);
    }
    // subject, body and attachments are those of any message
    let no = |more: Value, id: &str| {
        h.no(&h.account, send_card, with(base(), more), id);
    };
    no(json!({ "subject": "" }), "a2a.missing_parameter");
    no(json!({ "subject": long(257) }), "a2a.subject_too_long");
    no(json!({ "body": 1 }), "a2a.bad_text");
    no(json!({ "body": long(1024 * 1024) }), "a2a.body_too_large");
    no(json!({ "attachments": "x" }), "a2a.bad_attachment");
    // lengths people really use
    h.card(second(json!({
        "background": long(1900), "options": [long(783), "no"], "recommendation": "no" })));
}

#[test]
fn a_card_goes_to_one_other_active_person() {
    let h = desk();
    let no = |who: &str, p: Value, why: &str| {
        let e = h.no(who, send_card, p, "a2a.card_recipient");
        assert_eq!(e, json!({ "why": why }));
    };
    no(&h.account, asking(&h, "bob", 1), "not_a_person");
    no(&h.account, asking(&h, "helper", 1), "self");
    no(&h.account, asking(&h, "nobody", 1), "unknown");
    h.c.w.borrow_mut().person("dora");
    let dora = h.ok(
        &h.c.alice,
        invite,
        json!({ "member": h.c.m_alice, "account": "dora", "name": "dora", "mission": "m" }),
    );
    no(&h.account, asking(&h, "dora", 1), "unknown");
    let as_dora = with(asking(&h, "alice", 1), json!({ "member": dora["member"] }));
    let account = h.targets(&text(&dora, "member"), "account")[0].clone();
    h.no(&account, send_card, as_dora.clone(), "a2a.not_joined");
    h.ok(&account, leave, json!({ "member": dora["member"] }));
    no(&h.account, asking(&h, "dora", 1), "unknown");
    h.no(&account, send_card, as_dora, "a2a.left");
    h.no(
        &h.c.carol,
        send_card,
        asking(&h, "alice", 1),
        "a2a.not_your_member",
    );
    // a person asks another one
    let by_carol = with(asking(&h, "alice", 1), json!({ "member": h.c.m_carol }));
    let id = text(&h.ok(&h.c.carol, send_card, by_carol), "message_id");
    assert!(h.has(&h.delivery(&id), TASK));
    assert_eq!(h.see(&h.c.alice, &id)["sponsor_reads"], Value::Null);
}

#[test]
fn those_who_get_the_answers_as_well_are_others_of_the_team() {
    let h = desk();
    h.ok(&h.c.bob, leave, json!({ "member": h.c.m_bob }));
    let eleven: Vec<String> = (0..11).map(|i| format!("n{i}")).collect();
    for (list, why) in [
        (json!(["alice"]), "recipient"),
        (json!(["helper"]), "self"),
        (json!(["bob"]), "unknown"),
        (json!(["stranger"]), "unknown"),
        (json!(["carol", "Carol"]), "duplicate"),
        (json!(eleven), "too_many"),
    ] {
        let p = with(asking(&h, "alice", 1), json!({ "copyTo": list }));
        let e = h.no(&h.account, send_card, p, "a2a.bad_card");
        assert_eq!(e, json!({ "field": "copyTo", "why": why }));
    }
}

#[test]
fn a_document_is_named_by_its_id_and_not_held() {
    let h = desk();
    let (open, closed) = {
        let mut w = h.c.w.borrow_mut();
        let root = w.root.clone();
        let open = w.add("files:File", json!({}), &[&root]);
        let closed = w.add("files:File", json!({}), &[&root]);
        w.readable.insert((h.account.clone(), open.clone()));
        (open, closed)
    };
    let p = |id: &str| with(asking(&h, "alice", 1), json!({ "documentId": id }));
    let id = h.card(p(&open));
    assert_eq!(h.see(&h.c.alice, &id)["document_id"], open);
    assert!(h.c.w.borrow().links.iter().all(|l| l.to != open));
    let missing = "ffffffff-0000-4000-8000-000000000000";
    let refused = |id: &str| h.no(&h.account, send_card, p(id), "a2a.bad_card");
    assert_eq!(refused(&closed), refused(missing));
    assert_eq!(refused(missing)["why"], "document");
}

#[test]
fn questions_count_like_attachments_in_the_weight_of_a_message() {
    let h = desk();
    let p = json!({ "attachments": [{ "name": "f.txt", "upload": "tk_file" }] });
    let id = h.card(with(asking(&h, "alice", 20), p));
    assert_eq!(h.targets(&id, "attachments").len(), 1);
    let sizes = |n: &str| h.attr(&id, n).as_i64().unwrap();
    assert_eq!(sizes("totalSize"), sizes("bodySize") + 7);
    let id = h.card(asking(&h, "alice", 20));
    // as many more members as needed
    let mut many = Vec::new();
    for i in 0..27 {
        let account = h.c.w.borrow_mut().person(&format!("p{i}"));
        let p = json!({ "member": h.c.m_alice, "account": format!("p{i}"), "name": format!("p{i}"), "mission": "m" });
        let m = h.ok(&h.c.alice, invite, p);
        h.ok(&account, join, json!({ "member": m["member"] }));
        many.push(format!("p{i}"));
    }
    let on = |to: &[String]| {
        json!({ "member": h.c.m_alice, "to": to, "subject": "fw",
            "attachments": [{ "name": "card", "message_id": id }] })
    };
    let e = h.no(&h.c.alice, send, on(&many), "a2a.message_too_big");
    assert_eq!(e["weight"], 623);
    h.ok(&h.c.alice, send, on(&many[..26]));
    // an answer to twenty questions counts as well: 27 recipients in all, then 28
    let answer = |to: &[String]| json!({ "member": h.c.m_alice, "inReplyTo": id, "subject": "Re", "body": "yes", "to": to });
    let e = h.no(&h.c.alice, send, answer(&many), "a2a.message_too_big");
    assert_eq!(e["weight"], 609);
    assert_eq!(h.tasks().len(), 2);
    let a = h.ok(&h.c.alice, send, answer(&many[..26]));
    assert_eq!(a["answered"].as_array().unwrap().len(), 20);
    h.sound();
}

#[test]
fn the_sponsor_reads_the_cards_of_an_agent_but_cannot_answer() {
    let h = desk();
    let id = h.card(asking(&h, "carol", 2));
    let seen = h.see(&h.c.alice, &id);
    assert_eq!(seen["state"], "open");
    assert_eq!(seen["sponsor_reads"], json!({ "name": "alice" }));
    assert_eq!(seen["delivery"], Value::Null);
    assert_eq!(seen["questions"][1]["example"], "Example 2");
    let w = &h.c.w;
    let d = h.delivery(&id);
    assert!(!w.borrow().reads(&h.c.alice, &d));
    let p = json!({ "card": id, "answers": [{ "question": "1", "choice": "yes" }] });
    h.no(&h.c.alice, answer, p.clone(), "a2a.unknown_card");
    assert!(h.listed(&h.c.alice, json!({ "box": "open" })).is_empty());
    h.ok(&h.c.carol, answer, p);
    let seen = h.see(&h.c.alice, &id);
    assert_eq!(seen["questions"][0]["answer"]["choice"], "yes");
    assert_eq!(seen["questions"][1]["answered"], false);
}

#[test]
fn a_card_that_fails_leaves_nothing_not_even_at_the_card_it_replaces() {
    let h = desk();
    let old = h.card(asking(&h, "alice", 1));
    let file = |t: &str| json!({ "replaces": old, "attachments": [{ "name": "f", "upload": t }] });
    let p = with(asking(&h, "alice", 1), file("nonsense"));
    h.no(&h.account, send_card, p, "a2a.unknown_upload");
    // the second order, which writes the sizes of the files
    let orders = h.c.w.borrow().orders;
    h.c.w.borrow_mut().crash_at = Some(orders + 2);
    let p = with(asking(&h, "alice", 1), file("tk_file"));
    h.no(&h.account, send_card, p, "test.crash");
    h.sound();
}

// ---------------------------------------------------------------------------------------------
// Answering

#[test]
fn the_last_answer_takes_the_task_off_and_puts_the_card_into_the_archive() {
    let h = desk();
    let id = h.card(asking(&h, "alice", 2));
    let d = h.delivery(&id);
    let one =
        json!({ "card": id, "answers": [{ "question": "1", "choice": "no", "text": "Too much" }] });
    let a = h.ok(&h.c.alice, answer, one);
    assert_eq!(a["answered"], json!(["1"]));
    assert_eq!(a["open"], json!(["2"]));
    assert_eq!(a["state"], "open");
    assert_eq!(a["recipients"], names(&["helper"]));
    let m = text(&a, "message_id");
    {
        let w = h.c.w.borrow();
        assert_eq!(
            w.objs[&m].text.as_deref(),
            Some("## 1. Question 1?\n\n**Choice:** no\n\nToo much")
        );
        assert_eq!(w.objs[&m].attrs["subject"], "Re: Discount");
        assert!(w.objs[&m].frozen);
        assert_eq!(w.targets(&m, "inReplyTo"), std::slice::from_ref(&id));
        let part = &w.targets(&m, "answers")[0];
        assert!(w.reads(&h.account, part) && w.reads(&h.c.alice, part));
        assert!(!w.reads(&h.c.carol, part));
        assert_eq!(w.objs[&d].attrs["state"], "open");
        assert!(w.is(&d, TASK));
    }
    let open = json!({ "member": h.member, "state": "open" });
    let bot = Handle {
        w: &h.c.w,
        me: h.account.clone(),
    };
    assert_eq!(inbox(&bot, &open).unwrap()["entries"][0]["message_id"], m);
    assert_eq!(h.see(&h.account, &id)["state"], "open");
    let two = json!({ "card": id, "answers": [{ "question": "2", "text": "Later" }] });
    let a = h.ok(&h.c.alice, answer, two);
    assert_eq!(a["state"], "answered");
    assert_eq!(a["open"], json!([]));
    assert!(!h.has(&d, TASK));
    assert!(h.targets(&d, "assignees").is_empty());
    assert_eq!(h.attr(&d, "state"), "handled");
    assert_eq!(h.see(&h.account, &id)["state"], "answered");
    assert_eq!(
        h.listed(&h.c.alice, json!({ "box": "archive" })),
        std::slice::from_ref(&id)
    );
    assert!(h.listed(&h.c.alice, json!({ "box": "open" })).is_empty());
    // both at once
    let id = h.card(asking(&h, "alice", 2));
    let both = json!({ "card": id, "answers": [{ "question": "2", "choice": "no" }, { "question": "1", "choice": "yes" }] });
    let a = h.ok(&h.c.alice, answer, both);
    assert_eq!(a["answered"], json!(["1", "2"]));
    assert_eq!(h.targets(&text(&a, "message_id"), "answers").len(), 2);
    h.sound();
}

#[test]
fn an_answer_can_be_changed_and_the_latest_counts() {
    let h = desk();
    let id = h.card(asking(&h, "alice", 1));
    let give = |a: Value| {
        text(
            &h.ok(
                &h.c.alice,
                answer,
                json!({ "card": id, "answers": [with(json!({ "question": "1" }), a)] }),
            ),
            "message_id",
        )
    };
    let first = give(json!({ "choice": "yes" }));
    let second = give(json!({ "choice": "no" }));
    let q = |who: &str| h.see(who, &id)["questions"][0].clone();
    assert_eq!(q(&h.account)["answer"]["choice"], "no");
    assert_eq!(q(&h.account)["answer"]["message_id"], second);
    assert_eq!(q(&h.account)["earlier"], 1);
    assert!(h.c.w.borrow().reads(&h.account, &first));
    let third = give(json!({ "text": "It depends" }));
    assert_eq!(q(&h.c.alice)["answer"]["choice"], Value::Null);
    assert_eq!(q(&h.c.alice)["answer"]["text"], "It depends");
    assert_eq!(q(&h.c.alice)["earlier"], 2);
    assert!(
        !h.c.w.borrow().objs[&third]
            .text
            .as_ref()
            .unwrap()
            .contains("Choice")
    );
    assert!(h.tasks().is_empty());
}

#[test]
fn answers_that_do_not_fit_are_refused() {
    let h = desk();
    let id = h.card(asking(&h, "alice", 2));
    let no = |answers: Value, question: Value, why: &str| {
        let p = json!({ "card": id, "answers": answers });
        let e = h.no(&h.c.alice, answer, p, "a2a.bad_answer");
        assert_eq!(e["why"], why);
        assert_eq!(e.get("question").cloned().unwrap_or_default(), question);
    };
    let one = json!("1");
    no(
        json!([{ "question": "9", "choice": "yes" }]),
        json!("9"),
        "unknown_question",
    );
    no(
        json!([{ "choice": "yes" }]),
        Value::Null,
        "unknown_question",
    );
    no(
        json!([{ "question": "1", "choice": "maybe" }]),
        one.clone(),
        "not_an_option",
    );
    no(
        json!([{ "question": "1", "text": " " }]),
        one.clone(),
        "empty",
    );
    no(json!([{ "question": "1" }]), one.clone(), "empty");
    no(json!([]), Value::Null, "empty");
    no(
        json!([{ "question": "1", "choice": "yes" }, { "question": "1", "choice": "no" }]),
        one.clone(),
        "duplicate",
    );
    no(
        json!([{ "question": "1", "text": "x".repeat(4001) }]),
        one.clone(),
        "too_long",
    );
    no(
        json!([{ "question": "1", "text": "a\u{202e}b" }]),
        one,
        "bad_format",
    );
    let info = h.card(telling(&h, "alice"));
    let p = json!({ "card": info, "answers": [{ "question": "1", "text": "x" }] });
    assert_eq!(h.no(&h.c.alice, answer, p, "a2a.bad_answer")["why"], "info");
    // whoever is not asked learns nothing
    let p = |id: &str| json!({ "card": id, "answers": [{ "question": "1", "choice": "yes" }] });
    for who in [&h.c.carol, &h.account, &h.admin, &h.c.bob] {
        h.no(who, answer, p(&id), "a2a.unknown_card");
        h.no(who, answer, p(&h.c.team), "a2a.unknown_card");
    }
}

#[test]
fn a_message_of_the_person_asked_answers_every_open_question() {
    let h = desk();
    let card = || h.card(with(asking(&h, "alice", 2), json!({ "copyTo": ["carol"] })));
    let id = card();
    let a = h.reply(&h.c.alice, &h.c.m_alice, &id, json!({}));
    assert_eq!(a["answered"], json!(["1", "2"]));
    let m = text(&a, "message_id");
    // not to Bob, whom an empty list would name otherwise
    assert_eq!(h.reached(&m), ["carol", "helper"]);
    let parts = h.targets(&m, "answers");
    assert_eq!(parts.len(), 2);
    assert!(parts.iter().all(|p| h.attr(p, "text") == "With care"));
    assert!(h.tasks().is_empty());
    assert_eq!(h.attr(&h.delivery(&id), "state"), "handled");
    // Carol reads the answer, not the card
    assert!(h.c.w.borrow().reads(&h.c.carol, &m));
    let e = h.source(&h.c.carol, cards::card, json!({ "id": id }));
    refusal(e, "a2a.unknown_card");
    // others named get it as well
    let a = h.reply(&h.c.alice, &h.c.m_alice, &card(), json!({ "to": ["bob"] }));
    assert_eq!(
        h.reached(&text(&a, "message_id")),
        ["bob", "carol", "helper"]
    );
    let a = h.reply(
        &h.c.alice,
        &h.c.m_alice,
        &card(),
        json!({ "to": ["alice"] }),
    );
    assert_eq!(h.reached(&text(&a, "message_id")), ["carol", "helper"]);
    assert_eq!(a["warnings"], json!([]));
    // only what is still open
    let id = card();
    h.ok(
        &h.c.alice,
        answer,
        json!({ "card": id, "answers": [{ "question": "1", "choice": "yes" }] }),
    );
    let a = h.reply(&h.c.alice, &h.c.m_alice, &id, json!({}));
    assert_eq!(a["answered"], json!(["2"]));
    assert_eq!(
        h.see(&h.c.alice, &id)["questions"][0]["answer"]["choice"],
        "yes"
    );
    // an empty text is no answer, and a long one is cut at the answer alone
    let id = card();
    let p = json!({ "member": h.c.m_alice, "inReplyTo": id, "subject": "Re", "body": "" });
    let e = h.no(&h.c.alice, send, p, "a2a.bad_answer");
    assert_eq!(e, json!({ "why": "empty" }));
    let long = "y".repeat(5000);
    let a = h.reply(&h.c.alice, &h.c.m_alice, &id, json!({ "body": long }));
    let m = text(&a, "message_id");
    let cut = h.attr(&h.targets(&m, "answers")[0], "text");
    assert_eq!(cut.as_str().unwrap().chars().count(), 4000);
    assert!(cut.as_str().unwrap().ends_with('…'));
    assert_eq!(h.c.w.borrow().objs[&m].text.as_ref(), Some(&long));
    h.sound();
}

#[test]
fn asking_back_answers_nothing_and_goes_to_the_asker_alone() {
    let h = desk();
    let id = h.card(with(asking(&h, "alice", 2), json!({ "copyTo": ["carol"] })));
    let a = h.reply(
        &h.c.alice,
        &h.c.m_alice,
        &id,
        json!({ "query": true, "body": "" }),
    );
    let m = text(&a, "message_id");
    assert_eq!(h.reached(&m), ["helper"]);
    assert!(a.get("answered").is_none());
    assert!(h.targets(&m, "answers").is_empty());
    assert_eq!(h.tasks().len(), 1);
    assert_eq!(h.see(&h.c.alice, &id)["state"], "open");
    let a = h.reply(
        &h.c.alice,
        &h.c.m_alice,
        &id,
        json!({ "query": true, "to": ["bob"] }),
    );
    assert_eq!(h.reached(&text(&a, "message_id")), ["bob"]);
    // without a card the sender received
    let plain = h.ok(
        &h.account,
        send,
        json!({ "member": h.member, "to": ["alice"], "subject": "s" }),
    );
    let p = json!({ "member": h.c.m_alice, "subject": "Re", "query": true });
    for reply_to in [json!(null), plain["message_id"].clone()] {
        let e = h.no(
            &h.c.alice,
            send,
            with(p.clone(), json!({ "inReplyTo": reply_to })),
            "a2a.bad_parameters",
        );
        assert_eq!(e, json!({ "field": "query" }));
    }
    let own = json!({ "member": h.member, "subject": "s", "inReplyTo": id, "query": true });
    h.no(&h.account, send, own.clone(), "a2a.bad_parameters");
    h.no(
        &h.account,
        send,
        with(own.clone(), json!({ "query": "yes" })),
        "a2a.bad_parameters",
    );
    // `false` is fine everywhere, and the asker's own message is an ordinary one to everybody
    let a = h.ok(&h.account, send, with(own, json!({ "query": false })));
    assert_eq!(
        h.reached(&text(&a, "message_id")),
        ["alice", "bob", "carol"]
    );
    assert_eq!(h.tasks().len(), 1);
}

#[test]
fn a_message_about_a_settled_card_stays_among_those_concerned() {
    let h = desk();
    let card = |p: Value| h.card(with(p, json!({ "copyTo": ["carol"] })));
    let answered = card(asking(&h, "alice", 1));
    h.reply(&h.c.alice, &h.c.m_alice, &answered, json!({}));
    let withdrawn = card(asking(&h, "alice", 1));
    h.ok(&h.account, withdraw_card, json!({ "card": withdrawn }));
    let info = card(telling(&h, "alice"));
    for id in [answered, withdrawn, info] {
        let a = h.reply(&h.c.alice, &h.c.m_alice, &id, json!({ "body": "" }));
        let m = text(&a, "message_id");
        assert_eq!(h.reached(&m), ["carol", "helper"]);
        assert!(h.targets(&m, "answers").is_empty() && a.get("answered").is_none());
        let a = h.reply(&h.c.alice, &h.c.m_alice, &id, json!({ "to": ["bob"] }));
        assert_eq!(h.reached(&text(&a, "message_id")), ["bob"]);
    }
}

#[test]
fn an_answer_is_kept_when_the_asker_is_gone() {
    let h = desk();
    let card = || h.card(with(asking(&h, "carol", 1), json!({ "copyTo": ["alice"] })));
    let (a, b, c) = (card(), card(), card());
    h.ok(&h.c.alice, remove_agent, json!({ "agent": h.agent }));
    let p = |id: &str| json!({ "card": id, "answers": [{ "question": "1", "choice": "yes" }] });
    let done = h.ok(&h.c.carol, answer, p(&a));
    assert_eq!(ids_of(&done["warnings"]), ["a2a.asker_left"]);
    assert_eq!(done["recipients"], names(&["alice"]));
    assert_eq!(h.see(&h.c.alice, &a)["state"], "answered");
    // the reader leaves as well: kept without any delivery
    h.ok(&h.c.alice, leave, json!({ "member": h.c.m_alice }));
    let done = h.ok(&h.c.carol, answer, p(&b));
    assert_eq!(
        ids_of(&done["warnings"]),
        ["a2a.asker_left", "a2a.copy_reader_left"]
    );
    assert_eq!(done["recipients"], json!([]));
    let done = h.reply(&h.c.carol, &h.c.m_carol, &c, json!({}));
    assert_eq!(
        ids_of(&done["warnings"]),
        ["a2a.asker_left", "a2a.copy_reader_left"]
    );
    assert_eq!(done["answered"], json!(["1"]));
    h.sound();
}

// ---------------------------------------------------------------------------------------------
// Replacing and withdrawing

#[test]
fn a_card_takes_the_place_of_an_unanswered_one() {
    let h = desk();
    let old = h.card(asking(&h, "alice", 2));
    let p = with(
        asking(&h, "", 1),
        json!({ "to": null, "replaces": old, "key": "ANG-13" }),
    );
    let sent = h.ok(&h.account, send_card, p.clone());
    assert_eq!(sent["replaced"], old);
    let new = text(&sent, "message_id");
    assert_eq!(h.reached(&new), ["alice"]);
    assert_eq!(h.attr(&h.delivery(&old), "state"), "handled");
    assert_eq!(h.tasks(), [h.delivery(&new)]);
    let seen = h.see(&h.c.alice, &old);
    assert_eq!(seen["state"], "replaced");
    assert_eq!(seen["replaced_by"], new);
    assert_eq!(h.see(&h.c.alice, &new)["replaces"], old);
    // once only, and it takes no answers any more
    let e = h.no(&h.account, send_card, p, "a2a.card_replaced");
    assert_eq!(e, json!({ "card": old, "replaced_by": new }));
    let p = json!({ "card": old, "answers": [{ "question": "1", "choice": "yes" }] });
    let e = h.no(&h.c.alice, answer, p, "a2a.card_replaced");
    assert_eq!(e["replaced_by"], new);
    // not after the first answer
    let id = h.card(asking(&h, "alice", 2));
    h.ok(
        &h.c.alice,
        answer,
        json!({ "card": id, "answers": [{ "question": "2", "choice": "yes" }] }),
    );
    let p = with(asking(&h, "alice", 1), json!({ "replaces": id }));
    h.no(&h.account, send_card, p, "a2a.card_answered");
    h.no(
        &h.account,
        withdraw_card,
        json!({ "card": id }),
        "a2a.card_answered",
    );
    // not to somebody else, and not a card of somebody else
    let id = h.card(asking(&h, "alice", 1));
    let p = with(asking(&h, "carol", 1), json!({ "replaces": id }));
    let e = h.no(&h.account, send_card, p, "a2a.card_recipient");
    assert_eq!(e["why"], "differs");
    let plain = h.ok(
        &h.account,
        send,
        json!({ "member": h.member, "to": ["alice"], "subject": "s" }),
    );
    let plain = text(&plain, "message_id");
    for (who, member, id) in [
        (&h.c.bob, &h.c.m_bob, &id),
        (&h.account, &h.member, &plain),
        (&h.account, &h.member, &h.c.team),
    ] {
        let p = with(
            asking(&h, "alice", 1),
            json!({ "replaces": id, "member": member }),
        );
        h.no(who, send_card, p, "a2a.unknown_card");
        h.no(
            who,
            withdraw_card,
            json!({ "card": id }),
            "a2a.unknown_card",
        );
    }
    h.sound();
}

#[test]
fn a_withdrawn_card_leaves_a_note_that_wakes_nobody() {
    let h = desk();
    let id = h.card(with(
        asking(&h, "alice", 1),
        json!({ "copyTo": ["carol"], "subject": "S".repeat(256) }),
    ));
    h.ok(&h.c.carol, leave, json!({ "member": h.c.m_carol }));
    let done = h.ok(
        &h.account,
        withdraw_card,
        json!({ "card": id, "reason": "Settled by phone" }),
    );
    assert_eq!(done["card"], json!({ "key": "ANG-12", "kind": "info" }));
    let note = text(&done, "message_id");
    let d = h.delivery(&note);
    assert_eq!(h.attr(&d, "state"), "handled");
    assert_eq!(h.attr(&d, "handledAt"), h.attr(&note, "sentAt"));
    assert!(h.tasks().is_empty());
    let subject = h.attr(&note, "subject");
    assert!(subject.as_str().unwrap().starts_with("Withdrawn: SSS"));
    assert_eq!(subject.as_str().unwrap().chars().count(), 256);
    assert_eq!(h.attr(&note, "rank"), 60);
    assert_eq!(h.see(&h.c.alice, &note)["copy_to"], json!([]));
    assert_eq!(
        h.c.w.borrow().objs[&note].text.as_deref(),
        Some("Settled by phone")
    );
    assert_eq!(h.see(&h.c.alice, &id)["state"], "withdrawn");
    // without a reason a fixed text; information is replaced, never withdrawn
    let info = h.card(telling(&h, "alice"));
    let done = h.ok(&h.account, withdraw_card, json!({ "card": info }));
    let note = text(&done, "message_id");
    assert_eq!(
        h.c.w.borrow().objs[&note].text.as_deref(),
        Some("The card I-1 is withdrawn.")
    );
    assert_eq!(h.see(&h.c.alice, &info)["state"], "replaced");
    let info = h.card(telling(&h, "alice"));
    h.card(with(telling(&h, "alice"), json!({ "replaces": info })));
    assert_eq!(h.see(&h.account, &info)["state"], "replaced");
    h.no(
        &h.account,
        withdraw_card,
        json!({ "card": id, "reason": 1 }),
        "a2a.card_replaced",
    );
    let id = h.card(asking(&h, "alice", 1));
    h.no(
        &h.account,
        withdraw_card,
        json!({ "card": id, "reason": 1 }),
        "a2a.bad_parameters",
    );
    h.no(
        &h.account,
        withdraw_card,
        json!({ "card": id, "reason": "x".repeat(2001) }),
        "a2a.too_long",
    );
}

#[test]
fn cards_of_somebody_who_left_carry_no_task_and_can_still_be_withdrawn() {
    let h = desk();
    let (one, two) = (
        h.card(asking(&h, "carol", 1)),
        h.card(asking(&h, "carol", 2)),
    );
    let other = h.card(asking(&h, "alice", 1));
    h.ok(&h.c.carol, leave, json!({ "member": h.c.m_carol }));
    assert_eq!(h.tasks(), [h.delivery(&other)]);
    let seen = h.see(&h.account, &one);
    assert_eq!(seen["state"], "open");
    assert_eq!(seen["recipient_left"], true);
    assert_eq!(h.see(&h.c.carol, &one)["team"]["name"], "Crew");
    let p = json!({ "card": one, "answers": [{ "question": "1", "choice": "yes" }] });
    h.no(&h.c.carol, answer, p, "a2a.left");
    let done = h.ok(&h.account, withdraw_card, json!({ "card": one }));
    assert_eq!(done["recipients"], json!([]));
    assert_eq!(ids_of(&done["warnings"]), ["a2a.recipient_left"]);
    assert_eq!(h.see(&h.account, &one)["state"], "withdrawn");
    let left = |p: Value| {
        let e = h.no(&h.account, send_card, p, "a2a.card_recipient");
        assert_eq!(e["why"], "left");
    };
    left(with(asking(&h, "carol", 1), json!({ "replaces": two })));
    let note = text(&done, "message_id");
    let seen = h.see(&h.account, &note);
    assert_eq!(seen["recipient_name"], Value::Null);
    assert_eq!(seen["recipient_left"], true);
    assert_eq!(seen["state"], Value::Null);
    left(with(telling(&h, "carol"), json!({ "replaces": note })));
    h.no(
        &h.account,
        withdraw_card,
        json!({ "card": note }),
        "a2a.card_recipient",
    );
    // information still takes the place of the second
    h.card(with(telling(&h, "carol"), json!({ "replaces": two })));
    h.sound();
}

// ---------------------------------------------------------------------------------------------
// State, data sources

#[test]
fn whoever_only_got_the_card_passed_on_sees_that_it_is_answered_and_not_what() {
    let h = desk();
    let id = h.card(asking(&h, "carol", 1));
    let p = json!({ "member": h.c.m_carol, "to": ["bob"], "subject": "fw", "attachments": [{ "name": "c", "message_id": id }] });
    h.ok(&h.c.carol, send, p);
    h.reply(&h.c.carol, &h.c.m_carol, &id, json!({}));
    let seen = h.see(&h.c.bob, &id);
    assert_eq!(seen["state"], "answered");
    assert_eq!(seen["questions"][0]["answered"], true);
    assert_eq!(seen["questions"][0]["answer"], Value::Null);
    assert_eq!(seen["questions"][0]["earlier"], 0);
    for who in [&h.account, &h.c.alice, &h.c.carol] {
        assert_eq!(
            h.see(who, &id)["questions"][0]["answer"]["text"],
            "With care"
        );
    }
    // whether information was dealt with is for its recipient alone
    let id = h.card(telling(&h, "carol"));
    for state in ["open", "handled"] {
        let seen = h.see(&h.c.carol, &id);
        assert_eq!(seen["state"], state);
        assert_eq!(
            seen["delivery"],
            json!({ "id": h.delivery(&id), "state": state })
        );
        for who in [&h.account, &h.c.alice] {
            assert_eq!(h.see(who, &id)["state"], Value::Null);
            assert_eq!(h.see(who, &id)["delivery"], Value::Null);
        }
        h.ok(
            &h.c.carol,
            mark_handled,
            json!({ "member": h.c.m_carol, "id": id }),
        );
    }
    // the same answer for a message that is no card and for a card one does not read
    let plain = h.ok(
        &h.account,
        send,
        json!({ "member": h.member, "to": ["bob"], "subject": "s" }),
    );
    for id in [text(&plain, "message_id"), id] {
        let e = refusal(
            h.source(&h.c.bob, cards::card, json!({ "id": id })),
            "a2a.unknown_card",
        );
        assert_eq!(e, json!({ "card": id }));
    }
}

#[test]
fn a_handled_card_with_open_questions_still_waits() {
    let h = desk();
    let id = h.card(asking(&h, "alice", 1));
    h.ok(
        &h.c.alice,
        mark_handled,
        json!({ "member": h.c.m_alice, "id": id }),
    );
    assert_eq!(h.see(&h.c.alice, &id)["state"], "open");
    assert_eq!(
        h.listed(&h.c.alice, json!({ "box": "open" })),
        std::slice::from_ref(&id)
    );
    h.ok(
        &h.c.alice,
        answer,
        json!({ "card": id, "answers": [{ "question": "1", "choice": "yes" }] }),
    );
    assert!(h.tasks().is_empty());
}

#[test]
fn the_boxes_hold_each_card_once_in_their_order() {
    let h = desk();
    let ranked = |to: &str, rank: u32| h.card(with(asking(&h, to, 1), json!({ "rank": rank })));
    let (low, high, later) = (
        ranked("alice", 10),
        ranked("alice", 80),
        ranked("alice", 80),
    );
    let info = h.card(telling(&h, "alice"));
    ranked("carol", 90);
    // a reader of every task still sees only the own cards
    h.c.w.borrow_mut().assign("tasks:reader", &h.c.alice);
    let open = [high.clone(), later.clone(), low.clone(), info.clone()];
    assert_eq!(h.listed(&h.c.alice, json!({ "box": "open" })), open);
    let mut paged = Vec::new();
    for offset in [0, 2, 4] {
        paged.extend(h.listed(
            &h.c.alice,
            json!({ "box": "open", "offset": offset, "limit": 2 }),
        ));
    }
    assert_eq!(paged, open);
    // a second team
    let t = h.ok(
        &h.c.alice,
        create_team,
        json!({ "name": "Other", "memberName": "alice" }),
    );
    h.ok(
        &h.c.alice,
        invite,
        json!({ "member": t["member"], "account": "carol", "name": "carol", "mission": "m" }),
    );
    let m2 = h.targets(&h.c.carol, "a2aMembers")[1].clone();
    h.ok(&h.c.carol, join, json!({ "member": m2 }));
    let p = with(asking(&h, "alice", 3), json!({ "member": m2, "rank": 100 }));
    let there = text(&h.ok(&h.c.carol, send_card, p), "message_id");
    let all = h
        .source(&h.c.alice, cards::cards, json!({ "box": "open" }))
        .unwrap();
    assert_eq!(all["entries"].as_array().unwrap().len(), 5);
    let e = &all["entries"][0];
    assert_eq!(e["message_id"], there);
    assert_eq!(e["team"], json!({ "id": t["team"], "name": "Other" }));
    assert_eq!(e["open_questions"], 3);
    assert_eq!(e["member"], t["member"]);
    assert!(e.get("questions").is_none());
    assert_eq!(
        h.listed(&h.c.alice, json!({ "box": "open", "member": h.c.m_alice })),
        open
    );
    // what is done goes to the archive, newest first; the sender sees states
    h.reply(&h.c.alice, &h.c.m_alice, &low, json!({}));
    h.ok(
        &h.c.alice,
        mark_handled,
        json!({ "member": h.c.m_alice, "id": info }),
    );
    let note = text(
        &h.ok(&h.account, withdraw_card, json!({ "card": later })),
        "message_id",
    );
    assert_eq!(
        h.listed(&h.c.alice, json!({ "box": "archive" })),
        [note, info, later, low]
    );
    let sent = h
        .source(&h.account, cards::cards, json!({ "box": "sent" }))
        .unwrap();
    let states: Vec<&Value> = sent["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["state"])
        .collect();
    assert_eq!(
        json!(states),
        json!([null, "open", null, "withdrawn", "open", "answered"])
    );
    // refused
    let e = |p: Value, id: &str| refusal(h.source(&h.c.alice, cards::cards, p), id);
    e(
        json!({ "box": "open", "member": h.c.m_carol }),
        "a2a.not_your_member",
    );
    assert_eq!(
        e(json!({ "box": "x" }), "a2a.bad_parameters"),
        json!({ "field": "box" })
    );
    e(json!({ "box": "open", "limit": 0 }), "a2a.bad_window");
}

#[test]
fn envelopes_tell_cards_from_messages() {
    let h = desk();
    let old = h.card(asking(&h, "alice", 1));
    let new = h.card(with(asking(&h, "alice", 1), json!({ "replaces": old })));
    h.ok(
        &h.account,
        send,
        json!({ "member": h.member, "to": ["alice"], "subject": "s" }),
    );
    let alice = Handle {
        w: &h.c.w,
        me: h.c.alice.clone(),
    };
    let bot = Handle {
        w: &h.c.w,
        me: h.account.clone(),
    };
    let received = inbox(&alice, &json!({ "member": h.c.m_alice })).unwrap();
    let sent = outbox(&bot, &json!({ "member": h.member })).unwrap();
    for list in [received, sent] {
        let e = list["entries"].as_array().unwrap();
        assert!(e[0].get("card").is_none() && e[0].get("replaces").is_none());
        assert_eq!(e[1]["message_id"], new);
        assert_eq!(e[1]["card"], json!({ "key": "ANG-12", "kind": "question" }));
        assert_eq!(e[1]["replaces"], old);
        assert!(e[2].get("replaces").is_none());
    }
}

/// The envelope of a message as `message` answers it.
fn enveloped(h: &Hosted, who: &str, id: &str) -> Value {
    h.source(who, |caller, _, p| message(caller, p), json!({ "id": id }))
        .unwrap()
}

#[test]
fn an_envelope_says_whether_a_person_sent_the_message() {
    let h = desk();
    let (alice, bot) = (h.c.alice.clone(), h.account.clone());
    let write = |who: &str, member: &str, to: &str| {
        let p = json!({ "member": member, "to": [to], "subject": "s", "body": "b" });
        text(&h.ok(who, send, p), "message_id")
    };
    let of_person = write(&alice, &h.c.m_alice, "helper");
    let of_agent = write(&bot, &h.member, "alice");
    assert_eq!(h.attr(&of_person, "senderKind"), "person");
    assert_eq!(h.attr(&of_agent, "senderKind"), "agent");
    let e = enveloped(&h, &bot, &of_person);
    assert_eq!(e["sender_person"], true);
    assert_eq!(e["sender_kind"], "peer");
    assert!(e.get("answers").is_none() && e.get("in_reply_to_card").is_none());
    assert_eq!(enveloped(&h, &alice, &of_agent)["sender_person"], false);
    // cards of either, and what takes their place
    let card = h.card(asking(&h, "alice", 1));
    let gone = h.ok(&bot, withdraw_card, json!({ "card": card }));
    for id in [card, text(&gone, "message_id")] {
        assert_eq!(enveloped(&h, &alice, &id)["sender_person"], false);
    }
    let p = with(asking(&h, "carol", 1), json!({ "member": h.c.m_alice }));
    let id = text(&h.ok(&alice, send_card, p), "message_id");
    assert_eq!(enveloped(&h, &h.c.carol, &id)["sender_person"], true);
    // the inbox says it as well
    let handle = Handle {
        w: &h.c.w,
        me: bot.clone(),
    };
    let received = inbox(&handle, &json!({ "member": h.member })).unwrap();
    assert_eq!(received["entries"][0]["sender_person"], true);
}

#[test]
fn an_envelope_tells_an_answer_from_a_question_back() {
    let h = desk();
    let (alice, carol) = (h.c.alice.clone(), h.c.carol.clone());
    let id = h.card(with(asking(&h, "alice", 3), json!({ "copyTo": ["carol"] })));
    let sent = |a: Value| text(&a, "message_id");
    let back = sent(h.reply(&alice, &h.c.m_alice, &id, json!({ "query": true })));
    let e = enveloped(&h, &h.account, &back);
    assert_eq!(e["sender_person"], true);
    assert!(e.get("answers").is_none());
    assert_eq!(
        (&e["in_reply_to"], &e["in_reply_to_card"]),
        (&json!(id), &json!("ANG-12"))
    );
    let p = json!({ "card": id, "answers": [{ "question": "2", "choice": "yes" }] });
    let one = sent(h.ok(&alice, answer, p));
    let rest = sent(h.reply(&alice, &h.c.m_alice, &id, json!({})));
    for (m, answers) in [(&one, 1), (&rest, 2)] {
        let e = enveloped(&h, &h.account, m);
        assert_eq!(
            (&e["answers"], &e["in_reply_to_card"]),
            (&json!(answers), &json!("ANG-12"))
        );
        // who gets the answers as well reads how many, and nothing of the card
        let e = enveloped(&h, &carol, m);
        assert_eq!(
            (&e["answers"], &e["sender_person"]),
            (&json!(answers), &json!(true))
        );
        assert!(e.get("in_reply_to_card").is_none());
    }
    // a reply to what is no card
    let p = json!({ "member": h.member, "to": ["alice"], "subject": "s", "body": "b", "inReplyTo": rest });
    let thanks = sent(h.ok(&h.account, send, p));
    let e = enveloped(&h, &alice, &thanks);
    assert!(e["in_reply_to"] == rest && e.get("in_reply_to_card").is_none());
}

#[test]
fn messages_from_before_say_so_only_when_they_answer() {
    let h = desk();
    let alice = h.c.alice.clone();
    let id = h.card(asking(&h, "alice", 1));
    let back = h.reply(&alice, &h.c.m_alice, &id, json!({ "query": true }));
    let answered = h.reply(&alice, &h.c.m_alice, &id, json!({}));
    let (back, answered) = (text(&back, "message_id"), text(&answered, "message_id"));
    for m in [&id, &back, &answered] {
        let mut w = h.c.w.borrow_mut();
        assert!(
            w.objs
                .get_mut(m)
                .unwrap()
                .attrs
                .remove("senderKind")
                .is_some()
        );
    }
    for m in [&id, &back] {
        assert!(enveloped(&h, &alice, m).get("sender_person").is_none());
    }
    let e = enveloped(&h, &h.account, &answered);
    assert_eq!(
        (&e["sender_person"], &e["answers"]),
        (&json!(true), &json!(1))
    );
}

#[test]
fn a_card_without_its_subject_key_or_kind_is_refused() {
    let h = desk();
    let without = |field: &str, id: &str| {
        let p = with(asking(&h, "alice", 1), json!({ field: null }));
        h.no(&h.account, send_card, p, id)
    };
    let e = without("subject", "a2a.missing_parameter");
    assert_eq!(e["name"], "subject");
    for field in ["key", "kind"] {
        let e = without(field, "a2a.bad_card");
        assert_eq!((&e["field"], &e["why"]), (&json!(field), &json!("missing")));
    }
}

// ---------------------------------------------------------------------------------------------
// At the same time

/// The loser of two calls learns which objects changed, and nothing of what the recipient alone reads:
/// `refusal` looks at the parameters.
fn lost(r: Result<Value, String>) {
    refusal(r, "a2a.changed");
}

#[test]
fn of_two_calls_about_a_card_one_wins_and_the_other_repeats() {
    let choose =
        |id: &str, q: &str| json!({ "card": id, "answers": [{ "question": q, "choice": "yes" }] });
    // two answers, each to the question the other leaves open
    let h = desk();
    let w = &h.c.w;
    let id = h.card(asking(&h, "alice", 2));
    let r = overtaken(w, &h.c.alice, answer, choose(&id, "1"), &|| {
        h.ok(&h.c.alice, answer, choose(&id, "2"));
    });
    lost(r);
    assert_eq!(
        h.ok(&h.c.alice, answer, choose(&id, "1"))["state"],
        "answered"
    );
    // an answer by message and one by `answer`
    let id = h.card(asking(&h, "alice", 1));
    let p = json!({ "member": h.c.m_alice, "inReplyTo": id, "subject": "Re", "body": "x" });
    let r = overtaken(w, &h.c.alice, send, p, &|| {
        h.ok(&h.c.alice, answer, choose(&id, "1"));
    });
    lost(r);
    // an answer and the withdrawal, either way round
    let id = h.card(asking(&h, "alice", 1));
    let withdraw = json!({ "card": id });
    let r = overtaken(w, &h.account, withdraw_card, withdraw.clone(), &|| {
        h.ok(&h.c.alice, answer, choose(&id, "1"));
    });
    lost(r);
    h.no(&h.account, withdraw_card, withdraw, "a2a.card_answered");
    let id = h.card(asking(&h, "alice", 1));
    let r = overtaken(w, &h.c.alice, answer, choose(&id, "1"), &|| {
        h.ok(&h.account, withdraw_card, json!({ "card": id }));
    });
    lost(r);
    h.no(&h.c.alice, answer, choose(&id, "1"), "a2a.card_replaced");
    // two that take its place
    let id = h.card(asking(&h, "alice", 1));
    let p = with(asking(&h, "alice", 1), json!({ "replaces": id }));
    let r = overtaken(w, &h.account, send_card, p.clone(), &|| {
        h.ok(&h.account, send_card, p.clone());
    });
    lost(r);
    assert_eq!(h.targets(&id, "replacedBy").len(), 1);
    // the recipient only marks information handled: the sender does not learn that
    let id = h.card(telling(&h, "alice"));
    let r = overtaken(w, &h.account, withdraw_card, json!({ "card": id }), &|| {
        h.ok(
            &h.c.alice,
            mark_handled,
            json!({ "member": h.c.m_alice, "id": id }),
        );
    });
    lost(r);
    // two new cards to the same person
    let r = overtaken(w, &h.account, send_card, asking(&h, "alice", 1), &|| {
        h.card(asking(&h, "alice", 1));
    });
    lost(r);
    h.sound();
}

#[test]
fn nobody_leaves_with_the_task_of_a_card() {
    let h = desk();
    let w = &h.c.w;
    let go = json!({ "member": h.c.m_carol });
    let id = h.card(asking(&h, "carol", 1));
    // the card arrives while the member leaves
    let r = overtaken(w, &h.c.carol, leave, go.clone(), &|| {
        h.card(asking(&h, "carol", 1));
    });
    lost(r);
    // an answer does
    let p = json!({ "card": id, "answers": [{ "question": "1", "choice": "yes" }] });
    let r = overtaken(w, &h.c.carol, leave, go.clone(), &|| {
        h.ok(&h.c.carol, answer, p.clone());
    });
    lost(r);
    h.sound();
    // the other way round: the member has left when the card or the answer is written
    let before = w.borrow().clone();
    let r = overtaken(w, &h.account, send_card, asking(&h, "carol", 1), &|| {
        h.ok(&h.c.carol, leave, go.clone());
    });
    lost(r);
    h.no(
        &h.account,
        send_card,
        asking(&h, "carol", 1),
        "a2a.card_recipient",
    );
    h.sound();
    *w.borrow_mut() = before;
    let id = h.card(asking(&h, "carol", 1));
    let p = json!({ "card": id, "answers": [{ "question": "1", "choice": "yes" }] });
    let r = overtaken(w, &h.c.carol, answer, p.clone(), &|| {
        h.ok(&h.c.carol, leave, go.clone());
    });
    lost(r);
    h.no(&h.c.carol, answer, p, "a2a.left");
    h.sound();
}

#[test]
fn whenever_an_operation_is_overtaken_it_succeeds_or_says_that_something_changed() {
    type Call<'a> = (
        &'a str,
        fn(&Hosted) -> String,
        Op,
        fn(&Hosted, &str) -> Value,
    );
    let person: fn(&Hosted) -> String = |h| h.c.carol.clone();
    let agent: fn(&Hosted) -> String = |h| h.account.clone();
    // each about the card `id` with two questions to Carol
    let first: Call = (
        "first answer",
        person,
        answer,
        |_, id| json!({ "card": id, "answers": [{ "question": "1", "choice": "yes" }] }),
    );
    let all: Call = (
        "all answers",
        person,
        answer,
        |_, id| json!({ "card": id, "answers": [{ "question": "1", "text": "x" }, { "question": "2", "text": "y" }] }),
    );
    let message: Call = (
        "reply",
        person,
        send,
        |h, id| json!({ "member": h.c.m_carol, "inReplyTo": id, "subject": "Re", "body": "x", "to": [] }),
    );
    let back: Call = (
        "withdrawal",
        agent,
        withdraw_card,
        |_, id| json!({ "card": id }),
    );
    let instead: Call = ("replacement", agent, send_card, |h, id| {
        with(asking(h, "carol", 1), json!({ "replaces": id }))
    });
    let another: Call = ("new card", agent, send_card, |h, _| asking(h, "carol", 1));
    let gone: Call = (
        "leaving",
        person,
        leave,
        |h, _| json!({ "member": h.c.m_carol }),
    );
    let calls = [first, all, message, back, instead, another, gone];
    for (name, who, op, p) in calls {
        for (ahead, who2, op2, p2) in calls {
            let what = |n: usize| format!("{name} overtaken by {ahead} after read {n}");
            let reads = overtaken_anywhere(|n| {
                let h = desk();
                let id = h.card(asking(&h, "carol", 2));
                let other = || {
                    h.ok(&who2(&h), op2, p2(&h, &id));
                };
                let r = overtaken_at(&h.c.w, &who(&h), op, p(&h, &id), &other, Some(n))?;
                if let Err(e) = &r {
                    let e = kernel_error_id(e).unwrap_or_else(|| panic!("{}: {e}", what(n)));
                    // what a call after the other would say, or that something changed
                    let after = [
                        "a2a.changed",
                        "a2a.card_answered",
                        "a2a.card_replaced",
                        "a2a.card_recipient",
                        "a2a.left",
                    ];
                    // the membership of the group of the team is gone when it is read
                    let gone = name == "leaving" && ahead == name && e == "object.not_found";
                    assert!(gone || after.contains(&e.as_str()), "{}: {e}", what(n));
                }
                h.sound();
                Some(())
            });
            assert!(reads > 3, "{}", what(reads));
        }
    }
}

#[test]
fn a_lock_conflict_of_the_kernel_goes_through_unchanged() {
    let h = desk();
    let orders = h.c.w.borrow().orders;
    h.c.w.borrow_mut().crash_at = Some(orders + 1);
    h.c.w.borrow_mut().crash_with = Some(err("order.retry"));
    h.no(&h.account, send_card, asking(&h, "alice", 1), "order.retry");
}

// ---------------------------------------------------------------------------------------------
// Hooks

#[test]
fn nobody_writes_past_the_operations() {
    let h = desk();
    let w = &h.c.w;
    let id = h.card(asking(&h, "alice", 1));
    let plain = h.ok(
        &h.account,
        send,
        json!({ "member": h.member, "to": ["alice"], "subject": "s" }),
    );
    let (d, ordinary) = (h.delivery(&id), h.delivery(&text(&plain, "message_id")));
    for op in [
        json!({ "op": "detach", "id": d, "type": TASK }),
        json!({ "op": "attach", "id": d, "type": "tasks:Deadline", "values": {} }),
        json!({ "op": "attach", "id": ordinary, "type": TASK, "values": { "status": "open" } }),
        json!({ "op": "freeze", "id": d }),
        json!({ "op": "freeze", "id": h.c.m_alice }),
        json!({ "op": "freeze", "id": h.c.team }),
        json!({ "op": "freeze", "id": h.agent }),
        json!({ "op": "update", "id": d, "types": { DELIVERY: { "state": "handled" } } }),
        json!({ "op": "create", "ref": "x", "room": "a2a", "types": { CARD: {} } }),
        json!({ "op": "create", "ref": "x", "room": "a2a", "types": { QUESTION: {} } }),
        json!({ "op": "create", "ref": "x", "room": "a2a", "types": { ANSWER: {} } }),
        json!({ "op": "attach", "id": plain["message_id"], "type": CARD, "values": {} }),
        json!({ "op": "delete", "id": id }),
        json!({ "op": "delete", "id": plain["message_id"] }),
    ] {
        let before = w.borrow().clone();
        for who in [&h.c.alice, &h.admin] {
            let r = w.borrow_mut().apply_as(who, &json!([op]));
            refusal(r, "a2a.read_only");
        }
        *w.borrow_mut() = before;
    }
    // who does not read an object learns nothing of it: the kernel looks at that first
    let nobody = w.borrow_mut().person("nobody");
    for op in [
        json!({ "op": "update", "id": d, "types": { DELIVERY: { "state": "handled" } } }),
        json!({ "op": "detach", "id": d, "type": TASK }),
        json!({ "op": "attach", "id": d, "type": "tasks:Deadline", "values": {} }),
        json!({ "op": "unlink", "id": d, "end": "recipient" }),
        json!({ "op": "freeze", "id": d }),
        json!({ "op": "delete", "id": id }),
    ] {
        let r = w.borrow_mut().apply_as(&nobody, &json!([op]));
        refusal(r, "object.not_found");
    }
    // the module's own account cannot make a sent message a card, nor add a question to one
    let attach = json!([{ "op": "attach", "id": plain["message_id"], "type": CARD, "values": {} }]);
    refusal(w.borrow_mut().apply(&attach), "object.frozen");
    let late = json!([{ "op": "create", "ref": "late", "room": "a2a", "types": { QUESTION: question(2) } },
        { "op": "link", "reference": "a2a:CardQuestion.message", "from": "late", "to": id }]);
    let before = w.borrow().clone();
    refusal(w.borrow_mut().apply(&late), "object.frozen");
    *w.borrow_mut() = before;
    // the before-hook itself
    let carrier = w.borrow().carrier.clone();
    let ask = |who: &str, p: Value| {
        let handle = |me: &str| Handle { w, me: me.into() };
        guard(&handle(who), &handle(&carrier), &p)
    };
    let off =
        |id: &str, t: &str| json!({ "on": "detach", "type": DELIVERY, "id": id, "typeName": t });
    refusal(ask(&h.admin, off(&d, TASK)), "a2a.read_only");
    refusal(ask(&h.admin, off(&ordinary, DELIVERY)), "a2a.read_only");
    ask(&h.admin, off(&ordinary, TASK)).unwrap();
    ask(&carrier, off(&d, TASK)).unwrap();
    // a worker may take the mark off, and `tasks` puts it on again in the same order; nobody but `tasks`
    // and administrators put one on
    let mark = |op: &str| json!([{ "op": op, "id": d, "type": KEPT_BY_TASKS[0] }]);
    w.borrow_mut().apply_as(WORKER, &mark("detach")).unwrap();
    finish(w).unwrap();
    assert!(h.has(&d, TASK) && h.has(&d, KEPT_BY_TASKS[0]));
    let before = w.borrow().clone();
    refusal(
        w.borrow_mut().apply_as(WORKER, &mark("attach")),
        "rights.denied",
    );
    *w.borrow_mut() = before;
    // what `tasks` keeps at a task passes, there alone; whether somebody may write it, the rights say
    for t in KEPT_BY_TASKS {
        for on in ["attach", "detach"] {
            let p = |of: &str| json!({ "on": on, "type": of, "id": d, "typeName": t });
            ask("tasks", p(DELIVERY)).unwrap();
            ask("tasks", p(requests::REQUEST)).unwrap();
            refusal(ask("tasks", p("a2a:Agent")), "a2a.read_only");
        }
        let freeze = json!({ "on": "freeze", "type": DELIVERY, "id": d, "typeName": t });
        refusal(ask("tasks", freeze), "a2a.read_only");
    }
    for (on, t) in [
        ("attach", DELIVERY),
        ("freeze", DELIVERY),
        ("freeze", "a2a:Member"),
        ("link", CARD),
        ("create", ANSWER),
    ] {
        refusal(
            ask(
                &h.admin,
                json!({ "on": on, "type": t, "id": ordinary, "typeName": TASK }),
            ),
            "a2a.read_only",
        );
    }
}

#[test]
fn the_role_of_the_task_is_the_modules() {
    let h = desk();
    let d = h.delivery(&h.card(asking(&h, "alice", 1)));
    for values in [
        json!({ "role": null }),
        json!({ "role": "a2a:sponsor" }),
        json!({ "role": null, "subject": "x" }),
    ] {
        let op = json!([{ "op": "update", "id": d, "types": { TASK: values } }]);
        for who in ["tasks", &h.admin, &h.c.alice] {
            refusal(h.c.w.borrow_mut().apply_as(who, &op), "a2a.read_only");
        }
    }
    assert_eq!(h.attr(&d, "role"), MAILBOX);
}

/// The simulated tenant runs the hooks `module.ts` declares; here is what it has to declare, so that
/// nothing about cards is written past the operations.
#[test]
fn the_module_declares_the_hooks_of_cards() {
    let types = include_str!("../../../i3cm/types/a2a.ts");
    let before = |t: &str, on: &str, end: Option<&str>| {
        let n = hooks("before")
            .filter(|h| h.op == "guard" && h.of == t && h.on == [on] && h.end.as_deref() == end)
            .count();
        assert_eq!(n, 1, "{t} {on} {end:?}");
    };
    for t in [CARD, QUESTION, ANSWER] {
        for on in ["create", "update", "delete"] {
            before(t, on, None);
        }
    }
    for on in ["create", "update", "delete", "attach", "detach", "freeze"] {
        before(DELIVERY, on, None);
    }
    for t in ["a2a:Member", "a2a:Team", "a2a:Agent", requests::REQUEST] {
        before(t, "freeze", None);
    }
    // the kernel deletes a frozen object as a whole
    before("a2a:Message", "delete", None);
    before("a2a:Attachment", "delete", None);
    // every reference of these types
    for t in [CARD, QUESTION, ANSWER, DELIVERY, "a2a:Message"] {
        let class = format!("export class {} {{", t.strip_prefix("a2a:").unwrap());
        let start = types.find(&class).unwrap();
        let body = types[start..].split("\n}").next().unwrap();
        let mut references = 0;
        for line in body.lines().filter(|l| l.contains(": Ref<")) {
            let name = line.split(": Ref<").next().unwrap();
            let end = name.split(' ').next_back().unwrap();
            let end = end.trim_end_matches(['?', '!']);
            before(t, "link", Some(end));
            before(t, "unlink", Some(end));
            references += 1;
        }
        assert!(references > 0, "{t}");
    }
    let at_the_end = |t: &str| -> Vec<&str> {
        let h = hooks("transaction").find(|h| h.of == t && h.op == "check");
        h.unwrap().on.iter().map(String::as_str).collect()
    };
    assert_eq!(at_the_end("a2a:Message"), ["create"]);
    assert_eq!(at_the_end(ANSWER), ["create"]);
    assert_eq!(at_the_end(DELIVERY), ["attach", "detach"]);
    assert_eq!(at_the_end("a2a:Member"), ["update", "unlink"]);
    // which accounts may be deleted is for the kernel to say
    assert!(hooks("transaction").all(|h| h.of.starts_with("a2a:")));
}

#[test]
fn the_escalation_of_the_task_stops_nothing() {
    let h = desk();
    let id = h.card(asking(&h, "alice", 1));
    let d = h.delivery(&id);
    let r = h.c.w.borrow_mut().apply_as("tasks", &json!([
        { "op": "update", "id": d, "types": { TASK: { "due": "2020-01-01T00:00:00Z", "escalatedAt": "x", "status": "in_progress", "subject": "!" } } },
        { "op": "link", "reference": "tasks:Task.escalateTo", "from": d, "to": h.c.carol },
        { "op": "link", "reference": "tasks:Task.assignees", "from": d, "to": h.c.carol },
    ]));
    r.unwrap();
    finish(&h.c.w).unwrap();
    assert_eq!(h.see(&h.c.alice, &id)["state"], "open");
    refusal(
        h.source(&h.c.carol, cards::card, json!({ "id": id })),
        "a2a.unknown_card",
    );
    let done = json!([{ "op": "update", "id": d, "types": { TASK: { "status": "done" } } }]);
    refusal(
        h.c.w.borrow_mut().apply_as("tasks", &done),
        "tasks.status_reserved",
    );
    h.reply(&h.c.alice, &h.c.m_alice, &id, json!({}));
    assert!(!h.has(&d, TASK));
    assert!(h.targets(&d, "escalateTo").is_empty());
}

/// The operations of a card written by hand as the carrier: `q` question, `m` message, `d` delivery.
fn by_hand(h: &Hosted, kind: &str, deliveries: &[&str], task: bool) -> Vec<Value> {
    let names: Vec<Value> = deliveries.iter().map(|m| h.attr(m, "name")).collect();
    let mut ops = vec![
        json!({ "op": "create", "ref": "m", "room": "a2a", "types": {
            "a2a:Message": { "subject": "s", "sentAt": "2026-12-03T22:32:42Z", "recipientNames": names },
            CARD: { "key": "K", "kind": kind, "rank": 0, "topics": [] } } }),
        json!({ "op": "link", "reference": "a2a:Message.team", "from": "m", "to": h.c.team }),
        json!({ "op": "link", "reference": "a2a:Message.sender", "from": "m", "to": h.member }),
    ];
    if kind == ASKS {
        let q = with(question(1), json!({ "key": "1", "position": 0 }));
        ops.push(json!({ "op": "create", "ref": "q", "room": "a2a", "types": { QUESTION: q } }));
        ops.push(json!({ "op": "link", "reference": "a2a:CardQuestion.message", "from": "q", "to": "m" }));
    }
    for (i, m) in deliveries.iter().enumerate() {
        let d = format!("d{i}");
        let mut types = json!({ DELIVERY: { "state": "open" } });
        if task {
            types[TASK] = json!({ "subject": "s", "status": "open", "role": MAILBOX });
        }
        ops.push(json!({ "op": "create", "ref": d, "room": "a2a", "types": types }));
        ops.push(
            json!({ "op": "link", "reference": "a2a:Delivery.message", "from": d, "to": "m" }),
        );
        ops.push(
            json!({ "op": "link", "reference": "a2a:Delivery.recipient", "from": d, "to": m }),
        );
    }
    ops
}

#[test]
fn the_hook_refuses_cards_that_do_not_fit() {
    let h = desk();
    let w = &h.c.w;
    let is = |ops: Vec<Value>, what: &str| assert_eq!(forced(w, json!(ops))["what"], what);
    let fits = |ops: &[Value]| {
        let before = w.borrow().clone();
        w.borrow_mut().apply(&json!(ops)).unwrap();
        finish(w).unwrap();
        *w.borrow_mut() = before;
    };
    let (alice, carol, bob) = (
        h.c.m_alice.as_str(),
        h.c.m_carol.as_str(),
        h.c.m_bob.as_str(),
    );
    let link = |reference: &str, from: &str, to: &str| json!({ "op": "link", "reference": reference, "from": from, "to": to });
    let plus = |mut ops: Vec<Value>, more: Vec<Value>| {
        ops.extend(more);
        ops
    };
    fits(&by_hand(&h, ASKS, &[alice], true));
    fits(&by_hand(&h, INFO, &[alice], false));
    is(by_hand(&h, ASKS, &[alice], false), "card");
    is(by_hand(&h, INFO, &[alice], true), "card");
    is(by_hand(&h, ASKS, &[alice, carol], true), "card");
    is(by_hand(&h, ASKS, &[], true), "card");
    is(by_hand(&h, INFO, &[], false), "card");
    is(by_hand(&h, ASKS, &[bob], true), "card");
    for to in [alice, h.member.as_str()] {
        is(
            plus(
                by_hand(&h, INFO, &[alice], false),
                vec![link("a2a:Card.copyTo", "m", to)],
            ),
            "card",
        );
    }
    // the form of the question
    for more in [
        json!({ "options": ["yes"] }),
        json!({ "recommendation": "?" }),
        json!({ "example": "" }),
    ] {
        let bad = json!({ "op": "update", "id": "q", "types": { QUESTION: more } });
        is(plus(by_hand(&h, ASKS, &[alice], true), vec![bad]), "card");
    }
    // a message that is no card asks nothing and replaces nothing
    let mut plain = by_hand(&h, ASKS, &[alice], false);
    plain[0]["types"].as_object_mut().unwrap().remove(CARD);
    is(plain, "card");
    let old = h.card(asking(&h, "alice", 2));
    let mut plain = by_hand(&h, INFO, &[alice], false);
    plain[0]["types"].as_object_mut().unwrap().remove(CARD);
    is(
        plus(plain, vec![link("a2a:Message.replaces", "m", &old)]),
        "card",
    );
    // replacing without taking the task off, for somebody else, and an answered one
    let replaces = |to: &str, old: &str| {
        plus(
            by_hand(&h, INFO, &[to], false),
            vec![link("a2a:Message.replaces", "m", old)],
        )
    };
    is(replaces(alice, &old), "card");
    let d = h.delivery(&old);
    is(plus(requests::task_off(&d), replaces(carol, &old)), "card");
    fits(&plus(requests::task_off(&d), replaces(alice, &old)));
    // the task alone
    assert_eq!(
        forced(w, json!(requests::task_off(&d))),
        json!({ "what": "delivery", "id": d })
    );
    let other = json!([{ "op": "attach", "id": d, "type": "tasks:Deadline", "values": {} }]);
    assert_eq!(forced(w, other)["what"], "delivery");
    // a member that leaves with it
    let gone =
        json!([{ "op": "update", "id": alice, "types": { "a2a:Member": { "state": "left" } } }]);
    assert_eq!(forced(w, gone), json!({ "what": "member", "id": alice }));
    // answers
    let q = h.targets(&old, "questions");
    let foreign = h.card(asking(&h, "alice", 1));
    let foreign = h.targets(&foreign, "questions")[0].clone();
    let answers = |sender: &str, to: &str, given: &[(&str, Value)]| {
        let mut ops = vec![
            json!({ "op": "create", "ref": "r", "room": "a2a", "types": { "a2a:Message": { "subject": "Re", "recipientNames": [] } } }),
            link("a2a:Message.team", "r", &h.c.team),
            link("a2a:Message.sender", "r", sender),
            link("a2a:Message.inReplyTo", "r", to),
        ];
        for (i, (q, values)) in given.iter().enumerate() {
            let a = format!("x{i}");
            ops.push(
                json!({ "op": "create", "ref": a, "room": "a2a", "types": { ANSWER: values } }),
            );
            ops.push(link("a2a:Answer.message", &a, "r"));
            ops.push(link("a2a:Answer.question", &a, q));
        }
        ops
    };
    let yes = || json!({ "choice": "yes" });
    fits(&answers(alice, &old, &[(&q[0], yes())]));
    is(answers(carol, &old, &[(&q[0], yes())]), "answer");
    is(answers(alice, &old, &[(&foreign, yes())]), "answer");
    is(
        answers(alice, &old, &[(&q[0], json!({ "choice": "maybe" }))]),
        "answer",
    );
    is(answers(alice, &old, &[(&q[0], json!({}))]), "answer");
    is(
        answers(alice, &old, &[(&q[0], yes()), (&q[0], yes())]),
        "answer",
    );
    // the last answer without taking the task off
    is(
        answers(alice, &old, &[(&q[0], yes()), (&q[1], yes())]),
        "answer",
    );
    let done = plus(
        requests::task_off(&d),
        answers(alice, &old, &[(&q[0], yes()), (&q[1], yes())]),
    );
    fits(&done);
    // an answered card is not replaced any more
    h.ok(
        &h.c.alice,
        answer,
        json!({ "card": old, "answers": [{ "question": "1", "choice": "yes" }] }),
    );
    is(plus(requests::task_off(&d), replaces(alice, &old)), "card");
}

#[test]
fn sending_and_withdrawing_in_one_order_fits() {
    let h = desk();
    let w = &h.c.w;
    let sys_id = w.borrow().carrier.clone();
    let caller = Handle {
        w,
        me: h.account.clone(),
    };
    let sys = Handle { w, me: sys_id };
    let sent = send_card(&caller, &sys, &asking(&h, "alice", 1)).unwrap();
    // another module calls both operations: each has local names of its own
    w.borrow_mut().local.clear();
    withdraw_card(&caller, &sys, &json!({ "card": sent["message_id"] })).unwrap();
    finish(w).unwrap();
    assert!(h.tasks().is_empty());
    h.sound();
}

#[test]
fn cards_give_nobody_a_new_right() {
    let h = desk();
    let before = h.c.w.borrow().of_type("base:Assignment");
    let id = h.card(with(asking(&h, "alice", 2), json!({ "copyTo": ["bob"] })));
    h.reply(&h.c.alice, &h.c.m_alice, &id, json!({}));
    h.ok(
        &h.account,
        withdraw_card,
        json!({ "card": h.card(asking(&h, "carol", 1)) }),
    );
    h.ok(&h.c.carol, leave, json!({ "member": h.c.m_carol }));
    assert_eq!(h.c.w.borrow().of_type("base:Assignment"), before);
}
