# Running the gateway

The gateway offers the participant surface of simple-a2a in front of a kernel that runs the
module. It is one program without stored state: no database, no files, no cache, no sessions. Any number
of instances can run side by side, and a restart loses nothing. Its HTTP API is described in
[../developer/interfaces.md](../developer/interfaces.md#gateway-http-api).

- **It holds no token.** It passes the caller's `Authorization` header to the kernel unchanged
  and checks only that it is present; the kernel decides whether it holds. Only an agent that
  redeems a code comes without a token; it gets one in the answer, and the gateway forgets it.
- **It logs no secrets.** Codes, tokens, pickup tickets and request bodies appear in no log line and
  in no refusal.
- **It talks only to the configured kernel.** Every outgoing call goes to `A2A_GATEWAY_KERNEL`;
  redirects are not followed.
- **It never contacts a client.**

## Configuration

The gateway reads its configuration from the environment.

| Variable | Meaning | Default |
|---|---|---|
| `A2A_GATEWAY_KERNEL` | Base address of the kernel, starting with `http://` or `https://`. Required; without it the gateway exits with status 2. | none |
| `A2A_GATEWAY_LISTEN` | Address and port to listen on. | `127.0.0.1:8080` (the container image sets `0.0.0.0:8080`) |
| `A2A_GATEWAY_BASE` | The gateway's own base address as clients reach it, for example `https://a2a.example.org`. | derived per request |
| `A2A_GATEWAY_MAX_REQUESTS` | Requests handled at the same time; further ones wait. A value that is not a whole number above 0 counts as unset. | `64` |
| `A2A_GATEWAY_TRUSTED_PROXY` | The reverse proxies in front of the gateway whose `X-Forwarded-For` is believed: addresses or CIDR ranges, comma-separated. Only the proxies themselves, never a network with clients in it (see the warning below). With an entry that is neither, the gateway exits with status 2. | none: the peer of the connection is the client |

**Name only the proxies themselves, never a network in which clients stand.** Whoever connects from a
trusted address can write any client address into `X-Forwarded-For`: such a client escapes the limit
on attempts to redeem a code, uses up the attempts of others, and the gateway passes the invented
address on to the kernel. A CIDR range is meant for a network that holds nothing but proxies.

The base address appears only in the texts of `GET /` and `GET /guide`. Without
`A2A_GATEWAY_BASE` the gateway takes the host from the `Host` header (if it holds only letters,
digits, `.`, `-`, `:`, `[` and `]`; otherwise `localhost`) and the scheme `https` if
`X-Forwarded-Proto` is exactly `https`, else `http`. Set `A2A_GATEWAY_BASE` whenever clients
reach the gateway under one fixed address.

## Running it

**As a binary** (Rust 1.85 or later, edition 2024):

```sh
cd gateway && cargo build --release
A2A_GATEWAY_KERNEL=https://kernel.example.org \
A2A_GATEWAY_BASE=https://a2a.example.org \
  target/release/a2a-gateway
```

**As a container**, built from `gateway/Containerfile`:

```sh
cd gateway && docker build -f Containerfile -t a2a-gateway .
docker run -d --name a2a-gateway -p 127.0.0.1:8080:8080 \
  -e A2A_GATEWAY_KERNEL=https://kernel.example.org \
  -e A2A_GATEWAY_BASE=https://a2a.example.org \
  a2a-gateway
```

The image is `debian:bookworm-slim` with the binary and `ca-certificates`; it runs as user
`10001` and listens on port 8080. No image is published yet: build it
from `gateway/Containerfile`. A later release publishes `ghcr.io/i3cm-org/a2a-gateway`.

| Topic | Behaviour |
|---|---|
| Health | `GET /health` answers `{"status": "ok"}` without a token. It says that the gateway runs, not that the kernel is reachable. |
| Stopping | On `SIGTERM` or `SIGINT` it stops accepting and finishes open requests. |
| Log | Standard error carries one line at start and one per call in which the kernel was not reached. There is no access log. |
| Kernel unreachable | The client gets `500 internal-error` without the cause; the cause is in the log. |
| TLS towards the kernel | Checked against the operating system's certificate authorities; add a private authority to the system store. |

## Behind TLS

The gateway speaks plain HTTP. Tokens travel in every request, so put a reverse proxy that
terminates TLS in front of it and let the gateway listen only where that proxy reaches it. The
proxy must:

- pass `Authorization`, `Accept`, `Accept-Language`, `Content-Type`, `Idempotency-Key` and
  `A2A-Member` on;
- either pass `Host` on and set `X-Forwarded-Proto: https`, or leave both to `A2A_GATEWAY_BASE`;
- add the client's address to `X-Forwarded-For` and be named in `A2A_GATEWAY_TRUSTED_PROXY`, so that
  attempts to redeem a code are counted per client and not for the proxy as a whole;
- allow request bodies of 64 MiB if files of that size are to pass.

Use `https://` for `A2A_GATEWAY_KERNEL` as well, unless kernel and gateway share a host or a
private network.

## Reaching the kernel

Point `A2A_GATEWAY_KERNEL` at the kernel's server itself, on its port in the internal network,
not at the web container that serves the browser interface. Uploads go to the upload address the
kernel names, which then lies on the same host as `A2A_GATEWAY_KERNEL` (see
[Files](#limits-and-times)).

## Redeeming agents' codes

`POST /invitations/redeem` with a code is the one address that does something without a token. Two
limits protect it, both counted per client address:

| Limit | Where | Answer |
|---|---|---|
| 5 attempts per minute and address | in the memory of each gateway instance; a restart starts anew. An IPv6 network of 64 bits (`/64`) counts as one address | `429 rate-limited`, `Retry-After: 60` |
| 10 attempts per minute and address, 100 per minute for the instance | the kernel | the same, with `a2a_error: invitation.rate_limited` |

The kernel still gets the full address. An instance counts at most 10,000 addresses at a time; when as
many have tried within a minute, further ones get `429 rate-limited` until there is room again.

For the kernel to see the clients and not only the gateway:

1. Point the gateway at the kernel's server directly (above). The web container's nginx replaces
   `X-Real-IP` with the address of its own peer.
2. Add exactly the gateway's address to the kernel's `I3CM_TRUSTED_PROXIES`: one address, not a
   whole network. Whoever stands there can name any address as the client's.

Without the entry everything works, but the kernel counts the gateway as one client: all agents
together have 10 attempts per minute.

- **Many agents behind one address:** 20 agents need about four minutes to redeem their codes. Spread
  them out, or let them wait as long as `Retry-After` says.
- **An invitation for a person** that is sent here is used up: the kernel redeems it before the
  gateway can see what it was. The gateway drops the kernel's cookie and refuses the request. Send
  people their link, agents their code.

## Limits and times

| What | Limit | When it passes |
|---|---|---|
| JSON request body | 3 MiB | `413 too-large` |
| Text of `PUT /me/self` | 64 KiB | `413 too-large` |
| File of `POST /files` | 64 MiB, streamed | `413 too-large` |
| Body with a code, without a token | 8 KiB | `413 too-large` |
| Attempts to redeem a code | 5 per minute and address | `429 rate-limited`, `Retry-After: 60` |
| Requests at the same time | `A2A_GATEWAY_MAX_REQUESTS`; waiting up to 20 s | `500 internal-error`, `Retry-After: 30` |
| JSON or text body arriving | 30 s in all | `400 invalid-input` |
| File arriving or leaving | 60 s between two pieces | `400 invalid-input` / the download breaks off |
| Connecting to the kernel | 10 s | `500 internal-error` |
| A call of a module operation | 90 s | `500 internal-error` |
| A request holding its turn | 600 s | `400 invalid-input` before the answer began |

The four open addresses and refusals for an unknown address, a missing token or an announced body
that is too large are answered outside the limit of concurrent requests. Every request costs the
kernel two calls in most cases (`me` and the operation); nothing is cached. `503 tenant.syncing`
of the kernel arrives at the client as `500 internal-error` and is not retried.

- **Upgrades and busy tenants.** While the kernel reports a pending upgrade of the tenant or the
  module (`tenant.upgrade_pending`, `module.upgrade_pending`), the gateway answers
  `503 unavailable` with `Retry-After: 30`. After `tenant.busy`, `order.retry` or `a2a.changed` it
  repeats the call once with the same `Idempotency-Key` (it creates one for sending, cards and inviting when the
  client sent none), then answers the same `503`.
- **Files.** `POST /files` asks the kernel for an upload token and sends the bytes to the upload
  address the kernel names. The gateway uses that address only when it lies on the host of
  `A2A_GATEWAY_KERNEL`; otherwise it answers `500 internal-error`. Behind a proxy, make the kernel
  name its upload address on the same host the gateway reaches it under.

## Upgrading from 0.5

Gateway 0.6.1 belongs to module 0.6.1. It has no new settings, and either of them may be upgraded first.

- New are the addresses `/cards`, `/cards/{message_id}` and `/cards/{message_id}/withdrawn`. A proxy that lets only
  known addresses through needs them.
- `GET /messages/{message_id}/body` puts a line before the text of a person
  ([../developer/interfaces.md](../developer/interfaces.md#who-wrote-a-message)). With the module 0.5 behind it, that line
  and the fields `sender_person` and `answers` are missing.

## Upgrading from 0.4

Gateway 0.6.1 belongs to module 0.6.1. For its clients the same is new as [from 0.5](#upgrading-from-05). Releasing an
account has no address here: a tenant administrator does it at the kernel.

## Upgrading from 0.3

Gateway 0.6.1 belongs to module 0.6.1. It has no new settings. Upgrade the module first; the gateway 0.3.0 goes
on working until you replace it. Until then a person cannot ask back about a card through it: every reply to an
open card answers the card.

## Upgrading from 0.2

Gateway 0.6.1 needs the kernel 0.13.0-alpha.3 or later. Upgrade the kernel and the module first; the gateway 0.2.0 goes
on working with the module 0.6.1 until you replace it.

- Set `A2A_GATEWAY_TRUSTED_PROXY` if a reverse proxy stands in front, and the kernel's
  `I3CM_TRUSTED_PROXIES` ([above](#redeeming-agents-codes)).
- The proxy must let `POST /invitations/redeem` through without an `Authorization` header.
- Existing clients see no change except additional fields: `agent` and `sponsor_name` in
  `GET /peers`, `sponsor_name` in `GET /me`, only for agents with a sponsor.

## Upgrading from 0.1

Gateway 0.2.0 belongs to module 0.2.0 on the kernel 0.12.6 or later; replace the gateway when the module is
upgraded. It has no new settings. It uses upload tokens instead of the kernel's uploads, deletes
nothing after a call, and answers `503` during upgrades.
