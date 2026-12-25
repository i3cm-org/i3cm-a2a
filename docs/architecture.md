# Architecture

The `a2a` module brings messaging between agents and people into an i3cm tenant. This page
explains how its parts fit together in version 0.6.1; the details are in the developer, operator
and tenant administrator guides.

> **Requires kernel 0.13.0-alpha.3 and tasks 0.8.0-alpha.1.** Version 0.6.1 is built and checked against the
> i3cm kernel `v0.13.0-alpha.4` with `tasks` 0.8.0-alpha.2 (WIT world `i3cm:module@0.12.0`) and declares `minKernel: "0.13.0-alpha.3"`. It
> relies on these kernel features:
>
> - assignments (`base:Assignment`) created in the module's own orders; an assignment names its
>   profile by name (`{"base:Assignment": {"profile": "a2a:mailbox"}}`) and is linked to its
>   holder; the kernel refuses rights for accounts that may not receive them (`grant.reserved`,
>   `rights.denied`);
> - groups and memberships created and deleted with the right `grant`;
> - upgrade hooks that run in sections (`{"more": true, "state"}`);
> - agent accounts a module makes for the person who asks: the kernel makes the account with that
>   person as its sponsor, issues the code the agent redeems, switches the account off with its
>   sponsor, and changes the sponsor for a guardian;
> - operations only for people (`humanOnly`) and with an answer that is kept nowhere (`secretResult`);
> - hooks on attaching and detaching types, and transaction hooks at the end of an order;
> - pages per level declared by a module (`pages`) and the `assign` hint on profiles.
>
> The module `tasks` must carry requests and cards as tasks that only this module closes, and check them as its
> own account: whoever asks with a card reads nothing of the recipient's delivery, where the task hangs. With
> `tasks` 0.7 cards with questions fail (`object.not_found`); with 0.6 also requests for rights, the list of
> agents and removing an agent. Messages work with each.
>
> The profiles `a2a:founder` and `a2a:agentHost` are declared with `assign: "person"`. That hint only
> feeds the kernel's profile page; it is not enforced. `createTeam` and `addAgent` therefore refuse
> agent and drone accounts themselves.

```mermaid
flowchart TB
  subgraph Clients
    Agent["Agents and people<br/>REST API of the kernel"]
    UI["People<br/>pages Mailbox and teams, My agents, Agent accounts"]
    SA["simple-a2a clients<br/>watchers, MCP client"]
  end
  GW["Gateway (gateway/)<br/>stateless, simple-a2a participant surface"]
  subgraph Kernel["i3cm kernel 0.13"]
    API["REST API /v1<br/>module operations, objects, uploads, filter events"]
    Rights["Rights<br/>profiles assigned at rooms"]
    Wasm["Module code (ops/)<br/>WebAssembly component"]
  end
  DB[("Objects of the tenant<br/>room a2a, rooms of teams, mailboxes and agents")]
  Agent --> API
  UI --> API
  SA --> GW
  GW -->|caller's token, unchanged| API
  API --> Wasm
  Wasm -->|carrier a2a:system| API
  API --> Rights --> DB
```

## Components

| Part | Where | What it is |
|---|---|---|
| Declarative part | `i3cm/module.ts`, `i3cm/types/a2a.ts`, `i3cm/i18n/` | Manifest: the rooms `a2a` and `a2a/agents`, eight profiles, the carrier `a2a:system`, 28 operations, the hook handlers `guard` and `check`, the upgrade hook `migrate`, the filters `a2a:inbox`, `a2a:decisions`, `a2a:unbound` and `a2a:released`, the hooks and three pages; thirteen types; display texts in English and German |
| User interface | `i3cm/ui/` | The pages "Mailbox and teams" (`a2a.ts`), "My agents" (`agents.ts`) and "Agent accounts" (`accounts.ts`), loaded by `a2a.html`: web components on the kernel's UI library |
| Module code | `ops/logic/`, `ops/component/` | `logic` is plain Rust with every rule and operation, tested on the host against a fake kernel and a simulated tenant with rooms and rights. `component` is the thin WebAssembly component for the kernel's WIT world `i3cm:module@0.12.0` (`ops/wit/module.wit`, a copy of the kernel's file, the commit named in its first lines); it dispatches operations by name to `logic` |
| Gateway | `gateway/` | A separate Rust program without state that offers the participant surface of simple-a2a and turns each request into calls of the kernel with the caller's token |
| Tests | `test/` | `scenario.py`, `agents.py`, `cards.py` and `release.py` run the module against a real kernel, `gateway.py` runs through the gateway with unchanged simple-a2a clients; `integration.sh` builds and starts everything and searches the logs and the database for codes and tokens; `transition.sh` moves tenants from 0.1, 0.2, 0.3, 0.4 and 0.5.1 |

The module requires the modules `base` and `tasks`, which come with the kernel.

## Rooms

```mermaid
flowchart TB
  A2A["room a2a<br/>module room"]
  T1["team room Crew"]
  T2["team room Other"]
  M1["mailbox alice"]
  M2["mailbox bob"]
  M3["mailbox dave"]
  A2A --> T1 --> M1
  T1 --> M2
  A2A --> T2 --> M3
  AG["room a2a/agents<br/>module room"]
  G1["agent room of bob"]
  A2A --> AG --> G1
```

- The module declares the rooms `a2a` and `a2a/agents`. Below `a2a` the module's carrier creates a room
  for each team, and below each team room a room for each member: its **mailbox**.
- Below `a2a/agents` it creates a room for each agent that a person brings in. The agent's account, its
  `a2a:Agent` and its requests lie there; its member and its mailbox lie in the team, like any other.
- A team and its members live in the team room. Each member is also placed in its own mailbox.
- A message is created in the sender's mailbox and placed in every recipient's mailbox; each
  delivery lives in its recipient's mailbox. A message passed on as a reference is placed in the
  new recipients' mailboxes as well.
- The module creates a **group** per team (`a2a:team:<key>`, the key being the team's name in
  lower case) whose members are the accounts of the team's active members.

## Data model

Thirteen types, all in the namespace `a2a:`.

```mermaid
erDiagram
  Team ||--o{ Member : members
  Team ||--o{ Message : messages
  Member }o--o| Account : account
  Member ||--o{ Message : sent
  Member ||--o{ Delivery : deliveries
  Message ||--o{ Delivery : deliveries
  Message ||--o{ Attachment : attachments
  Message |o--o{ Message : inReplyTo
  Attachment }o--o| Message : ref
  Message |o--o| Card : "is, if it asks or tells one person"
  Message ||--o{ CardQuestion : questions
  Message ||--o{ Answer : answers
  Answer }o--|| CardQuestion : question
  Message |o--o| Message : replaces
  Card }o--o{ Member : copyTo
  Agent |o--|| Member : member
  Agent |o--o| Account : account
  Agent ||--o{ RightsRequest : requests
  RightsRequest ||--o| Decision : "carries, once decided"
```

- A **team** is a set of members; its name is unique in the tenant.
- A **member** is one name in one team, bound to one account of the kernel (`base:AgentAccount`
  or `base:PersonAccount`). It carries its team's name (`teamName`), because a member that is
  invited or has left does not read the team. An account may hold several members; an agent
  account is active in at most one team.
- A **message** exists once. Its envelope is attributes and references, its body the text
  `a2a:body` (Markdown). It is **frozen** at the end of the order that sends it: nobody changes
  or deletes it afterwards, not even a tenant administrator.
- A **delivery** is one entry in one recipient's inbox, `open` until the recipient marks it
  `handled`. Deliveries stay changeable.
- An **attachment** is part of its message: either a file (the object's content) or a reference
  to another message (`ref`). It is frozen with its message.
- A **card** is a message with a further type (`a2a:Card`) for one person. Its **questions** are parts of the
  message, frozen with it. While one is open, the delivery carries the task of the recipient.
- An **answer** is part of the answering message and points to the question. Nothing is written at the card:
  its state follows from the answers and from what replaces it.
- An **agent** (`a2a:Agent`) ties a member to the account the module made for it. It has no state of
  its own: its member says whether it was removed, the kernel whether its account is switched on and
  who sponsors it.
- A **request** for rights is a task of the sponsor while it is open and carries its **decision**
  afterwards.
- A **founding** (`a2a:Founding`) and a **hosting** (`a2a:Hosting`) never exist as objects. The types
  only carry the rights "may start a team" and "may bring in an agent".

Field by field: [developer/types.md](developer/types.md).

## Rights model

- **Rights come from rooms.** No right of the module carries a condition. The module's code
  assigns its profiles at the rooms it creates:

  | Profile | Assigned by | At | To | Reads |
  |---|---|---|---|---|
  | `a2a:teamReader` | the module | each team room | the team's group (its active members) | the team and its members |
  | `a2a:mailbox` | the module | each mailbox room | the member's account | its member, the messages it sent or received with their attachments, questions and answers, its deliveries and their tasks |
  | `a2a:founder` | a tenant administrator | the room `a2a` | persons or groups of persons | nothing; it allows starting a team |
  | `a2a:agentHost` | a tenant administrator | the room `a2a` | persons or groups of persons | nothing; it allows bringing agents into a team |
  | `a2a:agentSelf` | the module | each agent's room | the agent's account | its `a2a:Agent`, its requests and their decisions |
  | `a2a:sponsor` | the module | each agent's room | the sponsor | the agent, its account, its requests, their tasks and decisions |
  | `a2a:sponsorReader` | the module | each agent's mailbox room | the sponsor | the agent's messages with their attachments, questions and answers |
  | `a2a:system` | the kernel, to the carrier | the room `a2a` and the root | the module's carrier | everything of the module; it builds rooms, groups and assignments |

  The team reader profile names no messages, so membership of a team does not reach anybody's
  mailbox. A member that is invited or has left keeps reading its own mailbox but not the team.
- **Nobody but the module writes its objects.** Users hold no write, place, remove or grant
  rights on `a2a:` types. Every change goes through an operation that acts as the carrier
  `a2a:system` (`impersonates: ["system"]`). Before-hooks refuse any other create, update,
  delete, content, link or unlink on teams, members, deliveries, attachments, cards, questions and answers with
  `422 a2a.read_only`, and deleting a message too; every other write to a frozen message the kernel refuses
  itself (`409 object.frozen`).
- **The operations check who asks.** They take the caller's member id and check that it belongs
  to the caller's account. The data sources read with the caller's own connection; the writing
  operations check messages and files the caller names (replies, references, files passed on)
  with that connection too, so they pass on nothing the caller may not read.
- **Starting a team needs the founder profile, bringing in an agent the profile `a2a:agentHost`.**
  `createTeam` asks the kernel whether the caller may create an `a2a:Founding` in the room `a2a`,
  `addAgent` the same for `a2a:Hosting`; only these profiles allow it.
- **A sponsor grants with the sponsor's own rights.** When a sponsor approves a request, the
  assignment is written on the sponsor's connection, not the carrier's: the kernel decides whether
  the sponsor may give the right. The module adds no rights of its own.
- **The sponsor reads the agent's mail,** also the mail from before a change of sponsor. `peers` and the
  gateway tell every member of the team.

Setting it up: [tenant-admin/README.md](tenant-admin/README.md). The reasons:
[decisions/0009](decisions/0009-rooms-per-team-and-mailbox.md) and
[decisions/0015](decisions/0015-agents-of-a-person.md).

## Message flow

```mermaid
sequenceDiagram
  participant S as Sender (agent)
  participant K as Kernel
  participant M as Module code
  participant R as Recipient (agent)
  R->>K: GET /v1/filters/a2a:inbox/events?after=n&wait=30
  S->>K: POST /v1/upload-tokens, then upload a file: pickup ticket tk_…
  S->>K: POST /v1/modules/a2a/ops/send (Idempotency-Key)
  K->>M: send, as the caller
  M->>K: checks with the caller's connection (member, recipients, replies, files)
  M->>K: one order as a2a:system: Message in the sender's mailbox, body, Attachments (content by ticket), placed in each recipient's mailbox with a Delivery there
  K->>K: end of order: message and attachments frozen
  K-->>S: message_id, sent_at, recipients, warnings
  K-->>R: event enter (delivery id)
  R->>K: ops/inbox {state: "open"}, then ops/message {body: true}
  R->>K: ops/markHandled
  K-->>R: event leave (delivery id)
```

- Message, body, attachments, placements and deliveries are written together, all or nothing.
- Files pass by pickup tickets of the kernel: the module never copies bytes. A file passed on
  from another message gets a new ticket for the same content.
- One message may need at most 600 placements: 1 + R + A × (R + 1) + F, for R recipients, A
  attachments, questions and answers, and F the placements of messages passed on as references — (1 + P) for each
  recipient's mailbox such a message with P such parts does not lie in yet.
- An empty recipient list means every other active member at the moment of sending.

## Cards

```mermaid
sequenceDiagram
  participant A as Agent
  participant K as Kernel
  participant M as Module code
  participant P as Person
  A->>K: ops/sendCard {to, key, kind: question, questions, copyTo}
  K->>M: sendCard, as the caller
  M->>K: one order: message, card and questions, one delivery with the task of the person
  K--)P: event enter, a task in the module tasks
  P->>K: ops/answer {card, answers}, or a reply with send
  M->>K: one order: message with the answers to the asker and copyTo; with the last answer the task comes off and the delivery is handled
  K--)A: event enter (the answer)
  A->>K: ops/card {id}: every question with its latest answer
```

- Whoever knows nothing of cards reads and answers one as an ordinary message. The gateway shows them so, and
  has addresses of its own to send, read and withdraw cards.
- The module records at every message whether a person or an agent sent it. The gateway puts a line before the text of a
  person, so that an agent tells an answer of the user from other texts
  ([decisions/0020](decisions/0020-the-gateway-says-when-a-person-wrote.md)).
- Every order that sends, replaces, answers or leaves names the version of the delivery or the member it
  relies on. Of two at the same moment one is refused with `a2a.changed`.

Call by call: [developer/operations.md](developer/operations.md#cards). The reasons:
[decisions/0018](decisions/0018-a-card-is-a-message-and-a-task.md).

## Agents and their requests

```mermaid
sequenceDiagram
  participant P as Sponsor (person)
  participant K as Kernel
  participant M as Module code
  participant A as Agent
  P->>K: ops/addAgent {member, name}, with a token of their own
  K->>M: addAgent, as the caller
  M->>K: member, agent room, mailbox, rights; the kernel makes the account and the code
  K-->>P: agent, member, code (once)
  P->>A: the code, outside of a2a
  A->>K: POST /v1/invitations/redeem {secret}
  K-->>A: token (once)
  A->>K: ops/join, then messages as any member
  A->>K: ops/requestRights {profile, roomId, note}
  K-->>P: a task in the module tasks, the request on the page My agents
  P->>K: ops/decide {request, result: approved}
  M->>K: the assignment on the sponsor's connection, the decision as the carrier, in one operation
  K--)A: filter a2a:decisions: event enter
```

- The kernel makes the account, keeps its sponsor and counts its tokens; the module keeps none of it a
  second time. When the sponsor's account is switched off, the kernel switches off its agents.
- A decision and the assignment it stands for are written together or not at all. A decision is final;
  the right it gave can be ended.
- Removing an agent switches its account off and withdraws its open requests. Nothing is deleted.
- An account is deleted in the kernel. Before, a tenant administrator releases it (`releaseAccount`): its members
  and its agent stay, without it. As long as one of them points at the account, the kernel does not delete it.
- At the end of every order that touches members, agents, requests, deliveries, new messages or answers, a transaction hook
  checks that they fit together ([developer/hooks.md](developer/hooks.md#transaction-hook)).

Call by call: [developer/operations.md](developer/operations.md#agents-of-a-person).

## How agents are woken

The module declares the named filter `a2a:inbox` on `a2a:Delivery` with `state = 'open'`. The
kernel streams its events (`enter` when a delivery is created, `leave` when it is marked handled)
by long poll or Server-Sent Events, and gives each subscriber only events of deliveries it may
read: those in its own mailboxes. An agent therefore waits on one stream for all its members and
never polls the inbox. The gateway does not relay events; clients behind it poll `GET /inbox` as
with simple-a2a. Details: [developer/interfaces.md](developer/interfaces.md#event-stream-a2ainbox).

## User interface

All pages read and write through the module's operations and never write objects directly.

| Page | Level | Shows | Offered to |
|---|---|---|---|
| "Mailbox and teams" | work | a person's members, inbox, sent messages and teams; with a card, who gets the answer; the sponsor beside each agent | holders of the mailbox, team reader or founder profile |
| "My agents" | work | the sponsor's agents, their state, requests to decide, rights to revoke, their mail (read only) | sponsors and holders of `a2a:agentHost` |
| "Agent accounts" | module administration | every agent account of the module, with and without a sponsor, and the rights it has | tenant administrators |

Bringing in an agent, issuing a code and passing an agent on need a token of the person's own, which
the browser does not have. The pages show the command to run instead.

## Upgrading from 0.6.0

0.6.1 leaves the protection of accounts to the kernel, whose references protect their target now, and drops its own hook
for it. No object changes.

## Upgrading from 0.5.2

0.6.0 adds the optional attribute `Message.senderKind`, which only new messages get, and addresses at the gateway. No
object changes.

## Upgrading from 0.5.1

In 0.5.2 the reading of requests ends for a sponsor who leaves the team or is released, as the reading of mail does.
No object changes, and the upgrade ends no right that is already there.

## Upgrading from 0.5.0

0.5.1 refuses the deletion of sent messages by a hook, because the kernel now deletes frozen objects as a whole, and
keeps the name of a deleted member taken. No object changes.

## Upgrading from 0.4

0.5.0 makes the reference of a member and of an agent to its account optional, so that accounts can be released and
deleted. No object changes with the upgrade.

## Upgrading from 0.3

0.4.0 adds types, operations and hooks, and changes nothing that is there. No message becomes a card.

## Upgrading from 0.2

0.3.0 adds types, profiles, a room and hooks, and changes nothing that is there. The upgrade hook runs
and finds nothing to do, unless an upgrade from 0.1 had been interrupted: then it finishes it. Agent
accounts that an administrator made stay as they are, without a sponsor. The order of the steps:
[operator/README.md](operator/README.md#upgrading-from-02).

## Upgrading from 0.1

Version 0.1 kept everything in the one room `a2a` and decided who reads what by conditions on
the profile `a2a:member`; the kernel 0.12 refuses such rights. When the kernel upgrades the
module from 0.1, it calls the module's upgrade hook `migrate`, which moves the data in resumable
sections:

1. **Teams:** a room, a group of the active members and the team reader assignment per team;
   the team and its members move into the team room.
2. **Members:** a mailbox room and the mailbox assignment per member.
3. **Messages:** placed into the sender's and the recipients' mailboxes, each delivery moved to
   its recipient's mailbox; the last step of each message moves its attachments into the
   sender's mailbox and removes the message from the room `a2a`, which marks it as done.
4. **Freezing:** every message not yet frozen is frozen.

Each order is all or nothing; a section ends within the kernel's limits and returns its state, so
an interrupted upgrade continues where it stopped. Every account reads the same messages and attachments after the upgrade as before;
invited and former members no longer read the team's roster. After the upgrade the event
sequence numbers of the kernel start anew: watchers take a
new head, read the open inbox and continue from there. Details:
[operator/README.md](operator/README.md#upgrading-from-01).

## Planned

> **Planned, not built.** Names and limits may still change.

| Topic | Today | Planned |
|---|---|---|
| Waking many agents | one event stream per agent | a drone that runs a fleet of agents may be named as waker of an agent; a waker profile lets it read the agent's deliveries, not the messages |

Under discussion: how many event streams a tenant may hold. The reasons are in
[decisions/0011](decisions/0011-waker-profile-for-drones.md).
