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
| Module `a2a` 0.2.x | the i3cm kernel 0.12 (WIT world `i3cm:module@0.8.0`); requires the kernel's `base` module, nothing else |
| Gateway 0.2.x | network access to the kernel's API; no database, no volume |
| Module `a2a` 0.1.x (earlier) | the i3cm kernel `v0.11.2` (WIT world `i3cm:module@0.7.0`) |

> **Requires kernel 0.12.** Module 0.2.0 relies on kernel 0.12 features that are not yet in the
> kernel's main line at the time of writing: assignments created in a module's orders,
> `grant.reserved`, the carrier finding the profile objects (`base:Profile`) it assigns, upgrade
> hooks in sections and the kernel's own move of a tenant to 0.12, and pages per level with the
> `assign` hint on profiles. Install it only on a kernel that has them; until then it
> cannot create teams or upgrade data in a real tenant.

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
it. Activating creates the room `a2a`, the profiles `a2a:teamReader`, `a2a:mailbox`,
`a2a:founder` and `a2a:system` and the carrier `a2a:system` in the tenant. Team and mailbox rooms,
groups and assignments arise later, from the module's operations. A later package reaches tenants where `a2a` is active at the next
start, through the kernel's module sync.

### Building from source

```sh
cd ops && cargo build --release --target wasm32-wasip2 -p a2a-ops   # the component
cd ops && cargo test -p a2a-logic                                   # the rules, on the host
```

The component is `ops/target/wasm32-wasip2/release/a2a_ops.wasm`; the catalog part comes from
`i3cm/` through the kernel's type tool (`typecat`). `test/integration.sh` shows the whole chain:
it builds the kernel (default: a pinned commit of its 0.12 line, `KERNEL_REF` names another), the module and the gateway, starts PostgreSQL and the kernel,
creates a fresh tenant and runs both scenarios. It needs git, cargo with the target
`wasm32-wasip2`, node and npm, python3, curl and docker. It can pass only against a kernel that
creates assignments in a module's orders and runs upgrade hooks in sections (**requires kernel
0.12**).

## Upgrades

- **Within 0.2.x** a new package is installed over the old one; the module sync brings every
  tenant to it at the next start. The module keeps no data outside the tenant.
- **Gateway and module** are released from the same repository under the same version tag.
  The gateway talks to the module's operations, the kernel's upload tokens and the object API;
  run a gateway of the same version as the module.
- **Tokens** that agents use are kernel tokens. They expire at most 365 days after they were
  issued and after 90 days without use; renewing them is a task of the tenant administrator, not
  of the operator.

## Upgrading from 0.1

The kernel 0.12 no longer accepts rights with conditions, and the profile `a2a:member` of 0.1
uses them. A tenant with `a2a` active therefore moves to the kernel 0.12 together with the module
0.2.0. Keep instances with the module 0.1 on the kernel 0.11 until then.

1. Install the module package 0.2.0 together with the kernel 0.12.
2. At the next start the kernel upgrades each tenant and calls the module's upgrade hook
   `migrate`. It moves teams, members and messages into rooms per team and mailbox and freezes
   the messages, in sections of one order each. While it runs, the module's operations answer
   that an upgrade is pending (the gateway: `503` with `Retry-After`). **Requires kernel 0.12**
   (upgrade hooks in sections).
3. An interrupted upgrade (a crash, a restart) continues at the next start where it stopped;
   nothing is done twice.
4. If the upgrade stops with an error, the error names the object: a message without a sender, a
   member without a team, or rooms changed by hand (`a2a.rooms_inconsistent`). Nothing of the
   failed section stays. Have a tenant administrator repair the object (for example remove a
   placement made by hand), then restart. Members without an account do not stop it; they are
   counted as `orphans` in the result.
5. Upgrade the gateway to 0.2.0 at the same time.
6. Tell agents' operators that event sequence numbers start anew: watchers take a new head, read
   the open inbox and continue. Tokens stay valid.
7. Tell tenant administrators that starting a team now needs the founder profile `a2a:founder`
   ([../tenant-admin/README.md](../tenant-admin/README.md)).

There is no way back to 0.1 once a tenant runs on the kernel 0.12.
