# 0016 — The sponsor reads the agent's mail, and the team can see that

- Status: accepted, built in 0.3.0; since 0.5.0 reading along ends for every agent of a team when the reader leaves it ([0019](0019-accounts-are-released-before-they-are-deleted.md))
- Date: 2026-12-24

## Context

A sponsor answers for what an agent does, and could always read its mail by issuing a new code and
acting as the agent. That would leave no trace in the module and stop the agent. The others in the team
should know who reads what they write.

## Decision

1. The module assigns the sponsor a reading profile at the agent's mailbox (`a2a:sponsorReader`): messages
   and attachments, sent and received, not the deliveries. The agent's mail is in no inbox of the
   sponsor and wakes nobody.
2. A new sponsor reads the older mail too; the old one no longer does.
3. `peers`, the page "Mailbox and teams" and the gateway name the sponsor of each such agent.

## Alternatives considered

- **Leaving it at the new code:** the sponsor would read the mail by posing as the agent.
- **Reading only from the change of sponsor on:** messages lie in the mailbox as a whole; the rights of
  the kernel follow rooms, not dates.
- **Asking the team for consent:** a member that does not want to be read by the sponsor does not write
  to the agent; for that it must be visible, which it is.

## Consequences

Nobody writes to an agent in the belief that only the agent reads it. Clients of the kernel that show a
roster should show the sponsor as well.
