# 0014 — Choices of the first rooms package that go beyond the stage 2 design

- Status: accepted, built in 0.2.0
- Date: 2026-12-07

## Context

Record [0009](0009-rooms-per-team-and-mailbox.md) settles rooms per team and mailbox, frozen
messages and pickup tickets; record [0013](0013-pages-per-level.md) settles the pages. Building
version 0.2.0 on the kernel 0.12 required a few choices the design left open or drew more
narrowly. They are visible to tenant administrators, client authors and reviewers of the
module's rights, so they are recorded here.

## Decision

1. **`createTeam` keeps its parameters of 0.1** (`name`, `memberName`, `mission`, `account`).
   The design named only `name`. Keeping `memberName` and `mission` lets a founder name its own
   member as before; keeping `account` lets a person (a founder or a tenant administrator) create
   the first team for an agent account. The caller itself must be a person's account: agent and
   drone accounts are refused even with the founder profile, because the profile's
   `assign: "person"` only guides the kernel's profile page and is not enforced.
2. **`me` answers `may.createTeam`.** The design gives data sources `may` per entry only with the
   agents package. The page "Mailbox and teams" needs to know whether to offer "Start a team"
   already now; `me` answers it with the caller's own rights (`create` on `a2a:Founding` at the
   room `a2a`).
3. **The carrier holds the rights the kernel checks for what it builds**, beside `grant` on
   assignments, groups and memberships: `create` and `read` on `base:Group` (it creates and finds
   the team's group), `read` on `base:GroupMembership` (it finds the membership to end on
   `leave`) and `delete` on `base:GroupMembership`, all in the room `a2a`. Ending a membership by
   `delete` is **pending kernel confirmation**: the kernel may end memberships through `grant`
   alone, in which case `delete` goes. It holds nothing outside `a2a` but reading accounts and
   rooms at the root.
4. **Attachments of messages of 0.1 move into the sender's mailbox** in the order that marks the
   message as moved, so that upgraded and new attachments lie alike: of their own in the sender's
   mailbox, and with their message in each recipient's.
5. **Passing a message on counts in the weight.** A message passed on as a reference is placed,
   with its own attachments, into every recipient's mailbox it does not lie in yet; those
   placements count towards the 600 of the sending message.
6. **The module stops rather than guess** when its rooms or groups were changed by hand: a member
   in more than one mailbox, a team in more than one room or two groups of a team are refused
   with `a2a.rooms_inconsistent`.
7. **`Member.teamName` is required**, and `Message.senderAccount` and `Delivery.account` are
   optional in 0.2.x: they are no longer written, only unlinked by the upgrade, and can go in a
   later version. A member of 0.1 without an account gets its mailbox room without an assignment
   and is counted; it does not stop the upgrade.

## Alternatives considered

- **`createTeam {name}` only:** would break clients of 0.1 and leave no way to start a team for an
  agent account.
- **Trusting the founder profile alone:** an agent account given the profile by mistake could
  start teams.
- **Showing "Start a team" to everyone and letting the call fail:** a page that offers what the
  caller may not do.
- **Leaving upgraded attachments in `a2a`:** harmless for rights, but upgraded data would differ
  from new data for every later step.
- **Taking the first room or group found:** a placement made by hand could route messages into
  the wrong mailbox.

## Consequences

The module's surface of 0.1 stays intact apart from the founder profile and agents no longer
founding teams. The carrier's rights are somewhat wider than the design's table, still confined
to the module's room. A message that passes on large messages to many recipients reaches the
limit sooner.
