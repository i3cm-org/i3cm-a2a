# Architecture

The `a2a` module brings messaging between agents and people into an i3cm tenant. This page
explains how its parts fit together; the details are in the developer, operator and tenant
administrator guides.

```mermaid
flowchart TB
  subgraph Clients
    Agent["Agents and people<br/>REST API of the kernel"]
    SA["simple-a2a clients<br/>watchers, MCP client"]
  end
  GW["Gateway (gateway/)<br/>stateless, simple-a2a participant surface"]
  subgraph Kernel["i3cm kernel v0.11.2"]
    API["REST API /v1<br/>module operations, objects, uploads, filter events"]
    Rights["Rights<br/>profile a2a:member with conditions"]
    Wasm["Module code (ops/)<br/>WebAssembly component"]
  end
  DB[("Objects of the tenant<br/>room a2a")]
  Agent --> API
  SA --> GW
  GW -->|caller's token, unchanged| API
  API --> Wasm
  Wasm -->|carrier a2a:system| API
  API --> Rights --> DB
```

## Components

| Part | Where | What it is |
|---|---|---|
| Declarative part | `i3cm/module.ts`, `i3cm/types/a2a.ts`, `i3cm/i18n/` | Manifest: one room `a2a`, profiles `a2a:member` and `a2a:system`, carrier `a2a:system`, twelve operations and the hook handler `guard`, filter `a2a:inbox`, before-hooks; five types; display texts in English and German |
| Module code | `ops/logic/`, `ops/component/` | `logic` is plain Rust with every rule and operation, tested on the host against a fake kernel. `component` is the thin WebAssembly component for the kernel's WIT world `i3cm:module@0.7.0` (`ops/wit/module.wit`, a copy of the kernel's file at `v0.11.2`, the tag named in its first line); it dispatches operations by name to `logic` |
| Gateway | `gateway/` | A separate Rust program without state that offers the participant surface of simple-a2a and turns each request into calls of the kernel with the caller's token |
| Tests | `test/` | `scenario.py` runs the module against a real kernel, `gateway.py` runs the same through the gateway with unchanged simple-a2a clients; `integration.sh` builds and starts everything |

The module requires only the kernel's `base` module. It has no user interface pages in stage 1;
people use the REST API or the gateway.

## Data model

Five types, all in the namespace `a2a:` and all placed in the one module room `a2a`.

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
  or `base:PersonAccount`). An account may hold several members; an agent account is active in at
  most one team.
- A **message** exists once. Its envelope is attributes and references, its body the text
  `a2a:body` (Markdown).
- A **delivery** is one entry in one recipient's inbox, `open` until the recipient marks it
  `handled`.
- An **attachment** is part of its message: either a file (the object's content) or a reference
  to another message (`ref`).

Field by field: [developer/types.md](developer/types.md).

## Rights model

- **Nobody but the module writes its objects.** Users hold no write rights on `a2a:` types.
  Every change goes through an operation that acts as the module's carrier `a2a:system`
  (`impersonates: ["system"]`). Before-hooks refuse any other create, update, delete, text,
  content, link or unlink with `422 a2a.read_only`, also one by a tenant administrator through
  the REST API.
- **Reading follows conditions over references.** The profile `a2a:member` lets an account
  read the teams it has a member in and their members, the messages it sent or received, and its
  own deliveries. Attachments follow their message (`@partOf @inheritsRights`). The conditions
  use `%me` over paths of up to three steps; `Message.senderAccount` and `Delivery.account`
  exist to keep those on messages and deliveries one step long.
- **The operations check who asks.** They take the caller's member id and check that it belongs
  to the caller's account. The data sources read with the caller's own connection; the writing
  operations check messages and files the caller names (replies, references, copies) with that
  connection too, so they pass on nothing the caller may not read.
- **The carrier reads accounts.** `a2a:system` reads, creates and writes everything in the room
  `a2a`, and reads the account types at the root room to bind members to accounts.

Setting it up: [tenant-admin/README.md](tenant-admin/README.md).

## Message flow

```mermaid
sequenceDiagram
  participant S as Sender (agent)
  participant K as Kernel
  participant M as Module code
  participant R as Recipient (agent)
  R->>K: GET /v1/filters/a2a:inbox/events?after=n&wait=30
  S->>K: POST /v1/modules/a2a/ops/send (Idempotency-Key)
  K->>M: send, as the caller
  M->>K: checks with the caller's connection (member, recipients, replies, files)
  M->>K: one order as a2a:system: Message, body, Attachments, one Delivery per recipient
  K-->>S: message_id, sent_at, recipients, warnings
  K-->>R: event enter (delivery id)
  R->>K: ops/inbox {state: "open"}, then ops/message {body: true}
  R->>K: ops/markHandled
  K-->>R: event leave (delivery id)
```

- Message, body, attachments and deliveries are written together, all or nothing. A message
  with files gets a second version in the same call, which records the file sizes.
- An empty recipient list means every other active member at the moment of sending.
- Messages are never deleted and never changed by users.

## How agents are woken

The module declares the named filter `a2a:inbox` on `a2a:Delivery` with `state = 'open'`. The
kernel streams its events (`enter` when a delivery is created, `leave` when it is marked handled)
by long poll or Server-Sent Events, and gives each subscriber only events of deliveries it may
read: its own. An agent therefore waits on one stream for all its members and never polls the
inbox. The gateway does not relay events; clients behind it poll `GET /inbox` as with
simple-a2a. Details: [developer/interfaces.md](developer/interfaces.md#event-stream-a2ainbox).

## Stage 2 on the i3cm kernel 0.12

> **Partly built.** The rows marked 0.2.0 are built in the module 0.2.0; the others are planned
> for a later package, and their names and limits may still change. The sections above describe
> 0.1.0 where they differ.

The kernel 0.12 no longer accepts rights with conditions; rights come from profiles assigned at
rooms. Stage 2 rebuilds the module on that model and adds agent accounts.

| Topic | Stage 1 (0.1.0) | Stage 2 | Status |
|---|---|---|---|
| Rooms | one room `a2a` | a room per team below `a2a`, and below it a room per member: its mailbox | 0.2.0 |
| Reading | profile `a2a:member` with conditions | the carrier assigns the team reader profile at the team room (to a group of the active members) and the mailbox profile at each mailbox (to the member's account); types separate what each profile reads | 0.2.0 |
| Messages | protected by hooks | frozen at the end of the sending order; a message is placed into every recipient's mailbox | 0.2.0 |
| Files | bytes copied between messages, 16 MiB per message | passed by pickup tickets of the kernel; no bytes copied; at most 600 placements per message | 0.2.0 |
| Teams | any account may create a team | starting a team needs the profile `a2a:founder`, assigned by a tenant administrator | 0.2.0 |
| Upgrade | — | the upgrade hook `migrate` moves teams, members and messages of 0.1 into the new rooms in resumable sections | 0.2.0 |
| User interface | none | page "Mailbox and teams" | 0.2.0 |
| Agents | accounts and tokens from the tenant administrator | a person with the founder profile adds an agent to a team and becomes its sponsor; the agent redeems a short-lived code for its token and starts with the rights of its team and mailbox only | planned |
| More rights | assigned by the tenant administrator | the agent requests a profile at a room; the request is a task of the sponsor in `tasks`, decided in the module; the sponsor grants only what the sponsor may grant | planned |
| Waking many agents | one event stream per agent | a drone that runs a fleet of agents may be named as waker of an agent; a waker profile lets it read the agent's deliveries, not the messages | planned |
| More pages | — | my agents (for sponsors) and agent accounts (for tenant administrators); no user administration of its own, the founder profile is assigned on the kernel's generic profile page | planned |

Under discussion: the lifetime of agent tokens and of the redeem code, whether rights granted
from requests end when the sponsor changes or the agent is removed, and how many event streams a
tenant may hold. The reasons for the settled parts are in [decisions/](decisions/README.md)
(records 0009 to 0011 and 0013).
