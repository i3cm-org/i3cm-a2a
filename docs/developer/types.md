# Types

The module declares thirteen types in `i3cm/types/a2a.ts`, namespace `a2a:`. Teams and members lie
in their team's room below `a2a`; each member is also placed in its mailbox room. Messages are
created in the sender's mailbox and placed in each recipient's mailbox; deliveries lie in their
recipient's mailbox. An agent that a person brought in lies with its account and its requests in a
room of its own below `a2a/agents` ([architecture.md](../architecture.md#rooms)). Only the module's carrier
writes them ([hooks.md](hooks.md)); clients read them through the module's data sources
([operations.md](operations.md#data-sources-read-only)) or, with the rights the module assigns
at team and mailbox rooms, through the kernel's object API.

Every type is marked `@notClonable`: a copy would be a message nobody sent or a second member of an account. The
kernel refuses `clone` with `409 object.no_clone`.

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

One name in one team, bound to one account of the kernel until that account is released.

| Attribute | Type | Notes |
|---|---|---|
| `name` | `string` | indexed |
| `key` | `string` | unique in the tenant: `<team key>/<name key>`; `@identifying`, so it stays taken when the member is deleted |
| `state` | `Enum<"invited" \| "active" \| "left">` | indexed; see [operations.md](operations.md#member-states) |
| `slot` | `string` | unique in the tenant: `agent:<account>` for the active member of an agent account, so that a second one is refused even when two calls race; otherwise derived from the member |
| `mission` | `string`, optional | set by whoever invited the member, never changed |
| `selfImage` | `string`, optional | kept by the member itself (`setSelfImage`) |
| `team` | `Ref<Team, "members">` | |
| `teamName` | `string` | the team's name, kept with the member because a member that is invited or has left does not read the team |
| `account` | `Ref<Account, "a2aMembers">`, optional | `base:AgentAccount` or `base:PersonAccount`; never rebound. Missing only once the member has `left` and its account was released ([operations.md](operations.md#releaseaccount)), or deleted before 0.6.1. While it is there, the kernel does not delete the account (`409 object.referenced`); earlier versions of the member still name it |

Opposite ends: `sent` (from `Message.sender`), `deliveries` (from `Delivery.recipient`), `agent` (from
`Agent.member`), `cardCopies` (from `Card.copyTo`).

## `a2a:Message`

A message: envelope as attributes and references, body as the text `a2a:body`
(`text/markdown`). It exists once, placed in the sender's and every recipient's mailbox; each
recipient has a delivery pointing at it. The type is `@autoFreeze`: a message and its body are
frozen at the end of the order that creates it, and the kernel refuses every later change
(`409 object.frozen`). The module's hook refuses its deletion (`422 a2a.read_only`).

| Attribute | Type | Notes |
|---|---|---|
| `subject` | `string` | indexed; 1–256 characters, one line |
| `sentAt` | `DateTime` | |
| `senderName` | `string` | the sender's name in its team when the message was sent |
| `senderKind` | `Enum<"person" \| "agent">`, optional | what kind of account sent the message, as the module checked it when sending: a person's own account (`base:PersonAccount`), or any other. Missing on messages from before 0.6 |
| `recipientNames` | `string[]` | names as resolved when sending |
| `bodySize` | `Int` | bytes of the body |
| `totalSize` | `Int` | bytes of the body plus the file attachments; references count 0 |
| `team` | `Ref<Team, "messages">` | |
| `sender` | `Ref<Member, "sent">` | |
| `senderAccount` | `Ref<Account, "a2aSent">`, optional | only on messages of version 0.1, removed by the upgrade; no longer written |
| `inReplyTo` | `Ref<Message, "replies", "0..n">`, optional | the message this one answers |
| `replaces` | `Ref<Message, "replacedBy", "0..1">`, optional | a card only: the earlier card this one replaces or withdraws; a card is replaced at most once |

Opposite ends: `deliveries`, `attachments`, `questions`, `answers`, `replies`, `referencedBy`, `replacedBy`.

Read the body with `GET /v1/objects/{message_id}/texts/a2a:body`.

## `a2a:Delivery`

One entry in a recipient's inbox, in the recipient's mailbox. Only the recipient reads it. Deliveries
are not frozen: `markHandled` changes their state. The delivery of a card carries the type
`tasks:Task` (status `open`, role `a2a:mailbox`, the recipient among the `assignees`, the subject of the
card) exactly while a question is open, the card is not replaced and the recipient has not left.
Beside a task, here and at a request, hangs the mark `tasks:Open`, which the module `tasks` keeps.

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

## `a2a:Card`

Makes a message a **card**: structured questions, or a piece of information, for one person
(`@requires(Message)`). It is created with its message and frozen with it; nothing becomes a card later.

| Attribute | Type | Notes |
|---|---|---|
| `key` | `string` | indexed; the sender's own reference, such as `ANG-12`; not unique |
| `kind` | `Enum<"question" \| "info">` | indexed |
| `topics` | `string[]` | up to 10, to sort by |
| `rank` | `Int` | indexed; weight, 0 to 100 |
| `blocks` | `string`, optional | what stands still while the card is unanswered |
| `reviewedBy` | `string`, optional | who checked the card, in the sender's words; nobody verifies it |
| `documentId` | `string`, optional | id of the document the card is about, as text: it holds nothing, and the reader opens it with rights of their own |
| `copyTo` | `Ref<Member, "cardCopies">[]` | members who get the answers as well |

There is no state field. Whether the questions are answered says their end `answers`, whether the card was
replaced or withdrawn the end `replacedBy` of the message; the data sources compute the state
([operations.md](operations.md#state-of-a-card)).

## `a2a:CardQuestion`

One question of a card, a part of its message (`@partOf @inheritsRights`), frozen with it.

| Attribute | Type | Notes |
|---|---|---|
| `key` | `string` | `1`, `2`, … or the sender's own; unique within the card |
| `position` | `Int` | position in the card, from 0 |
| `question`, `background`, `example` | `string` | |
| `options` | `string[]` | 2 to 8 |
| `recommendation` | `string` | one of the options, word for word |
| `message` | `Ref<Message, "questions">` | |

Opposite end: `answers` (from `Answer.question`).

## `a2a:Answer`

The answer to one question, a part of the answering message (`@partOf @inheritsRights`), frozen with it. A
question may get several answers over time; the latest counts.

| Attribute | Type | Notes |
|---|---|---|
| `choice` | `string`, optional | one of the question's options, word for word |
| `text` | `string`, optional | the person's own words; at least one of the two is there |
| `message` | `Ref<Message, "answers">` | |
| `question` | `Ref<CardQuestion, "answers">` | |

## `a2a:Founding`

A type without attributes of which no object ever exists. The founder profile grants `create` on
it in the room `a2a`; `createTeam` asks the kernel whether the caller may create one, and a
before-hook refuses every real creation (`422 a2a.read_only`). It lets a tenant administrator
decide who may start teams with the kernel's ordinary profile assignment.

## `a2a:Hosting`

The same for the profile `a2a:agentHost`: `create` on it means "may bring an agent into a team", and no
object of it ever exists.

## `a2a:Agent`

An agent that a person brought into a team: it ties the member to the agent account the module made.
It has no attributes and no state. Whether it is removed says its member (`left`); whether its account
is switched off and who sponsors it says the kernel.

| Attribute | Type | Notes |
|---|---|---|
| `member` | `Ref<Member, "agent", "0..1">` | |
| `account` | `Ref<AgentAccount, "a2aAgent", "0..1">`, optional | made by the kernel for the module, with its sponsor. Missing once the agent was removed and its account released, or deleted before 0.6.1, together with that of the member; until then the kernel does not delete the account |

Opposite end: `requests` (from `RightsRequest.agent`).

## `a2a:RightsRequest`

A request of an agent for a profile at a room. It has no state field: while it is open it carries the
type `tasks:Task` (status `open`, role `a2a:sponsor`, the sponsor among the `assignees`), once decided it
carries `a2a:Decision`, never both and never neither.

| Attribute | Type | Notes |
|---|---|---|
| `profile` | `string` | `<module>:<name>` |
| `roomId` | `string` | id of the room as text: the agent need not be able to read the room |
| `note` | `string`, optional | the agent's words, at most 2,000 characters, without control or invisible formatting characters |
| `agent` | `Ref<Agent, "requests">` | |

## `a2a:Decision`

The decision on a request, attached to it once and never changed (`@requires(RightsRequest)`).

| Attribute | Type | Notes |
|---|---|---|
| `result` | `Enum<"approved" \| "denied" \| "withdrawn">` | indexed; the filter `a2a:decisions` holds the approved and denied ones |
| `decidedAt` | `DateTime` | |
| `reason` | `string`, optional | the sponsor's words, or `sponsor_cannot_grant` |
| `assignmentId` | `string`, optional | the assignment an approval gave, as text, because the assignment may end; whether the right still exists says the assignment alone |

## Display texts

`i3cm/i18n/en.ftl` and `de.ftl` name the types, their objects (`Team { $name }`,
`Delivery ({ $state })`, …) and the enum values.

## Filters

| Filter | Holds | For |
|---|---|---|
| `a2a:inbox` | deliveries not yet handled | everybody who waits for mail |
| `a2a:decisions` | requests that were approved or denied | the agent that waits for a decision |
| `a2a:released` | agents without an account | the module: `agents` finds the released agents of their last sponsor with it |
| `a2a:unbound` | members without an account that have not left | administrators: it should be empty ([hooks.md](hooks.md#what-the-hooks-do-not-stop)) |

A filter shows everybody only what they may read anyway. The first two have [event streams](interfaces.md#event-stream-a2ainbox);
the last two ask for a missing reference, which the kernel offers no events for, and serve lists only
(`GET /v1/types/a2a:Agent/objects?where=@a2a:released`).

## Upgrading from 0.5

`Message.senderKind` is new and optional. Sent messages are frozen and stay without it.

## Upgrading from 0.4

`Member.account` and `Agent.account` are optional now. No object changes: until an account is released,
every member and agent has one. Clients that read these ends must expect them empty.

## Upgrading from 0.3

`a2a:Card`, `a2a:CardQuestion`, `a2a:Answer` and `Message.replaces` are new. The objects of 0.3 are
unchanged.

## Upgrading from 0.2

`a2a:Hosting`, `a2a:Agent`, `a2a:RightsRequest` and `a2a:Decision` are new. The types of 0.2 and their
objects are unchanged.

## Upgrading from 0.1

In version 0.1 all objects lay in the room `a2a`, reading followed conditions over
`Message.senderAccount` and `Delivery.account`, and messages were protected by hooks instead of
being frozen. The upgrade hook moves the objects into team and mailbox rooms, sets `teamName`,
unlinks the two account references and freezes the messages
([operations.md](operations.md#migrate-upgrade-hook)). `a2a:Founding` and `teamName` are new.
