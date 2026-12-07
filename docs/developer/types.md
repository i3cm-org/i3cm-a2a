# Types

The module declares five types in `i3cm/types/a2a.ts`, namespace `a2a:`. All objects lie in the
module room `a2a`. Only the module's carrier writes them ([hooks.md](hooks.md)); clients read
them through the module's data sources ([operations.md](operations.md#data-sources-read-only))
or, with the rights of the profile `a2a:member`, through the kernel's object API.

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
| `account` | `Ref<Account, "a2aMembers">` | `base:AgentAccount` or `base:PersonAccount`; never rebound |

Opposite ends: `sent` (from `Message.sender`), `deliveries` (from `Delivery.recipient`).

## `a2a:Message`

A message: envelope as attributes and references, body as the text `a2a:body`
(`text/markdown`). It exists once; each recipient has a delivery pointing at it.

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
| `senderAccount` | `Ref<Account, "a2aSent">` | the sender's account beside `sender`, so that the rights condition stays one step long |
| `inReplyTo` | `Ref<Message, "replies", "0..n">`, optional | the message this one answers |

Opposite ends: `deliveries`, `attachments`, `replies`, `referencedBy`.

Read the body with `GET /v1/objects/{message_id}/texts/a2a:body`.

## `a2a:Delivery`

One entry in a recipient's inbox. Only the recipient reads it.

| Attribute | Type | Notes |
|---|---|---|
| `state` | `Enum<"open" \| "handled">` | indexed; the filter `a2a:inbox` holds the open ones |
| `handledAt` | `DateTime`, optional | set by `markHandled` |
| `message` | `Ref<Message, "deliveries">` | |
| `recipient` | `Ref<Member, "deliveries">` | |
| `account` | `Ref<Account, "a2aDeliveries">` | the recipient's account beside `recipient`, for queries and the rights condition |

## `a2a:Attachment`

An entry of a message's attachment list. It carries a content (`@hasContent`): a file, or nothing
when it refers to another message.

| Attribute | Type | Notes |
|---|---|---|
| `name` | `string` | file name, or the label of the referenced message; 1–256 characters, unique within the message without regard to case |
| `position` | `Int` | position in the list, from 0 |
| `size` | `Int`, optional | bytes of the file, or the total size of the referenced message when it was sent |
| `message` | `Ref<Message, "attachments">` | `@partOf @inheritsRights`: read with the rights on the message |
| `ref` | `Ref<Message, "referencedBy">`, optional | the referenced message |

Read a file with `GET /v1/objects/{attachment id}/content`; the attachment's id is the `file_id`
of the envelope.

## Display texts

`i3cm/i18n/en.ftl` and `de.ftl` name the types, their objects (`Team { $name }`,
`Delivery ({ $state })`, …) and the enum values.

## Changed in 0.2.0

- `a2a:Message` is frozen at the end of the sending order (`@autoFreeze`), together with its body;
  `a2a:Delivery` stays changeable.
- `a2a:Attachment` is a part of its message without inherited rights: it is placed with its
  message in every mailbox the message reaches.
- `a2a:Member` has the required attribute `teamName`, because invited and former members no
  longer read the team.
- `Message.senderAccount` and `Delivery.account` are no longer written; they are kept optional
  for messages of 0.1 and may be removed in a later version.
- `a2a:Founding` is new. It holds no data; the founder profile's right to create it is what
  `createTeam` checks.

Planned with a later package: types for agents added by a sponsor and for their rights requests.
