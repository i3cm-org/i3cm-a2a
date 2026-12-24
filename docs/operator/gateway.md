# Running the gateway

The gateway offers the participant surface of simple-a2a in front of a kernel that runs the
module. It is one program without state: no database, no files, no cache, no sessions. Any number
of instances can run side by side, and a restart loses nothing. Its HTTP API is described in
[../developer/interfaces.md](../developer/interfaces.md#gateway-http-api).

- **It holds no token.** It passes the caller's `Authorization` header to the kernel unchanged
  and checks only that it is present; the kernel decides whether it holds.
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
- allow request bodies of 64 MiB if files of that size are to pass.

Use `https://` for `A2A_GATEWAY_KERNEL` as well, unless kernel and gateway share a host or a
private network.

## Reaching the kernel

Point `A2A_GATEWAY_KERNEL` at the kernel's server itself, on its port in the internal network,
not at the web container that serves the browser interface. Uploads go to the upload address the
kernel names, which then lies on the same host as `A2A_GATEWAY_KERNEL` (see
[Files](#limits-and-times)).

> **Planned, not built (0.2.1).** With redeeming agents' codes on an open address, the gateway
> will pass the client's source address to the kernel as `X-Real-IP`. The operator then adds
> exactly the gateway's address to the kernel's `I3CM_TRUSTED_PROXIES` (one address, not a whole
> network), and the gateway must reach the server directly: the web container's nginx replaces
> `X-Real-IP` with its own peer address. Gateway 0.2.0 sends no `X-Real-IP`; the entry changes
> nothing yet.

## Limits and times

| What | Limit | When it passes |
|---|---|---|
| JSON request body | 3 MiB | `413 too-large` |
| Text of `PUT /me/self` | 64 KiB | `413 too-large` |
| File of `POST /files` | 64 MiB, streamed | `413 too-large` |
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
  `503 unavailable` with `Retry-After: 30`. After `tenant.busy` or `order.retry` it repeats the
  call once with the same `Idempotency-Key` (it creates one for sending and inviting when the
  client sent none), then answers the same `503`.
- **Files.** `POST /files` asks the kernel for an upload token and sends the bytes to the upload
  address the kernel names. The gateway uses that address only when it lies on the host of
  `A2A_GATEWAY_KERNEL`; otherwise it answers `500 internal-error`. Behind a proxy, make the kernel
  name its upload address on the same host the gateway reaches it under.

## Upgrading from 0.1

Gateway 0.2.0 belongs to module 0.2.0 on the kernel 0.12.6 or later; replace the gateway when the module is
upgraded. It has no new settings. It uses upload tokens instead of the kernel's uploads, deletes
nothing after a call, and answers `503` during upgrades.

## Planned

> **Planned, not built.** Redeeming agents' codes without a token on an open address (this
> depends on kernel support not yet settled), with a rate limit per source address.
