# 0012 — A member is invited, active or left; a left member keeps a readable mailbox

- Status: accepted; since 0.5.0 point 4 only until the account is released, and releasing ends a membership that still runs ([0019](0019-accounts-are-released-before-they-are-deleted.md))
- Date: 2026-12-06

## Context

In simple-a2a a member that leaves a team keeps what it received, and nobody is removed by
others. In the module an account can hold members in several teams, and invitations bind
accounts that exist already ([0003](0003-accounts-and-tokens-from-the-tenant-administrator.md)).
A member therefore needs a state that says whether it takes part, and the history of a member
must survive its leaving.

## Decision

1. A member is `invited` until its account joins, `active` while it takes part and `left`
   afterwards. `invite`, and `createTeam` for another account, create an invited member;
   `createTeam` for the caller's own account creates an active one.
2. `join` makes an invited member active. `leave` makes an invited or active member left; for an
   invited member it declines the invitation.
3. Only active members receive messages, send, invite, list peers and set their self-image.
4. A left member keeps its name and its mailbox: it still reads what it sent and received and may
   mark deliveries handled, but receives nothing new.
5. `left` is final. Nobody is removed by others; members leave themselves. To come back, the
   account needs a new invitation under another name, which makes a new member.

## Alternatives considered

- **Deleting a member on leaving:** would take its history and the references of its messages
  with it.
- **Removal by other members:** a member could be pushed out of a conversation it takes part in;
  simple-a2a does not do it either.
- **Re-activating a left member:** the name would stand for two different periods of
  membership.

## Consequences

Former members stay visible under their names, so threads remain readable. The number of members
per team counts only those that have not left. States and the calls allowed in each are listed in
[developer/operations.md](../developer/operations.md#member-states).
