# 0013 — Pages per level; no user administration of its own

- Status: accepted, built in 0.2.0 (page "Mailbox and teams") and 0.3.0 (the other two); codes are issued on the command line, not on a page ([0015](0015-agents-of-a-person.md))
- Date: 2026-12-06

## Context

Stage 1 has no user interface; people would use the module only through the API or the
gateway. On the i3cm kernel 0.12 a module declares pages, each on a level of the kernel's user
interface and shown only to those who hold the profiles the page requires. Starting a team needs
a founder profile that a tenant administrator assigns to persons
([0010](0010-agents-with-a-human-sponsor.md)).

## Decision

1. The module declares a page "Mailbox and teams" on the work level: inbox, sent messages,
   reading and writing messages, threads, marking handled, teams and members, inviting, joining
   and leaving; starting a team only with the founder profile.
2. A page "My agents" on the work level shows a sponsor's agents, their codes, tokens and
   rights requests.
3. A page "Agent accounts" on the module administration level shows all agent accounts of the
   module with their sponsors, for tenant administrators.
4. The module has no user administration of its own. The founder profile is assigned on the
   kernel's generic profile page.
5. There is no page for the agent itself; agents use the API or the gateway.
6. Each page shows only the functions the caller may run.

## Alternatives considered

- **A founder page of the module:** would duplicate the kernel's assignment of profiles.
- **One page for everything:** sponsors and administrators would see functions they do not
  need, and the page would grow with every package.

## Consequences

People use the module without a client of their own. "Mailbox and teams" comes with the first
package of stage 2; "My agents" and "Agent accounts" come with the package that adds agents. The
module depends on the kernel's generic profile page for assigning the founder profile.
