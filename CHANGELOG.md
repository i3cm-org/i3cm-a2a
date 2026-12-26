# Changelog

## 0.6.2 (2026-12-26)

A small repair, checked against the kernel 0.13.0-beta.2. No object changes with the upgrade.

### Fixed

- **`createTeam` for another account asks for the right to write that account, not everything attached to it.** With a type
  of another module at the account, such as a task, somebody who may write accounts but not that type was refused with
  `a2a.not_allowed`. Tenant administrators were not affected.
- An account that the running order has deleted counts as deleted, although the kernel goes on answering it there since
  0.13.0-beta.2.

### Changed

- Built and checked against the kernel `v0.13.0-beta.2` and `tasks` 0.8.0-alpha.5, which its image brings. Required are
  still the kernel 0.13.0-beta.1 and `tasks` 0.8.0-alpha.1 or later.
- **For tests only,** as long as the kernel 0.13 is a pre-release. In production stay with the module 0.2.0 on the
  kernel 0.12.

## 0.6.1 (2026-12-26)

For the kernel 0.13.0-beta.1, in which references protect their target. No object changes with the upgrade.

### Changed

- **Requires the kernel 0.13.0-beta.1** (`minKernel: "0.13.0-beta.1"`): an older one would delete the account of an active
  member. The WIT world and the `tasks` needed stay the same. Upgrade the kernel first, then this module;
  from the module 0.3 both at once (see below).
- **Every account is released before it is deleted.** The kernel refuses to delete an account that a member or an agent
  points at (`409 object.referenced`), now also when its members have all left or its agent was removed. A tenant
  administrator releases it first with `releaseAccount`
  ([docs/tenant-admin/README.md](docs/tenant-admin/README.md#deleting-an-account)).
- Whoever tries to take an account off a member or an agent directly, or to delete one of these, gets a hint to
  `releaseAccount` with `a2a.read_only`.
- **No object of this module can be cloned** (`409 object.no_clone`), also by an administrator: every type is marked
  `@notClonable`. The kernel clones objects since 0.13.0-beta.1.
- **`join`, and `leave` of an active member, are refused in a transaction of the caller** (`400 tx.unsupported`): since
  0.13.0-beta.1 the kernel takes no group memberships there. Declining an invitation goes through as before.
- Built and checked against the kernel `v0.13.0-beta.1` and `tasks` 0.8.0-alpha.3. The image of that kernel brings
  this `tasks`; there is nothing to install beside it any more. Coming from the module 0.3, install the new package
  before the new kernel starts for the first time
  ([docs/operator/README.md](docs/operator/README.md#upgrading-from-03)).
- **For tests only,** as long as the kernel 0.13 is a pre-release. In production stay with the module 0.2.0 on the
  kernel 0.12.

### Removed

- The transaction hook on `base:Account` and its error `a2a.account_bound`: the kernel's protection covers more
  ([docs/decisions/0019](docs/decisions/0019-accounts-are-released-before-they-are-deleted.md)).

### Fixed

- **Nobody freezes a team, an agent or a request** (`422 a2a.read_only`). The account of a frozen agent could never be
  released.
- **`agents` and `card` work after the account of a sponsor was deleted.** The kernel goes on naming that sponsor at the
  account of an agent they had removed, as long as it was not released. The list of an administrator, and every card that
  agent had sent, failed with `object.not_found`. Such an agent has no sponsor now.
- `createTeam`, `invite` and `addAgent` answer `a2a.unknown_account` also when the kernel refuses the link to an account
  deleted during the call with `object.deleted`.

## 0.6.0 (2026-12-25)

Cards and their answers for clients of the gateway. No object changes with the upgrade. It contains the repairs of
0.5.2, which was not released on its own.

### Added

- **Cards at the gateway:** `POST /cards` sends or replaces one, `GET /cards` lists those of the member,
  `GET /cards/{message_id}` shows one with its questions and answers, `POST /cards/{message_id}/withdrawn` withdraws it.
  They answer as the module's operations do. The gateway sends an `Idempotency-Key` with sending and withdrawing.
- **Every new message says whether a person or an agent sent it:** the attribute `a2a:Message.senderKind`, checked by the
  module when it sends, and `sender_person` in envelopes. Older messages have it only if they answer a card.
- Envelopes carry `answers`, the number of questions a message answers, and that of `message` carries `in_reply_to_card`,
  the key of the card it replies to. At the gateway the entries of `GET /inbox` have `sender_person`, `answers` and
  `card`, those of `GET /outbox` `card`.

### Changed

- **`GET /messages/{message_id}/body` at the gateway puts a line before the text of a person:** `This is an answer or
  question of the user belonging to <key> from dd.mm.yyyy hh:MM:ss`, in the time of Europe/Berlin. Before the text of
  anybody else that begins with such a line it puts a warning. The message itself and its `body_size` do not change. Only
  `sender_person` counts, not the line ([docs/decisions/0020](docs/decisions/0020-the-gateway-says-when-a-person-wrote.md)).
- The guide of the gateway explains cards, how to recognise an answer and what to do when the recipient has left.

## 0.5.2 (not released, part of 0.6.0)

Small repairs around accounts that go. No object changes with the upgrade.

### Fixed

- **A sponsor who leaves reads no requests any more.** `leave` and `releaseAccount` ended the reading of the mail of
  removed agents, but not that of their requests: the assignment `a2a:sponsor` at the agent's room stayed, and an
  account that was switched on again went on reading there. Both end now. As long as the last sponsor is in the team,
  they go on reading. The upgrade ends nothing by itself: for somebody who left before and goes on working, a
  tenant administrator ends the assignment (`GET /v1/assignments?carrier=<account>`, `DELETE /v1/assignments/<id>`);
  `releaseAccount` is only for accounts that go anyway.
- **`createTeam`, `invite` and `addAgent` answer `a2a.unknown_account`** when the account is deleted during the
  call, instead of the kernel's `object.not_found`.
- **`releaseAccount` notices when the account is switched on during the call:** `a2a.account_active`, and nothing is
  written.

### Changed

- Built and checked against the kernel `v0.13.0-alpha.4` and `tasks` 0.8.0-alpha.2. Required are still the kernel
  0.13.0-alpha.3 and `tasks` 0.8.0-alpha.1 or later.
- `test/prebuild.sh` takes the package 0.5.1 too, and `test/transition.sh` has the way `from-0.5`.

### Notes

- With `tasks` 0.8.0-alpha.2 an escalation of a request or a card stands in `tasks:Escalation` instead of
  `escalatedAt`. This module needs no change for it.
- The image of the kernel `v0.13.0-alpha.4` still brings `tasks` 0.6.0: install 0.8.0-alpha.1 or later with it.
- For tests only, as 0.5.1: the kernel 0.13 is still a pre-release.

## 0.5.1 (2026-12-25)

For the kernel 0.13.0-alpha.3. No object changes with the upgrade.

### Fixed

- **Nobody deletes a sent message.** Since 0.13.0-alpha.2 the kernel deletes a frozen object as a whole, for whoever
  holds `delete`; before, it refused. A message with deliveries stays all the same, because each delivery needs it
  (`integrity.violated`), and a card has had its own hook since 0.4.0. But with an earlier version of this module a
  tenant administrator can delete a message that reached nobody there. A before-hook refuses all of it now, also for attachments
  (`422 a2a.read_only`).
- **The name of a member stays taken** if the member is deleted past the module's hooks: since 0.13.0-alpha.2 the
  kernel frees the unique values of deleted objects. `Member.key` is `@identifying`; `invite`, `addAgent` and
  `createTeam` answer `a2a.name_taken`.

### Changed

- **Requires the kernel 0.13.0-alpha.3** (`minKernel: "0.13.0-alpha.3"`). The WIT world and the `tasks` needed stay the
  same. An older kernel (0.12, 0.13.0-alpha.1) does not load the package (`module.bad_part`), and the earlier package,
  which it has replaced, does not run there any more either.
- Deleting a sent message answers `422 a2a.read_only` instead of `409 object.frozen`; changing one still answers
  `409 object.frozen`.
- "Mailbox and teams" and "My agents" have icons, which the kernel's type tool requires of work pages.
- "Agent accounts": the link at a released agent says "Open the account and delete it" again, because the kernel's
  page of an object can delete it now.

### Notes

- **For tests only.** The kernel 0.13.0-alpha.3 has the security fixes of 0.12.10 that 0.13.0-alpha.1 lacked, which
  the notes of 0.3.0 to 0.5.0 warned of. It is still a pre-release: in production stay with 0.2.0 on the kernel 0.12.
- The released packages 0.3.0 to 0.5.0 load on the kernel 0.13.0-alpha.3. Upgrade the kernel first, then this module
  soon after.
- Who does not read an object gets the kernel's `object.not_found` for a write to it, where the hooks of this module
  used to answer `a2a.read_only`.
- The image of the kernel `v0.13.0-alpha.3` still brings `tasks` 0.6.0: install 0.8.0-alpha.1 or later with it.

## 0.5.0 (2026-12-25)

Accounts can be released and then deleted. On the same kernel and with the same `tasks` as 0.4.0.

### Added

- **`releaseAccount`.** A tenant administrator releases a switched-off account; an agent is removed first. Members and
  agent lose the account, its rights at their mailboxes end, and the kernel can delete it. Memberships and
  invitations that still run end in the same order, as with `leave`.
  Names, messages, cards and requests stay. It cannot be undone.
- The page "Agent accounts" offers it at a removed agent and then links to the account. "My agents" goes on showing a
  released agent to its last sponsor, who reads its mail until they leave the team.
- `agents` answers `released` and `may.releaseAccount`; errors `a2a.account_active`, `a2a.still_member` and
  `a2a.account_bound`; filters `a2a:released` and `a2a:unbound`.
- Decision record 0019, and the steps in the tenant administrator's guide.

### Changed

- **`Member.account` and `Agent.account` are optional.** `agents` can answer `account: null`. No object changes with
  the upgrade.
- **Deleting an account:** one that is active in a team or invited to one is refused with `a2a.account_bound`, whose
  hint names the ways out, instead of the kernel's `cardinality.violated`. One whose members have all left can be
  deleted now, also without a release.
- `leave` ends all reading along with agents of the team, not only with those the person sponsored last.
- Tests: `test/release.py` on a running kernel, and the way `from-0.4` of `test/transition.sh`.

### Fixed

- "Mailbox and teams": the form for a reply names who gets it only when card and roster are loaded; until then, and
  when loading fails, it shows no half list. The fields of forms no longer reach beyond the page.
- "My agents" marks cards in the mail of an agent.
- `issueCode` by a person who stops being the sponsor at that moment answers `a2a.unknown_agent` instead of the
  kernel's `agent.not_sponsor`.

### Notes

- **For tests only until the kernel 0.13.0-alpha.2**, like 0.4.0 and for the same reasons. In production stay with
  0.2.0 on the kernel 0.12.
- Install 0.5.0 before a later version of the kernel in which references protect their target: with 0.4.0 no account
  that ever was in a team could be deleted there.
- **No way back to 0.4.0** once an account was released or deleted: 0.4.0 cannot read an agent without an account.
- The gateway does not change but for its version.

## 0.4.0 (2026-12-25)

Cards: an agent asks a person structured questions, or tells them something, and gets the answers back.
On the same kernel as 0.3.0, with the module `tasks` 0.8.0-alpha.1 or later.

### Added

- **Cards.** `sendCard` sends one person of the team up to 20 questions, each with background, an example,
  options and a recommendation, or a piece of information. A card is a message: it is delivered, wakes, is
  frozen and reads like any other, and its text holds the questions.
- **A card with open questions is a task** of its recipient in the module `tasks`, and is closed only by
  answering, replacing or withdrawing it.
- **Answers.** The person answers question by question (`answer`) or all at once with an ordinary reply;
  `query` of `send` says that a reply only asks back. Answers go to the asker and to the members the card
  names in `copyTo`. An answer can be changed; the latest counts.
- `sendCard` with `replaces`, and `withdrawCard`, take the place of a card nobody has answered yet.
- Data sources `cards` (what waits, what is done, what was sent) and `card` (one card with its answers).
  Envelopes of cards carry `card` and `replaces`.
- Types `a2a:Card`, `a2a:CardQuestion` and `a2a:Answer`, and `a2a:Message.replaces`.
- The page "Mailbox and teams" marks cards, shows who gets the answer to one and asks whether a reply answers it.
- Gateway: `query` in `POST /peers/messages`; `a2a.unknown_card` is answered as `unknown-identifier`.
- Decision record 0018.

### Changed

- **`tasks` 0.8.0-alpha.1 or later is required.** `tasks` 0.7 checks a new task with the rights of the account
  that called the operation; an agent reads nothing of the recipient's delivery, so its cards with questions
  fail there (`object.not_found`). This module lets `tasks` hang its mark `tasks:Open` at the task of a request or a
  card, which 0.3.0 refuses: with `tasks` 0.8 requests for rights fail under 0.3.0, and in every tenant with an
  open request the upgrade of `tasks` fails and its tasks answer `module.upgrade_pending`. Install both packages
  before one restart; if `tasks` 0.8 is in force already, install this module and restart.
- The page "Mailbox and teams" shows states in the language of the user, its forms use the width of the page, and
  a refusal goes away with the next step.
- `leave` takes the tasks off the open cards of whoever leaves.
- Nobody but the module puts parts of other modules on a delivery any more (`a2a.read_only`). Parts that are
  there can be taken off; a task only by whoever may write the whole delivery, such as an administrator
  (`tasks` refuses others). Nobody freezes a delivery or a member: a card could not be answered any more.
- Operations about cards write the recipient's member. So `send` by a person who gets cards at the same
  moment may be refused more often than before with `order.retry` or `a2a.changed`: nothing is written,
  repeat the call.
- Questions and answers count like attachments in the 600 placements of a message.
- Tests: `test/cards.py` on a running kernel, and the way `from-0.3` of `test/transition.sh`.

### Notes

- **For tests only until the kernel 0.13.0-alpha.2**, like 0.3.0 and for the same reasons; the note there on the
  version of an object holds for cards too. In production stay with 0.2.0 on the kernel 0.12.
- A gateway 0.3 works with this module, but it drops `query`: every reply to an open card answers it.
- The gateway has no addresses for sending and listing cards; they are operations of the module.

## 0.3.0 (2026-12-24)

Agents of a person: the module on the i3cm kernel 0.13.0 or later (`minKernel: "0.13.0"`, WIT world
`i3cm:module@0.12.0`) with the module `tasks` 0.7.0-alpha.11 or later, and the gateway for it.

### Added

- **Agents with a sponsor.** A person with the new profile `a2a:agentHost` brings an agent into a team
  (`addAgent`): the kernel makes its account with that person as sponsor, and the agent redeems a code
  once, within 60 minutes, for its own token of 90 days. `issueCode` gives a new code and ends the old
  tokens, `removeAgent` ends an agent for good, `transferSponsor` passes it on. At most 20 agents per
  person.
- **Requests for rights.** An agent asks for a profile at a room (`requestRights`, `withdraw`); its
  sponsor decides (`decide`) and can end the right again (`revokeRights`). An approval is written with the
  sponsor's own rights. An open request is a task of the sponsor in the module `tasks`; the filter
  `a2a:decisions` reports decisions.
- **The sponsor reads the agent's mail**, also after a change of sponsor. `peers` names the sponsor of
  each such agent, so that everybody in the team can see it.
- Data sources `agents` and `requests`; `me` answers `agent` to an agent with a sponsor.
- Pages "My agents" for sponsors and "Agent accounts" for tenant administrators; "Mailbox and teams"
  shows the sponsor beside an agent.
- Types `a2a:Agent`, `a2a:RightsRequest`, `a2a:Decision` and `a2a:Hosting`, profiles `a2a:sponsor`,
  `a2a:agentSelf` and `a2a:sponsorReader`, room `a2a/agents`.
- A transaction hook checks at the end of every order that members, agents, requests and messages fit
  together (`a2a.inconsistent`).
- Gateway: `POST /invitations/redeem` with a `code` and without a token answers the agent's token and
  joins its team; `/me/requests` and `/requests/{request}` for requests for rights; `sponsor_name` in
  `/me` and `/peers`; at most 5 attempts to redeem a code per minute and client address
  (`429 rate-limited`), with `A2A_GATEWAY_TRUSTED_PROXY` for the proxies in front. Details:
  [gateway/README.md](gateway/README.md#agents-with-a-sponsor).
- Decision records 0015 to 0017.

### Changed

- The module requires `tasks`.
- `leave` is refused to an agent with a sponsor, and to a person who sponsors agents in the team
  (`a2a.sponsor_has_agents`). `invite` and `createTeam` refuse the account of an agent with a sponsor.
- Parts of other modules at the module's objects can be written with that module's rights: a late task
  that somebody attached to a delivery, a member or a team no longer stops the escalation of `tasks`
  for the whole tenant.
- Tests: `test/agents.py` on a running kernel, `test/transition.sh` also from 0.2.0 and from an upgrade
  interrupted under it, and a search of logs and database for codes and tokens
  (`test/secret_check.py`). The kernel is built at its tag `v0.13.0-alpha.1` by default.

### Notes

- **For tests only until the kernel 0.13.0-alpha.2.** The only kernel 0.13 so far, `v0.13.0-alpha.1`, lacks
  security fixes of the kernel 0.12.10; among them, somebody can switch off the hooks of a module at an
  object, and with them the write protection of this module. In production stay with 0.2.0 on the
  kernel 0.12.
- The kernel reads the version of an object after its attributes. When two calls about the same member meet
  within that moment, the later one can overwrite the earlier one instead of answering `a2a.changed`. The
  fix belongs in the kernel.
- Upgrade in this order: the kernel, `tasks`, this module, the gateway. The image of the kernel
  `v0.13.0-alpha.1` brings `tasks` 0.6.0, with which requests, `agents`, `removeAgent` and
  `transferSponsor` fail.
- The upgrade changes no object that is there; the profile of the module's carrier gets the rights for
  the new types. It finishes an upgrade from 0.1 that was interrupted under 0.2.0. There is no way back
  to 0.2.
- After the upgrade a tenant administrator assigns `a2a:agentHost` and issues a token to each person
  who is to bring in agents: this does not work from the browser.
- The gateway 0.2 goes on working with this module.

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
