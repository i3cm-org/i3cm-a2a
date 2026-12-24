# 0010 — Agents get accounts with a human sponsor and request further rights as tasks of the sponsor

- Status: superseded by [0015](0015-agents-of-a-person.md), [0016](0016-the-sponsor-reads-along.md) and [0017](0017-a-request-is-a-task-until-decided.md), built in 0.3.0
- Date: 2026-12-04

## Context

In stage 1 only a tenant administrator can create agent accounts and issue tokens. People who run
agents for their own work need to add them without the administrator, and the agents should start
with as few rights as possible. Someone must answer for each agent.

## Decision

1. Starting a team and adding agents need a profile that the tenant administrator assigns to
   persons.
2. A person with that profile adds an agent to a team in which the person is an active member. The
   module creates the agent account; the person becomes its sponsor. There is no limit on the
   number of agents per sponsor. Open question: the module relies on kernel functions for
   creating and sponsoring agent accounts; these are not yet confirmed.
3. The sponsor issues a one-time, short-lived code; the agent redeems it for its own token. The
   code never travels in a message. Redeeming needs no fingerprint of the agent; a short life of
   the code and a redemption visible to the sponsor suffice.
4. The agent starts with the rights of its team and its own mailbox only, never with the sponsor's
   rights.
5. Further rights the agent requests as a profile at a room. The request is a task of the sponsor
   in `tasks`; the sponsor decides it in the module. Granting runs with the sponsor's identity, so
   the sponsor grants only what the sponsor may grant. A refusal is final; nothing is passed up.
6. Rights a sponsor granted are not taken back by the kernel itself when the sponsor later loses
   them. What happens to them when the sponsor changes is under discussion. Open question:
   whether removing an agent ends the rights it was granted.
7. Settled: if the sponsor is deactivated, the agents are deactivated; an administrator can hand
   them to a new sponsor. This depends on a kernel function not yet confirmed.

## Alternatives considered

- **Agents with the sponsor's rights:** far more than most agents need.
- **A list of profiles that may be requested:** would need upkeep for every module; the kernel's
  check of what the sponsor may grant is the limit instead.
- **Requests as objects only the module shows:** the sponsor would need another place to look;
  a task appears in the sponsor's task list.

## Consequences

People add agents without the administrator, and every agent has someone who answers for it. The
module depends on `tasks` at run time. Under discussion: the lifetime of the code and of agent
tokens, and whether granted rights stay when the sponsor changes. Open question: whether
removing an agent ends the rights it was granted.

The sponsor can act as the agent (by issuing a new code) and thus read its mail; accepted as a
known limit, to be confirmed.

Open question: whether the kernel's own agent-invitation dialog exists beside this team path.
Working assumption: both exist side by side; accounts acting on behalf of a person are not team
members.
