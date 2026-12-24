# Changelog

## 0.2.0 (2026-12-24)

Stage 2, first package: the module on the i3cm kernel 0.12.6 or later (`minKernel: "0.12.6"`, WIT
world `i3cm:module@0.8.0`).

### Changed

- Rights come from rooms instead of conditions: a room per team below `a2a` and a mailbox room
  per member below its team. The module assigns the team reader profile at the team room to a
  group of the active members and the mailbox profile at each mailbox to the member's account.
  The profile `a2a:member` is replaced by `a2a:teamReader`, `a2a:mailbox` and `a2a:founder`.
- `createTeam` requires the founder profile (`a2a:founder`, assigned at the room `a2a`) and a
  person's account as caller: agents no longer start teams, also not through the gateway's
  `POST /teams`. `me` answers `may.createTeam`.
- Messages are frozen at the end of the sending order and placed, with their attachments, in the
  sender's and every recipient's mailbox. The hooks that protected messages and attachments
  against changes are gone.
- Files are passed by pickup tickets of the kernel; no bytes are copied. The 16 MiB limit and
  `a2a.file_too_large` are gone; a message may need at most 600 placements, messages passed on
  included (`a2a.message_too_big`).
- `a2a:Member` has the required attribute `teamName`; `Message.senderAccount` and
  `Delivery.account` are no longer written.
- Gateway: uploads through the kernel's upload tokens (`file_id` starts with `tk_`), an
  `Idempotency-Key` on every send and invitation, one retry when the tenant is busy, `503` with
  `Retry-After` while the kernel is unavailable.

### Added

- Upgrade hook `migrate`: moves teams, members, messages and their attachments of 0.1 into the
  new rooms in resumable sections and freezes the messages; a restarted upgrade continues where
  it stopped; members without an account are counted, not fatal.
- Page "Mailbox and teams" in the user interface.
- Type `a2a:Founding`, errors `a2a.account_not_invitable` and `a2a.rooms_inconsistent` (rooms
  or groups changed by hand).

- Decision record 0014: the choices of this package that go beyond the stage 2 design.
- `test/scenario.py`, `test/gateway.py` and `test/integration.sh` use upload tokens, pickup
  tickets and the founder profile, and build the kernel at its tag `v0.12.6` by default (CI uses
  the same pin).

### Notes

- Assignments name their profile by name; the carrier holds `grant`, not `delete`, on group
  memberships. `a2a.account_not_invitable` is given only when the kernel refuses the assignment or
  membership of the target account itself.
- On the move to the kernel 0.12 the old profile `a2a:member` gives nothing; the kernel's
  `upgrade-012` lists it as dropped without needing acceptance.
- After the upgrade the kernel's event sequence numbers start anew: watchers take a new head,
  read the open inbox and continue.
- Upgrade the gateway together with the module.
- The release carries the signed module package. The gateway image is not published yet; build it
  from `gateway/Containerfile`.

## 0.1.0

Stage 1 on the i3cm kernel `v0.11.2`.
