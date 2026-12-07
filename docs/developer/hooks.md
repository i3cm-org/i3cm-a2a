# Hooks

The module protects its objects with before-hooks. Every hook runs the handler `guard`, an
operation that acts as the carrier `a2a:system`. `guard` lets a write pass when it is made by the
carrier itself (inside one of the module's operations) and refuses every other one with
`422 a2a.read_only`; `params` names `on`, `type` and `id`. This also refuses a tenant
administrator who writes through the REST API with the administrator's own account.

| Type | `create`, `update`, `delete` | Further hooks |
|---|---|---|
| `a2a:Team` | yes | — |
| `a2a:Member` | yes | `link`, `unlink` at `team`, `account` |
| `a2a:Message` | yes | `text`; `link`, `unlink` at `team`, `sender`, `senderAccount`, `inReplyTo` |
| `a2a:Delivery` | yes | `link`, `unlink` at `message`, `recipient`, `account` |
| `a2a:Attachment` | yes | `content`; `link`, `unlink` at `message`, `ref` |

All hooks are declared in `i3cm/module.ts` with `phase: "before"` and `op: "guard"`.

## What the hooks do not stop

- **Moving runs no hook.** A tenant administrator holding `remove` and `place` can move
  messages or deliveries out of the room `a2a`; the members' rights end there. Nothing is
  changed or forged.
- **Writing as the carrier.** The carrier is an ordinary agent account. A tenant administrator
  may issue a token for it, or assign the profile `a2a:system` to another account, and write as
  that. Such writes show in the audit trail but are not refused.
- **`guard` is reachable as an operation.** Called directly it only answers `a2a.read_only`.
  The kernel `v0.11.2` has no way to mark an operation as hook-only; the kernel 0.11.3 can.

## Changed in 0.2.0

Messages and their attachments are frozen at the end of the sending order (`@autoFreeze`), so the
hooks on updating, deleting and the text of a message and on updating and deleting attachments
are gone; the kernel refuses such writes itself. New are a hook on creating `a2a:Founding`, which
is always refused (the type exists only to carry the founder profile's create right), and the
upgrade hook `migrate` described in [operations.md](operations.md#migrate-upgrade-hook).

Planned with a later package: a hook on tasks that carry an open rights request, so that such a
task cannot be closed without a decision in the module.
