# Hooks

The module protects its objects in two ways: messages and their attachments are frozen once sent,
and before-hooks guard everything else.

## Frozen messages

`a2a:Message` is declared `@autoFreeze`. A message, its body and its attachments (its parts) are
frozen at the end of the order that sends it. From then on the kernel refuses every update,
deletion, change of the body or of a file, and every link or unlink at a reference the message
holds, with `409 object.frozen` — also for a tenant administrator. No hook of the module is
involved. Deliveries are not frozen.

## Before-hooks

Every before-hook runs the handler `guard`, an operation that acts as the carrier `a2a:system`
and is marked `hookOnly` (it cannot be called directly). `guard` lets a write pass when it is made
by the carrier itself (inside one of the module's operations) and refuses every other one with
`422 a2a.read_only`; `params` names `on`, `type` and `id`. This also refuses a tenant
administrator who writes through the REST API with the administrator's own account.

| Type | Hooks |
|---|---|
| `a2a:Team` | `create`, `update`, `delete` |
| `a2a:Member` | `create`, `update`, `delete`; `link`, `unlink` at `team`, `account` |
| `a2a:Message` | `create`; `link`, `unlink` at `team`, `sender`, `senderAccount`, `inReplyTo` |
| `a2a:Delivery` | `create`, `update`, `delete`; `link`, `unlink` at `message`, `recipient`, `account` |
| `a2a:Attachment` | `create`, `content`; `link`, `unlink` at `message`, `ref` |
| `a2a:Founding` | `create`: always refused, also for the carrier; the type exists only to carry the founder profile's right |

All hooks are declared in `i3cm/module.ts` with `phase: "before"` and `op: "guard"`.

## Upgrade hook

`{ on: "upgrade", op: "migrate" }` runs when the kernel upgrades the module from 0.1. `migrate`
is `hookOnly` and acts as the carrier; it moves the data of 0.1 into team and mailbox rooms in
sections ([operations.md](operations.md#migrate-upgrade-hook)). **Requires kernel 0.12**
(upgrade hooks in sections).

## What the hooks do not stop

- **Placing and removing run no hook.** A tenant administrator holding `place` and `remove` in a
  mailbox room can place an object into another mailbox, or remove one; the members' rights
  follow the rooms. Nothing is changed or forged, and the kernel's change log records it.
- **Writing as the carrier.** The carrier is an ordinary agent account. A tenant administrator
  may issue a token for it, or assign the profile `a2a:system` to another account, and write as
  that. Such writes show in the audit trail but are not refused. Frozen messages stay frozen even
  then.

## Upgrading from 0.1

Version 0.1 had no frozen objects; it guarded updates, deletion and the body of messages and the
update and deletion of attachments with hooks. Those hooks are gone, because the kernel refuses
such writes to frozen objects itself. `guard` was reachable as an operation on the kernel 0.11.2;
it is `hookOnly` now.

## Planned

> **Planned, not built.** A hook on tasks that carry an open rights request, so that such a task
> cannot be closed without a decision in the module.
