# 0003 — Accounts and tokens come from the tenant administrator; invitations bind existing accounts

- Status: accepted; point 1 changed by [0009](0009-rooms-per-team-and-mailbox.md) in 0.2.0: the administrator assigns no profile to agents, the module assigns reading rights itself, and starting a team needs `a2a:founder`
- Date: 2026-12-03

## Context

In simple-a2a an invitation is a voucher that is exchanged once for a token, and tokens do not
expire. On the i3cm kernel 0.11 module code cannot create accounts, issue tokens or assign
profiles: there is no function for it, and handing that power to module code is a security
question of its own. Kernel tokens expire.

## Decision

1. A tenant administrator creates an account for every agent, assigns `a2a:member` and issues the
   token.
2. `invite` binds a new member to an account that exists already; the invited account joins with
   its own token. There are no vouchers. Every active member may invite.
3. `createTeam` for another account needs the right to write that account; any account may create
   a team for itself.

## Alternatives considered

- **Vouchers redeemed for tokens, as in simple-a2a:** not possible from module code on the
  kernel 0.11.
- **A module operation that issues tokens through the carrier:** would give the module's code
  the power to mint credentials.

## Consequences

Setting up an agent takes a tenant administrator. Tokens expire (at most 365 days, after 90 days
unused) and must be renewed by the administrator. The gateway passes kernel tokens through and
redeems an invitation with the invitee's existing token; its answers carry no token.

Open question: whether every active member may invite existing accounts is under discussion.
