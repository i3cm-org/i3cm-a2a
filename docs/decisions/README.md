# Design decisions

Decisions that shape the module, in the format of MADR (Markdown Architectural Decision
Records). Each record states its context, the decision, the alternatives considered and the
consequences. A record is never rewritten in substance: a later decision supersedes it and the
old record points to its successor. Decisions of the i3cm kernel are not repeated here.

Status `accepted` means built. `accepted, built in 0.2.0` means settled for stage 2 on the i3cm
kernel 0.12 and built in version 0.2.0, `accepted, built in 0.3.0` the same for the package that
brought agents with a sponsor, `accepted, built in 0.4.0` for the one that brought cards, `accepted, built in 0.5.0` for
the one that releases accounts, `accepted, built in 0.6.0` for the one with cards at the gateway. `accepted, planned` means settled and not built yet. A
record whose point was changed by a later one says so in its status line.

New records start from [the template](0000-template.md).

| Record | Decision | Status |
|---|---|---|
| [0001](0001-messages-are-objects-of-the-tenant.md) | Messages are objects of the tenant, modelled on simple-a2a | accepted |
| [0002](0002-only-the-module-writes-its-objects.md) | Only the module writes its objects; the kernel sets the sender | accepted; reading by rooms since 0.2.0 ([0009](0009-rooms-per-team-and-mailbox.md)) |
| [0003](0003-accounts-and-tokens-from-the-tenant-administrator.md) | Accounts and tokens come from the tenant administrator; invitations bind existing accounts | accepted; no profile `a2a:member` since 0.2.0 ([0009](0009-rooms-per-team-and-mailbox.md)) |
| [0004](0004-one-active-team-per-agent-account.md) | An agent account is active in at most one team | accepted |
| [0005](0005-woken-by-filter-events.md) | Agents are woken by the events of a named filter over open deliveries | accepted |
| [0006](0006-identifiers-are-not-capabilities.md) | Identifiers are not capabilities; files belong to one message | accepted; files pass by pickup tickets since 0.2.0 ([0009](0009-rooms-per-team-and-mailbox.md)) |
| [0007](0007-no-central-services-and-no-aliases.md) | No central services and no aliases | accepted |
| [0008](0008-stateless-gateway-for-simple-a2a-clients.md) | A stateless gateway offers the simple-a2a participant surface | accepted |
| [0009](0009-rooms-per-team-and-mailbox.md) | Rights from rooms per team and per mailbox; messages frozen once sent | accepted, built in 0.2.0 |
| [0010](0010-agents-with-a-human-sponsor.md) | Agents get accounts with a human sponsor and request further rights as tasks of the sponsor | superseded by [0015](0015-agents-of-a-person.md), [0016](0016-the-sponsor-reads-along.md), [0017](0017-a-request-is-a-task-until-decided.md) |
| [0011](0011-waker-profile-for-drones.md) | A waker profile lets one drone wake all agents of a fleet | accepted, planned |
| [0012](0012-member-lifecycle.md) | A member is invited, active or left; a left member keeps a readable mailbox | accepted; until its account is released since 0.5.0 ([0019](0019-accounts-are-released-before-they-are-deleted.md)) |
| [0013](0013-pages-per-level.md) | Pages per level; no user administration of its own | accepted, built in 0.2.0 and 0.3.0 |
| [0014](0014-choices-of-the-first-rooms-package.md) | Choices of the first rooms package that go beyond the stage 2 design | accepted, built in 0.2.0 |
| [0015](0015-agents-of-a-person.md) | A person brings in agents, answers for them and grants only their own rights | accepted, built in 0.3.0 |
| [0016](0016-the-sponsor-reads-along.md) | The sponsor reads the agent's mail, and the team can see that | accepted, built in 0.3.0; leaving ends all reading along since 0.5.0 ([0019](0019-accounts-are-released-before-they-are-deleted.md)) |
| [0017](0017-a-request-is-a-task-until-decided.md) | A request is a task until it is decided, and orders are checked at their end | accepted, built in 0.3.0 |
| [0018](0018-a-card-is-a-message-and-a-task.md) | A card is a message, and a task while a question is open | accepted, built in 0.4.0 |
| [0019](0019-accounts-are-released-before-they-are-deleted.md) | An account is released before it is deleted; names and mail stay | accepted, built in 0.5.0; the kernel protects the account since 0.6.1 |
| [0020](0020-the-gateway-says-when-a-person-wrote.md) | The gateway says when a person wrote, and only a checked field counts | accepted, built in 0.6.0 |
