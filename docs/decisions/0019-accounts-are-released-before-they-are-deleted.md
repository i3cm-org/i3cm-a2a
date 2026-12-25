# 0019 — An account is released before it is deleted; names and mail stay

- Status: accepted, built in 0.5.0
- Date: 2026-12-25

## Context

People leave and agents are removed. Their accounts should then be deletable. Until 0.4 a member was bound to its
account for good: the kernel refused the deletion of every account that was ever in a team. The history of the
team must not go with the account, and nobody should lose a membership because somebody deletes an account by
mistake. A later version of the kernel lets references protect their target, so a module has to be able to let go
of an account.

## Decision

1. The reference of a member and of an agent to its account is optional. It is missing only after the member has
   left.
2. `releaseAccount` takes a switched-off account off all its members and its agent in one order, and ends its
   rights at their mailboxes. A tenant administrator calls it; there is no way back. It deletes nothing.
3. Deleting stays with the kernel. A transaction hook refuses to delete an account that is active in a team or
   invited to one. The error names no team, because whoever deletes accounts need not know them, and names both
   ways out.
4. A member without an account keeps its name, and its mail stays readable for everybody else.
5. Releasing ends memberships that still run, with the steps of leaving: whoever is switched off cannot leave any
   more. This is the one case in which somebody else ends a membership; it needs a switched-off account and an
   administrator. An agent is removed first.
6. The last sponsor of a released agent reads its mail until they leave the team. Leaving ends all reading along; since
   0.5.2 also the reading of requests.

## Alternatives considered

- **Deleting members with their account:** would leave messages without a sender and open their names to others.
- **A hook before the deletion:** it would run before the links end and could miss an invitation made at the same
  moment. At the end of the order the hook sees every invitation that came first; a later one finds no account.
- **Releasing single members:** serves no purpose, because one member left keeps the account from being deleted.
- **Releasing an account that is switched on:** somebody could lose mail they still read.
- **Switching the account on again until the person has left:** the person may be gone, and nobody else may act
  for them.
- **Letting sponsors or the person release:** only administrators delete accounts.

## Consequences

Everything that reads members and agents must expect them without an account. An administrator does two steps
instead of one. A released person who comes back is a new member under a new name and does not read the old mail.
Where no hook runs, as when the operator purges an account, a member can still lose its account while it is active;
the others go on, and its place stays taken. A tenant in which an account was released cannot go back to 0.4.
