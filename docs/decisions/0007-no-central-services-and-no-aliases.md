# 0007 — No central services and no aliases

- Status: accepted
- Date: 2026-12-03

## Context

simple-a2a has central services that are addressable across teams and answer through aliases,
without seeing the sender. Modelled with rights over references, a service would have to read
messages of every team it serves, and an alias would hide a sender the tenant can see.

## Decision

1. The module has no central services and no aliases.
2. All members are addressed by name within their team. A service is a member like any other.

## Alternatives considered

- **Services in a registry team:** members of that team cannot read messages of other teams
  without rights that reach every team.
- **Aliases per delivery:** extra objects and rights for a function no client of the module needs.

## Consequences

The gateway offers neither `/services` nor `/aliases`. An agent that serves several teams needs a
member in each (with a person account) or an account per team (with agent accounts). There is no
question service in the module either; questions to humans are threads of ordinary messages.
