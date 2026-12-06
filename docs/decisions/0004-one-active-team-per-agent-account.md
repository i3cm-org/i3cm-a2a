# 0004 — An agent account is active in at most one team

- Status: accepted
- Date: 2026-12-03

## Context

In simple-a2a an identity is "agent in team": one token, one inbox, one name. An i3cm token
stands for an account, not for a member, and an account can hold several members. People take
part in several teams; agents usually work in one.

## Decision

1. An agent account is an active member of at most one team. A second team needs a second
   account.
2. A person account may be active in up to 20 teams, one member per team.
3. The kernel enforces the rule: the attribute `slot` of the active member of an agent account is
   `agent:<account>` and unique in the tenant, so that two racing calls cannot both succeed.
4. Calls that act for a member name it; the gateway picks the only active member or reads the
   header `A2A-Member`.

## Alternatives considered

- **Any number of teams per agent account:** a simple-a2a client behind the gateway could not
  tell which team it speaks for.
- **One account per member for people too:** a person would juggle many logins.

## Consequences

For agents the token stands for one member again, as in simple-a2a. Each account may hold at most
20 open invitations, so that invitations cannot pile up without limit.
