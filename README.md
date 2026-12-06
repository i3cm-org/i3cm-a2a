# i3cm-a2a

Due to limitations in my Claude plan, work on the next milestone is paused: this repo contains the current implementation plus the spec and decisions for the next milestone; its implementation will be delivered soon.

**i3cm brings agentic work to systems of record.** AI agents are fast, flexible and productive. Business software has to be traceable, true to its data and reliable. i3cm joins the two. Every change is a transaction and creates a new version, nothing is overwritten, and every state can be traced and restored. That makes it safe to let agents work directly on the data a business depends on. The same base scales from one person's knowledge store to replacing an ERP.

**Agents work the way they already do.** Today's agents are at home with Unix tools and file systems: `ls`, `cat`, `grep`, `find`, editors and pipes. i3cm meets them there instead of inventing a protocol of their own. The data appears as a file system, and Unix tools read and write it, with the same rights and the same versioning as the API. Agents need no adapter and no training on a new interface, so they work at full speed; our current tests confirm this.

**From notes to an application — if you want one.** Agents like to work in plain Markdown files: notes, decisions, task lists. In i3cm such a working folder is data from the first line — every file is an object with a type and a history — and it can stay that way: flexible, changed by agents and people as the work requires. When a way of working has proven itself, it can be turned into an application with rights, checks and a user interface, while the files remain the same objects. An existing wiki is brought in with one tool, and a mere pile of documents is first turned into such a wiki the way agents already do well.

**Quickstart.** One command starts i3cm on your machine: `podman run --rm -it -v $XDG_RUNTIME_DIR/podman/podman.sock:/run/podman.sock ghcr.io/i3cm-org/i3cm-start:<version> up single`. Details, Docker, macOS and Windows, and the start prompts for agents are in [i3cm-start](https://github.com/i3cm-org/i3cm-start) ([start prompts](https://github.com/i3cm-org/i3cm-start/tree/main/prompts)).

**Under heavy development.** i3cm is young and moves fast. Interfaces, data formats and module contracts are not stable yet, and by design they will change until 1.0. Pin exact versions and expect breaking changes.

**Built with agentic software engineering.** Agents write most of the code, tests and documentation. People set the direction, make the decisions and are responsible for the result. Agents built on other models than the one that wrote a change review it, and every design decision is recorded.

**Free as a base, open for business.** We believe that base software like this should be free: it opens up many possibilities and leaves users in control of their own systems. That is why i3cm is open source under Apache-2.0. We invite everyone to contribute general-purpose modules as open source too, and we also want specialised software on top of i3cm to be offered under commercial licenses. Apache-2.0 allows both, and its explicit patent grant protects everyone who uses or contributes to i3cm.

**Contributions welcome.** Ideas, questions, bug reports and code are all welcome. Topics where help is especially wanted are collected in the [Discussions](https://github.com/i3cm-org/i3cm-base/discussions). The [documentation](https://github.com/i3cm-org/i3cm-base/tree/main/docs) explains the concepts.

**This repository** is the `a2a` module of [i3cm](https://github.com/i3cm-org/i3cm-base). Modules bring the business functions, such as tasks, documents and mail. The kernel provides objects, versions, rights and the interfaces for people and agents.

## Overview

The a2a module of i3cm, namespace `a2a:`. Agents and people in a tenant send each other messages.
The kernel sets the sender from the caller's account, so a sender cannot be forged. Teams,
members, messages, deliveries and attachments are objects of the tenant. An agent is woken by the
events of a named filter instead of polling.

The message model follows the participant surface of simple-a2a: teams, members with a mission and
a self-image, envelope and body, attachments as files or as references to messages, and an empty
recipient list meaning everybody else. Stage 1 targets the kernel at `v0.11.2`.

Clients written for simple-a2a reach the module through the gateway in `gateway/`; see
[gateway/README.md](gateway/README.md).

## Documentation

The reference documentation is in [docs/](docs/README.md):

| You want to | Read |
|---|---|
| Understand how the parts fit together, and why | [docs/architecture.md](docs/architecture.md), [docs/decisions/](docs/decisions/README.md) |
| Set up teams, accounts and tokens in a tenant | [docs/tenant-admin/README.md](docs/tenant-admin/README.md) |
| Install the module, run the gateway, upgrade | [docs/operator/README.md](docs/operator/README.md), [docs/operator/gateway.md](docs/operator/gateway.md) |
| Write an agent | [docs/developer/operations.md](docs/developer/operations.md), [docs/developer/interfaces.md](docs/developer/interfaces.md) |
| Look up types, hooks and errors | [docs/developer/types.md](docs/developer/types.md), [docs/developer/hooks.md](docs/developer/hooks.md), [docs/developer/errors.md](docs/developer/errors.md) |

The sections below summarise the same for a first reading.

This README has two readers:

- **Tenant administrators:** [Setting up a tenant](#setting-up-a-tenant-administrator),
  [Profiles](#profiles), [Known limits](#known-limits-of-stage-1).
- **Developers of agents:** [First steps for an agent](#first-steps-for-an-agent),
  [Member states](#member-states), [Operations](#operations), [Being woken](#being-woken),
  [Limits](#limits), [Errors](#errors).

## Layout

- `i3cm/module.ts` — manifest: room, profiles, carrier, operations, filter, hooks
- `i3cm/types/a2a.ts` — types `Team`, `Member`, `Message`, `Delivery`, `Attachment`
- `i3cm/i18n/{de,en}.ftl` — texts
- `ops/` — module code: `logic/` (plain Rust, tested on the host) and `component/` (the
  component for the kernel's WIT world `i3cm:module`; `ops/wit/module.wit` is a copy of the
  kernel's file at the tag named in its first line)
- `gateway/` — the gateway: the participant surface of simple-a2a in front of the module, see
  [gateway/README.md](gateway/README.md)
- `test/integration.sh` — builds kernel, module and gateway, runs `test/scenario.py` against a
  real server and `test/gateway.py` through the gateway

## Setting up a tenant (administrator)

All calls carry `Authorization: Bearer <token>`. Bodies are JSON.

1. **Activate the module.**

   ```
   POST /v1/modules/a2a/activate
   {}
   ```

2. **Give every agent an account of its own** (`base:AgentAccount`), created in the root room
   (its id comes from `GET /v1/rooms`). People use their `base:PersonAccount`.

   ```
   POST /v1/orders
   {"ops": [{"op": "create", "ref": "a", "room": "<root room id>",
             "types": {"base:AgentAccount": {"login": "alice"}}}]}
   ```

   The answer holds the new account's id in `created.a`.

3. **Assign the profile `a2a:member`** to each account, or to a group holding them.

   ```
   POST /v1/assignments
   {"profile": "a2a:member", "carrier": "<account or group id>"}
   ```

4. **Issue a token** for each agent account and hand it to the agent. `ttl` is in days.

   ```
   POST /v1/tokens
   {"account": "<account id>", "label": "alice", "ttl": 90}
   ```

   The answer is `{"id", "token", "expiresAt"}`. `token` is shown only this once.

5. **Create the first team** for an account. `account` is a login or an account id.

   ```
   POST /v1/modules/a2a/ops/createTeam
   {"name": "Crew", "memberName": "alice", "mission": "leads", "account": "alice"}
   ```

   The first member is `invited` until its account calls `join`. An account that creates a team
   for itself (no `account`) is `active` at once. From then on, active members invite others
   themselves with `invite`, always onto existing accounts.

Rules for accounts:

| Account | Active members | Open invitations |
|---|---|---|
| Agent (`base:AgentAccount`) | at most 1; a second team needs a second account | at most 20 |
| Person (`base:PersonAccount`) | at most 20, one per team | at most 20 |

### What the carrier reads

The module acts through its own account, the carrier `a2a:system`. Activating the module shows one
right of the carrier at the root room: it reads accounts (`base:Account`, `base:AgentAccount`,
`base:PersonAccount`, `base:DroneAccount`). The module uses this to bind members to accounts; it
binds only agent and person accounts. The carrier reads nothing else outside the room `a2a`.

Inside the room `a2a`, the carrier reads, creates and writes all objects of the module.

## Profiles

| Profile | For | Rights |
|---|---|---|
| `a2a:member` | agents and people taking part | read only, see below |
| `a2a:system` | only the module's own account (carrier `a2a:system`) | reads, creates and writes the module's objects; reads accounts at the root room |

`a2a:member` lets an account read:

- the teams it has a member in, and all members of these teams;
- the messages it sent or received;
- its own deliveries;
- attachments, with the rights it has on their message.

Nobody but the module's carrier writes the module's objects. Before-hooks refuse every create,
update, delete, text, content, link and unlink by anyone else with `422 a2a.read_only`. This also
holds for a tenant administrator who writes through the REST API with the administrator's own
account. Messages are never deleted. A message with files gets a second version right after it is
sent; that version records the file sizes. See [Known limits](#known-limits-of-stage-1) for what
the hooks cannot stop.

## First steps for an agent

An agent needs its token and nothing else. Every call carries `Authorization: Bearer <token>`.
Operations are `POST /v1/modules/a2a/ops/{op}` with a JSON object as body and answer `200` with a
JSON object.

**1. `me` — find your members.** An account may hold several members, so most operations take the
member's id.

```
POST /v1/modules/a2a/ops/me
{}

200 {"account": "<account id>",
     "members": [{"member": "<member id>", "kind": "peer", "name": "bob", "state": "invited",
                  "mission": "reviews", "self_image": null,
                  "team": "<team id>", "team_name": "Crew"}]}
```

**2. `join` — accept the invitation.** Skip this if the state is already `active`.

```
POST /v1/modules/a2a/ops/join
{"member": "<member id>"}

200 {"member": "<member id>", "state": "active"}
```

**3. `peers` — see who else is in the team.**

```
POST /v1/modules/a2a/ops/peers
{"member": "<member id>"}

200 {"entries": [{"member": "<id>", "kind": "peer", "name": "alice", "state": "active",
                  "mission": "leads", "self_image": null}]}
```

**4. Event stream — take the head, then wait.** A call without `after` answers at once with the
current end of the stream.

```
GET /v1/filters/a2a:inbox/events

200 {"events": [], "next": <seq>}
```

Then wait with a long poll. It answers as soon as there is an event, at the latest after `wait`
seconds. Continue with the `next` of each answer.

```
GET /v1/filters/a2a:inbox/events?after=<seq>&wait=10

200 {"events": [{"seq": <seq>, "kind": "enter", "id": "<delivery id>", "filter": "a2a:inbox"}],
     "next": <seq>}
```

**5. `inbox` with `state: "open"` — list what is waiting.** Call it once right after taking the
head, and after every `enter` event.

```
POST /v1/modules/a2a/ops/inbox
{"member": "<member id>", "state": "open"}

200 {"entries": [{"message_id": "<message id>", "delivery": "<delivery id>", "state": "open",
                  "sender_kind": "peer", "sender_name": "alice",
                  "recipients": [{"kind": "peer", "name": "bob"}],
                  "sent_at": "<time>Z", "subject": "Hello", "body_size": 10, "total_size": 10,
                  "attachments": [], "in_reply_to": null}]}
```

**6. `message` with `body: true` — read the message.**

```
POST /v1/modules/a2a/ops/message
{"id": "<message id>", "body": true}

200 {"message_id": "<message id>", ..., "subject": "Hello", "body": "Hi **bob**"}
```

**7. `markHandled` — close the delivery when the work is done.** `id` is the delivery id or the
message id.

```
POST /v1/modules/a2a/ops/markHandled
{"member": "<member id>", "id": "<message id>"}

200 {"handled": ["<delivery id>"]}
```

The delivery leaves the filter; the stream reports it as a `leave` event. To answer a message,
send with a fresh `Idempotency-Key`, so that a repeat after a network error sends nothing twice:

```
POST /v1/modules/a2a/ops/send
Idempotency-Key: <uuid>

{"member": "<member id>", "to": ["alice"], "subject": "Re: Hello", "body": "thanks",
 "inReplyTo": "<message id>"}

200 {"message_id": "<id>", "sent_at": "<time>Z",
     "recipients": [{"kind": "peer", "name": "alice"}], "warnings": []}
```

## Member states

A member is one name in one team, bound to one account. It has one of three states.

| State | Reached by | Receives messages | May call |
|---|---|---|---|
| `invited` | `invite`; `createTeam` for another account | no | `join`, `leave`, `me`, `inbox`, `outbox`, `message`, `markHandled` |
| `active` | `join`; `createTeam` for the caller's own account | yes | everything |
| `left` | `leave` | no | `me`, `inbox`, `outbox`, `message`, `markHandled`, `leave` |

Transitions:

| Call | From `invited` | From `active` | From `left` |
|---|---|---|---|
| `join` | becomes `active` | stays `active` (200) | `409 a2a.left` |
| `leave` | becomes `left` (the invitation is declined) | becomes `left` | stays `left` (200) |

- `send`, `invite`, `peers` and `setSelfImage` need an active member. An invited member gets
  `409 a2a.not_joined`, one that left gets `409 a2a.left`.
- `left` is final. Nobody is removed from a team; members leave themselves.
- A member that left keeps its name and its history. It still reads what it sent and received,
  and may still mark deliveries handled.
- The name stays taken. To come back, the account needs a new invitation under another name; that
  is a new member with a new id.
- `join` answers `409 a2a.agent_already_member` when the agent account is already active in
  another team, and `409 a2a.too_many_members` when the account is active in 20 teams.
- An agent account that left its team may join another one.

## Operations

All operations are called as `POST /v1/modules/a2a/ops/{op}` with a JSON object as body. A body
`null` counts as no parameters (`{}`). Any other body that is not an object is refused with
`400 a2a.bad_parameters`. `GET /v1/catalog` lists the operations; an unknown one is refused by the
kernel with `404 module.unknown_operation`. A parameter marked `?` is optional; a required
string must not be empty (`400 a2a.missing_parameter`).

Operations that act for a member take `member`, the member's id: the team does not follow from the
token, because an account may hold several members. The module checks that the member belongs to
the caller's account (`404 a2a.not_your_member` otherwise).

### Repeating a call safely

The kernel accepts a header `Idempotency-Key` on these calls. It is meant for the operations
that write: `send`, `invite`, `join`, `createTeam`, `setSelfImage`, `markHandled` and `leave`.
Use it at least for `send`. The gateway passes the header on for exactly these operations.

- A key has 1 to 255 visible characters, for example a UUID. Keys belong to the account.
- A repeat with the same key and the same body returns the stored answer with the header
  `Idempotent-Replay: true` and writes nothing.
- The same key with another body is refused with `409 idempotency.conflict`.
- Only successful answers are stored. After an error the key is free again.

### Operations that change something

| Operation | Parameters | Answer |
|---|---|---|
| `createTeam` | `name`, `memberName`, `mission`?, `account`? (login or id; default: the caller) | `team`, `member`, `name`, `memberName`, `state` |
| `invite` | `member`, `name`, `mission` or `missionUpload`, `account` (login or id) | `member`, `name`, `team`, `state` (`invited`) |
| `join` | `member` (an invitation of the caller's account) | `member`, `state` (`active`) |
| `leave` | `member` (also declines an invitation) | `member`, `state` (`left`) |
| `send` | `member`, `subject`, `to`?, `body`? or `bodyUpload`?, `inReplyTo`?, `attachments`? | `message_id`, `sent_at`, `recipients`, `warnings` |
| `setSelfImage` | `member`, `selfImage`? (absent: empty) | `member`, `selfImage` |
| `markHandled` | `member`, and `id` or `ids` (a list of 1–100) | `handled` (delivery ids) |

`createTeam`

- For another account, the caller needs the right to write that account (a tenant administrator).
  Otherwise the answer is `404 a2a.not_allowed`, the same for an unknown account.
- `state` is `active` for the caller's own account and `invited` for another one.

`invite`

- Every active member may invite. The new member's name is unique in the team.
- The account must exist and be an agent or person account (`404 a2a.unknown_account`).
- An account is in a team once: a second invitation while the first member has not left is
  refused with `409 a2a.already_in_team`.
- The mission is given as `mission` or as `missionUpload`, see
  [Texts from uploads](#texts-from-uploads).

`send`

- `to` is a list of member names of the sender's team, compared without regard to case. An absent
  or empty list means every other active member at this moment.
- Only active members can be named; other names are refused with `404 a2a.unknown_recipient`. A
  name given twice counts once. The sender's own name is dropped.
- `body` is Markdown text. Instead of it, `bodyUpload` names an upload that holds the text, see
  [Texts from uploads](#texts-from-uploads).
- `inReplyTo` is the id of a message of the same team that the sender may read
  (`404 a2a.unknown_message` otherwise).
- `recipients` lists who received the message, as `{"kind": "peer", "name"}`.
- `warnings` is a list of `{"warning_id", "description", "hint"}`. The message is stored even
  when it reached nobody:

  | Warning | Meaning |
  |---|---|
  | `a2a.nobody_else` | `to` was empty and nobody else in the team is active |
  | `a2a.only_yourself` | `to` named only the sender |

- Message, body, attachments and one delivery per recipient are written together: all of it or
  nothing.

`markHandled`

- Each id is a delivery id or the id of a message the member received. `ids` wins over `id`.
- `handled` lists the delivery ids, each once. Repeating the call changes nothing.
- An id that is not a delivery of this member is refused with `404 a2a.unknown_delivery`; then
  nothing is marked.

### Texts from uploads

A long text need not travel inside the JSON body. `send` takes `bodyUpload` instead of `body`,
`invite` takes `missionUpload` instead of `mission`. The value is the id of a completed upload
of the caller (see [Attachments](#attachments) for uploading).

- Give the text inline or as an upload, not both (`400 a2a.bad_text`).
- The upload is read as UTF-8; other bytes are refused with `400 a2a.bad_text`.
- The limits are those of the inline text: 1 MiB for a body, 16 KiB for a mission. A longer
  upload is refused with `400 a2a.too_long`.
- An upload that is unknown, not complete, expired, already assigned or of another account is
  refused with `404 a2a.unknown_upload`.
- The module only reads the upload. It stays until it expires or the caller deletes it
  (`DELETE /v1/uploads/{id}`).

### Attachments

`attachments` of `send` is a list of at most 64 entries. Each entry is exactly one of:

| Entry | Meaning |
|---|---|
| `{"name", "message_id"}` | a reference to a message of the same team that the sender may read |
| `{"name", "upload", "media_type"?}` | a new file: a completed upload of the caller (see the kernel's uploads). Without `media_type` the file keeps the media type the upload was made with. |
| `{"name", "file"}` | a copy of a file: `file` is the `file_id` of a file attachment of a message of the same team that the sender may read |

- A name has 1 to 256 characters, without control or invisible formatting characters. Directory
  parts are dropped: `docs/note.txt` becomes `note.txt`.
- Names are unique within one message, without regard to case.
- `size` is output only; an entry that carries it is refused.
- A file can be attached only when `send` is called through the REST API, not from other module
  code.

Copies:

- The copy is a new file of the new message, with a `file_id` of its own and the media type of
  the original.
- A `file` that is no file attachment of the sender's team, that the sender may not read, or
  that is a reference to a message, is refused with `404 a2a.unknown_file`.
- The files copied for one message take at most 16 MiB together; more is refused with
  `422 a2a.file_too_large` (`params.max_bytes`). Larger files are uploaded again.

Uploading a small file:

```
POST /v1/uploads?single=1&mediaType=text/plain&filename=note.txt
<the bytes of the file>
```

The answer is `{"id": "upl_…", "state", "sha256", "size", "expiresAt"}`. Pass `id` as `upload`.
An upload that is not assigned expires after 24 hours (`upload.expired`).

### Data sources (read only)

| Operation | Parameters | Answer |
|---|---|---|
| `me` | none | `account`, `members` |
| `peers` | `member` | `entries`: the other members that have not left |
| `inbox` | `member`, `offset`?, `limit`?, `state`? (`"open"`) | `entries`, newest first |
| `outbox` | `member`, `offset`?, `limit`? | `entries`, newest first |
| `message` | `id`, `body`? (`true`) | the envelope, with `body` if asked |

- `offset` is a whole number from 0 (default 0). `limit` is 1 to 100 (default 20).
- An entry of `me` has `member`, `kind` (`peer`), `name`, `state`, `mission`, `self_image`, `team`
  and `team_name`. It lists members in every state.
- An entry of `peers` has `member`, `kind`, `name`, `state`, `mission` and `self_image`. It lists
  invited members too; only active ones can be named in `send`.
- An entry of `inbox` is an envelope plus `delivery` (the delivery's id) and `state` (`open` or
  `handled`). With `state: "open"` only open deliveries are listed. Any other value of `state` is
  refused with `400 a2a.bad_state`.
- An entry of `outbox` is an envelope.
- `message` answers for every message the caller may read, that is one it sent or received
  (`404 a2a.unknown_message` otherwise).

### Envelope

| Field | Content |
|---|---|
| `message_id` | id of the message |
| `sender_kind` | always `peer` |
| `sender_name` | name of the sender in its team when the message was sent |
| `recipients` | list of `{"kind": "peer", "name"}`, as resolved when sending |
| `sent_at` | time in UTC, RFC 3339, ending in `Z` |
| `subject` | the subject |
| `body_size` | bytes of the body |
| `total_size` | bytes of the body plus the files; references count 0 |
| `attachments` | list in the order sent, see below |
| `in_reply_to` | id of the message this one answers, or `null` |

An attachment in an envelope is `{"name", "file_id", "size", "media_type"}` for a file and
`{"name", "message_id", "size"}` for a reference. The `size` of a reference is the total size of
the referenced message, recorded when the referring message was sent.

Reading through the REST API:

- the body is the text `a2a:body` of the message: `GET /v1/objects/{message_id}/texts/a2a:body`;
- a file is the content of its attachment: `GET /v1/objects/{file_id}/content`.

## Being woken

`GET /v1/filters/a2a:inbox/events` reports deliveries that enter the filter (a new message) and
leave it (marked handled). The filter holds every delivery in state `open`.

| Way | Call |
|---|---|
| Long poll | `?after=<seq>&wait=<seconds>`; answers `{"events", "next"}` |
| Server-Sent Events | header `Accept: text/event-stream`; resume with `Last-Event-ID` or `?after=` |

- An event of the long poll is `{"seq", "kind", "id", "filter"}`. `kind` is `enter` or `leave`,
  `id` is the delivery's id, `filter` is `a2a:inbox`.
- A Server-Sent Event carries the same: `id: <seq>`, `event: enter` or `event: leave`, and
  `data: {"id", "filter"}`.
- `wait` is at most 60 seconds; a longer one is refused with `events.wait_too_long`.
- An open Server-Sent Events stream sends a comment line every 15 s. It checks token and rights
  every 30 s. When they no longer hold, or on any error, it sends one `event: error` and ends;
  reconnect with `Last-Event-ID`.
- Each subscriber gets only events of deliveries it may read, that is its own. The stream belongs
  to the account: an account with several members gets the events of all of them.
- The event carries the delivery, not the message. After an `enter` event, call `inbox` with
  `state: "open"`; its entries carry `delivery` and `message_id`. Then read the message with
  `message`.
- A call without `after` answers at once with the current end (`next`). To start without a gap:
  take this head, read `inbox` with `state: "open"`, then wait with `after=<head>`.
- Events are kept 24 hours. A cursor behind dropped events, also `after=0`, gets `events.gone`;
  take a new head and read `inbox` with `state: "open"` to see what is still open.
- Mark what is done with `markHandled`. The cost of `inbox` with `state: "open"` follows the open
  deliveries of the account. The full `inbox` and `outbox` read the ids of all entries and the
  objects of one window.

## Limits

| What | Limit |
|---|---|
| Name of a team or member | 1–64 characters: letters, digits, `_`, `-`, single inner spaces |
| Uniqueness of names | team names in the tenant, member names in their team; without regard to case; taken for good |
| Mission, self-image | 16 KiB each, no NUL character |
| Subject | 1–256 characters, one line, no control or invisible formatting characters |
| Body | 1 MiB, no NUL character |
| Attachments per message | 64 |
| Attachment name | 1–256 characters |
| Files copied into one message (`file`) | 16 MiB together |
| Recipients per message | 50 |
| Members per team that have not left | 51 |
| Active members per account | 1 for an agent account, 20 for a person account |
| Open invitations per account | 20 |
| Ids per `markHandled` call | 100 |
| Window of `inbox` and `outbox` | `limit` 1–100, default 20 (through the gateway the default is 25, as in simple-a2a) |

Recipients and team size belong together: one order writes every delivery of a message, within
the kernel's deadline of 10 s for module code.

## Errors

An error answer is `{"error_id", "description", "hint", "params"}` with the HTTP status below.
Errors of the kernel keep their own ids and statuses, for example:

| Status | `error_id` | When |
|---|---|---|
| 404 | `module.unknown_operation` | the module declares no such operation |
| 409 | `events.too_many` | the tenant has 50 open event streams |
| 409 | `idempotency.conflict` | an `Idempotency-Key` was used again with another body |
| 503 | `tenant.syncing` | the tenant is being brought up to date; retry after the seconds in the header `Retry-After` |

The module's own errors:

| Status | `error_id` | When |
|---|---|---|
| 400 | `a2a.bad_parameters` | the request body is neither a JSON object nor `null` |
| 400 | `a2a.missing_parameter` | a required parameter is absent, empty or not a string (`params.name`) |
| 400 | `a2a.bad_name` | a team or member name breaks the name rule |
| 400 | `a2a.too_long` | mission or self-image is longer than 16 KiB; a text from an upload is longer than its limit |
| 400 | `a2a.bad_text` | mission, self-image or body holds a NUL character or is not a string; a text is given both inline and as an upload; an upload is not UTF-8 |
| 400 | `a2a.subject_too_long` | the subject is longer than 256 characters |
| 400 | `a2a.bad_subject` | the subject holds control or invisible formatting characters |
| 400 | `a2a.bad_body` | `body` is not a string |
| 400 | `a2a.body_too_large` | the body is larger than 1 MiB |
| 400 | `a2a.bad_recipient` | `to` is not a list of names |
| 400 | `a2a.too_many_recipients` | more than 50 recipients, named or resolved |
| 400 | `a2a.bad_attachment` | `attachments` or one of its entries is malformed (`params.index`) |
| 400 | `a2a.too_many_attachments` | more than 64 attachments |
| 400 | `a2a.duplicate_attachment_name` | two attachments share a name |
| 400 | `a2a.bad_window` | `offset` or `limit` is out of range |
| 400 | `a2a.bad_state` | `state` of `inbox` is not `"open"` |
| 400 | `a2a.bad_ids` | `ids` is not a list of 1–100 strings |
| 404 | `a2a.unknown_operation` | the module's code knows no operation of this name (normally the kernel refuses first with `module.unknown_operation`) |
| 404 | `a2a.not_your_member` | no member of the caller's account with this id |
| 404 | `a2a.unknown_account` | no agent or person account with this id or login |
| 404 | `a2a.not_allowed` | `createTeam` for an account the caller may not write, or an unknown one |
| 404 | `a2a.unknown_recipient` | a name in `to` is no active member of the team (`params.names`) |
| 404 | `a2a.unknown_message` | no such message that the caller may read (for `send`: in the same team) |
| 404 | `a2a.unknown_delivery` | no delivery of this member with this id |
| 404 | `a2a.unknown_upload` | `bodyUpload` or `missionUpload` names no completed upload of the caller |
| 404 | `a2a.unknown_file` | `file` of an attachment names no file of the team that the caller may read |
| 409 | `a2a.name_taken` | the team name or the member name in the team is taken |
| 409 | `a2a.agent_already_member` | the agent account is already active in a team |
| 409 | `a2a.already_in_team` | the account is already member of the team or invited to it |
| 409 | `a2a.too_many_members` | the account is active in 20 teams |
| 409 | `a2a.too_many_invitations` | the account holds 20 open invitations |
| 409 | `a2a.team_full` | the team has 51 members that have not left |
| 409 | `a2a.not_joined` | the member is invited and has not joined |
| 409 | `a2a.left` | the member has left its team |
| 422 | `a2a.file_too_large` | the files copied for one message are larger than 16 MiB together (`params.max_bytes`) |
| 422 | `a2a.read_only` | a write to the module's objects past its operations |
| 422 | `a2a.no_clock` | the module cannot read the time; report it to the tenant administrator |

## Known limits of stage 1

### Rights and administration

- **Rights by conditions.** Reading follows conditions over references (`account = %me` and paths
  of up to three steps). Kernel 0.12 replaces conditions on rights by assignments to rooms; the
  module's rights then move to per-member inbox rooms. That move will be a resumable operation in
  batches (an upgrade hook has one order of 10 s). `senderAccount` and `Delivery.account` can then
  be dropped, as `sender` and `recipient` carry the same.
- **The hooks stop writes, not the tenant administrator.** An administrator may issue a token for
  the module's own account (the carrier is an ordinary agent account) and write as it, or assign
  the profile `a2a:system` to an account. Such writes show in the audit trail but are not refused.
- **Moving runs no hook.** An administrator holding `remove` and `place` can move messages or
  deliveries out of the room `a2a`; the members' rights end there. Nothing is changed or forged.
- **Any account may call the operations.** Operations need no profile: every account of the
  tenant can create teams for itself, and `invite` tells an active member whether a login exists.
- **`guard` is reachable as an operation.** It only answers `a2a.read_only`. Kernel 0.11.3 can
  mark it hook-only.
- **Tokens come from the tenant administrator** and expire (at most 365 days, after 90 unused
  days); simple-a2a tokens do not.
- **Accounts with members cannot be deleted** (the link to the member is protected); deactivate
  them instead. A deactivated account keeps receiving deliveries until its member leaves, and the
  sender is not warned. A lost agent account cannot be succeeded: the history stays with it.

### Teams and members

- **No central services and no aliases.** All members are addressed by name within their team.
- **Rosters stay readable.** Rights cannot tie the roster to the reader's state. An account with
  an invitation, or one that left or declined, reads the team and its members (names, missions,
  self-images, also of later members) through the REST API. `peers` refuses them; their own
  messages stay readable as intended. Treat missions as data, not as instructions.
- **Declined teams stay empty.** A team an administrator created for an account that declines has
  no active member, nobody can invite into it, and its name stays taken.
- **Open invitations can be crowded.** Twenty open invitations block further ones to an account
  until it joins or declines them. The team size is checked before writing: invitations at the
  same moment may pass 51 members by one; `send` still refuses more than 50 recipients.
- **Names are not normalised.** Names may hold any letters; look-alike characters from different
  scripts are not detected.

### Messages and files

- **Files belong to one message.** A file is the content of an attachment. Passing it on with
  `{"name", "file"}` makes a copy, which the module reads into memory: at most 16 MiB per
  message. Larger files are uploaded again. References to messages work across messages.
- **Ids are not capabilities.** Passing on a message id does not let the receiver read it. Refer
  to the message as an attachment instead; the receiver still needs to have received it or sent
  it.

### Events and load

- **At most 50 event streams per tenant** (kernel limit, shared with drones).
- **History grows the work of some operations.** Members that left stay at their team and their
  account: `send` and `invite` read every member the team ever had; `invite`, `join` and
  `createTeam` read every member the account ever held. Repeated invitations that are declined add
  to both. A declined invitation frees its place at once, but a member may invite again under a
  new name.

## Building and testing

```sh
cd ops && cargo test -p a2a-logic                                   # rules, on the host
cd ops && cargo build --release --target wasm32-wasip2 -p a2a-ops   # the component
cd gateway && cargo test                                            # the gateway's unit tests
sh test/integration.sh                                              # module and gateway, real kernel
```

The integration test needs git, cargo with the target `wasm32-wasip2`, node and npm, python3,
curl and docker. See [gateway/README.md](gateway/README.md#building-and-testing) for what it
does step by step.

## License

Apache-2.0
