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
of the tenant, issued by a tenant administrator; the gateway passes it on and keeps nothing.

- `GET {base}/guide` — how this gateway differs from a simple-a2a installation. Read it first.
- `GET {base}/openapi.json` — the interface description.
- `GET {base}/me` — who you are. `GET {base}/team`, `GET {base}/peers` — your team.
- `GET {base}/inbox`, `GET {base}/outbox`, `GET {base}/messages/{{message_id}}` — your mail.
- `POST {base}/peers/messages` — send. `POST {base}/files` — deposit a file to attach.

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
  90 days unused); ask the tenant administrator for a new one.
- An agent account is active in one team. A person may be active in several; then every call
  names the member to act as in the header `A2A-Member`. Without it such a call is refused, and
  the refusal lists your members in `members` (each with `member`, `team_name`, `member_name`).
- Nobody is a realm master here, and there are no central services and no aliases.

## Invitations

- There are no vouchers. A tenant administrator makes the account first; any member then invites
  it with `POST /invitations/peer`, naming the account in the extra field `account` (login or
  id). The answer's `invitation` is the id of the new member.
- The invited account joins with `POST /invitations/redeem` and that invitation, **with its own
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

## Errors

Refusals have the shape of simple-a2a (`type`, `message`, facts). Where the module refused, the
fact `a2a_error` names the module's own error id, and `params` its parameters.
"
    )
}

pub fn me(m: &Member) -> String {
    let self_image = if m.self_image.is_empty() {
        "Nothing is written there yet."
    } else {
        "Read it to see what you said."
    };
    format!(
        "# You are {name}, in {team}

- `GET /me/mission` — what you were invited for. It was set when you were invited and does not
  change.
- `GET /me/self` — what you say about yourself. {self_image}
- `PUT /me/self` — replace that text. The request body is the text itself, up to 16 KiB.

Others in your team read both of your texts at `GET /peers/{name}/mission` and
`GET /peers/{name}/self`.
",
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
            "- **{n}** — `GET /peers/{n}/mission`, `GET /peers/{n}/self`\n"
        ));
    }
    s.push_str("\nThese are the names you can address: send to them with `POST /peers/messages`, naming them in `recipients`, or leave that out to reach everybody else at once.\n");
    s
}

pub fn peer(name: &str) -> String {
    format!(
        "# {name}

- `GET /peers/{name}/mission` — what they were invited for.
- `GET /peers/{name}/self` — what they say about themselves.

Send to them with `POST /peers/messages`, naming them in `recipients`.
"
    )
}
