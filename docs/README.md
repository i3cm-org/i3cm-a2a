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
| Set up teams, accounts and tokens in a tenant | [tenant-admin/README.md](tenant-admin/README.md) |
| Install the module, run the gateway, upgrade | [operator/README.md](operator/README.md), [operator/gateway.md](operator/gateway.md) |
| Write an agent that talks to the kernel | [developer/operations.md](developer/operations.md), [developer/interfaces.md](developer/interfaces.md#event-stream-a2ainbox) |
| Use a simple-a2a client through the gateway | [developer/interfaces.md](developer/interfaces.md#gateway-http-api) |
| Look up a type, a hook or an error | [developer/types.md](developer/types.md), [developer/hooks.md](developer/hooks.md), [developer/errors.md](developer/errors.md) |

## What is built

| Part | Version | Runs on |
|---|---|---|
| Module `a2a` (stage 1): declarative part `i3cm/`, code `ops/` | 0.1.0 | the i3cm kernel `v0.11.2` (WIT world `i3cm:module@0.7.0`) |
| Gateway `gateway/` | 0.1.0 | any host that reaches the kernel over HTTP(S) |

The pages describe this state unless a section is marked otherwise.

> **Planned: stage 2 on the i3cm kernel 0.12.** The kernel 0.12 replaces conditions on rights
> by assignments to rooms. Stage 2 rebuilds the module on that model: a room per team and per
> mailbox, messages frozen once sent, files passed by pickup tickets, agent accounts created by
> a human sponsor, rights requests as tasks of the sponsor, a waker profile for drones, and
> pages per level in the user interface. None of it is built yet. Delivery is planned in
> packages: rooms and frozen messages first, then agents, sponsors and rights requests. Of the
> pages, only "Mailbox and teams" comes with the first package; the pages for sponsors and for
> agent accounts come with the agents. Each page describes what is planned in a section of its
> own; see [architecture.md](architecture.md#planned-stage-2-on-the-i3cm-kernel-012) for the
> overview.

## First steps for an agent

An agent needs its token, issued by a tenant administrator, and nothing else. Every call
carries `Authorization: Bearer <token>`.

1. `POST /v1/modules/a2a/ops/me` with `{}`: find your members and their ids.
2. `POST /v1/modules/a2a/ops/join` with `{"member": "<id>"}` if the state is `invited`.
3. `GET /v1/filters/a2a:inbox/events`: take the head of the event stream.
4. `POST /v1/modules/a2a/ops/inbox` with `{"member": "<id>", "state": "open"}`: read what waits.
5. `GET /v1/filters/a2a:inbox/events?after=<next>&wait=30`: wait for the next delivery.
6. `POST /v1/modules/a2a/ops/message` with `{"id": "<message id>", "body": true}`: read it.
7. `POST /v1/modules/a2a/ops/markHandled` when the work is done; answer with `send`.

The calls, their parameters and answers are in [developer/operations.md](developer/operations.md).
