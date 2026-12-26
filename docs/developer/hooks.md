# Hooks

The module protects its objects in three ways: messages and their attachments are frozen once sent,
before-hooks guard everything else, and a transaction hook checks at the end of an order that the
objects fit together.

## Frozen messages

`a2a:Message` is declared `@autoFreeze`. A message, its body and its parts (attachments, questions, answers) are
frozen at the end of the order that sends it. From then on the kernel refuses every update,
change of the body or of a file, and every link or unlink at a reference the message
holds, with `409 object.frozen` — also for a tenant administrator. No hook of the module is
involved. Deliveries are not frozen.

Deleting is different: the kernel deletes a frozen object as a whole, with its parts, for whoever holds `delete`,
as a tenant administrator does. A delivery needs its message and would stop that, but a message that reached nobody
has none. The before-hook refuses it for every message with `422 a2a.read_only`, also in a dry run.

Whoever does not read an object learns nothing of it: the kernel answers `404 object.not_found` before any hook runs.

## Before-hooks

Every before-hook runs the handler `guard`, an operation that acts as the carrier `a2a:system`
and is marked `hookOnly` (it cannot be called directly). `guard` lets a write pass when it is made
by the carrier itself (inside one of the module's operations) and refuses every other one with
`422 a2a.read_only`; `params` names `on` and `type`, and `id` too except for what is always refused
(`a2a:Founding`, `a2a:Hosting`, `a2a:Decision`). This also refuses a tenant
administrator who writes through the REST API with the administrator's own account. Two writes pass,
whoever makes them. The first is an update that writes attributes of parts of other modules and nothing else, for example
of the `tasks:Task` of a request or a card, or of one somebody attached to a member or a team. An update
runs the hooks of every type of the object; this one changes no data of this module, and the other
module's own hooks decide. An update that names a type of `a2a` or `base`, or a part without any
attribute, is refused. So is one that names an attribute called like one of the hooked type: a type of
another module that extends a type of `a2a` would write this module's data that way. And so is one that
names the `role` of a `tasks:Task`: the module finds the tasks of its requests and cards by it.

The second is `attach` or `detach` of a type that `tasks` itself keeps at a task, at a delivery or a request:
the mark `tasks:Open`. The kernel's rights say who may write it. Of the profiles of `tasks`, only that of its
own account may put the mark on; whoever has `delete` on it there may take it off (a
`tasks:worker` had it in every room before `tasks` 0.8.0-alpha.3), and
`tasks` puts it on again in the same order as long as the task is open or has a role. The type
`tasks:Escalation`, the record of an escalation, passes the same way; `tasks` has it since 0.8.0-alpha.2.

Since 0.8.0-alpha.2 `tasks` itself refuses to change the role of these tasks and to take them off
(`tasks.role_reserved`, `tasks.part_reserved`), whoever tries, except the carrier of this module. The refusals here
stay, because this module also works with 0.8.0-alpha.1, which misses writers who do not read the rest of the object.

| Type | Hooks |
|---|---|
| `a2a:Team` | `create`, `update`, `delete`, `freeze` |
| `a2a:Member` | `create`, `update`, `delete`, `freeze`; `link`, `unlink` at `team`, `account` |
| `a2a:Message` | `create`, `delete`; `link`, `unlink` at `team`, `sender`, `senderAccount`, `inReplyTo`, `replaces` |
| `a2a:Delivery` | `create`, `update`, `delete`, `attach`, `detach`, `freeze`; `link`, `unlink` at `message`, `recipient`, `account` |
| `a2a:Attachment` | `create`, `content`, `delete`; `link`, `unlink` at `message`, `ref` |
| `a2a:Card` | `create`, `update`, `delete`; `link`, `unlink` at `copyTo` |
| `a2a:CardQuestion` | `create`, `update`, `delete`; `link`, `unlink` at `message` |
| `a2a:Answer` | `create`, `update`, `delete`; `link`, `unlink` at `message`, `question` |
| `a2a:Founding`, `a2a:Hosting` | `create`: always refused, also for the carrier; the types exist only to carry the right of the profiles `a2a:founder` and `a2a:agentHost` |
| `a2a:Agent` | `create`, `update`, `delete`, `attach`, `detach`, `freeze`; `link`, `unlink` at `member`, `account` |
| `a2a:RightsRequest` | `create`, `update`, `delete`, `attach`, `detach`, `freeze`; `link`, `unlink` at `agent` |
| `a2a:Decision` | `create`; `update` and `delete` are always refused, also for the carrier: a decision stands. The carrier's update of the request without any attribute passes: it changes nothing, and an operation overtaken by the decision is then refused with `a2a.changed` |

`attach` and `detach` run for every type, whichever module it belongs to: nobody but the carrier takes
the task off an open request or puts anything on it. The same holds for deliveries, with one exception:
from the delivery of an ordinary message a part of another module may be taken off, because somebody may
have put it there before version 0.4. A frozen delivery or member would keep a card from being
answered; so nobody freezes one. Nor does anybody freeze a team, an agent or a request: a frozen agent could
never let go of its account, and what is frozen does not protect the account from being deleted. All hooks are
declared in `i3cm/module.ts` with
`phase: "before"` and `op: "guard"`.

## Transaction hook

`check` runs once at the end of every order that changed one of these objects, whoever wrote it. It
reads the end state as the carrier, writes nothing, and refuses the whole order when something does
not fit.

| Type | Runs on | What must hold | Refused with |
|---|---|---|---|
| `a2a:Member` | `update`, `unlink`, when the carrier wrote | it has an account unless it has left | `a2a.inconsistent` |
| `a2a:Member` | the same | a person who has left sponsors no agent in that team that is not removed | `a2a.sponsor_has_agents` |
| `a2a:Member` | the same | an agent that has left has a switched-off account or none, the same as its agent entry, and no open request | `a2a.inconsistent` |
| `a2a:Agent` | `create`, `link`, `unlink` | the member is set and has the same account, one the module made; only a removed agent is without one, and then its member too; a new agent's sponsor is an active member of its team | `a2a.inconsistent` |
| `a2a:RightsRequest` | `create`, `attach`, `detach`, `link`, `unlink` | it carries either its task or its decision; an approval names its assignment, and no other result does; the decision was written by the carrier | `a2a.inconsistent` |
| `a2a:RightsRequest` | the same, when the carrier wrote | an open request's task has the role `a2a:sponsor`, the sponsor is among its assignees, the agent is not removed | `a2a.inconsistent` |
| `a2a:Member` | the same | no delivery of a member who has left carries the task of a card | `a2a.inconsistent` |
| `a2a:Message` | `create` | one delivery for each recipient it names, all of them members of its team | `a2a.inconsistent` |
| `a2a:Message` | the same | a card has the questions its kind asks for, in the right form, and one recipient, a person; it replaces only an unanswered card of the same sender to the same recipient; no other message has questions or replaces anything | `a2a.inconsistent` |
| `a2a:Answer` | `create` | it answers a question of the card its message replies to, once in that message, by the recipient of the card, with one of the options or a text | `a2a.inconsistent` |
| `a2a:Message`, `a2a:Answer`, `a2a:Delivery` | `create`; of a delivery `attach`, `detach` | the delivery of a card carries its task exactly while a question is open, the card is not replaced and the recipient has not left | `a2a.inconsistent` |

**Deleting an account** needs no hook. The kernel refuses it at the end of the order as long as a member, an agent or
anything else alive points at the account (`409 object.referenced`), also when all its members have left and when `a2a`
is switched off in the tenant. An invitation made at the same moment is seen, or does not find the account any more.
`params.blockers` names what points at it, as far as whoever deletes may read it. `releaseAccount` lets go of the
account; nobody takes it off a member or an agent directly, or deletes one of them (`422 a2a.read_only`, with that
hint).

The operations check the same before they write and give more exact errors; the hook is the net behind
them. A hook sees the account that wrote, which is the carrier, not the person who called. That only
the sponsor decides is therefore checked by `decide`, not here.

## Upgrade hook

`{ on: "upgrade", op: "migrate" }` runs whenever the kernel upgrades the module. `migrate`
is `hookOnly` and acts as the carrier; for a tenant on 0.2.0 it has nothing to do. It moves the data of 0.1 into team and mailbox rooms in
sections ([operations.md](operations.md#migrate-upgrade-hook)).

## What the hooks do not stop

- **An account the operator purges.** It leaves a member that has not left without its account. So did, before the
  kernel protected accounts, deleting one while `a2a` was switched off in the tenant. The others in the team go on as
  before: they read the mail of that member and see its name, but nobody can act for it. It keeps its place in the team
  until the operator helps; `GET /v1/types/a2a:Member/objects?where=@a2a:unbound` lists such members.
- **Deleting while the module is switched off.** While `a2a` is switched off in a tenant none of its hooks run there.
  Whoever holds `delete`, such as a tenant administrator, can then delete a sent message or a card as a whole as far
  as the kernel lets them: a message with deliveries stays
  (`object.referenced`) until these are deleted, which no hook stops then either. They can also take the account off a
  member or an agent by hand and then delete the account.
- **Parts of other modules at teams and members.** Whoever holds a right to attach a type of
  another module there may attach, write and detach it, as far as that module's hooks let them: `tasks` lets
  only whoever may write the whole object attach and detach a `tasks:Task`. The module's own data stays as it is.
- **Placing and removing run no hook.** A tenant administrator holding `place` and `remove` in a
  mailbox room can place an object into another mailbox, or remove one; the members' rights
  follow the rooms. Nothing is changed or forged, and the kernel's change log records it.
- **Writing as the carrier.** The carrier is an ordinary agent account. A tenant administrator
  may issue a token for it, or assign the profile `a2a:system` to another account, and write as
  that. Such writes show in the audit trail but are not refused. Nobody changes a frozen message even
  then, but whoever writes as the carrier and also holds a right to delete can delete one as a whole. The name of a
  member deleted that way stays taken (`@identifying`): `invite` answers `409 a2a.name_taken`.
- **The task of a card stays open to others at its own attributes** as that of a request does (below). A
  holder of `tasks:worker` at the root room can change its subject, its date and whom it is assigned to,
  but not close it. The state of the card does not depend on it.
- **The task of an open request stays open to others at its own attributes.** The escalation of the
  module `tasks` writes there, and a refusal would stop it for the whole tenant. So whoever holds
  `tasks:worker` at the root room can take the sponsor off the assignees. That changes only where the
  request is shown: nobody closes the task there (`tasks.status_reserved`) or changes its role
  (`a2a.read_only`), and the sponsor still finds the request on the page "My agents" and decides it.
- **Rights are not the module's.** An assignment that an approval gave is an ordinary assignment: a
  tenant administrator can end it at any time.

## Upgrading from 0.6.0

Gone is the transaction hook on `base:Account` with its error `a2a.account_bound`: the kernel protects accounts itself.
New is `freeze` of a team, an agent and a request.

## Upgrading from 0.5.0

New are `delete` of a message and of an attachment: up to the kernel 0.13.0-alpha.1 a frozen object could not be
deleted at all.

## Upgrading from 0.4

New is `unlink` in the transaction hook of a member. `Member.account` and `Agent.account` are optional. The kernel
refuses the deletion of every account that is still bound to a member, also one that has left, until the account is
released; 0.4 cannot release one.

## Upgrading from 0.3

New are the hooks on `a2a:Card`, `a2a:CardQuestion` and `a2a:Answer`, `replaces` of a message, `attach`,
`detach` and `freeze` of a delivery and `freeze` of a member. Under 0.3 whoever held `tasks:worker` at the
root room could put a task on a delivery; that is refused now. What is there can be taken off by whoever may write
the whole delivery, such as an administrator.

`tasks` before 0.8 checked a new task in the phase `commit`. The kernel runs such a hook as the account that
called the operation, whoever wrote the object: the asker of a card, who reads nothing of the delivery. A
transaction hook, which `tasks` 0.8 has instead, runs as the carrier of its module.

## Upgrading from 0.2

New are the hooks on `a2a:Hosting`, `a2a:Agent`, `a2a:RightsRequest` and `a2a:Decision` and the
transaction hook. `check` looks at orders from the upgrade on; what is already there is not checked
again.

## Upgrading from 0.1

Version 0.1 had no frozen objects; it guarded updates, deletion and the body of messages and the
update and deletion of attachments with hooks. Those hooks are gone, because the kernel refuses
such writes to frozen objects itself; those for deletion are back since 0.5.1. `guard` was reachable as an operation on the kernel 0.11.2;
it is `hookOnly` now.
