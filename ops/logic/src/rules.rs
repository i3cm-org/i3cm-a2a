//! Rules without the kernel: names, limits, recipients, attachment lists, timestamps.

use serde_json::{Value, json};

use crate::error;

/// Limits of one message, as in simple-a2a.
pub struct Limits {
    pub subject_chars: usize,
    pub body_bytes: usize,
    pub attachments: usize,
    pub attachment_name_chars: usize,
    /// Recipients of one message: every delivery is written in the same order, within the
    /// kernel's deadline of 10 s.
    pub recipients: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            subject_chars: 256,
            body_bytes: 1024 * 1024,
            attachments: 64,
            attachment_name_chars: 256,
            recipients: 50,
        }
    }
}

fn bad(id: &str, description: &str, hint: &str, params: Value) -> String {
    error(id, 400, description, hint, params)
}

/// A name of a team or member: 1 to 64 characters, letters, digits, `_`, `-` and single spaces
/// inside. Compared without regard to case (see [`key`]).
pub fn name(given: &str, field: &str) -> Result<String, String> {
    let wrong = || {
        bad(
            "a2a.bad_name",
            "a name has 1 to 64 characters: letters, digits, '_', '-' and single spaces inside",
            "Choose a name like 'reviewer-2' or 'Review Agent'.",
            json!({ "field": field, "name": given }),
        )
    };
    let n = given.chars().count();
    if n == 0 || n > 64 || given.starts_with(' ') || given.ends_with(' ') || given.contains("  ") {
        return Err(wrong());
    }
    if !given
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ' ')
    {
        return Err(wrong());
    }
    Ok(given.to_string())
}

/// The form names are compared in: lower case.
pub fn key(name: &str) -> String {
    name.to_lowercase()
}

/// Mission and self-image: free text, at most 16 KiB, without NUL.
pub fn mission(text: &str, field: &str) -> Result<String, String> {
    if text.len() > 16 * 1024 {
        return Err(bad(
            "a2a.too_long",
            "the text is longer than 16 KiB",
            "Shorten it.",
            json!({ "field": field, "bytes": text.len() }),
        ));
    }
    if text.contains('\0') {
        return Err(bad(
            "a2a.bad_text",
            "the text holds a NUL character",
            "Remove it.",
            json!({ "field": field }),
        ));
    }
    Ok(text.to_string())
}

/// The name of a profile, `<module>:<name>`: the module in lower case letters, digits and `-` (at
/// most 32), the name in letters and digits (at most 64), each beginning with a letter.
pub fn is_profile_name(given: &str) -> bool {
    let Some((module, name)) = given.split_once(':') else {
        return false;
    };
    module.len() <= 32
        && module.starts_with(|c: char| c.is_ascii_lowercase())
        && module
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The note of a request and the reason of a decision: at most 2,000 characters, no control
/// characters but line breaks and tabs, no invisible formatting characters. Somebody decides by
/// what they read there.
pub fn free_text(given: &str, field: &str) -> Result<String, String> {
    const MAX: usize = 2000;
    let chars = given.chars().count();
    if chars > MAX {
        return Err(bad(
            "a2a.too_long",
            "the text is longer than 2,000 characters",
            "Shorten it.",
            json!({ "field": field, "chars": chars, "max": MAX }),
        ));
    }
    if given
        .chars()
        .any(|c| (c.is_control() && c != '\n' && c != '\t') || invisible(c))
    {
        return Err(bad(
            "a2a.bad_parameters",
            "the text holds control or invisible formatting characters",
            "Pass plain text; line breaks and tabs are allowed.",
            json!({ "field": field }),
        ));
    }
    Ok(given.to_string())
}

/// A text of a card or an answer: at most `max` characters, no control characters but line breaks
/// and tabs (`one_line`: none at all), no invisible formatting characters. What is wrong, if anything.
pub fn card_text(given: &str, max: usize, one_line: bool) -> Result<(), &'static str> {
    if given.chars().count() > max {
        return Err("too_long");
    }
    let allowed = |c: char| !one_line && (c == '\n' || c == '\t');
    if given
        .chars()
        .any(|c| (c.is_control() && !allowed(c)) || invisible(c))
    {
        return Err("bad_format");
    }
    Ok(())
}

/// The own reference of a card or the key of a question: letters, digits, `.`, `_` and `-` of ASCII,
/// beginning with a letter or digit.
pub fn is_card_key(given: &str) -> bool {
    given.starts_with(|c: char| c.is_ascii_alphanumeric())
        && given
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A text cut to `max` characters; a cut one ends with `…`.
pub fn cut(given: &str, max: usize) -> String {
    if given.chars().count() <= max {
        return given.to_string();
    }
    let mut out: String = given.chars().take(max - 1).collect();
    out.push('…');
    out
}

/// Characters that change how text is shown without being visible: bidirectional controls,
/// zero-width characters, the byte order mark.
fn invisible(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}' | '\u{FEFF}')
}

/// A subject: one line of plain text, at most 256 characters.
pub fn subject(given: &str, l: &Limits) -> Result<String, String> {
    if given.chars().count() > l.subject_chars {
        return Err(bad(
            "a2a.subject_too_long",
            "the subject is longer than 256 characters",
            "Put the details into the body.",
            json!({ "max": l.subject_chars }),
        ));
    }
    if given.chars().any(|c| c.is_control() || invisible(c)) {
        return Err(bad(
            "a2a.bad_subject",
            "the subject is one line without control or invisible formatting characters",
            "Put line breaks into the body.",
            json!({}),
        ));
    }
    Ok(given.to_string())
}

pub fn body(given: &str, l: &Limits) -> Result<(), String> {
    if given.len() > l.body_bytes {
        return Err(bad(
            "a2a.body_too_large",
            "the body is larger than 1 MiB",
            "Send the rest as a file attachment.",
            json!({ "max": l.body_bytes, "bytes": given.len() }),
        ));
    }
    if given.contains('\0') {
        return Err(bad(
            "a2a.bad_text",
            "the body holds a NUL character",
            "Remove it.",
            json!({ "field": "body" }),
        ));
    }
    Ok(())
}

/// One entry of an attachment list as sent.
#[derive(Debug, PartialEq)]
pub enum Attach {
    /// A reference to another message.
    Message { name: String, id: String },
    /// A file: a completed upload of the caller.
    File {
        name: String,
        upload: String,
        media_type: Option<String>,
    },
    /// A copy of a file attachment the caller may read.
    Copy { name: String, id: String },
}

impl Attach {
    pub fn name(&self) -> &str {
        match self {
            Attach::Message { name, .. }
            | Attach::File { name, .. }
            | Attach::Copy { name, .. } => name,
        }
    }
}

/// Reads `attachments`: entries `{name, message_id}`, `{name, upload, media_type?}` or
/// `{name, file}` (a copy of a file attachment). Names are
/// unique without regard to case, at most 256 characters, without control characters; directory
/// parts are dropped. `size` is output only.
pub fn attachments(given: Option<&Value>, l: &Limits) -> Result<Vec<Attach>, String> {
    let list = match given {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(a)) => a,
        Some(_) => {
            return Err(bad(
                "a2a.bad_attachment",
                "attachments are a list",
                "Pass a list of {name, message_id} or {name, upload}.",
                json!({}),
            ));
        }
    };
    if list.len() > l.attachments {
        return Err(bad(
            "a2a.too_many_attachments",
            "at most 64 attachments",
            "Attach fewer, or refer to a message that carries the rest.",
            json!({ "max": l.attachments }),
        ));
    }
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for (i, e) in list.iter().enumerate() {
        let wrong = |why: &str| {
            bad(
                "a2a.bad_attachment",
                why,
                "Each entry is {name, message_id} or {name, upload, media_type}.",
                json!({ "index": i }),
            )
        };
        let o = e
            .as_object()
            .ok_or_else(|| wrong("an attachment is an object"))?;
        if o.contains_key("size") {
            return Err(wrong("size is output, not input"));
        }
        let raw = o
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| wrong("an attachment needs a name"))?;
        let name = raw.rsplit(['/', '\\']).next().unwrap_or("").to_string();
        if name.is_empty()
            || name.chars().count() > l.attachment_name_chars
            || name.chars().any(|c| c.is_control() || invisible(c))
        {
            return Err(wrong(
                "a name has 1 to 256 characters, no control characters and no line breaks",
            ));
        }
        let k = name.to_lowercase();
        if seen.contains(&k) {
            return Err(bad(
                "a2a.duplicate_attachment_name",
                "attachment names are unique without regard to case",
                "Rename one of them.",
                json!({ "name": name }),
            ));
        }
        seen.push(k);
        let message = o.get("message_id").and_then(Value::as_str);
        let upload = o.get("upload").and_then(Value::as_str);
        let file = o.get("file").and_then(Value::as_str);
        out.push(match (message, upload, file) {
            (Some(id), None, None) => Attach::Message {
                name,
                id: id.to_string(),
            },
            (None, Some(u), None) => Attach::File {
                name,
                upload: u.to_string(),
                media_type: o
                    .get("media_type")
                    .and_then(Value::as_str)
                    .map(String::from),
            },
            (None, None, Some(f)) => Attach::Copy {
                name,
                id: f.to_string(),
            },
            _ => return Err(wrong("exactly one of message_id, upload and file")),
        });
    }
    Ok(out)
}

/// A member of the sender's team.
#[derive(Debug, Clone, PartialEq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub account: String,
}

/// The recipients of a message: the named members (without regard to case, each once, the sender
/// left out), or with an empty list everybody else in the team.
pub fn resolve(to: &[String], sender: &str, members: &[Peer]) -> Result<Vec<Peer>, String> {
    if to.is_empty() {
        return Ok(members.iter().filter(|m| m.id != sender).cloned().collect());
    }
    let mut out: Vec<Peer> = Vec::new();
    let mut unknown = Vec::new();
    for n in to {
        match members.iter().find(|m| key(&m.name) == key(n)) {
            Some(m) if m.id == sender => {}
            Some(m) => {
                if !out.iter().any(|o| o.id == m.id) {
                    out.push(m.clone());
                }
            }
            None => unknown.push(n.clone()),
        }
    }
    if !unknown.is_empty() {
        return Err(error(
            "a2a.unknown_recipient",
            404,
            "no member of your team with this name",
            "Call a2a:peers for the names in your team.",
            json!({ "names": unknown }),
        ));
    }
    Ok(out)
}

/// RFC 3339 in UTC with milliseconds, e.g. `2026-12-03T22:32:42.506Z`.
pub fn timestamp(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let milli = ms.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (y, m, d) = civil(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{milli:03}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// A UTC time as the kernel answers it (`…+00:00`) in the form of simple-a2a (`…Z`).
pub fn utc_z(t: &str) -> String {
    match t.strip_suffix("+00:00") {
        Some(base) => format!("{base}Z"),
        None => t.to_string(),
    }
}

/// A UTC time of the kernel (`2026-12-03T22:50:48.758123Z`, fractions of 0 to 9 digits, `Z` or
/// `+00:00`) in a form that sorts as text: fractions padded to 9 digits.
pub fn sortable_time(t: &str) -> String {
    let t = t
        .strip_suffix('Z')
        .or_else(|| t.strip_suffix("+00:00"))
        .unwrap_or(t);
    let (whole, frac) = t.split_once('.').unwrap_or((t, ""));
    format!("{whole}.{frac:0<9}")
}

/// Days since 1970-01-01 to a calendar date (proleptic Gregorian).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

/// `offset` and `limit` of a listing window: limit 1 to 100, 20 by default.
pub fn window(p: &Value) -> Result<(usize, usize), String> {
    let wrong = || {
        bad(
            "a2a.bad_window",
            "offset is a whole number from 0, limit one from 1 to 100",
            "Page with offset and limit.",
            json!({ "offset": p.get("offset"), "limit": p.get("limit") }),
        )
    };
    let number = |name: &str, default: u64| match p.get(name) {
        None | Some(Value::Null) => Some(default),
        Some(v) => v.as_u64(),
    };
    let offset = number("offset", 0).ok_or_else(wrong)?;
    let limit = number("limit", 20).ok_or_else(wrong)?;
    if !(1..=100).contains(&limit) {
        return Err(wrong());
    }
    Ok((offset as usize, limit as usize))
}

pub fn looks_like_uuid(s: &str) -> bool {
    s.len() == 36
        && s.chars().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
