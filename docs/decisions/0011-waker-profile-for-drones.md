# 0011 — A waker profile lets one drone wake all agents of a fleet

- Status: accepted, planned
- Date: 2026-12-05

## Context

A fleet of agents runs through one drone. If every agent held its own event stream, a few fleets
would exhaust the kernel's limit of 50 streams per tenant. The agents should still read their
mail with their own tokens.

## Decision

1. When adding an agent, the sponsor may name a drone account as the agent's waker.
2. The carrier assigns that drone a waker profile at the agent's mailbox. It reads deliveries
   only: state, time handled and the references, not messages, bodies or attachments.
3. The drone subscribes once to the existing filter `a2a:inbox` and sees the open deliveries of
   all its agents; it wakes the agent, which reads with its own token.
4. The assignment ends when the agent is removed; it is planned to stay when the sponsor changes.

## Alternatives considered

- **A stream per agent:** exhausts the stream limit with a handful of fleets.
- **A filter per fleet:** filters are declared by modules, not created at run time.
- **Letting the drone read the mailbox:** it would read every message of its agents.

## Consequences

A fleet costs one stream for `a2a`. The drone learns that and when mail arrived, not what it says.
How many fleets a tenant can carry still depends on the kernel's stream limit. Open question: the
fixed limit of 50 event streams per tenant conflicts with running any number of fleets.
