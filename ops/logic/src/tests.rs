use super::rules::*;
use super::*;

fn peer(id: &str, name: &str) -> Peer {
    Peer {
        id: id.into(),
        name: name.into(),
        account: format!("acc-{id}"),
    }
}

#[test]
fn names_follow_the_rules() {
    assert!(name("reviewer-2", "name").is_ok());
    assert!(name("Review Agent", "name").is_ok());
    for wrong in [
        "",
        " lead",
        "lead ",
        "two  spaces",
        "a/b",
        "tab\there",
        &"x".repeat(65),
    ] {
        assert!(name(wrong, "name").is_err(), "{wrong:?}");
    }
    assert_eq!(key("Review Agent"), "review agent");
}

#[test]
fn an_empty_list_means_everybody_else() {
    let team = vec![
        peer("1", "planner"),
        peer("2", "Reviewer"),
        peer("3", "tester"),
    ];
    let r = resolve(&[], "1", &team).unwrap();
    assert_eq!(
        r.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["2", "3"]
    );
}

#[test]
fn names_resolve_without_case_once_and_without_the_sender() {
    let team = vec![peer("1", "planner"), peer("2", "Reviewer")];
    let r = resolve(
        &["reviewer".into(), "REVIEWER".into(), "planner".into()],
        "1",
        &team,
    )
    .unwrap();
    assert_eq!(r, vec![peer("2", "Reviewer")]);
    let alone = resolve(&["planner".into()], "1", &team).unwrap();
    assert!(alone.is_empty());
}

#[test]
fn unknown_recipients_are_named() {
    let team = vec![peer("1", "planner")];
    let e = resolve(&["ghost".into()], "1", &team).unwrap_err();
    assert!(
        e.contains("a2a.unknown_recipient") && e.contains("ghost"),
        "{e}"
    );
}

#[test]
fn subject_and_body_limits() {
    let l = Limits::default();
    assert!(subject(&"s".repeat(256), &l).is_ok());
    assert!(subject(&"s".repeat(257), &l).is_err());
    assert!(subject("two\nlines", &l).is_err());
    assert!(subject("invoice \u{202E}fdp.exe", &l).is_err());
    assert!(subject("zero\u{200B}width", &l).is_err());
    assert!(body("nul\0", &l).is_err());
    assert!(mission("nul\0", "mission").is_err());
    assert!(body(&"b".repeat(1024 * 1024), &l).is_ok());
    assert!(body(&"b".repeat(1024 * 1024 + 1), &l).is_err());
}

#[test]
fn attachment_lists() {
    let l = Limits::default();
    let ok = attachments(
        Some(&json!([
            { "name": "dir/report.pdf", "upload": "upl_1", "media_type": "application/pdf" },
            { "name": "Plumber order", "message_id": "m-1" },
        ])),
        &l,
    )
    .unwrap();
    assert_eq!(
        ok[0],
        Attach::File {
            name: "report.pdf".into(),
            upload: "upl_1".into(),
            media_type: Some("application/pdf".into())
        }
    );
    assert_eq!(
        ok[1],
        Attach::Message {
            name: "Plumber order".into(),
            id: "m-1".into()
        }
    );
    let dup = attachments(
        Some(&json!([{ "name": "A", "message_id": "1" }, { "name": "a", "message_id": "2" }])),
        &l,
    )
    .unwrap_err();
    assert!(dup.contains("duplicate_attachment_name"));
    assert!(
        attachments(
            Some(&json!([{ "name": "a", "message_id": "1", "size": 3 }])),
            &l
        )
        .is_err()
    );
    assert!(
        attachments(
            Some(&json!([{ "name": "a", "message_id": "1", "upload": "u" }])),
            &l
        )
        .is_err()
    );
    assert!(attachments(Some(&json!([{ "name": "a" }])), &l).is_err());
    assert_eq!(
        attachments(Some(&json!([{ "name": "c.txt", "file": "att-1" }])), &l).unwrap()[0],
        Attach::Copy {
            name: "c.txt".into(),
            id: "att-1".into()
        }
    );
    assert!(
        attachments(
            Some(&json!([{ "name": "a", "file": "f", "upload": "u" }])),
            &l
        )
        .is_err()
    );
    let many: Vec<Value> = (0..65)
        .map(|i| json!({ "name": format!("n{i}"), "message_id": "x" }))
        .collect();
    assert!(attachments(Some(&Value::Array(many)), &l).is_err());
}

#[test]
fn timestamps_are_utc_with_milliseconds() {
    assert_eq!(timestamp(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(timestamp(1_796_337_162_506), "2026-12-03T22:32:42.506Z");
    assert_eq!(timestamp(951_782_400_000), "2000-02-29T00:00:00.000Z");
    assert_eq!(
        utc_z("2026-12-03T22:50:48.758+00:00"),
        "2026-12-03T22:50:48.758Z"
    );
    let (a, b, c) = (
        sortable_time("2026-12-03T22:50:42Z"),
        sortable_time("2026-12-03T22:50:42.506Z"),
        sortable_time("2026-12-03T22:50:42.506123+00:00"),
    );
    assert!(a < b && b < c, "{a} {b} {c}");
}

#[test]
fn windows() {
    assert_eq!(window(&json!({})).unwrap(), (0, 20));
    assert_eq!(
        window(&json!({ "offset": 5, "limit": 100 })).unwrap(),
        (5, 100)
    );
    assert!(window(&json!({ "limit": 0 })).is_err());
    assert!(window(&json!({ "limit": 101 })).is_err());
    for wrong in [
        json!({ "limit": "5" }),
        json!({ "limit": 5.5 }),
        json!({ "offset": -1 }),
    ] {
        assert!(window(&wrong).is_err(), "{wrong}");
    }
}

#[test]
fn uuids() {
    assert!(looks_like_uuid("0192f3a4-5b6c-7d8e-9f00-112233445566"));
    assert!(!looks_like_uuid("agent-login"));
}

#[test]
fn reading_kernel_answers() {
    let obj = json!({ "parts": [{ "type": "a2a:Member", "attributes": { "name": "x" } }], "references": { "team": ["t1"] } });
    assert_eq!(attr(&obj, "a2a:Member", "name"), Some(&json!("x")));
    assert_eq!(first_ref(&obj, "team").as_deref(), Some("t1"));
    assert_eq!(first_ref(&obj, "account"), None);
}

/// The functions for agent accounts of a host whose tests never reach them.
macro_rules! no_agent_accounts {
    () => {
        fn create_agent_account(&self, _: &str, _: &str) -> Result<String, String> {
            Err("no".into())
        }
        fn issue_redeem_code(&self, _: &str, _: u32) -> Result<Value, String> {
            Err("no".into())
        }
        fn deactivate_account(&self, _: &str) -> Result<(), String> {
            Err("no".into())
        }
        fn revoke_tokens(&self, _: &str) -> Result<u32, String> {
            Err("no".into())
        }
        fn account_info(&self, _: &str) -> Result<Value, String> {
            Err("no".into())
        }
        fn set_sponsor(&self, _: &str, _: &str) -> Result<(), String> {
            Err("no".into())
        }
    };
}

/// A host that answers only `me`: enough for the guard.
struct Only(&'static str);
impl Host for Only {
    no_agent_accounts!();
    fn me(&self) -> String {
        self.0.into()
    }
    fn get(&self, _: &str) -> Result<Value, String> {
        Err("no".into())
    }
    fn query(&self, _: &str, _: &Value) -> Result<Value, String> {
        Err("no".into())
    }
    fn ends(&self, _: &str, _: &str, _: u32, _: u32) -> Result<Vec<String>, String> {
        Err("no".into())
    }
    fn order(&self, _: &Value) -> Result<Value, String> {
        Err("no".into())
    }
    fn text(&self, _: &str, _: &str) -> Result<String, String> {
        Err("no".into())
    }
    fn may(&self, _: &str, _: &str) -> Result<bool, String> {
        Ok(false)
    }
    fn now_ms(&self) -> Result<i64, String> {
        Ok(0)
    }
    fn upload(&self, _: &str) -> Result<Vec<u8>, String> {
        Err("no".into())
    }
    fn content_ticket(&self, _: &str) -> Result<String, String> {
        Err("no".into())
    }
    fn rooms(&self) -> Result<Value, String> {
        Err("no".into())
    }
}

#[test]
fn the_guard_lets_only_the_carrier_write() {
    assert!(guard(&Only("carrier"), &Only("carrier"), &json!({})).is_ok());
    let e = guard(
        &Only("admin"),
        &Only("carrier"),
        &json!({ "on": "update", "type": "a2a:Message" }),
    )
    .unwrap_err();
    assert!(e.contains("a2a.read_only") && e.contains("422"), "{e}");
}

#[test]
fn a_member_of_somebody_else_is_refused() {
    let e = send(
        &Only("me"),
        &Only("carrier"),
        &json!({ "member": "m1", "subject": "s" }),
    )
    .unwrap_err();
    assert!(e.contains("a2a.not_your_member"), "{e}");
}

/// A host over fixed objects and reference ends; `ends` leaves out ids in `hidden` after paging,
/// as the kernel does with what the handle cannot read.
struct Store {
    me: String,
    objects: std::collections::HashMap<String, Value>,
    ends: std::collections::HashMap<(String, String), Vec<String>>,
    hidden: Vec<String>,
    orders: std::cell::RefCell<Vec<Value>>,
}

impl Store {
    fn new(me: &str) -> Self {
        Store {
            me: me.into(),
            objects: Default::default(),
            ends: Default::default(),
            hidden: Vec::new(),
            orders: Default::default(),
        }
    }
    fn object(&mut self, id: &str, t: &str, attrs: Value, refs: Value) {
        self.objects.insert(id.into(), json!({ "id": id, "types": [{ "type": t }], "parts": [{ "type": t, "attributes": attrs }], "references": refs }));
    }
}

impl Host for Store {
    no_agent_accounts!();
    fn me(&self) -> String {
        self.me.clone()
    }
    fn get(&self, id: &str) -> Result<Value, String> {
        self.objects
            .get(id)
            .cloned()
            .ok_or_else(|| "not found".into())
    }
    fn query(&self, _: &str, _: &Value) -> Result<Value, String> {
        Ok(json!([]))
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        let all = self
            .ends
            .get(&(id.to_string(), end.to_string()))
            .cloned()
            .unwrap_or_default();
        Ok(all
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .filter(|x| !self.hidden.contains(x))
            .collect())
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.orders.borrow_mut().push(ops.clone());
        Ok(json!({}))
    }
    fn text(&self, _: &str, _: &str) -> Result<String, String> {
        Ok(String::new())
    }
    fn may(&self, _: &str, _: &str) -> Result<bool, String> {
        Ok(false)
    }
    fn now_ms(&self) -> Result<i64, String> {
        Ok(1_796_337_162_506)
    }
    fn upload(&self, h: &str) -> Result<Vec<u8>, String> {
        if h == "tk_text" {
            Ok(b"from an upload".to_vec())
        } else {
            Err("no".into())
        }
    }
    fn content_ticket(&self, id: &str) -> Result<String, String> {
        self.objects
            .get(id)
            .and_then(|o| o.pointer("/content/size"))
            .map(|_| format!("tk_{id}"))
            .ok_or_else(|| "no".into())
    }
    fn rooms(&self) -> Result<Value, String> {
        Ok(json!({ "a2a": "room-a2a" }))
    }
}

#[test]
fn files_pass_on_only_from_the_team() {
    let mut h = Store::new("acc");
    h.object("m", "a2a:Message", json!({}), json!({ "team": ["t"] }));
    h.object("m2", "a2a:Message", json!({}), json!({ "team": ["other"] }));
    h.object(
        "f",
        "a2a:Attachment",
        json!({}),
        json!({ "message": ["m"] }),
    );
    h.objects.get_mut("f").unwrap()["content"] = json!({ "size": 10, "mediaType": "text/plain" });
    h.object(
        "r",
        "a2a:Attachment",
        json!({}),
        json!({ "message": ["m"], "ref": ["m2"] }),
    );
    h.object(
        "g",
        "a2a:Attachment",
        json!({}),
        json!({ "message": ["m2"] }),
    );
    h.objects.get_mut("g").unwrap()["content"] = json!({ "size": 10 });
    let (ticket, media) = team_file(&h, &h, "f", "t").unwrap();
    assert_eq!((ticket.as_str(), media.as_str()), ("tk_f", "text/plain"));
    for wrong in ["r", "g", "m"] {
        assert!(
            team_file(&h, &h, wrong, "t")
                .unwrap_err()
                .contains("a2a.unknown_file"),
            "{wrong}"
        );
    }
}

#[test]
fn short_pages_do_not_end_the_listing() {
    let mut h = Store::new("x");
    let ids: Vec<String> = (0..1200).map(|i| format!("d{i}")).collect();
    h.ends
        .insert(("m".into(), "deliveries".into()), ids.clone());
    // the first page loses one entry the handle cannot read
    h.hidden.push("d7".into());
    let got = all_ends(&h, "m", "deliveries").unwrap();
    assert_eq!(got.len(), 1199);
    assert_eq!(got.last().map(String::as_str), Some("d1199"));
}

fn handled_setup() -> Store {
    let mut h = Store::new("acc-bob");
    h.object(
        "bob",
        "a2a:Member",
        json!({ "name": "bob", "state": "active", "key": "crew/bob" }),
        json!({ "account": ["acc-bob"], "team": ["t"] }),
    );
    h.object("msg", "a2a:Message", json!({}), json!({}));
    h.object(
        "d-carol",
        "a2a:Delivery",
        json!({ "state": "open" }),
        json!({ "recipient": ["carol"], "message": ["msg"] }),
    );
    h.object(
        "d-bob",
        "a2a:Delivery",
        json!({ "state": "open" }),
        json!({ "recipient": ["bob"], "message": ["msg"] }),
    );
    h.ends.insert(
        ("msg".into(), "deliveries".into()),
        vec!["d-carol".into(), "d-bob".into()],
    );
    h
}

#[test]
fn mark_handled_finds_the_own_delivery_of_a_message() {
    let h = handled_setup();
    let r = mark_handled(&h, &h, &json!({ "member": "bob", "id": "msg" })).unwrap();
    assert_eq!(r["handled"], json!(["d-bob"]));
    let orders = h.orders.borrow();
    assert_eq!(orders[0][0]["id"], "d-bob");
}

#[test]
fn mark_handled_refuses_foreign_deliveries_and_other_objects() {
    let h = handled_setup();
    let e = mark_handled(&h, &h, &json!({ "member": "bob", "id": "d-carol" })).unwrap_err();
    assert!(e.contains("a2a.unknown_delivery"), "{e}");
    // a member id is no message: it must not mark the member's oldest delivery
    let e = mark_handled(&h, &h, &json!({ "member": "bob", "id": "bob" })).unwrap_err();
    assert!(e.contains("a2a.unknown_delivery"), "{e}");
    let e = mark_handled(&h, &h, &json!({ "member": "bob", "ids": ["d-bob", 3] })).unwrap_err();
    assert!(e.contains("a2a.bad_ids"), "{e}");
    let many: Vec<Value> = (0..101).map(|i| json!(format!("x{i}"))).collect();
    let e = mark_handled(&h, &h, &json!({ "member": "bob", "ids": many })).unwrap_err();
    assert!(e.contains("a2a.bad_ids"), "{e}");
    assert!(h.orders.borrow().is_empty());
}

#[test]
fn only_active_members_send() {
    let mut h = Store::new("acc-dan");
    h.object(
        "dan",
        "a2a:Member",
        json!({ "name": "dan", "state": "invited", "key": "crew/dan" }),
        json!({ "account": ["acc-dan"], "team": ["t"] }),
    );
    let e = send(&h, &h, &json!({ "member": "dan", "subject": "s" })).unwrap_err();
    assert!(e.contains("a2a.not_joined"), "{e}");
}

#[test]
fn texts_come_inline_or_from_an_upload() {
    let h = Store::new("x");
    assert_eq!(
        text_param(&h, &json!({ "body": "hi" }), "body", "bodyUpload", 10)
            .unwrap()
            .as_deref(),
        Some("hi")
    );
    assert_eq!(
        text_param(
            &h,
            &json!({ "bodyUpload": "tk_text" }),
            "body",
            "bodyUpload",
            100
        )
        .unwrap()
        .as_deref(),
        Some("from an upload")
    );
    assert!(
        text_param(
            &h,
            &json!({ "body": "x", "bodyUpload": "tk_text" }),
            "body",
            "bodyUpload",
            100
        )
        .unwrap_err()
        .contains("a2a.bad_text")
    );
    assert!(
        text_param(
            &h,
            &json!({ "bodyUpload": "tk_text" }),
            "body",
            "bodyUpload",
            5
        )
        .unwrap_err()
        .contains("a2a.too_long")
    );
    assert!(
        text_param(
            &h,
            &json!({ "bodyUpload": "upl_other" }),
            "body",
            "bodyUpload",
            100
        )
        .unwrap_err()
        .contains("a2a.unknown_upload")
    );
    assert_eq!(
        text_param(&h, &json!({}), "body", "bodyUpload", 100).unwrap(),
        None
    );
}
