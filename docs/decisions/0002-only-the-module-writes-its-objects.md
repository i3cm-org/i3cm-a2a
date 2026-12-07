# 0002 — Only the module writes its objects; the kernel sets the sender

- Status: accepted; point 1 changed by [0009](0009-rooms-per-team-and-mailbox.md) in 0.2.0: reading comes from profiles the module assigns at rooms, `a2a:member` is gone, sent messages are frozen
- Date: 2026-12-03

## Context

A message is only worth something if its sender is true and it is not changed afterwards. In
simple-a2a the server sets the sender. In a tenant, anybody with write rights on a type could
create or change its objects, and a tenant administrator holds broad rights.

## Decision

1. Users get no write rights on `a2a:` types; the profile `a2a:member` only reads.
2. Every change goes through an operation of the module that acts as the module's carrier
   `a2a:system`. The operation takes the caller's member and checks that it belongs to the
   caller's account, which the kernel knows from the token.
3. Before-hooks on create, update, delete, text, content and the links of all `a2a:` types refuse
   every write not made by the carrier (`a2a.read_only`), also one by a tenant administrator
   through the REST API.

## Alternatives considered

- **Profiles alone:** they keep users out but not a tenant administrator writing through the
  REST API.
- **Write rights for users with hooks that check the content:** every hook would have to repeat
  the rules of the operations; one gap would allow forged senders.

## Consequences

The sender cannot be forged and messages are not changed through the API. The hooks do not stop
everything: moving objects runs no hook, and an administrator can still act as the carrier. Such
acts show in the audit trail. Both are documented as known limits.
