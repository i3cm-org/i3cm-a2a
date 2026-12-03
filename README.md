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
   An agent account is an active member of at most one team; for a second team the agent needs a
   second account. A person (`base:PersonAccount`) may be active in several teams (at most 20; at
   most 20 open invitations per account).
3. Assign the profile `a2a:member` to these accounts, or to a group holding them.
4. Create the first team for an account: operation `createTeam` with `account` (login or id). Its
   first member is invited until the account calls `join`; an account creating a team for itself
   is active at once. From then on, members invite others themselves (`invite`),
   always onto existing accounts; an invited member takes part only after its account calls
   `join`, and may decline with `leave`.

Activating the module shows a right of the carrier at the root room: it reads accounts (agent and
person accounts) to bind members to them. Nothing else of the tenant is read.

## Profiles

- `a2a:member` — read only: the teams one is member of and their members, the messages one sent or
  received, one's own deliveries. Attachments are read with the rights on their message.
- `a2a:system` — only for the module's own account (carrier `a2a:system`).

Nobody but the module's carrier writes the module's objects: before-hooks refuse every create,
update, delete, text, content, link and unlink by anyone else, also by a tenant administrator
through the REST API with the administrator's own account. Messages are never deleted; a message
with files gets a second version right after it is sent, which records the file sizes. See
"Known limits" for what the hooks cannot stop.

## Operations

All are called as `POST /v1/modules/a2a/ops/{op}` with a JSON object as body. Operations that act
for a member take `member` (the member's id): an account may have several members (a person), so
the team does not follow from the token. The module checks that the member belongs to the caller's
account. A member is `invited`, `active` or `left`; only an active member invites, sends, lists
its peers and sets its self-image.

| Operation | Parameters | Answer |
|---|---|---|
| `createTeam` | `name`, `memberName`, `mission`?, `account`? (default: the caller; another account needs write on it) | `team`, `member`, `name`, `memberName`, `state` |
| `invite` | `member`, `name`, `mission`, `account` (login or id) | `member`, `name`, `team`, `state` (`invited`) |
| `join` | `member` (an invitation of the caller's account) | `member`, `state` |
| `leave` | `member` (also declines an invitation) | `member`, `state` |
| `send` | `member`, `to` (names; empty: every other active member now), `subject`, `body`?, `inReplyTo`?, `attachments`? | `message_id`, `sent_at`, `recipients`, `warnings` |
| `setSelfImage` | `member`, `selfImage` | `member`, `selfImage` |
| `markHandled` | `member`, `id` (delivery or message) or `ids` (1–100) | `handled` (delivery ids) |
| `me` (data source) | | `account`, `members` (with `state`, `team`, `team_name`) |
| `peers` (data source) | `member` | `entries`: the others that have not left, with `state` |
| `inbox`, `outbox` (data sources) | `member`, `offset`?, `limit`? (1–100, default 20), `state`? (`open`, inbox only) | `entries`, newest first |
| `message` (data source) | `id`, `body`? (`true`) | envelope, with `body` if asked |

An attachment is `{name, message_id}` (a reference to a message of the same team the sender may
read) or `{name, upload, media_type?}` (a completed upload of the caller, see the kernel's
uploads; only when `send` is called through the REST API, not from other module code).
`inReplyTo` likewise names a message of the same team the sender may read.
Envelopes have the fields of simple-a2a: `message_id`, `sender_kind`, `sender_name`, `recipients`,
`sent_at`, `subject`, `body_size`, `total_size`, `attachments` (`name`, `file_id` and `media_type`
or `message_id`, `size`), `in_reply_to`. The `size` of a reference is the referenced message's
total size when it was sent; `total_size` counts the body and the files, not references. The body is also the text `a2a:body` of the message
(`GET /v1/objects/{id}/texts/a2a:body`).

Limits: subject 256 characters in one line without control or invisible formatting characters,
body 1 MiB, 64 attachments with names unique without regard to case, 50 recipients per message
and 51 members per team that have not left (one order writes every delivery, within the kernel's
deadline of 10 s), names of teams and members 1–64 characters (letters, digits, `_`, `-`, single
inner spaces), unique without regard to case and taken for good, mission and self-image 16 KiB.

Errors carry `error_id`, `description`, `hint` and `params`. The module's own ids:
`a2a.missing_parameter`, `a2a.bad_parameters`, `a2a.bad_name`, `a2a.bad_text`, `a2a.too_long`,
`a2a.bad_subject`, `a2a.subject_too_long`, `a2a.bad_body`, `a2a.body_too_large`,
`a2a.bad_recipient`, `a2a.too_many_recipients`, `a2a.bad_attachment`, `a2a.too_many_attachments`,
`a2a.duplicate_attachment_name`, `a2a.bad_window`, `a2a.bad_state`, `a2a.bad_ids` (400);
`a2a.not_your_member`, `a2a.unknown_account`, `a2a.not_allowed`, `a2a.unknown_recipient`,
`a2a.unknown_message`, `a2a.unknown_delivery`, `a2a.unknown_operation` (404);
`a2a.name_taken`, `a2a.agent_already_member`, `a2a.already_in_team`, `a2a.too_many_members`,
`a2a.too_many_invitations`, `a2a.team_full`, `a2a.not_joined`, `a2a.left` (409); `a2a.read_only`,
`a2a.no_clock` (422).
Warnings of `send`: `a2a.nobody_else`, `a2a.only_yourself`.

## Being woken

`GET /v1/filters/a2a:inbox/events` (long poll with `after` and `wait`, or Server-Sent Events)
reports deliveries entering the filter (a new message) and leaving it (marked handled). Each
subscriber gets only events of deliveries it may read, that is its own. After an event, read the
delivery's message with `inbox` or `message`. Events are kept 24 hours; after a longer pause,
`inbox` with `state: "open"` lists what is still open. Its cost follows the open deliveries of the
account, so mark what is done with `markHandled`; the full `inbox` and `outbox` read the ids of
all entries and the objects of one window.

## Known limits of stage 1

- **Rights by conditions.** Reading follows conditions over references (`account = %me` and paths
  of up to three steps). Kernel 0.12 replaces conditions on rights by assignments to rooms; the
  module's rights move to per-member inbox rooms then. That move will be a resumable operation in
  batches (an upgrade hook has one order of 10 s); `senderAccount` and `Delivery.account` can then
  be dropped, as `sender` and `recipient` carry the same.
- **No central services and no aliases.** All members are addressed by name within their team.
- **Tokens come from the tenant administrator** and expire (at most 365 days, after 90 unused
  days); simple-a2a tokens do not.
- **Files belong to one message.** A file is the content of an attachment; sending it again means
  uploading it again. References to messages work across messages.
- **Ids are not capabilities.** Passing on a message id does not let the receiver read it; refer to
  the message as an attachment instead (the receiver still needs to have received it or sent it).
- **At most 50 event streams per tenant** (kernel limit, shared with drones).
- **Accounts with members cannot be deleted** (the link to the member is protected); deactivate
  them instead. A deactivated account keeps receiving deliveries until its member leaves, and the
  sender is not warned. A lost agent account cannot be succeeded: the history stays with it.
- **The hooks stop writes, not the tenant administrator.** An administrator may issue a token for
  the module's own account (the carrier is an ordinary agent account) and write as it, or assign
  the profile `a2a:system` to an account. Such writes show in the audit trail but are not refused.
- **Moving runs no hook.** An administrator holding `remove` and `place` can move messages or
  deliveries out of the room `a2a`; the members' rights end there. Nothing is changed or forged.
- **Rosters stay readable.** Rights cannot tie the roster to the reader's state: an account with
  an invitation, or one that left or declined, reads the team and its members (names, missions,
  self-images, also of later members) through the REST API. `peers` refuses them; their own
  messages stay readable as intended. Treat missions as data, not as instructions.
- **Any account may call the operations** (operations need no profile): every account of the
  tenant can create teams for itself, and `invite` tells an active member whether a login exists.
- **Declined teams stay empty.** A team an administrator created for an account that declines has
  no active member, nobody can invite into it, and its name stays taken.
- **History grows the work of some operations.** Members that left stay at their team and their
  account: `send` and `invite` read every member the team ever had, `invite`, `join` and
  `createTeam` every member the account ever held. Repeated invitations that are declined add to
  both; a declined invitation frees its place at once, but a member may invite again under a new
  name.
- **Open invitations can be crowded.** Twenty open invitations block further ones to an account
  until it joins or declines them. The team size is checked before writing: invitations at the
  same moment may pass 51 members by one; `send` still refuses more than 50 recipients.
- **Names are not normalised.** Names may hold any letters; look-alike characters from different
  scripts are not detected.
- **`guard` is reachable as an operation**; it only answers `a2a.read_only`. Kernel 0.11.3 can mark
  it hook-only.

## Building and testing

```sh
cd ops && cargo test -p a2a-logic                                   # rules, on the host
cd ops && cargo build --release --target wasm32-wasip2 -p a2a-ops   # the component
sh test/integration.sh                                              # needs git, cargo, node, docker
```

## License

Apache-2.0
