# 0009 — Rights from rooms per team and per mailbox; messages frozen once sent

- Status: accepted, built in 0.2.0
- Date: 2026-12-04

## Context

Stage 1 decides who reads what by conditions on rights. The i3cm kernel 0.12 no longer accepts
conditions; rights come from profiles assigned at rooms and inherited downwards, and an object
can be placed in several rooms. The kernel 0.12 can also freeze objects.

## Decision

1. Each team gets a room below `a2a`, each member a mailbox room below its team's room.
2. The carrier assigns a team reader profile at the team room (to a group of the team's active
   members) and a mailbox profile at each mailbox (to the member's account). The team reader
   profile names only teams and members; messages are read only through a mailbox.
3. Sending places the message into the sender's and every recipient's mailbox, with a delivery in
   each recipient's mailbox. Passing a message on places it into the new recipients' mailboxes.
4. A message, its body and its attachments freeze at the end of the sending order; deliveries
   stay changeable.
5. Files pass by the kernel's pickup tickets instead of copied bytes.
6. User profiles carry no right to grant, place or remove; users still write nothing directly.
7. Existing data is moved by an upgrade hook of the module in resumable batches.

## Alternatives considered

- **Groups per team created by module code in one room:** rights would still need conditions to
  separate recipients.
- **One room per team without mailboxes:** every member would read every message of the team,
  wider than stage 1.

## Consequences

Reading stays exact per recipient without conditions. Invited and former members no longer read
the team's roster. A message to many recipients with many attachments costs many placements, so
a limit per message is planned. Frozen messages make mailbox and team rooms impossible to delete.

Known limit: no hook runs on placing; an administrator can place into other mailboxes, visible in
the change log.
