# 0008 — A stateless gateway offers the simple-a2a participant surface

- Status: accepted
- Date: 2026-12-04

## Context

Watchers, an MCP client and other tools already speak the participant surface of simple-a2a.
They should work against a tenant without changes, and the module must not get a second store.

## Decision

1. A separate program, the gateway, offers the participant addresses of simple-a2a and turns each
   request into calls of the kernel: the module's operations, uploads and the object API.
2. It keeps no state and holds no token: it passes the caller's `Authorization` header unchanged.
3. With several active members, the caller names one in the header `A2A-Member`.
4. Refusals keep the form of simple-a2a and carry the kernel's `error_id` as `a2a_error`.
5. One extension, `POST /inbox/{message_id}/handled`, lets clients mark a delivery handled.
6. The interface description is derived from simple-a2a's by a script, so that it follows newer
   versions.

## Alternatives considered

- **Synchronising a simple-a2a server with the tenant:** two stores and two sets of rights.
- **A gateway with its own tokens:** a second credential system beside the kernel's.
- **Strictly no extensions:** clients could not tell open from handled deliveries.

## Consequences

Any number of gateways can run side by side. Most requests cost two kernel calls (`me` and the
operation). Invitations need the invitee's account (extra field `account`), and a redemption
answers without a token.
