# 0017 — A request is a task until it is decided, and orders are checked at their end

- Status: accepted, built in 0.3.0
- Date: 2026-12-24

## Context

A request for rights must show among the sponsor's tasks, be decided exactly once, and never say
"approved" when no right was given. A state field beside a task would be a second truth.

## Decision

1. An open request carries the type `tasks:Task` itself; there is no task object beside it. When it is
   decided, the task is taken off and `a2a:Decision` put on in the same order. There is no state field.
2. The decision and the assignment it stands for are written in one operation. A decision is never
   changed; whether the right still exists says the assignment alone.
3. When the kernel refuses the assignment, nothing is written and the sponsor is told. The page then
   denies the request with a fixed reason, which the agent can tell from a refusal by choice.
4. The task cannot be closed in the module `tasks`, because the profile that is its role allows no
   writing. Its other attributes stay open to others, so that the escalation of that module works.
5. A transaction hook checks at the end of every order that members, agents, requests and messages fit
   together. The operations check first and give the exact errors; the hook is the net behind them.

## Alternatives considered

- **A task of its own that points to the request:** two objects that can disagree.
- **Denying a request automatically when the kernel refuses:** an operation that fails writes nothing;
  the sponsor should also see why.
- **Checking only in the operations:** an operation that forgets a case would go unnoticed.

## Consequences

The module needs a `tasks` that knows roles of tasks as profiles (0.7.0-alpha.11 or later; since 0.4.0 of this
module 0.8.0-alpha.1, see [0018](0018-a-card-is-a-message-and-a-task.md)). Whoever may
write tasks in the whole tenant can take the sponsor off the assignees; the request then shows only on
the page "My agents". The hook does not know the person who called, only the carrier: that the sponsor
decides is checked by the operation.
