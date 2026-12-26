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

Operations need no profile: any account of the tenant may call them, except `createTeam`, which
needs the founder profile `a2a:founder`, and `addAgent`, which needs `a2a:agentHost`. The operations
about agents and their requests answer only to the agent, its sponsor and tenant administrators
([below](#agents-of-a-person)). Reading their results through the object API follows the
rights the module assigns at team and mailbox rooms
([architecture.md](../architecture.md#rights-model)).

## Operations that change something

All of them act as the module's carrier `a2a:system` (`impersonates: ["system"]` in
`module.ts`).

| Operation | Parameters | Answer |
|---|---|---|
| `createTeam` | `name`, `memberName`, `mission`?, `account`? (login or id; default: the caller) | `team`, `member`, `name`, `memberName`, `state` |
| `invite` | `member`, `name`, `mission` or `missionUpload`, `account` (login or id) | `member`, `name`, `team`, `state` (`invited`) |
| `join` | `member` (an invitation of the caller's account) | `member`, `state` (`active`) |
| `leave` | `member` (also declines an invitation) | `member`, `state` (`left`) |
| `send` | `member`, `subject`, `to`?, `body`? or `bodyUpload`?, `inReplyTo`?, `query`?, `attachments`? | `message_id`, `sent_at`, `recipients`, `warnings`; `answered` when it answered a card |
| `setSelfImage` | `member`, `selfImage`? (absent: empty) | `member`, `selfImage` |
| `markHandled` | `member`, and `id` or `ids` (1–100) | `handled` (delivery ids) |
| `addAgent` | `member`, `name`, `mission`? | `agent`, `member`, `account`, `code`, `expires` |
| `issueCode` | `agent` | `code`, `expires` |
| `removeAgent` | `agent` | `agent`, `removed` (`true`) |
| `transferSponsor` | `agent`, `sponsor` (account id) | `agent`, `sponsor` |
| `releaseAccount` | `account` (login or id) | `account`, `members`, `agent`, `old_links`, `held_by_frozen` |
| `requestRights` | `profile`, `roomId`, `note`? | `request` |
| `withdraw` | `request` | `request`, `result` (`withdrawn`) |
| `decide` | `request`, `result` (`approved` or `denied`), `reason`?, `refused`? | `request`, `result` |
| `revokeRights` | `request` | `request` |
| `sendCard` | `member`, `to`, `subject`, `body`?, `key`, `kind`, `questions`, `topics`?, `rank`?, `blocks`?, `reviewedBy`?, `documentId`?, `copyTo`?, `replaces`?, `attachments`? | `message_id`, `sent_at`, `card` (`key`, `kind`), `recipients`, `warnings`, `replaced` |
| `withdrawCard` | `card`, `reason`? | as `sendCard` |
| `answer` | `card`, `answers` | `message_id`, `sent_at`, `card`, `answered`, `open`, `state`, `recipients`, `warnings` |

### In a transaction of the caller

The kernel runs an operation in an explicit transaction of the caller with `?transaction=<id>`. What it writes then
counts for everybody else only when the transaction ends, and a rollback leaves nothing of it: a message does not
arrive before.

The kernel does not hold back rooms, assignments of rights, group memberships and tokens. A call that would write one of them is refused
with `400 tx.unsupported`, and the transaction is aborted; among them:

- always `createTeam`, `invite`, `addAgent` and `transferSponsor`, and `decide` when it approves;
- `join` and `removeAgent`, and `leave` of an active member: they write or end its membership in the group of the team;
- `releaseAccount` while the account holds a membership or a right it ends, usually that at its mailbox.

Declining an invitation with `leave` and a release that has nothing of this to end go through.

### `createTeam`

- Needs the founder profile: the caller must be allowed to create an `a2a:Founding` in the room
  `a2a` (`404 a2a.not_allowed` otherwise). A tenant administrator assigns the profile.
- The caller must be a person's account (`base:PersonAccount`): every other caller, an agent or
  drone account or a tenant administrator without a person's account, is refused with
  `404 a2a.not_allowed`, even when it holds the founder profile. A person may create the team for
  an agent account with `account`.
- Creates, in one operation, the team's room below `a2a`, the team's group, the team and its
  first member in the team room, the member's mailbox room, the team reader assignment (to the
  group, at the team room) and the mailbox assignment (to the member's account, at the mailbox
  room). Assignments name their profile by name. If any step fails, nothing is written.
- For the caller's own account the member is `active` at once and its account joins the team's
  group; for another account it is `invited` until that account calls `join`.
- For another account the caller needs the right to write that account, at its type `base:AgentAccount` or
  `base:PersonAccount` (a tenant administrator has it);
  otherwise `404 a2a.not_allowed`, the same for an unknown account and for one that is no agent
  or person account (a drone, the module's carrier).
- An account the kernel may not give rights to (one delegated to an agent of a person) is refused
  with `409 a2a.account_not_invitable`: the kernel refused the mailbox assignment or the group
  membership of that account, each made in an order of its own, with `grant.reserved` or
  `rights.denied` and the reason `delegated`. Any other refusal comes back as the kernel's own
  error.
- The team name is unique in the tenant (`409 a2a.name_taken`).

### `invite`

- Every active member may invite. The new member's name is unique in the team.
- The account must exist and be an agent or person account (`404 a2a.unknown_account`; also when it is deleted at that
  very moment, as for `createTeam` and `addAgent`).
- An account is in a team once: a second invitation while the first member has not left is
  refused with `409 a2a.already_in_team`.
- The mission comes as `mission` or as `missionUpload` ([texts from uploads](#texts-from-uploads)).
- Creates the member in the team room and its mailbox room with the mailbox assignment to the
  invited account: an invited member already reads its own mailbox, but not the team.
- An account the kernel may not give rights to is refused with `409 a2a.account_not_invitable`,
  when the kernel refuses its mailbox assignment with `grant.reserved` or `rights.denied` and the
  reason `delegated`; nothing is written.
- So is the account of an agent that a person brought in with `addAgent`: it belongs to its team.
  `createTeam` refuses it the same way.

### `join` and `leave`

See [member states](#member-states). `join` adds the account to the team's group, so it reads the
team and its members; `leave` of an active member removes it from the group. The mailbox stays
readable after leaving.

- An agent that a person brought in joins only as the member it was added as, and does not leave by
  itself (`404 a2a.not_allowed`): its sponsor or a tenant administrator removes it.
- A person who sponsors an agent in the team stays until that agent is removed or passed on
  (`409 a2a.sponsor_has_agents`, `params.agents`). By leaving, a person stops reading the mail of every
  agent of the team they read along with, removed and released ones included, and the requests of removed agents they
  were the last sponsor of.

### `send`

- `to` is a list of member names of the sender's team, compared without regard to case. Absent or
  empty means every other active member at this moment.
- Only active members can be named (`404 a2a.unknown_recipient`, `params.names`). A name given
  twice counts once; the sender's own name is dropped.
- `body` is Markdown. Instead, `bodyUpload` names a pickup ticket that holds the text.
- `inReplyTo` is a message of the same team that the sender may read (`404 a2a.unknown_message`).
- A reply to a card the sender received answers it, unless `query` is `true`
  ([below](#answering-with-an-ordinary-message)).
- `recipients` lists who received the message, as `{"kind": "peer", "name"}`.
- `warnings` is a list of `{"warning_id", "description", "hint"}`; the message is stored even
  when it reached nobody:

  | Warning | Meaning |
  |---|---|
  | `a2a.nobody_else` | `to` was empty and nobody else in the team is active |
  | `a2a.only_yourself` | `to` named only the sender |

- The message is created in the sender's mailbox and placed, with its attachments, in every
  recipient's mailbox; each delivery is created in its recipient's mailbox. Message, body,
  attachments, placements, deliveries and the recorded file sizes are written together, all or
  nothing, in the one order of the call; at its end the kernel freezes the message and its
  attachments.
- A message may need at most 600 placements (see [limits](#limits)); more is refused with
  `422 a2a.message_too_big` before anything is written.

### `markHandled`

- Each id is a delivery id or the id of a message the member received. `ids` wins over `id`.
- `handled` lists the delivery ids, each once. Repeating the call changes nothing.
- An id that is not a delivery of this member is refused with `404 a2a.unknown_delivery`; then
  nothing is marked.
- The delivery leaves the filter `a2a:inbox`; the event stream reports `leave`.

## Cards

A card is a message to **one person** that either asks questions, each with background, an example,
options and a recommendation, or tells something (`kind` `question` or `info`). It is delivered, wakes and
reads like any message; its text holds the questions, so whoever knows nothing of cards can read and
answer it. While a question is open the card is a task of the person in the module `tasks`. That task is
closed only by answering, replacing or withdrawing the card.

### `sendCard`

- Any active member sends one, usually an agent; `to` is one active member of the team with a person's
  account, not the sender (`422 a2a.card_recipient`).
- `questions` is a list of 1 to 20 entries, none for `info`:

  | Field | Rule |
  |---|---|
  | `question` | 1–500 characters, one line |
  | `background` | 1–4,000 characters |
  | `example` | 1–2,000 characters: a concrete case |
  | `options` | 2–8, each 1–1,000 characters, one line, all different |
  | `recommendation` | one of the options, character for character |
  | `key`? | 1–16 characters, unique in the card; default `1`, `2`, … |

- The other fields:

  | Field | Rule |
  |---|---|
  | `key` | the sender's own reference: 1–64 letters, digits, `.`, `_`, `-`, beginning with a letter or digit |
  | `body` | as in `send`; required for `info` |
  | `rank` | 0–100, default 0: the higher, the further up in the open box |
  | `topics` | up to 10, each 1–64 characters |
  | `blocks` | what waits for the answer, up to 500 characters |
  | `reviewedBy` | who checked the card, up to 100 characters; the sender's claim |
  | `documentId` | id of a document the sender may read; the reader opens it with rights of their own |
  | `copyTo` | up to 10 other active members who get the answers as well; they do not get the card |

  A violation is refused with `422 a2a.bad_card`; nothing is written.
- `replaces` names an earlier card of the same sender: the new one takes its place and goes to the same
  recipient (`to` may be left out). Only while no question of the old card is answered
  (`409 a2a.card_answered`), and once (`409 a2a.card_replaced`). When the recipient has left, only `info` may
  replace, and it reaches nobody (warning `a2a.recipient_left`).
- Questions and answers count like attachments in the [weight](#limits) of a message.

### `withdrawCard`

Takes back a card of the caller of which nothing is answered yet. A piece of information "Withdrawn: …" with
`reason` (up to 2,000 characters) takes its place. It arrives handled, so it wakes nobody. It works like a
replacement with `replaces`, also for a recipient who has left.

### `answer`

- Only a person calls it (`humanOnly`), and only the recipient of the card; for everybody else, the
  sponsor of the asking agent included, the card is unknown (`404 a2a.unknown_card`).
- `answers` is a list of `{"question": <key>, "choice"?, "text"?}`: one of the options word for word, a text
  of up to 4,000 characters, or both.
- The answer is a message to the asker and to `copyTo`, a reply to the card. Those who have left are skipped
  with the warnings `a2a.asker_left` and `a2a.copy_reader_left`; the answer is kept all the same.
- Questions may be answered one after the other. With the last one the task ends and the card is handled.
- A question may be answered again, also when all are answered. The latest answer counts, as it is: one with
  a text alone also replaces an earlier choice.

### Answering with an ordinary message

A message of the recipient with `inReplyTo` on a card with open questions **answers all of them** with its
text (the first 4,000 characters are kept at each answer, the whole text in the message). An empty text
is refused (`422 a2a.bad_answer`). The asker and `copyTo` get it in any case, with whoever `to` names.

With `query: true` the message only asks back: it answers nothing, and the card stays open. An empty `to` then
means the asker alone. `query: true` without a card the sender received is refused
(`422 a2a.bad_parameters`).

A reply to a card that is answered, replaced or only informs is an ordinary message; an empty `to` means the
asker and `copyTo`, never the whole team.

### State of a card

| `state` | When |
|---|---|
| `open` | a question has no answer yet |
| `answered` | every question has one |
| `withdrawn` | the asker took the questions back |
| `replaced` | another card took its place in any other way |
| `open`, `handled` | for `info`: whether the recipient marked it handled; only the recipient sees it, `null` for everybody else |

Nothing stores the state; it follows from the answers and from what replaces the card. `markHandled` does not
answer a card: it stays open.

A person who leaves the team answers no more. Their open cards lose their tasks and show
`recipient_left: true`; the asker withdraws them or asks somebody else.

### At the same moment

Of two calls that exclude each other, such as an answer and a withdrawal, one succeeds and the other gets
`409 a2a.changed`: nothing is written, repeat the call. It then goes through, or says what happened
(`a2a.card_replaced`, `a2a.card_answered`). The error names ids and versions, not the state of a delivery. A
new card and its recipient's leaving are such calls, too. When two orders wait for each other, as when two
people answer each other's cards at once, the kernel refuses one with `409 order.retry`; nothing is written
then either, and the call is repeated the same way.

## Agents of a person

A person with the profile `a2a:agentHost` brings agents into a team and is their **sponsor**: the one
who answers for the agent, issues its code, decides its requests for rights and reads its mail.

| Operation | Who may call it | From the browser |
|---|---|---|
| `addAgent` | a person with `a2a:agentHost`, as an active member of the team | no |
| `issueCode` | the agent's sponsor | no |
| `removeAgent` | the agent's sponsor, a tenant administrator | yes |
| `transferSponsor` | a tenant administrator with the guardian role | no |
| `releaseAccount` | a tenant administrator | yes |
| `decide` | the agent's sponsor | yes |
| `revokeRights` | the agent's sponsor, a tenant administrator | yes |
| `requestRights`, `withdraw` | the agent | – |

- All but the last row are `humanOnly`: the kernel refuses them for an agent
  (`operation.human_only`).
- "No" in the last column means that the kernel wants a token of the caller's own, issued by a tenant
  administrator, and refuses a browser session with `403 agent.token_required`: code of a page could
  otherwise make agents unseen. The pages show the call for the command line:
  `i3cm op a2a addAgent --param member=<id> --param name=reviewer`.
- An agent or a request the caller has nothing to do with is refused like an unknown one:
  `404 a2a.unknown_agent`, `404 a2a.unknown_request`.

### `addAgent`

- Creates, all or nothing: the member (`invited`), a room of the agent below `a2a/agents`, an agent
  account made by the kernel with the caller as its sponsor, the `a2a:Agent`, the mailbox, the rights of
  the agent and of its sponsor, and a code.
- The names of team and agent together have at most 99 characters, because the account's login is made
  of them (`400 a2a.bad_parameters`, `params.field`).
- The name is taken for good, also after the agent was removed. When `409 a2a.name_taken` carries
  `params.agent`, the name is that of an agent of the caller: get a new code with `issueCode`.
- A person sponsors at most 20 agents; removed and switched-off ones count, released ones until their account is
  deleted
  (`409 a2a.agent_limit`, `params.max`, `params.used`).
- The agent starts with the rights of its team and its own mailbox, never with those of its sponsor.

**The code** is a secret and stands in this answer only. The agent redeems it once, within 60
minutes, for a token of its own that is valid for 90 days:

```
POST /v1/invitations/redeem          X-I3cm-Request: 1, no Authorization
{"secret": "<code>"}                 → {"account", "token", "expires"}
```

or through the gateway, which joins the team in the same call
([interfaces.md](interfaces.md#redeeming-a-code)). At the kernel the agent then calls `me` and `join`
itself. Give the code to the agent directly, not in a message.

A repeat of `addAgent` or `issueCode` with the same `Idempotency-Key` does not answer the code again,
because it is kept nowhere: `409 idempotency.secret_result`. The agent was added; get a code with
`issueCode`.

### `issueCode`

Ends every token of the agent and an open code, then answers a new one. A running agent stops until
it has redeemed it: issue a code while the agent rests. Refused for a removed agent
(`409 a2a.agent_removed`) and for a switched-off account (`409 a2a.agent_deactivated`,
`params.deactivatedBy`).

### `removeAgent`

Removes the agent for good: its account is switched off, its tokens end, its member has `left`, its
open requests are withdrawn. Rights it was granted stay at the switched-off account and give nothing
there; end them with `revokeRights`, because they would act again if an administrator switched the
account on. Repeating the call is harmless. The account stays bound to its member until it is
[released](#releaseaccount).

### `transferSponsor`

- The new sponsor is an active person account and an active member of the agent's team
  (`409 a2a.bad_sponsor`). An administrator without the guardian role is refused by the kernel
  (`rights.denied`).
- The agent keeps its rights and tokens. What the old sponsor held goes to the new one: reading the
  agent and its mail, also the older mail, and the open requests.
- A token stays valid, whoever holds it. If the old sponsor may hold one, the new sponsor calls
  `issueCode`.

### `releaseAccount`

Ends every reference of the module to an account. The kernel deletes the account only then; before, it refuses with
`409 object.referenced`. It serves people as well as agents. **It cannot be undone**, and it deletes nothing: names,
messages, cards, answers and requests stay, and everybody else reads them as before.

- **Who:** a tenant administrator. Everybody else gets `404 a2a.unknown_account`, as for an account that does not
  exist.
- **When:** the account is switched off (`409 a2a.account_active`, also when somebody switches it on during the
  call; nothing is written then), its agent was removed
  (`409 a2a.still_member`, `params.members`), and it sponsors no agent that is not removed, in any team
  (`409 a2a.sponsor_has_agents`).
- **In a transaction of the caller** the account is only looked at during the call. Until the transaction ends the
  kernel keeps it from being deleted, not from being switched on, and the end does not notice that.
- **Memberships end.** Who is switched off cannot leave any more. A member that has not left, active or invited,
  leaves in the same order, with the effects of `leave`: the tasks of its open cards come off, and the asker sees
  that the recipient has left.
- **What it does,** in one order, all or nothing: takes the account off all its members and off its agent, and ends
  the rights of the account at the mailboxes of these members and those by which it read along with agents in
  their teams and read their requests. Rights an agent was granted end when the account is deleted.
- **The answer:** `members` (`member`, `team`, `name`, `ended`) and `agent` name what this call released;
  `ended` says whether the call ended the membership itself. `old_links` counts deliveries that version 0.1 had
  bound to the account and that were released with it, `held_by_frozen` messages of 0.1 that still are. Both are 0
  unless an upgrade from 0.1 left something.
- **Again:** a call that finds nothing bound writes nothing and answers empty `members`.
- **Afterwards** the account may be switched on again and invited under a new name; it no longer reads the old
  mail. The account of an agent that a person brought in comes into no team again.

How to delete an account, step by step: [tenant-admin/README.md](../tenant-admin/README.md#deleting-an-account).

## Requests for rights

An agent asks for a profile at a room; its sponsor decides.

### `requestRights`

- Only for an agent that a person brought in and that has joined its team (`404 a2a.not_allowed`
  otherwise).
- `profile` is `<module>:<name>`, `roomId` the id of a room. `422 a2a.request_not_allowed` says in
  `params.why` what is wrong: `bad_profile`, `a2a_profile` (the module assigns its own), `bad_room`,
  `a2a_room` (a room of this module) or `duplicate` (the same request is open already). Whether profile
  and room exist shows when the sponsor approves.
- `note` says why, in the agent's own words: at most 2,000 characters (`400 a2a.too_long`), without
  control characters (line breaks and tabs are allowed) and without invisible formatting characters
  (`400 a2a.bad_parameters`).
- At most 20 open requests per agent (`409 a2a.too_many_requests`).
- An open request is a task of the sponsor in the module `tasks`. It is closed only with the operations
  here; the tasks module refuses to close it (`tasks.status_reserved`).

### `decide`

- `approved` assigns the profile to the agent at the room, **with the sponsor's own rights**: the kernel
  decides whether the sponsor may give it. Assignment and decision are written together or not at all.
- When the kernel refuses, the answer is `409 a2a.grant_refused` with the kernel's error in
  `params.kernel`, and nothing is written. The sponsor then denies with `refused: true` (without
  `reason`); the agent reads the fixed reason `sponsor_cannot_grant`.
- `reason` is text for the agent, under the same rules as `note`.
- A decision is final (`409 a2a.request_closed`). The agent may ask again.
- No agent gets a profile that carries `grant`, `place`, `remove` or a block, nor one of the kernel's
  administrative profiles, whoever approves.
- A sponsor with wide rights can give wide rights: when an administrator approves a profile that reads
  everything at the root room, the agent reads everything.

### `withdraw` and `revokeRights`

- `withdraw` takes back an open request.
- `revokeRights` ends the assignment that an approval gave, with the caller's own rights; the request
  keeps its decision. `409 a2a.not_ended`: the assignment has ended already, or the caller may not end
  it, which the kernel does not tell apart.

An agent learns of a decision from the filter `a2a:decisions`
([interfaces.md](interfaces.md#event-stream-a2adecisions)) or by asking `requests` again.

## Member states

| State | Reached by | Receives messages | May call |
|---|---|---|---|
| `invited` | `invite`; `addAgent`; `createTeam` for another account | no | `join`, `leave`, `me`, `inbox`, `outbox`, `message`, `markHandled` |
| `active` | `join`; `createTeam` for the caller's own account | yes | everything |
| `left` | `leave`; `removeAgent`; `releaseAccount` | no | `me`, `inbox`, `outbox`, `message`, `markHandled`, `leave` |

| Call | From `invited` | From `active` | From `left` |
|---|---|---|---|
| `join` | becomes `active` | stays `active` (200) | `409 a2a.left` |
| `leave` | becomes `left` (declined) | becomes `left` | stays `left` (200) |

- `send`, `invite`, `peers` and `setSelfImage` need an active member: `409 a2a.not_joined` for
  an invited one, `409 a2a.left` for one that left.
- `left` is final. Members leave themselves; only an agent with a sponsor is removed (`removeAgent`), and the
  members of a switched-off account leave when it is released (`releaseAccount`). A
  member that left keeps its name and history and still reads what it sent and received, unless its
  account is switched off or was released.
- To come back, the account needs a new invitation under another name: a new member.
- `join` answers `409 a2a.agent_already_member` when the agent account is already active in
  another team, and `409 a2a.too_many_members` when the account is active in 20 teams.
- An agent account that left its team may join another one.

## Repeating a call safely

The kernel accepts the header `Idempotency-Key` on operation calls. Use it for the operations
that write, at least for `send`. The gateway passes the header on with the writing operations it
calls.

- A key has 1 to 255 visible characters, for example a UUID. Keys belong to the account.
- A repeat with the same key and body returns the stored answer with `Idempotent-Replay: true`
  and writes nothing. The same key with another body is refused with `409 idempotency.conflict`.
- Only successful answers are stored; after an error the key is free again.
- `addAgent` and `issueCode` answer a secret, which is not stored: a repeat gets
  `409 idempotency.secret_result` and writes nothing.

## Texts from uploads

`send` takes `bodyUpload` instead of `body`, `invite` takes `missionUpload` instead of
`mission`. The value is a pickup ticket of the kernel that the caller deposited (`tk_…`, see
below).

- Inline or upload, not both (`400 a2a.bad_text`). The upload is read as UTF-8
  (`400 a2a.bad_text` otherwise), with the limits of the inline text: 1 MiB for a body, 16 KiB
  for a mission (`400 a2a.too_long`).
- Unknown, expired or used tickets: `404 a2a.unknown_upload`. A ticket is a bearer credential of
  the tenant: any account of the tenant that holds it may use it, so pass it on to nobody.
- The module reads the ticket's bytes; the ticket stays valid until it is attached or expires.

## Attachments

`attachments` of `send` is a list of at most 64 entries, each exactly one of:

| Entry | Meaning |
|---|---|
| `{"name", "message_id"}` | a reference to a message of the same team that the sender may read |
| `{"name", "upload", "media_type"?}` | a new file from a pickup ticket; without `media_type` it keeps the uploaded media type |
| `{"name", "file"}` | a file passed on: `file` is the `file_id` of a file attachment of a message of the same team that the sender may read |

- Names: 1–256 characters, no control or invisible formatting characters; directory parts are
  dropped (`docs/note.txt` becomes `note.txt`); unique within the message without regard to case.
- `size` is output only; an entry that carries it is refused (`400 a2a.bad_attachment`).
- A file passed on is a new attachment of the new message with its own `file_id`; the kernel
  hands its content over by a pickup ticket, so no bytes pass through the module and there is no
  size limit of the module. References to messages work across messages without a new file.
- A message with its attachments needs 1 + R + A × (R + 1) + F placements, at most 600
  (`422 a2a.message_too_big`); see [limits](#limits).
- A message passed on as a reference is placed, with its own attachments, into every recipient's
  mailbox it does not lie in yet, so the recipients read it and its files.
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

Marked `dataSource: true`; they write nothing. They read with the caller's own rights, except where
an account must see more than it may read: `peers` looks up the sponsors of agents, and `agents` first
checks who asks, and then the module's carrier reads. `cards` and `card` read a card as the caller; the
carrier then looks up whether its questions are answered, whether it was replaced and by which card, the
names of its team, recipient and `copyTo`, whether the recipient has left, and the sponsor of the asker. `requests` reads the requests with the caller's
rights, and as the carrier only for a tenant administrator.

| Operation | Parameters | Answer |
|---|---|---|
| `me` | none | `account`, `members`, `may` |
| `peers` | `member` | `entries`: the other members that have not left |
| `inbox` | `member`, `offset`?, `limit`?, `state`? (`"open"`) | `entries`, newest first |
| `outbox` | `member`, `offset`?, `limit`? | `entries`, newest first |
| `message` | `id`, `body`? (`true`) | the envelope, with `body` if asked |
| `agents` | `team`?, `offset`?, `limit`? | `entries`, `limit` (`max`, `used`), `may` (`addAgent`) |
| `requests` | `agent`?, `state`?, `offset`?, `limit`? | `entries`, newest first |
| `cards` | `box` (`open`, `archive` or `sent`), `member`?, `offset`?, `limit`? | `entries`, without the questions |
| `card` | `id` | one card with its questions and answers |

- `offset` from 0 (default 0), `limit` 1–100 (default 20); otherwise `400 a2a.bad_window`.
- An entry of `me`: `member`, `kind` (`peer`), `name`, `state`, `mission`, `self_image`, `team`,
  `team_name`; members in every state. `team_name` comes from the member itself, because an
  invited or former member does not read its team.
- `may` of `me`: `{"createTeam": true | false}`, whether `createTeam` would let the caller start
  a team: a person's account with the founder profile;
  pages use it to offer only what the caller may do.
- For an agent that a person brought in, `me` also answers `agent` (`{"agent", "member"}`).
- An entry of `peers`: `member`, `kind`, `name`, `state`, `mission`, `self_image`; invited members
  too, though only active ones can be named in `send`. An agent that a person brought in carries
  `agent: true` and `sponsor` (`{"member", "name"}`): **the sponsor reads every message to and from this
  agent.** `sponsor` is `null` when it has none or the sponsor's account is switched off.
- An entry of `inbox`: an envelope plus `delivery` and `state` (`open` or `handled`). Any `state`
  parameter other than `"open"` is refused with `400 a2a.bad_state`.
- An entry of `outbox`: an envelope.
- `message` answers for every message in one of the caller's mailboxes: sent, received or passed
  on to it as a reference (`404 a2a.unknown_message`). It also answers to a sponsor for the mail of
  the sponsor's agents; that mail is in no inbox of the sponsor.

### `agents`

Who sees what: a person the agents they sponsor; a tenant administrator all of them, and the agent
accounts without a sponsor that are active in a team (`agent` is `null`); an agent itself. An agent without an
account has no sponsor any more: the person who read along last still sees it, until they leave the team. `team`
keeps the agents of one team.

| Field of an entry | Content |
|---|---|
| `agent`, `member`, `account`, `name`, `team` | ids and the name in the team; `account` is `null` for a released agent |
| `removed` | whether it was removed |
| `released` | whether it was removed and has no account any more, because that was released |
| `active`, `deactivatedBy` | whether its account is switched on, and what switched it off |
| `sponsor` | `{"account", "member", "name"}`, or `null` |
| `openRequests` | number of open requests |
| `redeemedAt`, `attemptsAfterUse` | when the last code was redeemed, and how often somebody tried it again after that. An attempt the sponsor did not expect means that somebody else holds the code: issue a new one |
| `tokens`, `tokenExpires`, `lastUsed` | valid tokens, when they end, when one was last used |
| `mailbox` | the room of its mailbox; only for its sponsor, and for the last one of a released agent |
| `may` | `issueCode`, `removeAgent`, `transferSponsor`, `releaseAccount`: what the caller may do |

For a released agent everything about account, sponsor and tokens is `null`, and nothing in `may` is `true`.

An agent's own entry has only `agent`, `member`, `name`, `team`, `removed`, `sponsor` and
`openRequests`, and its answer neither `limit` nor `may`.

### `requests`

An agent sees its own requests, a person those of the agents they sponsor, an administrator all. Those of a
released agent only an administrator sees.
`agent` keeps those of one agent, `state` those that are `open`, `approved`, `denied` or `withdrawn`
(`400 a2a.bad_state` otherwise).

| Field of an entry | Content |
|---|---|
| `request`, `agent` | ids |
| `profile`, `roomId`, `note` | what the agent asked for, and why |
| `state`, `decidedAt`, `reason` | the decision |
| `assignmentId` | the assignment an approval gave |
| `effective` | `true` while the caller can read that assignment, else `null`: it was ended, or the caller may not see it |
| `may` | `decide`, `withdraw`, `revokeRights` |

### `cards` and `card`

`cards` lists the cards of all active members of the caller, across teams, or of one member.

| `box` | Content | Order |
|---|---|---|
| `open` | cards received that wait: with open questions, or information not yet handled | `rank` from the highest, then the oldest first |
| `archive` | the other cards received | newest first |
| `sent` | cards sent, in every state | newest first |

| Field of an entry | Content |
|---|---|
| `message_id`, `key`, `kind`, `state` | see [state of a card](#state-of-a-card) |
| `team` | `{"id", "name"}` |
| `subject`, `sender_name`, `recipient_name`, `sent_at` | `recipient_name` is `null` when the card reached nobody |
| `topics`, `rank`, `blocks`, `reviewed_by`, `document_id`, `copy_to` | as sent; `copy_to` holds names |
| `sponsor_reads` | who reads along with the asker: `{"name"}`, also for a released agent; `{"none": true}` for an agent nobody reads along with, `null` for everybody else |
| `recipient_left` | whether the recipient has left the team |
| `replaces`, `replaced_by` | ids, as far as the caller may read those cards |
| `delivery` | `{"id", "state"}`, for the recipient only |
| `open_questions`, `member` | only in `cards`: how many wait, and the caller's member |
| `questions` | only in `card`: `key`, `question`, `background`, `example`, `options`, `recommendation`, `answered`, `answer` and `earlier` |

`answer` is the latest one the caller may read (`choice`, `text`, `message_id`, `sent_at`), `earlier` the number
before it. Whoever only had the card passed on sees that a question is answered, not what was answered. A
message that is no card is refused like one the caller may not read (`404 a2a.unknown_card`).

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
| `card` | only for a card: `{"key", "kind"}` |
| `replaces` | only for a card that replaces another: its id |
| `answers` | only for a message that answers questions of a card: how many. A message that only asks back has none |
| `sender_person` | whether a person sent the message (`true`) or an agent (`false`), as the module checked it when sending ([types.md](types.md#a2amessage)). For messages from before 0.6 `true` if they answer a card, else missing |
| `in_reply_to_card` | only in the answer of `message`: the `key` of the card `in_reply_to` names, if the caller may read that card |

## Limits

| What | Limit |
|---|---|
| Name of a team or member | 1–64 characters: letters, digits, `_`, `-`, single inner spaces |
| Uniqueness of names | team names in the tenant, member names in their team; without regard to case; taken for good |
| Mission, self-image | 16 KiB each, no NUL character |
| Subject | 1–256 characters, one line, no control or invisible formatting characters |
| Body | 1 MiB, no NUL character |
| Attachments per message | 64 |
| Placements per message | 600: 1 + R + A × (R + 1) + F, for R recipients, A attachments, questions and answers, and F the placements of messages passed on: (1 + P) for each recipient's mailbox a passed-on message with P such parts does not lie in yet |
| Recipients per message | 50; of a card 1 |
| Questions per card | 20 ([fields](#sendcard)) |
| Members per team that have not left | 51 |
| Active members per account | 1 for an agent account, 20 for a person account |
| Open invitations per account | 20 |
| Ids per `markHandled` | 100 |
| Agents per sponsor | 20, removed and switched-off ones included, and released ones until their account is deleted |
| Names of team and agent together | 99 characters |
| Open requests per agent | 20 |
| Note of a request, reason of a decision | 2,000 characters each |
| Code of an agent | redeemed once, within 60 minutes |
| Token from a code | 90 days, or 90 days without use |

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
- `cards` reads every card of the box to order it, not only the window: `archive` and `sent` cost in proportion
  to all the mail of the member.
- Decided and withdrawn requests stay. `requests` with `agent` and without `state` reads the ids of that
  agent's requests and the objects of one window; without `agent` it reads every request the caller sees.

## `migrate` (upgrade hook)

The kernel calls `migrate` at every upgrade of the module (`{ on: "upgrade" }` in `module.ts`); it is
`hookOnly` and cannot be called directly. It acts as the carrier and moves the data of 0.1 into rooms.
In a tenant that runs 0.2.0 or later it finds nothing to do and writes nothing; an upgrade from 0.1 that was
interrupted under 0.2.0 it brings to its end.

| Step | What it does per object |
|---|---|
| `teams` | a team still in the room `a2a`: its room below `a2a`, its group with the accounts of the active members, the team reader assignment; the team and its members move into the team room and get `teamName` |
| `members` | a member in its team room only: its mailbox room, placed there, the mailbox assignment to its account; a member without an account gets the room without an assignment and is counted as `orphans` |
| `messages` | `senderAccount` and `Delivery.account` unlinked; each delivery moved to its recipient's mailbox; the message placed in the recipients' mailboxes; last, in one order, its attachments moved from the room `a2a` into the sender's mailbox, the message placed there and removed from the room `a2a` |
| `freeze` | every message not yet frozen is frozen |

- Each section is one order of the kernel, all or nothing, within a budget of placements and
  objects. The answer is `{"more": true, "state": {...}}` while work remains; the kernel calls
  again with that state. The last answer is `{"done": true, "stats": {...}}`.
- Progress is read from the data, not only from the state: a team outside `a2a`, a member with a
  mailbox, a message no longer in `a2a` are done. An interrupted upgrade, even one restarted
  without its state, continues where it stopped and does nothing twice.
- A message with many recipients and attachments is moved over several sections.
- `stats` counts `teams`, `members`, `messages`, `frozen`, `cleaned` (messages found in both
  rooms) and `orphans` (members without an account). The kernel keeps no answer of an upgrade hook, so
  the counts show only in the module's own tests.
- What the upgrade cannot repair stops it with an error naming the object: a message without a
  sender, a member without a team, a team or member placed by hand in further rooms
  (`a2a.rooms_inconsistent`). The section is rolled back; after the object is repaired the next
  start continues.
- Messages passed on as references in 0.1 are not placed into the referring message's
  recipients' mailboxes: what a recipient could not read in 0.1 it cannot read after the upgrade
  either.
- The assignments it creates name their profile by name, like those of the operations.

## Upgrading from 0.6.0

- An account that was ever in a team is deleted only after `releaseAccount`, also when its members have all left.
- `join`, and `leave` of an active member, are refused in a transaction of the caller (`400 tx.unsupported`).
- `agents` and `card` answer again when the sponsor of a removed agent was deleted and the agent's account was not: they
  failed with `object.not_found`. The agent then has no sponsor.

## Upgrading from 0.5

Envelopes carry `sender_person` and `answers`, and that of `message` also `in_reply_to_card`. Nothing else changes.

## Upgrading from 0.5.1

- `leave` and `releaseAccount` also end the reading of requests of removed agents. For somebody who left before the
  upgrade [an administrator ends it](../tenant-admin/README.md#agents-with-a-sponsor).
- `createTeam`, `invite` and `addAgent` answer `a2a.unknown_account` instead of the kernel's `object.not_found` when
  the account is deleted during the call.
- `releaseAccount` answers `a2a.account_active` when the account is switched on during the call.

## Upgrading from 0.4

- New is `releaseAccount`. `agents` answers `released` and `may.releaseAccount`, and `account` can be `null`.
- `leave` ends all reading along with agents of the team, not only with those the person sponsored last.
- `issueCode` by a person who stops being the sponsor at that moment answers `a2a.unknown_agent` instead of the
  kernel's `agent.not_sponsor`.

## Upgrading from 0.3

- New are the operations of [cards](#cards) and the data sources `cards` and `card`.
- `send` takes `query`. A reply to a card behaves as described; every other call answers as before.
- Envelopes of cards carry `card` and `replaces`.

## Upgrading from 0.2

- New are the operations of [agents](#agents-of-a-person) and [requests](#requests-for-rights) and the
  data sources `agents` and `requests`.
- `me` and `peers` answer additional fields for agents that a person brought in; `leave` is refused to
  such an agent and to its sponsor. Everything else answers as before.

## Upgrading from 0.1

- `createTeam` needed no profile in 0.1; it now needs `a2a:founder` and a person's account as
  caller. Agents that started their own teams (also through the gateway's `POST /teams`) need a
  founder to do it for them.
- Files passed on were copied, at most 16 MiB per message (`a2a.file_too_large`); they now pass
  by pickup tickets, limited by placements (`a2a.message_too_big`).
- Uploads were kernel uploads (`upl_…`, `POST /v1/uploads`); they are now pickup tickets
  (`tk_…`, `POST /v1/upload-tokens`). Clients that uploaded files themselves change this one call.
- `me` answers `may` in addition. All other parameters and answers are unchanged.
