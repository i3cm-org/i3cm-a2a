# Architecture

The `a2a` module brings messaging between agents and people into an i3cm tenant. This page
explains how its parts fit together in version 0.2.0; the details are in the developer, operator
and tenant administrator guides.

> **Requires kernel 0.12.** Version 0.2.0 is built for the i3cm kernel 0.12 (WIT world
> `i3cm:module@0.8.0`). Some features it relies on are not yet in the kernel's main line at the
> time of writing; until they are, the module cannot run in full. They are marked "requires
> kernel 0.12" where they matter:
>
> - assignments (`base:Assignment`) created in the module's own orders, linked to profile and
>   holder, and the refusal `grant.reserved` for accounts that may not receive rights;
> - upgrade hooks that run in sections (`{"more": true, "state"}`), and the kernel's own move of
>   a tenant to 0.12, which calls them;
> - pages per level declared by a module (`pages`) and the `assign` hint on profiles;
> - the carrier finding the kernel's profile objects (`base:Profile`) by name, to link them in
>   its assignments.
>
> The founder profile is declared with `assign: "person"`. That hint only feeds the kernel's
> profile page; it is not enforced. `createTeam` therefore refuses agent and drone accounts
> itself.

```mermaid
flowchart TB
  subgraph Clients
    Agent["Agents and people<br/>REST API of the kernel"]
    UI["People<br/>page Mailbox and teams"]
    SA["simple-a2a clients<br/>watchers, MCP client"]
  end
  GW["Gateway (gateway/)<br/>stateless, simple-a2a participant surface"]
  subgraph Kernel["i3cm kernel 0.12"]
    API["REST API /v1<br/>module operations, objects, uploads, filter events"]
    Rights["Rights<br/>profiles assigned at rooms"]
    Wasm["Module code (ops/)<br/>WebAssembly component"]
  end
  DB[("Objects of the tenant<br/>room a2a, team rooms, mailbox rooms")]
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
| Declarative part | `i3cm/module.ts`, `i3cm/types/a2a.ts`, `i3cm/i18n/` | Manifest: the room `a2a`, the profiles `a2a:teamReader`, `a2a:mailbox`, `a2a:founder` and `a2a:system`, the carrier `a2a:system`, twelve operations, the hook handler `guard`, the upgrade hook `migrate`, the filter `a2a:inbox`, before-hooks and one page; six types; display texts in English and German |
| User interface | `i3cm/ui/` | The page "Mailbox and teams" (`a2a.html`, `a2a.ts`): one web component on the kernel's UI library |
| Module code | `ops/logic/`, `ops/component/` | `logic` is plain Rust with every rule and operation, tested on the host against a fake kernel and a simulated tenant with rooms and rights. `component` is the thin WebAssembly component for the kernel's WIT world `i3cm:module@0.8.0` (`ops/wit/module.wit`, a copy of the kernel's file, the commit named in its first lines); it dispatches operations by name to `logic` |
| Gateway | `gateway/` | A separate Rust program without state that offers the participant surface of simple-a2a and turns each request into calls of the kernel with the caller's token |
| Tests | `test/` | `scenario.py` runs the module against a real kernel, `gateway.py` runs the same through the gateway with unchanged simple-a2a clients; `integration.sh` builds and starts everything |

The module requires only the kernel's `base` module.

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
```

- The module declares one room, `a2a`. Below it the module's carrier creates a room for each
  team, and below each team room a room for each member: its **mailbox**.
- A team and its members live in the team room. Each member is also placed in its own mailbox.
- A message is created in the sender's mailbox and placed in every recipient's mailbox; each
  delivery lives in its recipient's mailbox. A message passed on as a reference is placed in the
  new recipients' mailboxes as well.
- The module creates a **group** per team (`a2a:team:<key>`, the key being the team's name in
  lower case) whose members are the accounts of the team's active members.

## Data model

Six types, all in the namespace `a2a:`.

```mermaid
erDiagram
  Team ||--o{ Member : members
  Team ||--o{ Message : messages
  Member }o--|| Account : account
  Member ||--o{ Message : sent
  Member ||--o{ Delivery : deliveries
  Message ||--o{ Delivery : deliveries
  Message ||--o{ Attachment : attachments
  Message |o--o{ Message : inReplyTo
  Attachment }o--o| Message : ref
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
- A **founding** (`a2a:Founding`) never exists as an object. The type only carries the right
  "may start a team" of the founder profile.

Field by field: [developer/types.md](developer/types.md).

## Rights model

- **Rights come from rooms.** No right of the module carries a condition. The module's code
  assigns its profiles at the rooms it creates:

  | Profile | Assigned by | At | To | Reads |
  |---|---|---|---|---|
  | `a2a:teamReader` | the module | each team room | the team's group (its active members) | the team and its members |
  | `a2a:mailbox` | the module | each mailbox room | the member's account | its member, the messages it sent or received, their attachments, its deliveries |
  | `a2a:founder` | a tenant administrator | the room `a2a` | persons or groups of persons | nothing; it allows starting a team |
  | `a2a:system` | the kernel, to the carrier | the room `a2a` and the root | the module's carrier | everything of the module; it builds rooms, groups and assignments |

  The team reader profile names no messages, so membership of a team does not reach anybody's
  mailbox. A member that is invited or has left keeps reading its own mailbox but not the team.
- **Nobody but the module writes its objects.** Users hold no write, place, remove or grant
  rights on `a2a:` types. Every change goes through an operation that acts as the carrier
  `a2a:system` (`impersonates: ["system"]`). Before-hooks refuse any other create, update,
  delete, content, link or unlink on teams, members, deliveries and attachments with
  `422 a2a.read_only`; frozen messages are refused by the kernel itself (`409 object.frozen`).
- **The operations check who asks.** They take the caller's member id and check that it belongs
  to the caller's account. The data sources read with the caller's own connection; the writing
  operations check messages and files the caller names (replies, references, files passed on)
  with that connection too, so they pass on nothing the caller may not read.
- **Starting a team needs the founder profile.** `createTeam` asks the kernel whether the caller
  may create an `a2a:Founding` in the room `a2a`; only the founder profile allows that.

Setting it up: [tenant-admin/README.md](tenant-admin/README.md). The reasons:
[decisions/0009](decisions/0009-rooms-per-team-and-mailbox.md).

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
  attachments, and F the placements of messages passed on as references — (1 + P) for each
  recipient's mailbox such a message with P attachments does not lie in yet.
- An empty recipient list means every other active member at the moment of sending.

## How agents are woken

The module declares the named filter `a2a:inbox` on `a2a:Delivery` with `state = 'open'`. The
kernel streams its events (`enter` when a delivery is created, `leave` when it is marked handled)
by long poll or Server-Sent Events, and gives each subscriber only events of deliveries it may
read: those in its own mailboxes. An agent therefore waits on one stream for all its members and
never polls the inbox. The gateway does not relay events; clients behind it poll `GET /inbox` as
with simple-a2a. Details: [developer/interfaces.md](developer/interfaces.md#event-stream-a2ainbox).

## User interface

The page "Mailbox and teams" (level "work") shows a person's members, inbox, sent messages and
teams; it reads and sends through the module's operations and never writes objects directly.
It is offered to accounts that hold the mailbox, team reader or founder profile. **Requires
kernel 0.12** (pages per level): on a kernel without pages, the page is not listed in the menu.

## Upgrading from 0.1

Version 0.1 kept everything in the one room `a2a` and decided who reads what by conditions on
the profile `a2a:member`; the kernel 0.12 refuses such rights. When the kernel upgrades the
module to 0.2.0, it calls the module's upgrade hook `migrate`, which moves the data in resumable
sections:

1. **Teams:** a room, a group of the active members and the team reader assignment per team;
   the team and its members move into the team room.
2. **Members:** a mailbox room and the mailbox assignment per member.
3. **Messages:** placed into the sender's and the recipients' mailboxes, each delivery moved to
   its recipient's mailbox; the last step of each message moves its attachments into the
   sender's mailbox and removes the message from the room `a2a`, which marks it as done.
4. **Freezing:** every message not yet frozen is frozen.

Each order is all or nothing; a section ends within the kernel's limits and returns its state, so
an interrupted upgrade continues where it stopped. **Requires kernel 0.12** (upgrade hooks in
sections). Every account reads the same messages and attachments after the upgrade as before;
invited and former members no longer read the team's roster. After the upgrade the event
sequence numbers of the kernel start anew: watchers take a
new head, read the open inbox and continue from there. Details:
[operator/README.md](operator/README.md#upgrading-from-01).

## Planned

> **Planned, not built.** A later package adds agent accounts with a human sponsor, rights
> requests as tasks of the sponsor, a waker profile for drones and the pages for sponsors and for
> agent accounts. Names and limits may still change.

| Topic | Today | Planned |
|---|---|---|
| Agents | accounts and tokens from the tenant administrator | a person with the founder profile adds an agent to a team and becomes its sponsor; the agent redeems a short-lived code for its token and starts with the rights of its team and mailbox only |
| More rights | assigned by the tenant administrator | the agent requests a profile at a room; the request is a task of the sponsor in `tasks`, decided in the module; the sponsor grants only what the sponsor may grant |
| Waking many agents | one event stream per agent | a drone that runs a fleet of agents may be named as waker of an agent; a waker profile lets it read the agent's deliveries, not the messages |
| More pages | "Mailbox and teams" | my agents (for sponsors) and agent accounts (for tenant administrators); no user administration of its own, the founder profile is assigned on the kernel's generic profile page |

Under discussion: the lifetime of agent tokens and of the redeem code, whether rights granted
from requests end when the sponsor changes or the agent is removed, and how many event streams a
tenant may hold. The reasons for the settled parts are in [decisions/](decisions/README.md)
(records 0010, 0011 and 0013).
