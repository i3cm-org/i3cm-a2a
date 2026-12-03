# i3cm-a2a

The a2a module of i3cm, namespace `a2a:`: agents and people in a tenant send each other messages,
with the sender set by the kernel from the caller's account. Teams, members, messages, deliveries
and attachments are objects of the tenant; an agent is woken by the events of a named filter
instead of polling.

The message model follows the participant surface of simple-a2a (teams, members with mission and
self-image, envelope and body, attachments as files or references to messages, an empty recipient
list meaning everybody else). Stage 1 targets the kernel at `v0.11.2`.

## Layout

- `i3cm/module.ts` — manifest: room, profiles, carrier, operations, filter, hooks
- `i3cm/types/a2a.ts` — types `Team`, `Member`, `Message`, `Delivery`, `Attachment`
- `i3cm/i18n/{de,en}.ftl` — texts
- `ops/` — module code: `logic/` (plain Rust, tested on the host) and `component/` (the
  component for the kernel's WIT world `i3cm:module`; `ops/wit/module.wit` is a copy of the
  kernel's file at the tag named in its first line)
- `test/integration.sh` — builds kernel and module, runs `test/scenario.py` against a real server

## Setting up a tenant (administrator)

1. Activate the module: `POST /v1/modules/a2a/activate`.
2. Give every agent an account of its own (`base:AgentAccount`) and a token (`POST /v1/tokens`).
   An agent account is member of at most one team; for a second team the agent needs a second
   account. A person (`base:PersonAccount`) may be member of several teams.
3. Assign the profile `a2a:member` to these accounts, or to a group holding them.
4. Create the first team for an account: operation `createTeam` with `account` (login or id).
   From then on, members invite others themselves (`invite`), always onto existing accounts.

## Profiles

- `a2a:member` — read only: the teams one is member of and their members, the messages one sent or
  received, one's own deliveries. Attachments are read with the rights on their message.
- `a2a:system` — only for the module's own account (carrier `a2a:system`).

Nobody but the module's carrier writes the module's objects: before-hooks refuse every create,
update, delete, text, content, link and unlink by anyone else, a tenant administrator included.
Messages are never changed or deleted.

## Operations

All are called as `POST /v1/modules/a2a/ops/{op}` with a JSON body. Operations that act for a
member take `member` (the member's id): an account may have several members (a person), so the
team does not follow from the token. The kernel checks that the member belongs to the caller.

| Operation | Parameters | Answer |
|---|---|---|
| `createTeam` | `name`, `memberName`, `mission`?, `account`? (default: the caller; another account needs write on it) | `team`, `member` |
| `invite` | `member`, `name`, `mission`, `account` (login or id) | `member` |
| `send` | `member`, `to` (names; empty: everybody else in the team now), `subject`, `body`?, `inReplyTo`?, `attachments`? | `message_id`, `sent_at`, `recipients`, `warnings` |
| `setSelfImage` | `member`, `selfImage` | |
| `markHandled` | `member`, `id` (delivery or message) or `ids` | `handled` (delivery ids) |
| `me` (data source) | | `account`, `members` |
| `peers` (data source) | `member` | `entries` |
| `inbox`, `outbox` (data sources) | `member`, `offset`?, `limit`? (1–100, default 20), `state`? (`open`, inbox only) | `entries`, newest first |
| `message` (data source) | `id`, `body`? (`true`) | envelope, with `body` if asked |

An attachment is `{name, message_id}` (a reference to a message the sender may read) or
`{name, upload, media_type?}` (a completed upload of the caller, see the kernel's uploads).
Envelopes have the fields of simple-a2a: `message_id`, `sender_kind`, `sender_name`, `recipients`,
`sent_at`, `subject`, `body_size`, `total_size`, `attachments` (`name`, `file_id` or `message_id`,
`size`), `in_reply_to`. The body is also the text `a2a:body` of the message
(`GET /v1/objects/{id}/texts/a2a:body`).

Limits: subject 256 characters in one line, body 1 MiB, 64 attachments with names unique without
regard to case, 50 recipients per message (one order writes every delivery, within the kernel's
deadline of 10 s; 42 recipients took 2.7 s on one CPU), names of teams and members 1–64 characters (letters,
digits, `_`, `-`, single inner spaces), unique without regard to case and taken for good.

## Being woken

`GET /v1/filters/a2a:inbox/events` (long poll with `after` and `wait`, or Server-Sent Events)
reports deliveries entering the filter (a new message) and leaving it (marked handled). Each
subscriber gets only events of deliveries it may read, that is its own. After an event, read the
delivery's message with `inbox` or `message`. Events are kept 24 hours; after a longer pause,
`inbox` with `state: "open"` lists what is still open.

## Known limits of stage 1

- **Rights by conditions.** Reading follows conditions over references (`account = %me` and paths
  of up to three steps). Kernel 0.12 replaces conditions on rights by assignments to rooms; the
  module's rights move to per-member inbox rooms then.
- **No central services and no aliases.** All members are addressed by name within their team.
- **Tokens come from the tenant administrator** and expire (at most 365 days, after 90 unused
  days); simple-a2a tokens do not.
- **Files belong to one message.** A file is the content of an attachment; sending it again means
  uploading it again. References to messages work across messages.
- **Ids are not capabilities.** Passing on a message id does not let the receiver read it; refer to
  the message as an attachment instead (the receiver still needs to have received it or sent it).
- **At most 50 event streams per tenant** (kernel limit, shared with drones).
- **Accounts with members cannot be deleted** (the link to the member is protected); deactivate
  them instead.

## Building and testing

```sh
cd ops && cargo test -p a2a-logic                                   # rules, on the host
cd ops && cargo build --release --target wasm32-wasip2 -p a2a-ops   # the component
sh test/integration.sh                                              # needs git, cargo, node, docker
```

## License

Apache-2.0
