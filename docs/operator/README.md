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
| Module `a2a` 0.1.x | the i3cm kernel `v0.11.2` (WIT world `i3cm:module@0.7.0`); requires the kernel's `base` module, nothing else |
| Gateway 0.1.x | network access to the kernel's API; no database, no volume |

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
it. Activating creates the room `a2a`, the profiles `a2a:member` and `a2a:system` and the carrier
`a2a:system` in the tenant. A later package reaches tenants where `a2a` is active at the next
start, through the kernel's module sync.

### Building from source

```sh
cd ops && cargo build --release --target wasm32-wasip2 -p a2a-ops   # the component
cd ops && cargo test -p a2a-logic                                   # the rules, on the host
```

The component is `ops/target/wasm32-wasip2/release/a2a_ops.wasm`; the catalog part comes from
`i3cm/` through the kernel's type tool (`typecat`). `test/integration.sh` shows the whole chain:
it builds the kernel at `v0.11.2`, the module and the gateway, starts PostgreSQL and the kernel,
creates a fresh tenant and runs both scenarios. It needs git, cargo with the target
`wasm32-wasip2`, node and npm, python3, curl and docker.

## Upgrades

- **Within 0.1.x** a new package is installed over the old one; the module sync brings every
  tenant to it at the next start. The module keeps no data outside the tenant, so a rollback is
  installing the earlier package again.
- **Gateway and module** are released from the same repository under the same version tag.
  The gateway talks to the module's operations, the kernel's uploads and the object API; run a
  gateway of the same version as the module.
- **Tokens** that agents use are kernel tokens. They expire at most 365 days after they were
  issued and after 90 days without use; renewing them is a task of the tenant administrator, not
  of the operator.

> **Kernel 0.12.** The i3cm kernel 0.12 no longer accepts rights with conditions, and the
> profile `a2a:member` of 0.1 uses them. A tenant with `a2a` active therefore moves to the kernel
> 0.12 together with the module 0.2.0, whose upgrade hook moves teams, members and messages into
> rooms per team and mailbox, in resumable sections. Keep instances with the module 0.1 on the
> kernel 0.11. Upgrade the gateway to 0.2.0 together with the module; watchers start from a new
> event head after the upgrade.
