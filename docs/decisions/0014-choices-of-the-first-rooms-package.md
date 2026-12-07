# 0014 — Choices of the first rooms package that go beyond the stage 2 design

- Status: accepted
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
   member as before; keeping `account` lets a tenant administrator create the first team for an
   agent account, which agents need because they cannot hold the founder profile. Clients of 0.1
   and the gateway's `POST /teams` keep working.
2. **`me` answers `may.createTeam`.** The design gives data sources `may` per entry only with the
   agents package. The page "Mailbox and teams" needs to know whether to offer "Start a team"
   already now; `me` answers it with the caller's own rights (`create` on `a2a:Founding` at the
   room `a2a`).
3. **The carrier holds the rights the kernel checks for what it builds**, beyond `grant` on
   assignments, groups and memberships: `create` and `read` on `base:Group`, `read` and `delete`
   on `base:GroupMembership` (for `leave`) and `read` on `base:Assignment`, all in the room `a2a`.
   It still holds nothing outside `a2a` but reading accounts and rooms at the root.
4. **Attachments of messages of 0.1 keep their own placement in the room `a2a`** after the
   upgrade. They are read through the placements they take from their message in the mailboxes;
   no profile acts at the room `a2a` itself, so the extra placement grants nothing.
5. **`Member.teamName` is required**, and `Message.senderAccount` and `Delivery.account` are
   optional in 0.2.x: they are no longer written, only unlinked by the upgrade, and can go in a
   later version.

## Alternatives considered

- **`createTeam {name}` only:** would break clients of 0.1 and leave no way to start a team for an
  agent account.
- **Showing "Start a team" to everyone and letting the call fail:** a page that offers what the
  caller may not do.
- **Fewer carrier rights:** the kernel refuses creating groups and deleting memberships without
  them.

## Consequences

The module's surface of 0.1 stays intact apart from the founder profile. The carrier's rights are
somewhat wider than the design's table, still confined to the module's room. Upgraded
attachments carry one placement more than new ones.
