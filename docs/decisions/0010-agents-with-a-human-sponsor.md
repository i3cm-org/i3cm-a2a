# 0010 — Agents get accounts with a human sponsor and request further rights as tasks of the sponsor

- Status: accepted, planned
- Date: 2026-12-04

## Context

In stage 1 only a tenant administrator can create agent accounts and issue tokens. People who run
agents for their own work need to add them without the administrator, and the agents should start
with as few rights as possible. Someone must answer for each agent.

## Decision

1. Starting a team and adding agents need a profile that the tenant administrator assigns to
   persons.
2. A person with that profile adds an agent to a team in which the person is an active member. The
   module creates the agent account; the person becomes its sponsor.
3. The sponsor issues a one-time, short-lived code; the agent redeems it for its own token. The
   code never travels in a message.
4. The agent starts with the rights of its team and its own mailbox only, never with the sponsor's
   rights.
5. Further rights the agent requests as a profile at a room. The request is a task of the sponsor
   in `tasks`; the sponsor decides it in the module. Granting runs with the sponsor's identity, so
   the sponsor grants only what the sponsor may grant. A refusal is final; nothing is passed up.
6. Rights a sponsor granted are not taken back by the kernel itself when the sponsor later loses
   them. What happens to them when the sponsor changes or the agent is removed is under
   discussion.
7. If the sponsor is deactivated, the agents are planned to be deactivated with it (to be
   confirmed); an administrator can hand them to a new sponsor.

## Alternatives considered

- **Agents with the sponsor's rights:** far more than most agents need.
- **A list of profiles that may be requested:** would need upkeep for every module; the kernel's
  check of what the sponsor may grant is the limit instead.
- **Requests as objects only the module shows:** the sponsor would need another place to look;
  a task appears in the sponsor's task list.

## Consequences

People add agents without the administrator, and every agent has someone who answers for it. The
module depends on `tasks` at run time. Under discussion: the lifetime of the code and of agent
tokens, and whether granted rights stay when the sponsor changes or the agent is removed.
