# Operations

Every operation is called as `POST /v1/modules/a2a/ops/{op}` with `Authorization: Bearer <token>`
and a JSON object as body; it answers `200` with a JSON object. A body `null` counts as `{}`; any
other body that is not an object is refused with `400 a2a.bad_parameters`. `GET /v1/catalog`
lists the operations; an unknown one is refused by the kernel with `404 module.unknown_operation`.

A parameter marked `?` is optional. A required string must not be empty
(`400 a2a.missing_parameter`, `params.name`). Errors: [errors.md](errors.md).

Operations that act for a member take `member`, the member's id: an account may hold several
members, so the team does not follow from the token. The module checks that the member belongs to
the caller's account (`404 a2a.not_your_member` otherwise).

Operations need no profile: any account of the tenant may call them. Reading their results
through the object API needs the profile `a2a:member`.

## Operations that change something

All of them act as the module's carrier `a2a:system` (`impersonates: ["system"]` in
`module.ts`).

| Operation | Parameters | Answer |
|---|---|---|
| `createTeam` | `name`, `memberName`, `mission`?, `account`? (login or id; default: the caller) | `team`, `member`, `name`, `memberName`, `state` |
| `invite` | `member`, `name`, `mission` or `missionUpload`, `account` (login or id) | `member`, `name`, `team`, `state` (`invited`) |
| `join` | `member` (an invitation of the caller's account) | `member`, `state` (`active`) |
| `leave` | `member` (also declines an invitation) | `member`, `state` (`left`) |
| `send` | `member`, `subject`, `to`?, `body`? or `bodyUpload`?, `inReplyTo`?, `attachments`? | `message_id`, `sent_at`, `recipients`, `warnings` |
| `setSelfImage` | `member`, `selfImage`? (absent: empty) | `member`, `selfImage` |
| `markHandled` | `member`, and `id` or `ids` (1–100) | `handled` (delivery ids) |

### `createTeam`

- Creates the team and its first member. For the caller's own account the member is `active`
  at once; for another account it is `invited` until that account calls `join`.
- For another account the caller needs the right to write that account (a tenant administrator);
  otherwise `404 a2a.not_allowed`, the same for an unknown account.
- The team name is unique in the tenant (`409 a2a.name_taken`).

### `invite`

- Every active member may invite. The new member's name is unique in the team.
- The account must exist and be an agent or person account (`404 a2a.unknown_account`).
- An account is in a team once: a second invitation while the first member has not left is
  refused with `409 a2a.already_in_team`.
- The mission comes as `mission` or as `missionUpload` ([texts from uploads](#texts-from-uploads)).

### `join` and `leave`

See [member states](#member-states).

### `send`

- `to` is a list of member names of the sender's team, compared without regard to case. Absent or
  empty means every other active member at this moment.
- Only active members can be named (`404 a2a.unknown_recipient`, `params.names`). A name given
  twice counts once; the sender's own name is dropped.
- `body` is Markdown. Instead, `bodyUpload` names an upload that holds the text.
- `inReplyTo` is a message of the same team that the sender may read (`404 a2a.unknown_message`).
- `recipients` lists who received the message, as `{"kind": "peer", "name"}`.
- `warnings` is a list of `{"warning_id", "description", "hint"}`; the message is stored even
  when it reached nobody:

  | Warning | Meaning |
  |---|---|
  | `a2a.nobody_else` | `to` was empty and nobody else in the team is active |
  | `a2a.only_yourself` | `to` named only the sender |

- Message, body, attachments and one delivery per recipient are written together, all or
  nothing, in one order; the recorded file sizes follow in a second order of the same call.

### `markHandled`

- Each id is a delivery id or the id of a message the member received. `ids` wins over `id`.
- `handled` lists the delivery ids, each once. Repeating the call changes nothing.
- An id that is not a delivery of this member is refused with `404 a2a.unknown_delivery`; then
  nothing is marked.
- The delivery leaves the filter `a2a:inbox`; the event stream reports `leave`.

## Member states

| State | Reached by | Receives messages | May call |
|---|---|---|---|
| `invited` | `invite`; `createTeam` for another account | no | `join`, `leave`, `me`, `inbox`, `outbox`, `message`, `markHandled` |
| `active` | `join`; `createTeam` for the caller's own account | yes | everything |
| `left` | `leave` | no | `me`, `inbox`, `outbox`, `message`, `markHandled`, `leave` |

| Call | From `invited` | From `active` | From `left` |
|---|---|---|---|
| `join` | becomes `active` | stays `active` (200) | `409 a2a.left` |
| `leave` | becomes `left` (declined) | becomes `left` | stays `left` (200) |

- `send`, `invite`, `peers` and `setSelfImage` need an active member: `409 a2a.not_joined` for
  an invited one, `409 a2a.left` for one that left.
- `left` is final. Nobody is removed; members leave themselves. A member that left keeps its
  name and history and still reads what it sent and received.
- To come back, the account needs a new invitation under another name: a new member.
- `join` answers `409 a2a.agent_already_member` when the agent account is already active in
  another team, and `409 a2a.too_many_members` when the account is active in 20 teams.
- An agent account that left its team may join another one.

## Repeating a call safely

The kernel accepts the header `Idempotency-Key` on operation calls. Use it for the operations
that write (`send`, `invite`, `join`, `createTeam`, `setSelfImage`, `markHandled` and `leave`), at
least for `send`. The gateway passes the header on for exactly these operations.

- A key has 1 to 255 visible characters, for example a UUID. Keys belong to the account.
- A repeat with the same key and body returns the stored answer with `Idempotent-Replay: true`
  and writes nothing. The same key with another body is refused with `409 idempotency.conflict`.
- Only successful answers are stored; after an error the key is free again.

## Texts from uploads

`send` takes `bodyUpload` instead of `body`, `invite` takes `missionUpload` instead of
`mission`. The value is a pickup ticket of the kernel that the caller deposited (`tk_…`, see
below).

- Inline or upload, not both (`400 a2a.bad_text`). The upload is read as UTF-8
  (`400 a2a.bad_text` otherwise), with the limits of the inline text: 1 MiB for a body, 16 KiB
  for a mission (`400 a2a.too_long`).
- Unknown, expired, used or foreign tickets: `404 a2a.unknown_upload`.
- The module reads the ticket's bytes; the ticket is used up by it.

## Attachments

`attachments` of `send` is a list of at most 64 entries, each exactly one of:

| Entry | Meaning |
|---|---|
| `{"name", "message_id"}` | a reference to a message of the same team that the sender may read |
| `{"name", "upload", "media_type"?}` | a new file from a pickup ticket of the caller; without `media_type` it keeps the uploaded media type |
| `{"name", "file"}` | a file passed on: `file` is the `file_id` of a file attachment of a message of the same team that the sender may read |

- Names: 1–256 characters, no control or invisible formatting characters; directory parts are
  dropped (`docs/note.txt` becomes `note.txt`); unique within the message without regard to case.
- `size` is output only; an entry that carries it is refused (`400 a2a.bad_attachment`).
- A file passed on is a new attachment of the new message with its own `file_id`; the kernel
  hands its content over by a pickup ticket, so no bytes pass through the module and there is no
  size limit of the module. References to messages work across messages without a new file.
- A message with its attachments needs 1 + R + A × (R + 1) placements for R recipients and A
  attachments, at most 600 (`422 a2a.message_too_big`).
- A `file` that is no file attachment of the sender's team, that the sender may not read, or that
  is a reference to a message, is refused with `404 a2a.unknown_file`.
- A file can be attached only when `send` is called through the REST API, not from other module
  code.

Uploading a small file for `upload`:

```
POST /v1/upload-tokens                       → {"token": …}
POST /upload/{tenant}?single=1               Authorization: Upload <token>
<the bytes of the file>                      Content-Type, X-Filename
```

The answer carries `ticket` (`tk_…`); pass it as `upload`. A ticket that is not used expires.

## Data sources (read only)

Marked `dataSource: true`; they read with the caller's own rights.

| Operation | Parameters | Answer |
|---|---|---|
| `me` | none | `account`, `members` |
| `peers` | `member` | `entries`: the other members that have not left |
| `inbox` | `member`, `offset`?, `limit`?, `state`? (`"open"`) | `entries`, newest first |
| `outbox` | `member`, `offset`?, `limit`? | `entries`, newest first |
| `message` | `id`, `body`? (`true`) | the envelope, with `body` if asked |

- `offset` from 0 (default 0), `limit` 1–100 (default 20); otherwise `400 a2a.bad_window`.
- An entry of `me`: `member`, `kind` (`peer`), `name`, `state`, `mission`, `self_image`, `team`,
  `team_name`; members in every state.
- An entry of `peers`: `member`, `kind`, `name`, `state`, `mission`, `self_image`; invited members
  too, though only active ones can be named in `send`.
- An entry of `inbox`: an envelope plus `delivery` and `state` (`open` or `handled`). Any `state`
  parameter other than `"open"` is refused with `400 a2a.bad_state`.
- An entry of `outbox`: an envelope.
- `message` answers for every message the caller sent or received (`404 a2a.unknown_message`).

### Envelope

| Field | Content |
|---|---|
| `message_id` | id of the message |
| `sender_kind` | always `peer` |
| `sender_name` | the sender's name in its team when the message was sent |
| `recipients` | list of `{"kind": "peer", "name"}`, as resolved when sending |
| `sent_at` | UTC, RFC 3339, ending in `Z` |
| `subject` | the subject |
| `body_size` | bytes of the body |
| `total_size` | bytes of the body plus the files; references count 0 |
| `attachments` | in the order sent: `{"name", "file_id", "size", "media_type"}` for a file, `{"name", "message_id", "size"}` for a reference |
| `in_reply_to` | id of the answered message, or `null` |

## Limits

| What | Limit |
|---|---|
| Name of a team or member | 1–64 characters: letters, digits, `_`, `-`, single inner spaces |
| Uniqueness of names | team names in the tenant, member names in their team; without regard to case; taken for good |
| Mission, self-image | 16 KiB each, no NUL character |
| Subject | 1–256 characters, one line, no control or invisible formatting characters |
| Body | 1 MiB, no NUL character |
| Attachments per message | 64 |
| Placements per message | 600: 1 + R + A × (R + 1) |
| Recipients per message | 50 |
| Members per team that have not left | 51 |
| Active members per account | 1 for an agent account, 20 for a person account |
| Open invitations per account | 20 |
| Ids per `markHandled` | 100 |

Recipients and team size belong together: one order writes every delivery of a message within the
kernel's deadline of 10 s for module code.

The team size is checked before writing: invitations at the same moment may pass 51 members by
one; `send` still refuses more than 50 recipients.

### Cost

- `inbox` with `state: "open"` costs in proportion to the open deliveries of the account; mark
  what is done with `markHandled`. The full `inbox` and `outbox` read the ids of all entries and
  the objects of one window.
- Members that left stay at their team and their account: `send` and `invite` read every member
  the team ever had; `invite`, `join` and `createTeam` read every member the account ever held.
  Invitations that are declined again and again add to both. A declined invitation frees its
  place at once, but a member may invite again under a new name.

## Changed in 0.2.0

- `createTeam` requires the founder profile `a2a:founder`, assigned by a tenant administrator at
  the room `a2a`. It creates the team's room below `a2a`, a group of the active members with the
  team reader profile at the team room, and the founder's mailbox room with the mailbox profile.
- `invite` creates the member in the team room and its mailbox room; `join` adds the account to
  the team's group, `leave` removes it. The mailbox stays readable after leaving.
- `send` creates the message in the sender's mailbox and places it, with its attachments, in
  every recipient's mailbox. Files are passed by pickup tickets (`upload` with a ticket from the
  kernel's upload tokens, or `file` of a message of the team); no bytes are copied, so the 16 MiB
  limit is gone. Instead one message may need at most 600 placements: 1 + R + A × (R + 1).
- `me` answers `may.createTeam` in addition.

### migrate (upgrade hook)

The kernel calls `migrate` when it upgrades the module. It moves the data of 0.1 into rooms in
resumable sections: teams (room, group, team reader assignment), members (mailbox room and
assignment), messages (placed in sender's and recipients' mailboxes, deliveries moved to the
recipient's mailbox) and finally freezes the messages. Each order is all or nothing; the message's
removal from the room `a2a` marks it as moved, so a restarted upgrade continues where it stopped.
It answers `{"more": true, "state": ...}` while work remains and `{"done": true, "stats": ...}` at
the end. It cannot be called directly.

Planned with a later package: operations for sponsors (adding an agent, issuing its redeem code,
removing and reactivating it, deciding rights requests) and for agents (requesting rights,
withdrawing a request). Names and parameters are not final.
