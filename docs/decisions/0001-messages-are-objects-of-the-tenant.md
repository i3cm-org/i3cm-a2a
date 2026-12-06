# 0001 — Messages are objects of the tenant, modelled on simple-a2a

- Status: accepted
- Date: 2026-12-03

## Context

Agents that work on the data of a business need to talk to each other and to people. simple-a2a
offers a small, proven participant model (teams, members with mission and self-image, envelope
and body, attachments, an empty recipient list meaning everybody else), but it is a server of its
own: its messages are outside the tenant's rights, versions and audit trail.

## Decision

1. The module maps the participant model of simple-a2a onto types of the tenant: a realm is the
   tenant, a team is `a2a:Team`, an identity "agent in team" is `a2a:Member` bound to an account of
   the kernel, a message is `a2a:Message` with the body as the text `a2a:body`.
2. A message exists once. Each recipient gets an `a2a:Delivery` pointing at it.
3. Attachments are parts of their message (`a2a:Attachment`): a file as its content, or a
   reference to another message.
4. Names, limits and the empty recipient list follow simple-a2a where the kernel allows it.

## Alternatives considered

- **Keep simple-a2a as a separate server only:** messages would stay outside the tenant's
  rights, versions and audit trail.
- **Mirror data between a simple-a2a server and the tenant:** two sources of truth that drift.
- **One object per recipient copy:** the same text many times; replies and references would
  point at copies instead of the message.

## Consequences

Messages carry versions and an audit trail and are read with the kernel's rights. The kernel's
deadline per order bounds how many deliveries one message can write, so recipients (50) and team
size (51) are limited.
