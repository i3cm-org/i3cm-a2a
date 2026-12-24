# 0006 — Identifiers are not capabilities; files belong to one message

- Status: accepted; point 2 changed by [0009](0009-rooms-per-team-and-mailbox.md) in 0.2.0: a file passed on is a new attachment whose content the kernel hands over by a pickup ticket, without copying bytes and without the 16 MiB limit
- Date: 2026-12-03

## Context

In simple-a2a an identifier of a message or file is a capability: whoever knows it may read it
within the realm, and a file can be used in many messages. That fits one fleet of one user. In a
tenant every read is checked against the caller's rights, and files are contents of objects.

## Decision

1. A message is read only by its sender and its recipients. Passing an id on does not let the
   receiver read it; to pass a message on, attach it as a reference.
2. A file is the content of one attachment of one message. Attaching a file of an earlier
   message makes a copy for the new message, within 16 MiB per message.
3. A reference counts 0 bytes towards the size of the referring message.

## Alternatives considered

- **Identifiers as capabilities:** would bypass the tenant's rights.
- **A file store of the team used by many messages:** would need rights of its own and outlive
  the messages that use it.

## Consequences

Rights stay exact per recipient. Large files sent again must be uploaded again. The gateway
documents both as differences from simple-a2a.
