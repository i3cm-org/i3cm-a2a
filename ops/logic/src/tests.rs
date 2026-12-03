use super::rules::*;
use super::*;

fn peer(id: &str, name: &str) -> Peer {
    Peer { id: id.into(), name: name.into(), account: format!("acc-{id}") }
}

#[test]
fn names_follow_the_rules() {
    assert!(name("reviewer-2", "name").is_ok());
    assert!(name("Review Agent", "name").is_ok());
    for wrong in ["", " lead", "lead ", "two  spaces", "a/b", "tab\there", &"x".repeat(65)] {
        assert!(name(wrong, "name").is_err(), "{wrong:?}");
    }
    assert_eq!(key("Review Agent"), "review agent");
}

#[test]
fn an_empty_list_means_everybody_else() {
    let team = vec![peer("1", "planner"), peer("2", "Reviewer"), peer("3", "tester")];
    let r = resolve(&[], "1", &team).unwrap();
    assert_eq!(r.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["2", "3"]);
}

#[test]
fn names_resolve_without_case_once_and_without_the_sender() {
    let team = vec![peer("1", "planner"), peer("2", "Reviewer")];
    let r = resolve(&["reviewer".into(), "REVIEWER".into(), "planner".into()], "1", &team).unwrap();
    assert_eq!(r, vec![peer("2", "Reviewer")]);
    let alone = resolve(&["planner".into()], "1", &team).unwrap();
    assert!(alone.is_empty());
}

#[test]
fn unknown_recipients_are_named() {
    let team = vec![peer("1", "planner")];
    let e = resolve(&["ghost".into()], "1", &team).unwrap_err();
    assert!(e.contains("a2a.unknown_recipient") && e.contains("ghost"), "{e}");
}

#[test]
fn subject_and_body_limits() {
    let l = Limits::default();
    assert!(subject(&"s".repeat(256), &l).is_ok());
    assert!(subject(&"s".repeat(257), &l).is_err());
    assert!(subject("two\nlines", &l).is_err());
    assert!(body(&"b".repeat(1024 * 1024), &l).is_ok());
    assert!(body(&"b".repeat(1024 * 1024 + 1), &l).is_err());
}

#[test]
fn attachment_lists() {
    let l = Limits::default();
    let ok = attachments(Some(&json!([
        { "name": "dir/report.pdf", "upload": "upl_1", "media_type": "application/pdf" },
        { "name": "Plumber order", "message_id": "m-1" },
    ])), &l).unwrap();
    assert_eq!(ok[0], Attach::File { name: "report.pdf".into(), upload: "upl_1".into(), media_type: "application/pdf".into() });
    assert_eq!(ok[1], Attach::Message { name: "Plumber order".into(), id: "m-1".into() });
    let dup = attachments(Some(&json!([{ "name": "A", "message_id": "1" }, { "name": "a", "message_id": "2" }])), &l).unwrap_err();
    assert!(dup.contains("duplicate_attachment_name"));
    assert!(attachments(Some(&json!([{ "name": "a", "message_id": "1", "size": 3 }])), &l).is_err());
    assert!(attachments(Some(&json!([{ "name": "a", "message_id": "1", "upload": "u" }])), &l).is_err());
    assert!(attachments(Some(&json!([{ "name": "a" }])), &l).is_err());
    let many: Vec<Value> = (0..65).map(|i| json!({ "name": format!("n{i}"), "message_id": "x" })).collect();
    assert!(attachments(Some(&Value::Array(many)), &l).is_err());
}

#[test]
fn timestamps_are_utc_with_milliseconds() {
    assert_eq!(timestamp(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(timestamp(1_796_337_162_506), "2026-12-03T22:32:42.506Z");
    assert_eq!(timestamp(951_782_400_000), "2000-02-29T00:00:00.000Z");
    assert_eq!(utc_z("2026-12-03T22:50:48.758+00:00"), "2026-12-03T22:50:48.758Z");
}

#[test]
fn windows() {
    assert_eq!(window(&json!({})).unwrap(), (0, 20));
    assert_eq!(window(&json!({ "offset": 5, "limit": 100 })).unwrap(), (5, 100));
    assert!(window(&json!({ "limit": 0 })).is_err());
    assert!(window(&json!({ "limit": 101 })).is_err());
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

/// A host that answers only `me`: enough for the guard.
struct Only(&'static str);
impl Host for Only {
    fn me(&self) -> String { self.0.into() }
    fn get(&self, _: &str) -> Result<Value, String> { Err("no".into()) }
    fn query(&self, _: &str, _: &Value) -> Result<Value, String> { Err("no".into()) }
    fn ends(&self, _: &str, _: &str, _: u32, _: u32) -> Result<Vec<String>, String> { Err("no".into()) }
    fn order(&self, _: &Value) -> Result<Value, String> { Err("no".into()) }
    fn text(&self, _: &str, _: &str) -> Result<String, String> { Err("no".into()) }
    fn may(&self, _: &str, _: &str) -> Result<bool, String> { Ok(false) }
    fn now_ms(&self) -> i64 { 0 }
}

#[test]
fn the_guard_lets_only_the_carrier_write() {
    assert!(guard(&Only("carrier"), &Only("carrier"), &json!({})).is_ok());
    let e = guard(&Only("admin"), &Only("carrier"), &json!({ "on": "update", "type": "a2a:Message" })).unwrap_err();
    assert!(e.contains("a2a.read_only") && e.contains("422"), "{e}");
}

#[test]
fn a_member_of_somebody_else_is_refused() {
    let e = send(&Only("me"), &Only("carrier"), &json!({ "member": "m1", "subject": "s" })).unwrap_err();
    assert!(e.contains("a2a.not_your_member"), "{e}");
}
