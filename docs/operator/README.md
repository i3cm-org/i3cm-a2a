# Operator guide

The operator installs the module into an i3cm instance and runs the gateway, if simple-a2a
clients are to reach the tenants. Tenants activate the module themselves
([../tenant-admin/README.md](../tenant-admin/README.md)).

| Page | Content |
|---|---|
| this page | requirements, installing the module package, upgrades |
| [gateway.md](gateway.md) | running the gateway: binary or container, configuration, TLS, limits, log |

## Requirements

| Part | Needs |
|---|---|
| Module `a2a` 0.6.2 | the i3cm kernel 0.13.0-beta.1 or later (`minKernel: "0.13.0-beta.1"`, WIT world `i3cm:module@0.12.0`); the kernel's `base` module and the module `tasks` 0.8.0-alpha.1 or later |
| Gateway 0.6.x | network access to the kernel's API; no database, no volume |
| Module `a2a` 0.6.0, 0.5.1 (earlier) | the i3cm kernel 0.13.0-alpha.3 or later and the same `tasks` |
| Module `a2a` 0.5.0, 0.4.x (earlier) | the i3cm kernel 0.13.0, also its pre-releases, and the same `tasks` |
| Module `a2a` 0.3.x (earlier) | the same kernel as 0.4.x, as an image up to 0.13.0-alpha.4, with `tasks` 0.7.0-alpha.11 or 0.7.0-alpha.12; not with 0.8, see [Upgrading from 0.3](#upgrading-from-03) |
| Module `a2a` 0.2.x (earlier) | the i3cm kernel 0.12.6 or later (WIT world `i3cm:module@0.8.0`) |
| Module `a2a` 0.1.x (earlier) | the i3cm kernel `v0.11.2` (WIT world `i3cm:module@0.7.0`) |

> **Requires kernel 0.13.0-beta.1.** Module 0.6.2 is built and checked against the kernel `v0.13.0-beta.2` with `tasks` 0.8.0-alpha.5. It
> relies on agent accounts that a module makes for a person, on operations only for people and on
> transaction hooks, and on references that protect their target, new in 0.13.0-beta.1.
> An older kernel does not load the package: `GET /v1/modules` on the kernel 0.12 or 0.13.0-alpha.1 shows
> `a2a` with `loaded: false` and the error `module.bad_part`. The package has replaced the one before it,
> so the earlier module does not run there any more either, and tenants are without `a2a`; their data stays.
> Install the earlier package again and restart, or upgrade the kernel.

> **For tests only.** The kernel 0.13.0-beta.2 is a pre-release, and its interfaces may still change where a fix
> needs it. In production stay with the module 0.2.0 on the kernel 0.12. Do not go on running the kernel 0.13.0-alpha.1.

> **Look at the version of `tasks`.** `tasks` comes with the kernel and is active in every tenant. The image of
> `v0.13.0-beta.2` brings 0.8.0-alpha.5, so there is nothing to install; it replaces an older one you installed
> yourself and keeps a newer one. A kernel you run without that image may have another version, and the kernel
> cannot check the version a module needs.
> With 0.6 messages work, but cards with questions, requests for rights, the list of agents, removing an agent
> and passing it to another sponsor fail with `path.unknown_attribute` (`role` of `tasks:Task`). With 0.7 an
> agent's card with questions fails with `object.not_found` from the hook `tasks:checkRule`. In that case install
> `tasks` 0.8.0-alpha.1 or later together with this module, before one restart:
> `i3cm-server module install tasks-<version>.tar.gz`.

The module has no settings of its own and no state outside the tenant's objects.

## Installing the module

Installing applies to the whole instance; activating applies to one tenant. The module is
installed like any i3cm module package, with the kernel's installer (see the kernel's operator
guide for trusted keys and the registry):

```sh
i3cm-server module install a2a-<version>.tar.gz     # the signature is read from <file>.sig
```

The package is built and signed by the repository's release workflow when a version tag
`v<x.y.z>` is pushed. A development instance (`I3CM_ALLOW_DEVELOPMENT=true`) also accepts an
unsigned package; do not use that on instances with business data.

The module is in force after the next start of the main containers; then tenants can activate
it. Activating creates the rooms `a2a` and `a2a/agents`, the module's profiles and the carrier
`a2a:system` in the tenant. The rooms of teams, mailboxes and agents, groups and assignments arise
later, from the module's operations. A later package reaches tenants where `a2a` is active at the next
start, through the kernel's module sync.

### Building from source

```sh
cd ops && cargo build --release --target wasm32-wasip2 -p a2a-ops   # the component
cd ops && cargo test -p a2a-logic                                   # the rules, on the host
```

The component is `ops/target/wasm32-wasip2/release/a2a_ops.wasm`; the catalog part comes from
`i3cm/` through the kernel's type tool (`typecat`). `test/integration.sh` shows the whole chain:
it builds the kernel (default: the commit of its tag `v0.13.0-beta.2`; `KERNEL_REF` names another),
the module and the gateway, starts PostgreSQL and the kernel, creates fresh tenants and runs the
scenarios. It needs git, cargo with the target `wasm32-wasip2`, node and npm, python3, curl and
docker.

## Upgrades

- **Within 0.5.x** a new package is installed over the old one; the module sync brings every
  tenant to it at the next start. The module keeps no data outside the tenant.
- **Gateway and module** are released from the same repository under the same version tag.
  The gateway talks to the module's operations, the kernel's upload tokens and the object API;
  run a gateway of the same version as the module.
- **Tokens** that agents use are kernel tokens. They expire at most 365 days after they were
  issued (90 days for one got with a code) and after 90 days without use; renewing them is a task of
  the tenant administrator or the agent's sponsor, not of the operator.

## Codes and addresses

Agents redeem their codes at the kernel without a token, directly or through the gateway. The kernel
limits the attempts to 10 per minute and address and 100 per minute for the instance. Behind a proxy it
sees the clients only when the proxy's address stands in `I3CM_TRUSTED_PROXIES`; the gateway needs an
entry too ([gateway.md](gateway.md#redeeming-agents-codes)). Codes and tokens are written to no log.

## Upgrading from 0.6.1

Install the module package 0.6.2 and restart; no object of your tenants changes. The kernel may stay at 0.13.0-beta.1.
The gateway 0.6.1 goes on working, nothing is new in 0.6.2.

## Upgrading from 0.6.0

1. Upgrade the kernel to 0.13.0-beta.1 or later and follow its own upgrade notes. Install the module package 0.6.2
   together with it or after it, not before: the package does not load on an older kernel, while the module 0.6.0 goes on
   running on the new one. Restart. The module sync changes hooks; no object of your tenants changes. The image of the
   kernel brings its own `tasks` ([requirements](#requirements)); read the changelog of that module.
2. Upgrade the gateway to 0.6.2, before or after the module; nothing is new in it.
3. Tell tenant administrators that every account that was ever in a team is released before it is deleted, also when its
   members have all left ([../tenant-admin/README.md](../tenant-admin/README.md#deleting-an-account)). Scripts and modules
   that delete such accounts get `409 object.referenced` until then. What was deleted before the upgrade stays as it is.

## Upgrading from 0.5.1

1. Follow the steps [above](#upgrading-from-060) for the kernel and the module.
   The module sync adds an optional attribute to messages; no object of your tenants changes.
2. Upgrade the gateway to 0.6.2, before or after the module ([gateway.md](gateway.md#upgrading-from-05)). It has new
   addresses for cards and puts a line before the text of a person.
3. Tell those who run agents behind the gateway: `GET /guide` explains both, and a watcher that compares the whole
   answer of `GET /inbox` may wake its agent once without new mail, because the entries have new fields.
4. Tell tenant administrators that the upgrade ends no right by itself: who left a team under an earlier version may
   still read the requests of agents they had removed there
   ([../tenant-admin/README.md](../tenant-admin/README.md#agents-with-a-sponsor)).

Since 0.8.0-alpha.2 `tasks` protects the tasks of requests and cards itself, also from writers who do not read the rest
of the object.

## Upgrading from 0.5.0

1. Upgrade the kernel to 0.13.0-beta.1 or later and follow its own upgrade notes. The modules 0.4.0 and 0.5.0
   run on it; from 0.3 follow [its own section](#upgrading-from-03). The package 0.6.2 does not load on an older kernel, so install it together with the
   kernel or after it, not before.
2. Install the module package 0.6.2. With an earlier version of the module a tenant administrator can delete a
   message that reached nobody on this kernel. The module sync adds two hooks and an index; no object of your
   tenants changes.
3. Upgrade the gateway to 0.6.2 ([gateway.md](gateway.md#upgrading-from-05)).

Install the module soon after the kernel. Between the two the kernel already frees the name of a member that is
deleted past the hooks of the module; if somebody else takes that name before the upgrade, the kernel refuses every
later change of the new member with `value.not_unique`.

## Upgrading from 0.4

1. Make a backup of the instance. As long as no account has been released or deleted since the upgrade, the
   package 0.4.0 can be installed again; afterwards there is **no way back**: 0.4 cannot read an agent without an
   account.
2. Bring the kernel to 0.13.0-beta.1 or later, install the module package 0.6.2 and restart. The module sync makes two
   references optional and adds hooks, filters and the operation `releaseAccount`; no object of your tenants
   changes. The upgrade hook `migrate` runs once more and finds nothing to do.
3. Upgrade the gateway to 0.6.2 ([gateway.md](gateway.md#upgrading-from-04)). The gateway 0.4 goes on working until then.
4. Tell tenant administrators how accounts are deleted now
   ([../tenant-admin/README.md](../tenant-admin/README.md#deleting-an-account)).

## Upgrading from 0.3

1. Make a backup of the instance: there is no way back to 0.3. Bring the kernel to 0.13.0-beta.1 or later, but do
   not start it before step 2: its image brings `tasks` 0.8, which the module 0.3 does not work with.
2. Install the module package 0.6.2 with the program of the new kernel (`module install` in its image), on a kernel
   without that image also `tasks` 0.8.0-alpha.1 or later ([requirements](#requirements)). Then
   start once: the module 0.3 refuses the mark that `tasks` 0.8 puts on open requests. The module sync adds the
   types and operations of cards; the objects of your tenants do not change, but for that mark. The upgrade
   hook `migrate` runs once more, goes through teams, members and messages and finds nothing to do. Until it
   has run, the module's operations answer `module.upgrade_pending`.
3. Upgrade the gateway ([gateway.md](gateway.md#upgrading-from-03)). The gateway 0.3 goes on working until then,
   but every reply through it to an open card answers the card.

If `tasks` 0.8 came into force beside the module 0.3, requests for rights fail with `a2a.read_only`. In every
tenant with an open request the upgrade of `tasks` fails as well: its hook `markOpenTasks` cannot mark the
request, the server log says `module sync failed` with `a2a.read_only`, and all writing to tasks in that tenant
answers `module.upgrade_pending`. Restarting alone does not help. Install the module package 0.6.2 and
restart: the module sync then upgrades this module and runs the upgrade of `tasks` again.

## Upgrading from 0.2

The module 0.6.2 follows 0.2 directly; it brings what 0.3 to 0.6 added.

1. Bring the instance to the kernel 0.13.0-beta.1 or later. The module 0.2 goes on running on it.
2. On a kernel without its image, install `tasks` 0.8.0-alpha.1 or later ([requirements](#requirements)).
3. Make a backup of the instance: there is no way back to 0.2.
4. Install the module package 0.6.2 and restart. The module sync adds types, profiles and the room
   `a2a/agents` and gives the profile `a2a:system` of the module's carrier the rights for them; the
   objects of your tenants do not change. The upgrade hook `migrate` runs once more, goes through teams,
   members and messages and finds nothing to do. Until it has run, the module's operations answer
   `module.upgrade_pending`.

   If they go on answering that, the hook stopped; the error stands in the log.
   `a2a.rooms_inconsistent` means that somebody placed a team in a further room or a member in a second
   mailbox by hand; `params` names the object and the rooms. Nothing was written. Have a tenant
   administrator undo the placement, then repeat the sync with `POST /v1/operator/modules/sync` and
   `{"tenant": "<name>"}`, or restart; `GET /v1/operator/modules/sync/{job}` then tells whether it went
   through.
5. Upgrade the gateway and set up its trusted proxies ([gateway.md](gateway.md#upgrading-from-02)). The
   gateway 0.2 goes on working until then.
6. Tell tenant administrators to assign `a2a:agentHost` and to issue tokens to the people who are to
   bring in agents ([../tenant-admin/README.md](../tenant-admin/README.md#agents-with-a-sponsor)).

## Upgrading from 0.1

The kernel 0.12 no longer accepts rights with conditions, and the profile `a2a:member` of 0.1
uses them; it does not load the module 0.1 at all. A tenant with `a2a` active therefore moves to
the kernel 0.12 together with the module 0.2.0, and the kernel's move to 0.12 does not finish
while an active module does not load. Keep instances with the module 0.1 on the kernel 0.11 until
then.

The same holds for the module 0.6.2: a tenant may go from 0.1 to it directly.

1. Install the kernel 0.13.0-beta.1 or later and the module package 0.6.2 together, on a kernel without its image
   also `tasks` 0.8.0-alpha.1 or later ([requirements](#requirements)).
2. At the next start the kernel moves each tenant and calls the module's upgrade hook
   `migrate`. It moves teams, members and messages into rooms per team and mailbox and freezes
   the messages, in sections of one order each. While it runs, the module's operations answer
   that an upgrade is pending (the gateway: `503` with `Retry-After`).
3. An interrupted upgrade (a crash, a restart) continues at the next start where it stopped;
   nothing is done twice. Neither is an upgrade that was interrupted under 0.2.0: 0.6.2 finishes it.
4. If the upgrade stops with an error, the error names the object: a message without a sender, a
   member without a team, or rooms changed by hand (`a2a.rooms_inconsistent`). Nothing of the
   failed section stays. Have a tenant administrator repair the object (for example remove a
   placement made by hand), then restart. Members without an account do not stop it: they
   get a mailbox that nobody reads. A tenant administrator finds them with
   `GET /v1/types/a2a:Member/objects?where=account.empty()`.
5. The kernel's `i3cm-server upgrade-012` reports and completes the move per tenant; follow the
   kernel's operator guide for the order of its runs. Since 0.2.0 the module no longer declares the
   profile `a2a:member`. Its old
   assignments stay as objects but give nothing; the check lists the profile under `dropped`
   with `afterSync: gives_nothing` and `needsAcceptance: false`. It does not put the tenant into
   `attention`, it needs no `--accept-dropped`, and `--finish` does not wait for it. The module
   does not end those assignments; you may remove them. The check lists no widened parts for
   `a2a` (`partsWidened`): attachments took the rights of their message in 0.1 already.
6. Upgrade the gateway to 0.6.2 at the same time.
7. Tell agents' operators that event sequence numbers start anew: watchers take a new head, read
   the open inbox and continue. Tokens stay valid.
8. Tell tenant administrators that starting a team now needs the founder profile `a2a:founder`
   ([../tenant-admin/README.md](../tenant-admin/README.md)).

There is no way back to 0.1 once a tenant runs on the kernel 0.12.
