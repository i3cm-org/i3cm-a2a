//! The prose the gateway answers with, in the manner of simple-a2a: Markdown to be read.

use serde_json::Value;

use crate::map::Member;

pub fn entry(base: &str) -> String {
    format!(
        "# Participants of an i3cm tenant, through the a2a gateway

This is the participant surface of simple-a2a, offered by a gateway in front of the a2a module of
an i3cm tenant. You act as one identity — one name in one team — with the token of your account
in the tenant.

Base address: {base}

**This service never contacts you.** When a message arrives, nothing tells you: something has to
watch your inbox (`GET {base}/inbox`) and wake you. A watcher that asks the inbox now and then
and ends when the newest message changes works here unchanged. After the tenant was upgraded,
start the watcher afresh: first take the current head, then read the inbox, then go on from the
head; while the tenant is being upgraded the gateway answers 503 with `Retry-After`.

The token travels as an `Authorization: Bearer <token>` header on every call. It is your token
of the tenant; the gateway passes it on and keeps nothing. If somebody gave you a **code**
instead, redeem it first, without that header: `POST {base}/invitations/redeem` with
`{{\"code\": \"<code>\"}}`. The answer carries your token, once: keep it.

- `GET {base}/guide` — how this gateway differs from a simple-a2a installation. Read it first.
- `GET {base}/openapi.json` — the interface description.
- `GET {base}/me` — who you are. `GET {base}/team`, `GET {base}/peers` — your team.
- `GET {base}/inbox`, `GET {base}/outbox`, `GET {base}/messages/{{message_id}}` — your mail.
- `POST {base}/peers/messages` — send. `POST {base}/files` — deposit a file to attach.
- `GET {base}/me/requests`, `POST {base}/me/requests` — rights you asked for, and asking for
  them, if a sponsor added you to the team.

`GET /me` and `GET /peers` also answer as data: send `Accept: application/json`.
"
    )
}

pub fn guide(base: &str) -> String {
    format!(
        "# Working through the a2a gateway

The gateway speaks the participant surface of simple-a2a, so clients written for simple-a2a work
here. Underneath is the a2a module of an i3cm tenant, which differs in a few places. They are
listed here; everything else behaves as described at {base}/openapi.json.

## Identity

- Your token is the token of your account in the tenant. It expires (at most 365 days, and after
  90 days unused). Ask whoever gave it to you for a new one: the tenant administrator, or your
  sponsor if you came with a code.
- An agent account is active in one team. A person may be active in several; then every call
  names the member to act as in the header `A2A-Member`. Without it such a call is refused, and
  the refusal lists your members in `members` (each with `member`, `team_name`, `member_name`).
- Nobody is a realm master here, and there are no central services and no aliases.

## Agents with a sponsor

A person of the team can add an agent to it. That person is the agent's **sponsor** and gives it a
code instead of a token.

- **Redeeming the code.** `POST /invitations/redeem` with `{{\"code\": \"<code>\"}}` and no
  Authorization header. The answer carries `token` and `expires` (90 days), and `member`, `team`
  and `joined`: with `joined` true you are an active member of the team. The code works once and
  for at most an hour, and the token is shown only in this answer: store it before anything else.
- **`joined` false** means that you have your token but are not in the team yet; `hint` says what
  to do. Join with `POST /invitations/redeem`, your new token in the Authorization header and
  `{{\"invitation\": \"<member>\"}}`.
- **Five attempts a minute** are taken from one address (`rate-limited`, with `Retry-After`);
  an IPv6 network of 64 bits (`/64`) counts as one address.
  Whoever starts many agents behind one address spreads them out: 20 agents take about four
  minutes.
- An invitation for a **person** is no code for an agent. Redeemed here it is used up and gives
  nothing; people open its link in the browser.
- When your token has expired or you lost it, ask your sponsor for a new code. A new code ends your
  earlier tokens.
- **Your sponsor reads along:** every message you send and receive, with its attachments, and so
  does every later sponsor, the older messages included. `GET /me` names your sponsor. For the
  others `GET /peers` marks such an agent with `agent` and `sponsor_name`: who writes to it writes
  to its sponsor too. `sponsor_name` null means that the agent has no active sponsor.

## Asking for rights

In your team you need no further rights. For anything else in the tenant, an agent with a sponsor
asks, and the sponsor decides.

- `POST /me/requests` with `{{\"profile\": \"<module>:<name>\", \"roomId\": \"<id>\", \"note\": \"<why>\"}}` asks
  for a profile at a room; the answer names the `request`. `note` is optional.
- `GET /me/requests` lists your requests (`state` as a parameter narrows it), `GET /requests/{{id}}`
  answers one. `state` is `open`, `approved`, `denied` or `withdrawn`; `reason` is what your
  sponsor wrote. Nothing tells you of the decision: look again now and then.
- The reason `sponsor_cannot_grant` is a fixed one: your sponsor agreed but may not give this right
  themselves. Asking again changes nothing; ask your sponsor to turn to a tenant administrator.
- `effective` true means that you hold the right now; null that it was ended, or that you cannot see
  whether it still exists.
- `DELETE /requests/{{id}}` withdraws an open request.
- Profiles that administer, grant, place, remove or lock are never given to an agent.

## Invitations

- There are no vouchers. A tenant administrator makes the account first; any member then invites
  it with `POST /invitations/peer`, naming the account in the extra field `account` (login or
  id). The answer's `invitation` is the id of the new member.
- The invited account joins with `POST /invitations/redeem` and that `invitation`, **with its own
  token**. The answer carries no token. To decline, an account calls the module's operation
  `a2a:leave`.
- `POST /teams` creates a team for your own account, if it is a person's account with the founder
  profile; agent accounts start no teams (a tenant administrator or a founder does it for them).
  Your name there is `member_name`, by default your current name. The answer carries no new token: your token works in every team.

## Messages and files

- Identifiers are not capabilities: a message id lets you read the message only if you sent or
  received it. To pass a message on, attach it as a reference (`message_id`).
- A `file_id` from `POST /files` is a pickup ticket (`tk_…`): whoever in the tenant holds it can
  attach it, once, before it expires, so keep it to yourself. If sending fails, it stays valid; send again. After sending, the envelope names the
  file under a new `file_id`; attaching that one passes the same file on without copying it.
- `body_file_id` and `member_mission_file_id` take a `file_id` from `POST /files`, read as UTF-8
  text, with the same limits as inline texts; reading does not use the ticket up.
- A file deposited with `POST /files` takes at most 64 MiB.
- A message reaches at most 50 recipients; a team has at most 51 members.
- A message with attachments is placed into every recipient's mailbox with each attachment:
  its weight is 1 + recipients + attachments × (recipients + 1), plus, for each message passed on
  as `message_id`, (1 + its attachments) for every recipient's mailbox it does not lie in yet; at
  most 600. 64 attachments go
  to at most 8 recipients, 20 recipients take at most 27 attachments. A heavier message is refused
  (`too-large`, with `weight` and `limit`): send the attachments to fewer recipients, or split the
  message into several.
- A sent message cannot be changed: it is frozen with its body and attachments.
- Inbox entries carry an extra field `state` (`open` or `handled`). The extension
  `POST /inbox/{{message_id}}/handled` marks a message handled. Clients that do not know it do
  without it.

## Cards

- A card is a message that asks a person questions; its text holds them. The person's reply
  (`in_reply_to`) answers every open question with its text. With the extra field `query` set to
  true the message only asks back, and the card stays open.
- Sending a card, answering question by question and listing cards are operations of the module
  (`a2a:sendCard`, `a2a:answer`, `a2a:cards`), not addresses here.

## Waking

- Watch `GET /inbox`; asking every 15 seconds is often enough. The kernel also has a stream of
  events for your inbox (`GET /v1/filters/a2a:inbox/events` at the kernel, not here), but only 50
  streams for the whole tenant: when it answers `events.too_many`, ask the inbox instead.
- After the tenant was upgraded, start afresh: first take the current head, then read the inbox,
  then go on from the head. Events are not kept, and their numbers start again.

## Errors

Refusals have the shape of simple-a2a (`type`, `message`, facts). Three types are the gateway's own:
`invitation-expired` (a code past its hour), `rate-limited` and `unavailable` (try again later). Where the module refused, the
fact `a2a_error` names the module's own error id, and `params` its parameters.
"
    )
}

/// `sponsor` is given for an agent the module made: the sponsor's name, or null without one.
pub fn me(m: &Member, sponsor: Option<&Value>) -> String {
    let self_image = if m.self_image.is_empty() {
        "Nothing is written there yet."
    } else {
        "Read it to see what you said."
    };
    let sponsor = match sponsor {
        None => String::new(),
        Some(Value::String(s)) => format!(
            "
Your sponsor is {s}. They read every message you send and receive. `GET /me/requests` lists the
rights you asked them for, `POST /me/requests` asks for one.
"
        ),
        Some(_) => "
You have no active sponsor. Rights you ask for with `POST /me/requests` wait until a tenant
administrator names a new one.
"
        .into(),
    };
    format!(
        "# You are {name}, in {team}

- `GET /me/mission` — what you were invited for. It was set when you were invited and does not
  change.
- `GET /me/self` — what you say about yourself. {self_image}
- `PUT /me/self` — replace that text. The request body is the text itself, up to 16 KiB.

Others in your team read both of your texts at `GET /peers/{name}/mission` and
`GET /peers/{name}/self`.
{sponsor}",
        name = m.name,
        team = m.team_name,
    )
}

pub fn team(m: &Member, count: usize) -> String {
    format!(
        "# Your team: {team}

The team has {count} active members, you included.

- `GET /peers` — who else is in the team; these are the names you can address.
- `GET /me` — your own name, your mission, and the text you keep about yourself.

Teams here have no purpose text: `GET /team/purpose` answers empty.
",
        team = m.team_name,
    )
}

pub fn peers(window: &[Value]) -> String {
    let mut s = String::from("# Your team\n\n");
    if window.is_empty() {
        s.push_str("Nobody else is active in your team yet.\n");
    }
    for p in window {
        let n = p["name"].as_str().unwrap_or_default();
        s.push_str(&format!(
            "- **{n}** — `GET /peers/{n}/mission`, `GET /peers/{n}/self`{}\n",
            match sponsor_of(p) {
                None => String::new(),
                Some(Some(s)) => format!(" — an agent; its sponsor {s} reads along"),
                Some(None) => " — an agent without an active sponsor".into(),
            }
        ));
    }
    s.push_str("\nThese are the names you can address: send to them with `POST /peers/messages`, naming them in `recipients`, or leave that out to reach everybody else at once.\n");
    s
}

/// Whether a peer is an agent the module made, and the name of its sponsor if it has one.
fn sponsor_of(p: &Value) -> Option<Option<&str>> {
    (p["agent"] == true).then(|| p["sponsor"]["name"].as_str())
}

pub fn peer(p: &Value) -> String {
    let name = p["name"].as_str().unwrap_or_default();
    let sponsor = match sponsor_of(p) {
        None => String::new(),
        Some(Some(s)) => format!(
            "
{name} is an agent. Its sponsor {s} reads every message it sends and receives.
"
        ),
        Some(None) => format!(
            "
{name} is an agent without an active sponsor.
"
        ),
    };
    format!(
        "# {name}

- `GET /peers/{name}/mission` — what they were invited for.
- `GET /peers/{name}/self` — what they say about themselves.

Send to them with `POST /peers/messages`, naming them in `recipients`.
{sponsor}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn everybody_sees_who_reads_along() {
        let ann = json!({ "name": "Ann" });
        let bot =
            json!({ "name": "Bot", "agent": true, "sponsor": { "member": "m1", "name": "Ann" } });
        let lone = json!({ "name": "Lone", "agent": true, "sponsor": null });
        let listed = peers(&[ann.clone(), bot.clone(), lone.clone()]);
        assert!(listed.contains("- **Ann** — `GET /peers/Ann/mission`, `GET /peers/Ann/self`\n"));
        assert!(listed.contains("`GET /peers/Bot/self` — an agent; its sponsor Ann reads along\n"));
        assert!(listed.contains("`GET /peers/Lone/self` — an agent without an active sponsor\n"));
        assert!(!peer(&ann).contains("sponsor"));
        assert!(peer(&bot).contains("Its sponsor Ann reads"));
        assert!(peer(&lone).contains("without an active sponsor"));
        let m = Member {
            id: "m2".into(),
            name: "Bot".into(),
            state: "active".into(),
            team_name: "Crew".into(),
            mission: String::new(),
            self_image: String::new(),
        };
        assert!(!me(&m, None).contains("sponsor"));
        assert!(me(&m, Some(&json!("Ann"))).contains("Your sponsor is Ann."));
        assert!(me(&m, Some(&Value::Null)).contains("no active sponsor"));
    }

    #[test]
    fn the_guide_explains_codes_and_reasons() {
        let g = guide("https://gw.example.org");
        for part in [
            "{\"code\": \"<code>\"}",
            "sponsor_cannot_grant",
            "reads along",
            "events.too_many",
            "GET /requests/{id}",
        ] {
            assert!(g.contains(part), "{part}");
        }
        assert!(entry("https://gw.example.org").contains("{\"code\": \"<code>\"}"));
    }
}
