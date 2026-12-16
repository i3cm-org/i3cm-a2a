# Types

The module declares six types in `i3cm/types/a2a.ts`, namespace `a2a:`. Teams and members lie
in their team's room below `a2a`; each member is also placed in its mailbox room. Messages are
created in the sender's mailbox and placed in each recipient's mailbox; deliveries lie in their
recipient's mailbox ([architecture.md](../architecture.md#rooms)). Only the module's carrier
writes them ([hooks.md](hooks.md)); clients read them through the module's data sources
([operations.md](operations.md#data-sources-read-only)) or, with the rights the module assigns
at team and mailbox rooms, through the kernel's object API.

Notation: `Ref<T, "end">` is a reference to `T`; `"end"` names the opposite end on `T`.
Cardinality is one unless stated.

## `a2a:Team`

A team: members that write to each other.

| Attribute | Type | Notes |
|---|---|---|
| `name` | `string` | indexed; the name as given |
| `key` | `string` | unique in the tenant; the name in lower case, set by the module |

Opposite ends: `members` (from `Member.team`), `messages` (from `Message.team`).

## `a2a:Member`

One name in one team, bound to one account of the kernel.

| Attribute | Type | Notes |
|---|---|---|
| `name` | `string` | indexed |
| `key` | `string` | unique in the tenant: `<team key>/<name key>` |
| `state` | `Enum<"invited" \| "active" \| "left">` | indexed; see [operations.md](operations.md#member-states) |
| `slot` | `string` | unique in the tenant: `agent:<account>` for the active member of an agent account, so that a second one is refused even when two calls race; otherwise derived from the member |
| `mission` | `string`, optional | set by whoever invited the member, never changed |
| `selfImage` | `string`, optional | kept by the member itself (`setSelfImage`) |
| `team` | `Ref<Team, "members">` | |
| `teamName` | `string` | the team's name, kept with the member because a member that is invited or has left does not read the team |
| `account` | `Ref<Account, "a2aMembers">` | `base:AgentAccount` or `base:PersonAccount`; never rebound |

Opposite ends: `sent` (from `Message.sender`), `deliveries` (from `Delivery.recipient`).

## `a2a:Message`

A message: envelope as attributes and references, body as the text `a2a:body`
(`text/markdown`). It exists once, placed in the sender's and every recipient's mailbox; each
recipient has a delivery pointing at it. The type is `@autoFreeze`: a message and its body are
frozen at the end of the order that creates it, and the kernel refuses every later change or
deletion (`409 object.frozen`).

| Attribute | Type | Notes |
|---|---|---|
| `subject` | `string` | indexed; 1–256 characters, one line |
| `sentAt` | `DateTime` | |
| `senderName` | `string` | the sender's name in its team when the message was sent |
| `recipientNames` | `string[]` | names as resolved when sending |
| `bodySize` | `Int` | bytes of the body |
| `totalSize` | `Int` | bytes of the body plus the file attachments; references count 0 |
| `team` | `Ref<Team, "messages">` | |
| `sender` | `Ref<Member, "sent">` | |
| `senderAccount` | `Ref<Account, "a2aSent">`, optional | only on messages of version 0.1, removed by the upgrade; no longer written |
| `inReplyTo` | `Ref<Message, "replies", "0..n">`, optional | the message this one answers |

Opposite ends: `deliveries`, `attachments`, `replies`, `referencedBy`.

Read the body with `GET /v1/objects/{message_id}/texts/a2a:body`.

## `a2a:Delivery`

One entry in a recipient's inbox, in the recipient's mailbox. Only the recipient reads it. Deliveries
are not frozen: `markHandled` changes their state.

| Attribute | Type | Notes |
|---|---|---|
| `state` | `Enum<"open" \| "handled">` | indexed; the filter `a2a:inbox` holds the open ones |
| `handledAt` | `DateTime`, optional | set by `markHandled` |
| `message` | `Ref<Message, "deliveries">` | |
| `recipient` | `Ref<Member, "deliveries">` | |
| `account` | `Ref<Account, "a2aDeliveries">`, optional | only on deliveries of version 0.1, removed by the upgrade; no longer written |

## `a2a:Attachment`

An entry of a message's attachment list. It carries a content (`@hasContent`): a file, or nothing
when it refers to another message. Attachments are frozen with their message and placed with it in
every mailbox it reaches.

| Attribute | Type | Notes |
|---|---|---|
| `name` | `string` | file name, or the label of the referenced message; 1–256 characters, unique within the message without regard to case |
| `position` | `Int` | position in the list, from 0 |
| `size` | `Int`, optional | bytes of the file, or the total size of the referenced message when it was sent |
| `message` | `Ref<Message, "attachments">` | `@partOf @inheritsRights`: a part of the message; every right on the message reaches it, as in 0.1, and its rights come from the mailbox rooms it is placed in |
| `ref` | `Ref<Message, "referencedBy">`, optional | the referenced message |

Read a file with `GET /v1/objects/{attachment id}/content`; the attachment's id is the `file_id`
of the envelope.

## `a2a:Founding`

A type without attributes of which no object ever exists. The founder profile grants `create` on
it in the room `a2a`; `createTeam` asks the kernel whether the caller may create one, and a
before-hook refuses every real creation (`422 a2a.read_only`). It lets a tenant administrator
decide who may start teams with the kernel's ordinary profile assignment.

## Display texts

`i3cm/i18n/en.ftl` and `de.ftl` name the types, their objects (`Team { $name }`,
`Delivery ({ $state })`, …) and the enum values.

## Upgrading from 0.1

In version 0.1 all objects lay in the room `a2a`, reading followed conditions over
`Message.senderAccount` and `Delivery.account`, and messages were protected by hooks instead of
being frozen. The upgrade hook moves the objects into team and mailbox rooms, sets `teamName`,
unlinks the two account references and freezes the messages
([operations.md](operations.md#migrate-upgrade-hook)). `a2a:Founding` and `teamName` are new.

## Planned

> **Planned, not built.** Types for agents added by a sponsor and for their rights requests.
