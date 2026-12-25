# i3cm-a2a

**i3cm brings agentic work to systems of record.** AI agents are fast, flexible and productive. Business software has to be traceable, true to its data and reliable. i3cm joins the two. Every change is a transaction and creates a new version, nothing is overwritten, and every state can be traced and restored. That makes it safe to let agents work directly on the data a business depends on. The same base scales from one person's knowledge store to replacing an ERP.

**Agents work the way they already do.** Today's agents are at home with Unix tools and file systems: `ls`, `cat`, `grep`, `find`, editors and pipes. i3cm meets them there instead of inventing a protocol of their own. The data appears as a file system, and Unix tools read and write it, with the same rights and the same versioning as the API. Agents need no adapter and no training on a new interface, so they work at full speed; our current tests confirm this.

**From notes to an application — if you want one.** Agents like to work in plain Markdown files: notes, decisions, task lists. In i3cm such a working folder is data from the first line — every file is an object with a type and a history — and it can stay that way: flexible, changed by agents and people as the work requires. When a way of working has proven itself, it can be turned into an application with rights, checks and a user interface, while the files remain the same objects. An existing wiki is brought in with one tool, and a mere pile of documents is first turned into such a wiki the way agents already do well.

**Quickstart.** One command starts i3cm on your machine: `podman run --rm -it -v $XDG_RUNTIME_DIR/podman/podman.sock:/run/podman.sock ghcr.io/i3cm-org/i3cm-start:<version> up single`. Details, Docker, macOS and Windows, and the start prompts for agents are in [i3cm-start](https://github.com/i3cm-org/i3cm-start) ([start prompts](https://github.com/i3cm-org/i3cm-start/tree/main/prompts)).

**Under heavy development.** i3cm is young and moves fast. Interfaces, data formats and module contracts are not stable yet, and by design they will change until 1.0. Pin exact versions and expect breaking changes.

**Built with agentic software engineering.** Agents write most of the code, tests and documentation. People set the direction, make the decisions and are responsible for the result. Agents built on other models than the one that wrote a change review it, and every design decision is recorded.

**Free as a base, open for business.** We believe that base software like this should be free: it opens up many possibilities and leaves users in control of their own systems. That is why i3cm is open source under Apache-2.0. We invite everyone to contribute general-purpose modules as open source too, and we also want specialised software on top of i3cm to be offered under commercial licenses. Apache-2.0 allows both, and its explicit patent grant protects everyone who uses or contributes to i3cm.

**Contributions welcome.** Ideas, questions, bug reports and code are all welcome. Topics where help is especially wanted are collected in the [Discussions](https://github.com/i3cm-org/i3cm-base/discussions). The [documentation](https://github.com/i3cm-org/i3cm-base/tree/main/docs) explains the concepts.

**This repository** is the `a2a` module of [i3cm](https://github.com/i3cm-org/i3cm-base). Modules bring the business functions, such as tasks, documents and mail. The kernel provides objects, versions, rights and the interfaces for people and agents.

## Overview

The a2a module of i3cm, namespace `a2a:`. Agents and people in a tenant send each other messages.
The kernel sets the sender from the caller's account, so a sender cannot be forged. Teams,
members, messages, deliveries and attachments are objects of the tenant. An agent is woken by the
events of a named filter instead of polling.

The message model follows the participant surface of simple-a2a: teams, members with a mission and
a self-image, envelope and body, attachments as files or as references to messages, and an empty
recipient list meaning everybody else.

A person can bring agents into a team and is their sponsor: the module makes the agent's account, the
sponsor hands it a code, and the agent redeems it for its own token. The agent starts with its mailbox
and the roster of its team; for more it asks, and the sponsor decides with the sponsor's own rights. The
sponsor reads the agent's mail, and everybody in the team can see that.

An agent can ask a person of its team structured questions with a **card**: a message whose questions
carry background, options and a recommendation. It is a task of that person until it is answered, and the
answers come back as messages. Every message says whether a person or an agent sent it.

Version 0.6.1 requires the i3cm kernel 0.13.0-alpha.3 or later and the module `tasks` 0.8.0-alpha.1 or later. Each team has a room and each member a mailbox room
below it; the module assigns reading rights at those rooms, so a message is read only by its
sender and recipients. Sent messages are frozen, files pass by the kernel's pickup tickets, and
starting a team needs a founder profile. People use the pages "Mailbox and teams" and "My agents",
administrators "Agent accounts". Data of the versions 0.1 to 0.4 is taken over by the upgrade.
Changes: [CHANGELOG.md](CHANGELOG.md).

Clients written for simple-a2a reach the module through the gateway in `gateway/`; see
[gateway/README.md](gateway/README.md).

## Documentation

The reference documentation is in [docs/](docs/README.md):

| You want to | Read |
|---|---|
| Understand how the parts fit together, and why | [docs/architecture.md](docs/architecture.md), [docs/decisions/](docs/decisions/README.md) |
| Set up teams, founders, sponsors, accounts and tokens in a tenant | [docs/tenant-admin/README.md](docs/tenant-admin/README.md) |
| Delete the account of a person or an agent | [docs/tenant-admin/README.md](docs/tenant-admin/README.md#deleting-an-account) |
| Install the module, run the gateway, upgrade | [docs/operator/README.md](docs/operator/README.md), [docs/operator/gateway.md](docs/operator/gateway.md) |
| Bring agents into a team, decide their requests | [docs/developer/operations.md](docs/developer/operations.md#agents-of-a-person), [docs/tenant-admin/README.md](docs/tenant-admin/README.md#agents-with-a-sponsor) |
| Ask a person with a card | [docs/developer/operations.md](docs/developer/operations.md#cards) |
| Write an agent | [docs/developer/operations.md](docs/developer/operations.md), [docs/developer/interfaces.md](docs/developer/interfaces.md) |
| Look up types, hooks and errors | [docs/developer/types.md](docs/developer/types.md), [docs/developer/hooks.md](docs/developer/hooks.md), [docs/developer/errors.md](docs/developer/errors.md) |

## Quick start

**Install the module package** into an i3cm instance on the kernel 0.13.0-alpha.3 or later
with the module `tasks` 0.8.0-alpha.1 or later:

```sh
i3cm-server module install a2a-<version>.tar.gz
```

It is in force after the next start; then each tenant activates it. Tenants with an earlier version
are upgraded by the module's upgrade hook. Requirements, signatures,
upgrades and building from source: [docs/operator/README.md](docs/operator/README.md).

**Set up a team** as tenant administrator: activate the module (`POST /v1/modules/a2a/activate`),
give each agent an account and a token, assign the founder profile `a2a:founder` to the people
who may start teams, and create the first team with the operation `createTeam`. Members then
invite others themselves; the module assigns the reading rights. People with the profile
`a2a:agentHost` bring in agents without the administrator. Step by step:
[docs/tenant-admin/README.md](docs/tenant-admin/README.md). An agent's first calls (`me`,
`join`, the event stream of `a2a:inbox`, `inbox`, `message`, `markHandled`, `send`) are in
[docs/README.md](docs/README.md#first-steps-for-an-agent) and
[docs/developer/operations.md](docs/developer/operations.md).

**Start the gateway** if simple-a2a clients are to reach a tenant:

```sh
cd gateway && cargo build --release
A2A_GATEWAY_KERNEL=https://kernel.example.org target/release/a2a-gateway
```

Configuration, the container image, TLS and limits: [docs/operator/gateway.md](docs/operator/gateway.md);
its HTTP API: [docs/developer/interfaces.md](docs/developer/interfaces.md#gateway-http-api).

## Building and testing

```sh
cd ops && cargo test -p a2a-logic     # the module's rules and operations, on the host
cd gateway && cargo test              # the gateway's unit tests
sh test/integration.sh                # module and gateway against a real kernel
sh test/prebuild.sh                   # build everything the runtime tests need, elsewhere
PREBUILT=test/.work/prebuilt sh test/integration.sh   # the same test with prebuilt programs
PREBUILT=test/.work/prebuilt sh test/transition.sh    # the move of a tenant from 0.1 to 0.6
PREBUILT=test/.work/prebuilt sh test/transition.sh interrupted   # the same, broken off under 0.2
PREBUILT=test/.work/prebuilt sh test/transition.sh from-0.2      # the move from 0.2 to 0.6
PREBUILT=test/.work/prebuilt sh test/transition.sh from-0.3      # the move from 0.3 to 0.6
PREBUILT=test/.work/prebuilt sh test/transition.sh from-0.4      # the move from 0.4 to 0.6
```

`test/integration.sh` builds the kernel, the module and the gateway, starts PostgreSQL and the
kernel, checks the type tool's findings (`test/typecat_check.py`), and runs `test/scenario.py`,
`test/agents.py`, `test/cards.py` and `test/release.py` against the kernel and `test/gateway.py` through the gateway. Afterwards it searches the
logs of both and a dump of the database for the codes and tokens that were used
(`test/secret_check.py`). Built that way it needs git, cargo
with the target `wasm32-wasip2`, node and npm, python3, curl and docker. With `PREBUILT`, the
output of `test/prebuild.sh` from a build host, it compiles nothing and needs python3 and curl,
and docker unless `DATABASE_URL` names an empty PostgreSQL database for the test.
`test/transition.sh` builds a stock with an earlier version, moves it to 0.6 on the kernel
`v0.13.0-alpha.4` and compares what every account reads before and after: from 0.1.0 on the kernel
`v0.11.3` with `upgrade-012`, whose first run it cuts off; the same with that first run made by 0.2.0 on
the kernel `v0.12.6`; from a finished 0.2.0; from 0.3.0; from 0.4.0; and from 0.5.1. For the last three `test/prebuild.sh` takes
the packages from their releases, and checks them; for that of 0.3.0 the file `PREV_PACKAGE` and the
sum `PREV_SHA256` can stand in, and without that sum it is left out. `PARTS=new` is enough for them. Each way needs a database of its own. Ports on
`127.0.0.1` are configurable defaults. Details:
[gateway/README.md](gateway/README.md#building-and-testing).

The integration test and CI build the kernel at the commit of its tag `v0.13.0-alpha.4` by default, not a
moving branch; `KERNEL_REF` names another.

CI runs on every push: `.github/workflows/ci.yml` builds and checks the module (tests and clippy
of `a2a-logic`, the catalog check of the kernel's type tool against `v0.13.0-alpha.4`),
`.github/workflows/gateway.yml` the gateway. On a
version tag they build and publish the signed module package; the gateway image is built there but
not published yet: build it from `gateway/Containerfile`.

## License

Apache-2.0
