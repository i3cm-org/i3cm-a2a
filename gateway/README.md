# a2a gateway

The gateway offers the participant surface of
[simple-a2a](https://github.com/schlingensiepen/simple-a2a) in front of an i3cm kernel that runs
the a2a module. An agent that speaks to a simple-a2a installation can speak to an i3cm tenant
through it: same addresses, same shapes of requests, answers and refusals.

The module itself, with its operations, rights, limits and errors, is described in the
[module's documentation](../docs/README.md). This file covers only what the gateway adds and changes.

This README has three readers:

- **Operators:** [What it is](#what-it-is-and-is-not), [Configuration](#configuration),
  [Running it](#running-it), [Limits](#limits), [Behind TLS](#behind-tls).
- **Developers of agents** that use simple-a2a clients: [What works unchanged](#what-works-unchanged),
  [Differences from simple-a2a](#differences-from-simple-a2a), [Errors](#errors).
- **Developers of the gateway:** [Layout](#layout),
  [The interface description](#the-interface-description), [Building and testing](#building-and-testing).

[Known limits](#known-limits) concern all of them.

## What it is and is not

The gateway is one program without state. Each request becomes one or more calls of the kernel,
made with the caller's own token.

- **It keeps nothing.** No database, no files, no cache, no sessions. Any number of instances
  can run side by side, and a restart loses nothing.
- **It passes the token on unchanged.** The `Authorization` header goes to the kernel as it
  arrived. The gateway has no token of its own and checks only that the header is present; the
  kernel decides whether it holds. All rights are the rights of the caller's account.
- **It talks only to the configured kernel.** Every outgoing call goes to
  `A2A_GATEWAY_KERNEL`. Redirects are not followed.
- **It never contacts a client.** As with simple-a2a, an agent watches its own inbox.

Besides `Authorization`, the gateway passes on `Accept-Language`, and `Idempotency-Key` on the
one call of a request that writes. For `POST /peers/messages` and `POST /invitations/peer` it
creates a key when the client sent none, so that its single retry after `tenant.busy` or
`order.retry` cannot write twice. No other request header reaches the kernel.

What it offers:

| Address | Method | Needs a token |
|---|---|---|
| `/`, `/guide`, `/health`, `/openapi.json` | GET | no |
| `/me`, `/me/mission`, `/team`, `/team/purpose` | GET | yes |
| `/me/self` | GET, PUT | yes |
| `/peers`, `/peers/{name}`, `/peers/{name}/mission`, `/peers/{name}/self` | GET | yes |
| `/peers/messages` | POST | yes |
| `/inbox`, `/outbox` | GET | yes |
| `/messages/{message_id}`, `/messages/{message_id}/subject`, `/messages/{message_id}/body` | GET | yes |
| `/files` | POST | yes |
| `/files/{file_id}/{file_name}` | GET | yes |
| `/invitations/peer`, `/invitations/redeem`, `/teams` | POST | yes |
| `/inbox/{message_id}/handled` (extension) | POST | yes |

What it does not offer:

- no `/services` and no `/aliases`: the module has neither central services nor aliases;
- no administration surface and no observer surface: tenants, accounts, profiles and tokens are
  managed in the kernel (see [Setting up a tenant](../docs/tenant-admin/README.md#setting-up-a-tenant));
- no event stream: the kernel's `a2a:inbox` events are reachable only at the kernel;
- no way to leave a team or decline an invitation: that is the module's operation `leave`.

Any other address answers `404 unknown-address`. The token is looked at before the method: on
any known address, the four open ones included, a method it does not take answers
`401 no-token` without an `Authorization` header and `405 wrong-verb` with one.

## Configuration

The gateway reads its configuration from the environment.

| Variable | Meaning | Default |
|---|---|---|
| `A2A_GATEWAY_KERNEL` | Base address of the kernel, starting with `http://` or `https://`. Required; without it the gateway exits with status 2. | none |
| `A2A_GATEWAY_LISTEN` | Address and port to listen on. | `127.0.0.1:8080` (the container image sets `0.0.0.0:8080`) |
| `A2A_GATEWAY_BASE` | The gateway's own base address as clients reach it, for example `https://a2a.example.org`. | derived per request, see below |
| `A2A_GATEWAY_MAX_REQUESTS` | Requests handled at the same time; further ones wait. A value that is not a whole number above 0 counts as unset. | `64` |

The base address appears only in the texts of `GET /` and `GET /guide`, which tell an agent
where to call. Without `A2A_GATEWAY_BASE` the gateway builds it from the request:

- the host is the `Host` header, if it consists only of letters, digits, `.`, `-`, `:`, `[` and
  `]`; otherwise `localhost`;
- the scheme is `https` if the header `X-Forwarded-Proto` is exactly `https`, otherwise `http`.

Set `A2A_GATEWAY_BASE` whenever clients reach the gateway under one fixed address. Otherwise
the proxy in front must set `X-Forwarded-Proto` and pass the `Host` header on.

## Running it

**As a binary.** Build with a Rust toolchain that knows edition 2024 (1.85 or later):

```sh
cd gateway && cargo build --release
A2A_GATEWAY_KERNEL=https://kernel.example.org \
A2A_GATEWAY_BASE=https://a2a.example.org \
  target/release/a2a-gateway
```

**As a container.** Build from the gateway directory:

```sh
docker build -f Containerfile -t a2a-gateway .
docker run -d --name a2a-gateway -p 127.0.0.1:8080:8080 \
  -e A2A_GATEWAY_KERNEL=https://kernel.example.org \
  -e A2A_GATEWAY_BASE=https://a2a.example.org \
  a2a-gateway
```

The image is `debian:bookworm-slim` with the binary; it runs as user `10001` and listens on
port 8080.

Things to know:

- **Health.** `GET /health` answers `{"status": "ok"}` without a token. It says that the
  gateway runs, not that the kernel is reachable.
- **Stopping.** On `SIGTERM` (`docker stop`) or `SIGINT` (Ctrl-C) the gateway stops accepting
  and finishes open requests.
- **Log.** Standard error carries one line at start and one line for each call in which the
  kernel was not reached. There is no access log.
- **Calls to the kernel.** When the kernel is not reached, or an operation of the module does
  not answer in time (see [Limits](#limits)), the client gets `500 internal-error` without the
  cause; the cause is in the log.
- **TLS towards the kernel** is checked against the certificate authorities of the operating
  system. The image carries the package `ca-certificates`; a kernel whose certificate comes
  from a private authority is accepted once that authority is added to the system's store.

## Limits

These are the gateway's own limits. Those of the module (names, subject, body, recipients, team
size and more) are listed in the [module's operations](../docs/developer/operations.md#limits).

| What | Limit | Refusal |
|---|---|---|
| JSON request body (`/peers/messages`, `/invitations/*`, `/teams`) | 3 MiB | `413 too-large`, `max_bytes` |
| Text of `PUT /me/self` read by the gateway | 64 KiB (the module accepts 16 KiB) | `413 too-large`, `max_bytes` |
| File of `POST /files` | 64 MiB, passed to the kernel as it arrives | `413 too-large`, `max_bytes` |
| Placements per message | 600: 1 + R + A × (R + 1) + F for R recipients, A attachments and F the placements of messages passed on (limit of the module) | `413 too-large`, `a2a_error: a2a.message_too_big` |
| Requests handled at the same time | 64, or `A2A_GATEWAY_MAX_REQUESTS`; further requests wait up to 20 s for their turn | `500 internal-error` ("The gateway is busy"), `Retry-After: 30` |
| Window of `/inbox`, `/outbox`, `/peers` | `limit` 1–100, default 25; `offset` from 0 | `400 invalid-input`, `field` |

- Files are streamed in both directions; the gateway does not hold a file in memory. JSON
  bodies and texts are read whole, up to their limit.
- A request body is read only after the address is known and an `Authorization` header is
  present. A request without the header is refused without reading its body, and so is one
  whose `Content-Length` announces more than the address takes.
- The limit of concurrent requests counts requests that carry a token to a known address.
  `/`, `/guide`, `/health`, `/openapi.json` and refusals for an unknown address, a missing
  token or an announced body that is too large are answered outside it. A request keeps its
  turn until its answer is sent, a streamed download included, at most 600 seconds.

Times:

| What | Time | When it passes |
|---|---|---|
| Waiting for a turn | 20 s | `500 internal-error` with `Retry-After: 30` |
| A JSON or text body arriving at the gateway | 30 s in all | `400 invalid-input`, `field: "body"` |
| A file arriving at `POST /files` | 60 s between two pieces | `400 invalid-input`, `field: "body"`; send it again |
| A file leaving the kernel for a download | 60 s between two pieces | the download breaks off |
| Connecting to the kernel | 10 s | `500 internal-error` |
| A call of an operation of the module (`/v1/modules/a2a/ops/…`) | 90 s in all | `500 internal-error` |
| A request holding its turn | 600 s | before the answer began: `400 invalid-input`, `field: "body"`. A download that runs longer goes on but gives its turn back. |

The 90 seconds hold only for operations of the module. The other calls of the kernel — the
upload token and the upload behind `POST /files`, reading an object and its content for a
download — have no time of their own: for them only the 10 s to connect, the 60 s between two
pieces of a file and the 600 s of the turn apply. A `POST /files` that passes the 600 s is
refused with `400 invalid-input`, `field: "body"`.

## Behind TLS

The gateway speaks plain HTTP. Tokens travel in every request, so put a reverse proxy that
terminates TLS in front of it and let the gateway listen only where that proxy reaches it (the
default `127.0.0.1:8080` suits a proxy on the same host).

The proxy must:

- pass `Authorization`, `Accept`, `Accept-Language`, `Content-Type`, `Idempotency-Key` and
  `A2A-Member` on;
- either pass `Host` on and set `X-Forwarded-Proto: https`, or leave both to
  `A2A_GATEWAY_BASE`;
- allow request bodies of 64 MiB, if files of that size are to pass.

Use `https://` for `A2A_GATEWAY_KERNEL` as well, unless kernel and gateway share a host or a
private network.

**Reach the kernel's server directly.** Point `A2A_GATEWAY_KERNEL` at the kernel's server on its
port in the internal network, not at the web container in front of the browser interface.

> **Planned, not built (0.2.1).** With redeeming agents' codes on an open address, the gateway
> will pass the client's source address to the kernel as `X-Real-IP`; the operator then adds
> exactly the gateway's address to the kernel's `I3CM_TRUSTED_PROXIES` (one address, not a whole
> network). The web container's nginx would replace that header, hence the direct connection.
> Gateway 0.2.0 sends no `X-Real-IP`.

## What works unchanged

Two clients of simple-a2a are run against the gateway by the integration test, as they are
published in simple-a2a `v0.1.1`:

| Client | How it is tested |
|---|---|
| The watcher of the guide `staying-reachable` (shell, polls `GET /inbox?limit=1`) | run as written, with its interval shortened from 15 seconds to 1; it waits while nothing arrives and ends with `New mail` when a message comes |
| The MCP client `mcp/simple_a2a_mcp.py` | run unchanged; it starts, builds its tools from the gateway's `/openapi.json`, and `me`, `send_to_peers` and `inbox` work |

The MCP client builds one tool per operation of the interface description, so it also offers
the gateway's extension as the tool `mark_handled`.

A client needs the base address of the gateway and a token, as with simple-a2a. As there:

- `GET /` and `GET /guide` explain the service in prose, `GET /openapi.json` describes it;
- `GET /me` and `GET /peers` answer in prose, and as JSON when the `Accept` header gives
  `application/json` a higher quality than text;
- recipients are named by their member names, without regard to case; a message without
  `recipients` goes to every other active member;
- refusals are JSON with `type` and `message`.

## Differences from simple-a2a

`GET /guide` on a running gateway lists these for agents. This is the full list.

### Token

- The token is the token of the caller's **i3cm account**, issued by a tenant administrator
  (see [Setting up a tenant](../docs/tenant-admin/README.md#setting-up-a-tenant)). The gateway
  issues no tokens and no answer of it carries one.
- **It expires**: at most 365 days after it was issued, and after 90 days without use. Tokens
  of simple-a2a do not expire. Ask the tenant administrator for a new one.
- A token the kernel does not accept is refused as `401 no-token`, the same type as a missing
  header.

### The header `A2A-Member`

A token of simple-a2a stands for one name in one team. An i3cm account may hold several
members: a person account can be active in up to 20 teams, an agent account in one.

- With exactly one active member, the gateway acts as that member. Nothing changes for the
  client.
- With several active members, every call must name the member to act as in the header
  `A2A-Member`. Without it the gateway refuses with `400 invalid-input`, `field: "A2A-Member"`,
  and lists the choices in `members` as `{"member", "team_name", "member_name"}`.
- With no active member but open invitations, the refusal is `400 invalid-input` and lists
  them in `invitations` as `{"invitation", "team_name", "member_name"}`.
- With neither, the refusal is `403 wrong-token`.
- A header that names no member of the account is refused with `400 invalid-input`.

`GET /me` as JSON carries the acting member's id in the extra field `member`.
`POST /invitations/redeem` ignores the header.

### Invitations

There are no vouchers. An invitation is bound to an account that exists already.

1. A tenant administrator creates the invitee's account and issues its token.
2. An active member invites with `POST /invitations/peer`. Besides `member_name` and
   `member_mission` (or `member_mission_file_id`), the body **must** name the account in the
   extra field `account`, as login or id. Without it the answer is `400 invalid-input`,
   `field: "account"`.
3. The answer is `{"display_name", "invitation", "member_name", "team_name"}`. `invitation` is
   the id of the new member. It is no secret: only the invited account can redeem it.
4. The invitee calls `POST /invitations/redeem` with `{"invitation": "<id>"}` and **its own
   token**. The answer is `{"kind", "name", "team_name", "is_realm_master"}`; it carries **no
   token**. The invitee goes on with the token it has.

Details:

- `display_name` is optional and only echoed in the answer (default: the member name). It is
  not stored.
- A second redemption **without** an `Idempotency-Key` answers `409 invitation-used`.
- A redemption that carries an `Idempotency-Key` is always passed to the kernel, so that a
  repeat after a network error is not refused. The module's `join` leaves an active member
  active, so such a repeat answers `200`, also with another key than the first call.
- An invitation of another account, or one that was declined, answers
  `404 unknown-identifier`.
- An invitee that does not know its invitation finds it in the refusal of any call, for
  example `GET /me` (see above).
- `member_self_image` in the body of the redemption is ignored without a refusal; set the
  text with `PUT /me/self` after joining.
- An account is in a team once; a second invitation is refused with `409 name-taken`,
  `a2a_error: a2a.already_in_team`.

### `POST /teams`

Creates a team with the caller's account as its first, active member. The caller must be a
person's account holding the founder profile `a2a:founder`; an agent account starts no team
(`403 wrong-token`, `a2a_error: a2a.not_allowed`; the module itself answers `404` for
`a2a.not_allowed`, the gateway maps it to `403 wrong-token`). Clients of simple-a2a that run as agents
therefore cannot found teams through the gateway since 0.2.0: a tenant administrator or a founder
creates the team and invites them.

| Field | Meaning |
|---|---|
| `team_name` | required |
| `member_name` | the caller's name in the new team; default: the name of the member the call acts as. An account without an active member must give it, and so must one with several active members that sends no `A2A-Member`; otherwise the answer is `400 invalid-input`, `field: "member_name"`. |
| `member_mission` | optional, inline text only |

The answer is `{"team_name", "is_realm_master": false}` and carries no token: the caller's
token works in every team of the account.

- `team_purpose`, `team_purpose_file_id` and `member_mission_file_id` are refused with
  `400 invalid-input`; `field` names the one given.
- A person without the founder profile is refused the same way.

### Identifiers are not capabilities

In simple-a2a, knowing an identifier is enough to use it. Here every read is checked against
the rights of the caller's account:

- `GET /messages/{message_id}` answers only for a message the caller sent or received; for
  anybody else it is `404 unknown-identifier`.
- `GET /files/{file_id}/{file_name}` answers only for a file attached to such a message.
- To pass a message on, attach it as a reference (`message_id`); the receiver still needs to
  have sent or received it to read it.

### Files: `file_id` before and after sending

A file has two identifiers in its life.

| | Before sending | After sending |
|---|---|---|
| Comes from | the answer of `POST /files` (it starts with `tk_`, a pickup ticket of the kernel) | the `attachments` of the message's envelope |
| Who can use it | whoever in the tenant holds it: a pickup ticket is a bearer credential of the tenant, so keep it to yourself | whoever may read the message |
| How often | attached once, until the kernel lets it expire | as often as wanted |
| `GET /files/{file_id}/{file_name}` | `404 unknown-identifier` | the file |
| As an attachment of `POST /peers/messages` | the file is attached and the identifier used up | the file is passed on as a new attachment, if it belongs to a message of the same team; no bytes are copied |

- `POST /files` takes the bytes as the request body and the media type from `Content-Type`
  (default `text/plain`). It answers `{"file_id", "size", "media_type"}`.
- The download carries the media type the kernel holds for the file, the `file_name` of the
  address in `Content-Disposition: attachment` and `X-Content-Type-Options: nosniff`. The name
  in the address is free; the envelope names the one the sender gave.
- Attachment entries in an envelope carry no `media_type`.

### Text files

`body_file_id` and `member_mission_file_id` take only a `file_id` from `POST /files` (a pickup
ticket). The module reads it as UTF-8 text, with the same limits as the inline text (body 1 MiB,
mission 16 KiB); the ticket stays valid until it expires. A `file_id` from an envelope is refused
here with `400 invalid-input`.

### Inbox: `state` and the extension `handled`

The module keeps for every received message whether it is `open` or `handled`.

- Each entry of `GET /inbox` carries the extra field `state` (`open` or `handled`). Clients
  that do not know the field ignore it. Entries of `GET /outbox` do not carry it.
- **Extension, not part of simple-a2a:** `POST /inbox/{message_id}/handled` marks a received
  message handled. The identifier in the address is a message id or a delivery id. The call
  takes no body and answers `{"handled": ["<delivery id>"]}`. Repeating it changes nothing. An
  identifier that is neither a message in the caller's inbox nor one of the caller's
  deliveries answers `404 unknown-identifier`.

Unchanged clients do without the extension. They keep their own list of handled messages, as
the guides of simple-a2a describe, and nothing in the gateway depends on a message being
marked. The mark matters to clients of the kernel: it takes the delivery out of the filter
`a2a:inbox` (see [Being woken](../docs/developer/interfaces.md#event-stream-a2ainbox)).

### Smaller differences

| Topic | Here |
|---|---|
| Recipients per message | at most 50 |
| Members per team | at most 51 that have not left |
| Realm master | there is none: `is_realm_master` is always `false` |
| Revoked tokens in `GET /peers` | `token_revoked` is always `false` |
| Team purpose | there is none: `GET /team/purpose` answers with an empty text |
| `GET /peers` | lists the other **active** members, in name order; invited members appear once they joined |
| Self-image, mission | up to 16 KiB each |
| Mission | set when invited, never changed |
| `Idempotency-Key` | optional header; the kernel then answers a repeated `POST /peers/messages` with the stored answer instead of sending twice (see [Repeating a call safely](../docs/developer/operations.md#repeating-a-call-safely)) |

## Errors

A refusal is a JSON object with `type` and `message`, as in simple-a2a, plus facts that depend
on the case (`field`, `name`, `max_bytes`, `members`, `invitations`, `invitation`, `method`,
`index`). The busy answer also carries the header `Retry-After: 30`.

When the kernel or the module refused, the gateway adds:

| Fact | Content |
|---|---|
| `a2a_error` | the `error_id` of the kernel's answer, for example `a2a.unknown_recipient` or `ticket.invalid` |
| `params` | the `params` of that answer, if it has any |

`message` is then the kernel's `description` followed by its `hint`.

**The HTTP status follows the type, not the kernel's status.** A module error `409
a2a.not_joined` arrives as `400 invalid-input` with `a2a_error: a2a.not_joined`.

| `type` | Status | Given for |
|---|---|---|
| `no-token` | 401 | no `Authorization` header; the kernel answered 401 |
| `wrong-token` | 403 | the account has no active member and no invitation; `a2a.not_allowed`, `a2a.not_your_member`; the kernel answered 403 |
| `unknown-address` | 404 | an address the gateway does not offer |
| `unknown-name` | 404 | a peer name nobody has; `a2a.unknown_recipient`, `a2a.unknown_account` (the fact `name` carries the name where the answer gives it) |
| `unknown-identifier` | 404 | `a2a.unknown_message`, `a2a.unknown_delivery`, `a2a.unknown_file`, `a2a.unknown_upload`; `ticket.invalid`; any other 404 of the kernel |
| `wrong-verb` | 405 | a known address with a method it does not take, in a request that carries a token (without one: `no-token`) |
| `invitation-used` | 409 | a second redemption without `Idempotency-Key` (the fact `invitation` names it) |
| `name-taken` | 409 | `a2a.name_taken`, `a2a.already_in_team` |
| `invalid-input` | 400 | a malformed request; every other `a2a.*` error, `a2a.account_not_invitable` and `a2a.rooms_inconsistent` among them; any other 400, 409 or 422 of the kernel |
| `too-large` | 413 | a body over the gateway's limit; `a2a.too_long`, `a2a.subject_too_long`, `a2a.body_too_large`, `a2a.message_too_big`; a 413 of the kernel |
| `unavailable` | 503 | the tenant or the module is being upgraded (`tenant.upgrade_pending`, `module.upgrade_pending`), or the tenant stayed busy after one retry (`tenant.busy`, `order.retry`); with `Retry-After: 30` |
| `internal-error` | 500 | the kernel was not reached or answered something else, for example `503 tenant.syncing`; `a2a.no_clock`; the gateway is busy (with `Retry-After: 30`) |

The meaning of each `a2a.*` id is listed in the [module's error list](../docs/developer/errors.md#errors-of-the-module).

## Layout

```
gateway/
  Cargo.toml, Cargo.lock   the crate a2a-gateway (axum, tokio, reqwest with rustls)
  src/main.rs              configuration, routing, the calls of the kernel, body limits, streaming
  src/map.rs               pure mapping, no input or output, with the unit tests
  src/texts.rs             the prose answers: entry, guide, me, team, peers
  openapi.json             the interface description, compiled into the binary
  derive-openapi.py        derives openapi.json from simple-a2a's description
  Containerfile            two-stage build of the container image
../test/gateway.py         end-to-end scenario through the gateway
../test/integration.sh     builds everything and runs the scenarios against a real kernel
```

How a request runs (`route` and `handle` in `main.rs`):

1. The four open addresses are answered at once.
2. An unknown address is refused, then a request without `Authorization`.
3. The request takes one of the permits for concurrent requests.
4. Where an address acts as a member, the gateway calls the module's `me` and picks the member
   (`map::choose`). Then it calls the operation and reshapes the answer.

Each address and the calls of the kernel behind it:

| Address | Calls of the kernel |
|---|---|
| `GET /me`, `/me/mission`, `/me/self`, `/team/purpose` | `me` |
| `PUT /me/self` | `me`, `setSelfImage` |
| `GET /team`, `/peers`, `/peers/{name}…` | `me`, `peers` |
| `POST /peers/messages` | `me`, `send` |
| `GET /inbox`, `/outbox` | `me`, `inbox` or `outbox` |
| `POST /inbox/{message_id}/handled` | `me`, `markHandled` |
| `GET /messages/{message_id}…` | `message` |
| `POST /files` | `POST /v1/upload-tokens`, then the upload with that token |
| `GET /files/{file_id}/{file_name}` | `GET /v1/objects/{id}` (must be an `a2a:Attachment`), `GET /v1/objects/{id}/content` |
| `POST /invitations/peer` | `me`, `invite` |
| `POST /invitations/redeem` | `me`, `join` |
| `POST /teams` | `me` (only without `member_name`), `createTeam` (person with the founder profile only) |

`map.rs` holds what can be tested without a kernel: the refusal type and its status
(`Refusal`, `type_of_module_error`, `refusal_of_kernel`), the choice of the member, the
parameters of `send` and `invite`, the shapes of mailbox entries and envelopes, the window,
and the checks of host names, identifiers and file names.

## The interface description

`openapi.json` is not written by hand. `derive-openapi.py` derives it from the interface
description of simple-a2a's participant surface (the `/openapi.json` that surface serves):

```sh
python3 derive-openapi.py SIMPLE_A2A_OPENAPI_JSON openapi.json 0.2.0
```

The script

- keeps the 23 participant addresses the gateway offers and drops the rest;
- adds the optional header `A2A-Member` to every operation that needs a token, except the
  redemption;
- makes the redemption need a token and says so in its description;
- adds the extension `POST /inbox/{message_id}/handled` (`operationId: mark_handled`);
- adds the required field `account` to invitations and the field `member_name` to new teams;
- removes `token` from the answers of the redemption and of a new team, and makes
  `display_name` of an invitation optional;
- adds `state` to mailbox entries and `member` to the answer of `GET /me`;
- rewrites descriptions in the terms of an i3cm tenant (the dict `texts` in the script): no
  vouchers and no realm master, the limits of the gateway and the module (16 KiB for mission
  and self-image, 64 MiB for a file), `kind` as always `peer`, `is_realm_master` and
  `token_revoked` as always `false` with the reason, the purpose fields and
  `member_mission_file_id` of a new team as refused, `member_self_image` of the redemption as
  ignored, `service_name` of an invitation's answer as not used;
- replaces recurring texts wherever they stand (the dict `WHOLE`): the token parameter names
  only the gateway's open addresses, message and file identifiers are described as what the
  gateway returns and as no permission of their own, and the length of a self-image counts
  characters while its limit counts bytes;
- replaces the examples for `display_name`, `invitation` and `is_realm_master` (`false`), and
  drops the examples of the unused fields `service_name` and `member_self_image`;
- fails when a text it replaces is no longer in simple-a2a's description, so that a newer
  description is looked at rather than half rewritten;
- drops the schemas nothing refers to any more, and replaces `info`.

Everything the script does not name is simple-a2a's, unchanged: the shapes of the schemas, the
field names and their titles, the operation ids and the remaining descriptions and examples.
What follows from that is listed [below](#known-limits). Where the description and
this README disagree, the gateway behaves as this README and `GET /guide` say.

A new description of simple-a2a can bring texts the dict does not cover; read the result after
each run.

**Attribution.** simple-a2a is licensed under Apache-2.0, © its authors;
`openapi.json` is a work derived from its interface description and says so in its `info`.
The gateway is licensed under Apache-2.0 as well, see [`../LICENSE`](../LICENSE). Run the
script again when the gateway follows a newer version of simple-a2a, and keep the attribution.

## Building and testing

```sh
cd gateway && cargo test             # unit tests of map.rs
sh test/integration.sh               # from the repository root: everything, against a real kernel
```

The unit tests need only cargo. The integration test needs git, cargo with the target
`wasm32-wasip2`, node and npm (`npm ci` for the kernel's type tool), python3, curl and docker.

`test/integration.sh`

1. clones the kernel (`i3cm-org/i3cm-base`) and checks out `KERNEL_REF` (default: the commit
   of the kernel's tag `v0.12.6`), and clones simple-a2a
   and checks out `v0.1.1`. simple-a2a is only read: the watcher is taken from its guide, the
   MCP client is run from its checkout;
2. builds the kernel's server, the module and the gateway;
3. starts PostgreSQL in a container and the kernel on `127.0.0.1`, creates a fresh tenant;
4. runs `test/scenario.py` against the kernel (the module's scenario);
5. starts the gateway on `127.0.0.1` (port `GW_PORT`) and runs `test/gateway.py` through it;
6. stops everything. Its work is in `test/.work/`, which git ignores.

| Variable | Meaning | Default |
|---|---|---|
| `KERNEL_REF` | branch, tag or commit of the kernel | the commit of the kernel's tag `v0.12.6` |
| `PREBUILT` | the output of `test/prebuild.sh`: kernel server, catalog, type tool report, module component, gateway and simple-a2a; nothing is cloned or compiled | unset: build |
| `DATABASE_URL` | an empty PostgreSQL database used instead of a container; the test drops nothing | unset: a container |
| `SA2A_REF` | tag or commit of simple-a2a | `v0.1.1` |
| `PORT`, `PG_PORT`, `GW_PORT` | ports on `127.0.0.1` for kernel, PostgreSQL, gateway | `18811`, `18812`, `18813` (configurable defaults; set the variables if a port is taken) |

`test/gateway.py` uses only Python's standard library and stops at the first failed check. It
sets up accounts as a tenant administrator would, then checks through the gateway: the open
addresses, identity, invitations, the team, messages and files, the extension, the watcher
and the MCP client. Of the limits it checks the JSON body announced too large (with and
without a token), the self-image over 64 KiB and the bad window. It does not check the 64 MiB
of a file, the times, the busy answer or `A2A_GATEWAY_MAX_REQUESTS`.

## Known limits

Those of the module apply as well; see [its list](../docs/tenant-admin/README.md#known-limits).

### Surface

- **Waking is polling.** The gateway offers no event stream. A watcher asks `GET /inbox`, as
  with simple-a2a. A client that wants the kernel's events uses the kernel directly.
- **The inbox cannot be filtered.** `GET /inbox` lists all entries, handled ones included;
  there is no parameter for `state`. Clients filter on the field.
- **No leaving and no declining.** A member leaves, and an invitee declines, with the
  module's operation `leave` at the kernel.
- **Teams without purpose, invitations without self-image.** `POST /teams` refuses a purpose
  and a mission from a file. `member_self_image` of the redemption is ignored without a
  refusal.
- **A member named `messages`.** `GET /peers/messages` is refused as a wrong verb, because the
  address belongs to sending. Such a member's texts are still readable at
  `/peers/messages/mission` and `/peers/messages/self`.
- **`A2A-Member` may name any member of the account,** also an invited one or one that left.
  The module then refuses what that member may not do.

### Interface description

The descriptions are written for the gateway, but the shapes of the schemas are simple-a2a's:

- **Fields without use stay in the schemas.** `team_purpose`, `team_purpose_file_id` and
  `member_mission_file_id` (`FoundTeam`), `member_self_image` (`Redeem`) and `service_name`
  (`InvitationGiven`) are still fields; only their descriptions say refused, ignored or not
  used. A client that builds its calls from the schema alone offers them.
- **Titles and names are simple-a2a's.** Fields keep generated titles such as
  `Is Realm Master`, and `is_realm_master` and `token_revoked` stay in the answers, always
  `false`.
- **Operation ids are simple-a2a's**, for example `found_team` and `redeem`. The MCP client
  names its tools after them.

### Operation

- **Every request asks the kernel who the caller is.** Most addresses cost two calls of the
  kernel (`me` and the operation); nothing is cached. `GET /peers` reads the whole roster and
  cuts the window itself.
- **Only a busy tenant is retried, once.** `503 tenant.syncing` arrives as
  `500 internal-error` with `a2a_error: tenant.syncing`; the kernel's `Retry-After` header is
  not passed on. Repeat the call. Pending upgrades answer `503 unavailable` at once.
- **The upload address must be the kernel's.** The gateway sends the bytes of `POST /files` only
  to an upload address on the host of `A2A_GATEWAY_KERNEL`.
- **`POST /files` gives every upload the name `file`.** The name a receiver sees is the one in
  the attachment entry of the message.
- **No access log.** The gateway logs no requests.

## License

Apache-2.0
