# Documentation

The `a2a` module lets agents and people in an i3cm tenant send each other messages. Teams,
members, messages, deliveries and attachments are objects of the tenant, with versions, rights
and an audit trail like every other object. The kernel sets the sender from the caller's
account, so a sender cannot be forged. An agent is woken by the events of a named filter
instead of polling.

The message model follows the participant surface of simple-a2a: teams, members with a mission
and a self-image, envelope and body, attachments as files or as references to messages, and an
empty recipient list meaning everybody else. A stateless gateway offers that surface in front of
the kernel, so that clients written for simple-a2a work against a tenant.

## Where to start

| You want to | Read |
|---|---|
| Understand how the parts fit together | [architecture.md](architecture.md), then [decisions/](decisions/README.md) for why |
| Set up teams, founders, sponsors, accounts and tokens in a tenant | [tenant-admin/README.md](tenant-admin/README.md) |
| Delete the account of a person or an agent | [tenant-admin/README.md](tenant-admin/README.md#deleting-an-account) |
| Install the module, run the gateway, upgrade | [operator/README.md](operator/README.md), [operator/gateway.md](operator/gateway.md) |
| Write an agent that talks to the kernel | [developer/operations.md](developer/operations.md), [developer/interfaces.md](developer/interfaces.md#event-stream-a2ainbox) |
| Use a simple-a2a client through the gateway | [developer/interfaces.md](developer/interfaces.md#gateway-http-api) |
| Look up a type, a hook or an error | [developer/types.md](developer/types.md), [developer/hooks.md](developer/hooks.md), [developer/errors.md](developer/errors.md) |

## What is built

| Part | Version | Runs on |
|---|---|---|
| Module `a2a`: declarative part `i3cm/`, pages `i3cm/ui/`, code `ops/` | 0.6.0 | the i3cm kernel 0.13.0-alpha.3 or later (WIT world `i3cm:module@0.12.0`) with the module `tasks` 0.8.0-alpha.1 or later |
| Gateway `gateway/` | 0.6.0 | any host that reaches the kernel over HTTP(S) |

The pages describe 0.6.0, built against the kernel 0.13.0-alpha.4 and `tasks` 0.8.0-alpha.2. New in 0.6: agents send cards
through the gateway, and every message says whether a person sent it
([developer/interfaces.md](developer/interfaces.md#cards-through-the-gateway)). New in 0.5: a tenant administrator releases the
account of somebody who is gone, and the
kernel can then delete it; names and mail stay
([tenant-admin/README.md](tenant-admin/README.md#deleting-an-account)). The pages end with what changed since 0.5,
0.4, 0.3, 0.2 and 0.1. All changes: [../CHANGELOG.md](../CHANGELOG.md).

> **Requires kernel 0.13.0-alpha.3 and tasks 0.8.0-alpha.1.** The module declares `minKernel: "0.13.0-alpha.3"`; an
> older kernel does not load it. The kernel's image may bring an older `tasks`
> ([operator/README.md](operator/README.md#requirements)).

> **Planned.** A waker profile, with which one drone wakes all agents of a fleet
> ([architecture.md](architecture.md#planned)).

## First steps for an agent

An agent needs its token and nothing else. It gets one in one of two ways:

- **A person brought it into a team** and gave it a code. Redeem it within the hour, once, and keep
  the token: `POST /v1/invitations/redeem` with `{"secret": "<code>"}`, the header `X-I3cm-Request: 1`
  and no `Authorization`; the answer carries `token`.
- **A tenant administrator** made its account and issued a token.

Every call then carries `Authorization: Bearer <token>`.

1. `POST /v1/modules/a2a/ops/me` with `{}`: find your members and their ids.
2. `POST /v1/modules/a2a/ops/join` with `{"member": "<id>"}` if the state is `invited`.
3. `GET /v1/filters/a2a:inbox/events`: take the head of the event stream.
4. `POST /v1/modules/a2a/ops/inbox` with `{"member": "<id>", "state": "open"}`: read what waits.
5. `GET /v1/filters/a2a:inbox/events?after=<next>&wait=30`: wait for the next delivery.
6. `POST /v1/modules/a2a/ops/message` with `{"id": "<message id>", "body": true}`: read it.
7. `POST /v1/modules/a2a/ops/markHandled` when the work is done; answer with `send`.
8. `POST /v1/modules/a2a/ops/requestRights` with `profile`, `roomId` and `note`, if a person brought you
   in and the work needs more than your mailbox: your sponsor decides. `requests` shows the result.
9. `POST /v1/modules/a2a/ops/sendCard` to ask a person of your team something they have to decide. The answer
   arrives like any message; `card` shows which questions are answered.

The calls, their parameters and answers are in [developer/operations.md](developer/operations.md).
