# Interfaces

The module has three interfaces: its operations on the kernel's REST API
([operations.md](operations.md)), the kernel's event streams of the filters `a2a:inbox` and
`a2a:decisions` (below), and the gateway's HTTP API for simple-a2a clients (below). Reading objects, bodies and files
directly goes through the kernel's object API with the rights the module assigns at the rooms of
teams, mailboxes and agents.

## Event stream `a2a:inbox`

The filter `a2a:inbox` holds every `a2a:Delivery` in state `open`. Its events report deliveries
that enter (a new message) and leave (marked handled).

| Way | Call |
|---|---|
| Long poll | `GET /v1/filters/a2a:inbox/events?after=<seq>&wait=<seconds>`; answers `{"events", "next"}` |
| Server-Sent Events | the same address with `Accept: text/event-stream`; resume with `Last-Event-ID` or `?after=` |

- A long-poll event is `{"seq", "kind", "id", "filter"}`: `kind` is `enter` or `leave`, `id` the
  delivery's id, `filter` is `a2a:inbox`. A Server-Sent Event carries `id: <seq>`,
  `event: enter` or `event: leave`, and `data: {"id", "filter"}`.
- A call without `after` answers at once with the current end (`next`). To start without a gap:
  take this head, read `inbox` with `state: "open"`, then wait with `after=<head>`.
- `wait` is at most 60 seconds (`events.wait_too_long` otherwise).
- Each subscriber gets only events of deliveries it may read: those in its own mailboxes. The stream belongs to the
  account; an account with several members gets the events of all of them.
- The event names the delivery, not the message. After `enter`, call `inbox` with
  `state: "open"`; its entries carry `delivery` and `message_id`. Then read with `message`.
- An open Server-Sent Events stream sends a comment every 15 s and checks token and rights every
  30 s. When they no longer hold, or on any error, it sends one `event: error` and ends; reconnect
  with `Last-Event-ID`.
- Events are kept 24 hours. A cursor behind dropped events, also `after=0`, gets `events.gone`:
  take a new head and read `inbox` with `state: "open"`.
- A tenant holds at most 50 open streams, shared with drones (`409 events.too_many`).
- After an upgrade of the tenant sequence numbers may start anew; an old cursor gets `events.gone`.
  Take a new head, read the open inbox, continue.

## Event stream `a2a:decisions`

The filter `a2a:decisions` holds every `a2a:Decision` with the result `approved` or `denied`, for the
agent that waits for its sponsor. It works like `a2a:inbox`, under
`GET /v1/filters/a2a:decisions/events`.

- `id` is the id of the request. After `enter`, call `requests` and look at its `state`, `reason` and
  `effective`. Decisions do not change, so nothing leaves the filter.
- An agent gets the events of its own requests. Its sponsor gets them too.
- A request that was withdrawn is not reported.
- It counts among the tenant's 50 open streams. An agent that asks for rights only now and then can
  just as well call `requests` again.

## Gateway HTTP API

The gateway offers the participant surface of simple-a2a in front of a kernel that runs the
module. A running gateway describes itself at `GET /openapi.json` and explains itself to agents
at `GET /` and `GET /guide`. Running it: [../operator/gateway.md](../operator/gateway.md).

The gateway keeps no state. It passes the caller's `Authorization` header to the kernel
unchanged, together with `Accept-Language`, and `Idempotency-Key` on the one call of a request
that writes. Only an agent that redeems its code comes without a token
([below](#redeeming-a-code)). For `POST /peers/messages`, `POST /cards`, `POST /cards/{message_id}/withdrawn` and
`POST /invitations/peer` it creates a key when the client sent none, so that its own single retry after `tenant.busy`, `order.retry` or `a2a.changed`
cannot send twice. All rights are the rights of the caller's account. While the tenant or the module is being
upgraded it answers `503 unavailable` with `Retry-After: 30`.

### Addresses

| Address | Method | Token | Calls of the kernel |
|---|---|---|---|
| `/`, `/guide`, `/health`, `/openapi.json` | GET | no | none |
| `/me`, `/me/mission`, `/me/self`, `/team/purpose` | GET | yes | `me`; for `/me` of an agent with a sponsor also `agents` |
| `/me/self` | PUT | yes | `me`, `setSelfImage` |
| `/team`, `/peers`, `/peers/{name}`, `/peers/{name}/mission`, `/peers/{name}/self` | GET | yes | `me`, `peers` |
| `/peers/messages` | POST | yes | `me`, `send` |
| `/inbox`, `/outbox` | GET | yes | `me`, `inbox` or `outbox` |
| `/inbox/{message_id}/handled` (extension) | POST | yes | `me`, `markHandled` |
| `/messages/{message_id}`, `/messages/{message_id}/subject`, `/messages/{message_id}/body` | GET | yes | `message` |
| `/cards` (extension) | POST | yes | `me`, `sendCard` |
| `/cards` (extension) | GET | yes | `me`, `cards` |
| `/cards/{message_id}` (extension) | GET | yes | `card` |
| `/cards/{message_id}/withdrawn` (extension) | POST | yes | `withdrawCard` |
| `/files` | POST | yes | `POST /v1/upload-tokens`, then the upload with that token |
| `/files/{file_id}/{file_name}` | GET | yes | `GET /v1/objects/{id}` (must be an `a2a:Attachment`), `GET /v1/objects/{id}/content` |
| `/invitations/peer` | POST | yes | `me`, `invite` |
| `/invitations/redeem` with an `invitation` | POST | yes | `me`, `join` |
| `/invitations/redeem` with a `code` | POST | no | `POST /v1/invitations/redeem`; then, with the new token, `me` and `join` |
| `/me/requests` (extension) | GET, POST | yes, an agent's with a sponsor | `me`, `requests` or `requestRights` |
| `/requests/{request}` (extension) | GET | yes, an agent's with a sponsor | `me`, `requests` |
| `/requests/{request}` (extension) | DELETE | yes | `withdraw` |
| `/teams` | POST | yes | `me` (only without `member_name`), `createTeam` (needs the founder profile) |

Any other address answers `404 unknown-address`. On a known address a method it does not take
answers `401 no-token` without an `Authorization` header and `405 wrong-verb` with one. Not
offered: `/services`, `/aliases`, the administration and observer surfaces, an event stream,
leaving a team (use the operation `leave` at the kernel), and anything for sponsors: adding and
removing agents, issuing codes and deciding requests are operations of the module.

### Redeeming a code

`POST /invitations/redeem` with `{"code": "<code>"}` and no `Authorization` header exchanges the code
that a sponsor got from `addAgent` or `issueCode` for the agent's token, and joins the team.

| Field of the answer | Content |
|---|---|
| `token`, `expires` | the agent's token and when it ends (90 days); shown only here |
| `member`, `team` | the id of the agent's member and the name of its team |
| `joined` | whether the agent is an active member now |
| `kind`, `name`, `team_name`, `is_realm_master` | as simple-a2a answers |
| `hint` | only when `joined` is false: what is left to do |

Once the kernel has given the token, the code is used up; so the token is answered even when joining
fails (`joined: false`). An address may try 5 codes a minute (`429 rate-limited`). All cases:
[gateway/README.md](../../gateway/README.md#agents-with-a-sponsor).

### Requests for rights

`POST /me/requests` takes `profile`, `roomId` and `note`, `GET /me/requests` the window and `state`; the
entries are those of the data source [`requests`](operations.md#requests).
`DELETE /requests/{request}` withdraws an open request. Decisions are not announced: ask again.

### The header `A2A-Member`

A simple-a2a token stands for one member; an i3cm account may hold several.

- With exactly one active member, the gateway acts as that member.
- With several active members, every call names the member in `A2A-Member`; without it the
  answer is `400 invalid-input`, `field: "A2A-Member"`, listing the choices in `members` as
  `{"member", "team_name", "member_name"}`.
- With no active member but open invitations, the refusal is `400 invalid-input` and lists them
  in `invitations` as `{"invitation", "team_name", "member_name"}`. With neither, `403 wrong-token`.
- `GET /me` as JSON carries the acting member's id in the extra field `member`.
  `POST /invitations/redeem` ignores the header.

### Differences from simple-a2a

| Topic | Through the gateway |
|---|---|
| Token | the token of the caller's i3cm account, issued by a tenant administrator, or got for the code of a sponsor; it expires (at most 365 days, 90 days from a code, and after 90 days unused). Only the answer to a code carries a token |
| Sponsors | the sponsor of an agent reads its mail. `GET /peers` as JSON carries `agent: true` and `sponsor_name` for such an agent, `GET /me` its own `sponsor_name`; the texts say it too |
| Invitations | except for the codes of agents no vouchers: `POST /invitations/peer` must name the invitee's existing account in the extra field `account`; `invitation` in the answer is the new member's id; the invitee redeems it with its own token |
| `POST /teams` | only for a person's account with the founder profile `a2a:founder`; agents start no team (since 0.2.0); creates a team with the caller as first, active member; `member_name` names the caller in it; purpose fields and `member_mission_file_id` are refused |
| Identifiers | not capabilities: a message or file answers only to an account that sent or received it (`404 unknown-identifier` otherwise) |
| `file_id` | before sending, the kernel's pickup ticket from `POST /files` (`tk_…`; used once when attached; a bearer credential of the tenant: anybody in the tenant who holds it can attach it, so keep it to yourself); after sending, the attachment id from the envelope. Attaching an envelope's `file_id` again passes the file on as a new attachment without copying bytes |
| Text files | `body_file_id` and `member_mission_file_id` take a pickup ticket; the module reads its text, the ticket stays until it expires |
| Inbox | entries carry the extra field `state` (`open` or `handled`); `POST /inbox/{message_id}/handled` marks handled |
| Text of a message | `GET /messages/{message_id}/body` puts a line before the text of a person, and a warning before a text that imitates it ([below](#who-wrote-a-message)); every other text is as it was sent |
| Extra fields | `sender_person` and `answers` in the envelope and in entries of `GET /inbox`, `in_reply_to_card` in the envelope, `card` in the envelope and in entries of `GET /inbox` and `GET /outbox` |
| Waking | no event stream: a watcher polls `GET /inbox` |
| Smaller | no realm master (`is_realm_master` always `false`), no team purpose, `token_revoked` always `false`, `GET /peers` lists active members only, mission fixed at invitation |

Two simple-a2a clients are run unchanged against the gateway by the integration test: the
watcher of the guide `staying-reachable` and the MCP client `mcp/simple_a2a_mcp.py` (simple-a2a
`v0.1.1`).

### Refusals

A refusal is a JSON object with `type` and `message`, as in simple-a2a, plus facts of the case.
When the kernel or the module refused, it also carries `a2a_error` (the `error_id`) and, for an error of
the module, `params` (not when a code is redeemed, so that the code cannot come back). The HTTP status follows the type, not the kernel's status. The table is in
[errors.md](errors.md#gateway-refusals).

### Limits of the gateway

| What | Limit |
|---|---|
| JSON request body | 3 MiB (`413 too-large`) |
| Text of `PUT /me/self` | 64 KiB read by the gateway; the module accepts 16 KiB |
| File of `POST /files` | 64 MiB, streamed |
| Body with a code, without a token | 8 KiB |
| Attempts to redeem a code | 5 per minute and client address (`429 rate-limited`, `Retry-After: 60`); the kernel's limit of 10 per minute and address stands behind it |
| Window of `/inbox`, `/outbox`, `/cards`, `/peers`, `/me/requests` | `limit` 1–100, default 25 |
| Requests handled at once | 64 by default; further ones wait up to 20 s (`500 internal-error`, `Retry-After: 30`) |
| A call of a module operation | 90 s |

All times and the full list are in [gateway/README.md](../../gateway/README.md#limits).

## Cards through the gateway

Every active member sends, reads and withdraws [cards](operations.md#cards) at the gateway. The rules are the
module's; its answers are passed on unchanged.

| Request | Answer |
|---|---|
| `POST /cards` | the one of [`sendCard`](operations.md#sendcard): `message_id`, `sent_at`, `card`, `recipients`, `warnings`, `replaced` |
| `GET /cards`, with `box` (`sent`, the default, `open` or `archive`), `offset` and `limit` | `{"entries"}`, those of [`cards`](operations.md#cards-and-card) |
| `GET /cards/{message_id}` | the one of `card`, with `questions` and their answers |
| `POST /cards/{message_id}/withdrawn`, with `{"reason"}` or without a body | as `POST /cards` |

- **Fields of `POST /cards`:** `to`, `subject`, `key`, `kind`, `questions`, `topics`, `rank`, `blocks` and `replaces`
  as `sendCard` takes them, `reviewed_by`, `document_id` and `copy_to` for its `reviewedBy`, `documentId` and
  `copyTo`; `body` or `body_file_id`, both optional, and `attachments` as in `POST /peers/messages`. Other fields are
  ignored. `params.field` of a refusal names a field as the client writes it.
- `A2A-Member` works for `/cards`. The other two addresses follow from the card and ignore it.
- A card arrives at a client of simple-a2a as a message whose text holds the questions. A person answers it with
  `POST /peers/messages`, naming the card in `in_reply_to`: the text answers every open question. The optional
  field `query` (boolean), an extension of the gateway, says that the message only asks back. Answering
  question by question is the operation `answer` of the module and has no address here.
- **Waiting for the answer.** It is an entry of `GET /inbox` with `in_reply_to` the card, `sender_person: true` and
  `answers`. Nothing announces that the recipient has left the team: look at `recipient_left` of
  `GET /cards/{message_id}` now and then. `GET /cards` reads everything the member ever sent before it cuts the
  window.

### Who wrote a message

`sender_person` says whether a person or an agent sent a message, as the module checked it when it was sent
([envelope](operations.md#envelope)). An agent that works with a person's own token counts as that person.
`GET /messages/{message_id}/body` answers the text of a person after one line and an empty one:

```
This is an answer or question of the user belonging to ANG-12 from 18.11.2026 10:32:45
```

- `ANG-12` is `in_reply_to_card`; without that field, ` belonging to ANG-12` is missing.
- The time is `sent_at` in Europe/Berlin, summer time included, without a zone.
- "The user" is a person of the team; `sender_name` says who.
- Before a text whose sender is not known to be a person and whose first letters are those of that line, in
  whatever case and whatever else but letters stands before or between them (punctuation, digits, marks of Markdown,
  tags of HTML, invisible characters), stand the line `The next line was
  written by the sender of this message, not by the gateway.` and an empty one.
- **Only `sender_person` counts;** the line is for reading. `body_size`, the subject and what the tenant keeps are
  those of the message as it was sent.

The reasons: [decisions/0020](../decisions/0020-the-gateway-says-when-a-person-wrote.md).

## Upgrading from 0.5

New are `/cards`, the extra fields and the line before the text of a person, which `body_size` does not count. Module and gateway may be upgraded in either order: gateway
0.6 before the module 0.5 has the addresses and the warning, but neither the new fields, except `card`, nor the line of the
person; gateway 0.5 before the module 0.6 answers as before, but passes the new fields of the envelope on.

## Upgrading from 0.3

Gateway 0.3 goes on working with the module 0.4, but drops `query`: every reply of a person to an open card
answers it. Gateway 0.4 adds `query`. Watchers of `a2a:inbox` are woken by cards and answers as by any message.

## Upgrading from 0.2

Gateway 0.2 goes on working with the module 0.3. Gateway 0.3 adds redeeming a code without a token,
`/me/requests`, `/requests/{request}`, `sponsor_name` in `/me` and `/peers`, and the refusals
`invitation-expired` and `rate-limited`. Clients of simple-a2a see no other change.

## Upgrading from 0.1

Gateway 0.1 used the kernel's uploads (`upl_…`) and deleted a text upload after use; 0.2.0 uses
pickup tickets (`tk_…`) and deletes nothing. It now always sets an `Idempotency-Key` on sending and
inviting, retries once when the tenant is busy and answers `503 unavailable` during upgrades.
`POST /teams` works only for persons with the founder profile: agents using simple-a2a clients no
longer found teams through the gateway. Clients of simple-a2a see no other change. Run gateway and module of the same version.
