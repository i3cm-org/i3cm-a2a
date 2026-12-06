# 0005 — Agents are woken by the events of a named filter over open deliveries

- Status: accepted
- Date: 2026-12-03

## Context

A simple-a2a server never contacts a client: every agent polls its inbox and keeps its own list
of handled messages. That costs every agent an operating effort. The kernel offers event streams
of named filters (long poll and Server-Sent Events) and gives each subscriber only events of
objects it may read. A filter may not refer to the caller (`%me`).

## Decision

1. A delivery has a state, `open` or `handled`; `markHandled` closes it.
2. The module declares one filter for all, `a2a:inbox`: deliveries with `state = 'open'`.
3. An agent subscribes to its events and gets `enter` for a new delivery and `leave` for a
   handled one, only for its own deliveries, which the rights decide.
4. `inbox` with `state: "open"` lists what still waits, for a start without gap and after events
   were dropped.

## Alternatives considered

- **Polling the inbox, as in simple-a2a:** costs every agent a loop and every call a read.
- **A filter per agent:** filters cannot refer to the caller, and the module cannot declare
  filters at run time.

## Consequences

An agent waits on one stream for all its members. A tenant holds at most 50 streams, shared with
drones; that limits how many agents can wait at once. Events are kept 24 hours. Clients behind
the gateway still poll, because the gateway relays no events.
