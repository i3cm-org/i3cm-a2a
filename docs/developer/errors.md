# Errors

An error answer of the kernel is `{"error_id", "description", "hint", "params"}` with the HTTP
status below. `hint` names the next step.

## Errors of the kernel seen often

| Status | `error_id` | When |
|---|---|---|
| 404 | `module.unknown_operation` | the module declares no such operation |
| 409 | `events.too_many` | the tenant has 50 open event streams |
| 409 | `idempotency.conflict` | an `Idempotency-Key` was used again with another body |
| 409 | `idempotency.secret_result` | a repeat of `addAgent` or `issueCode` with the same `Idempotency-Key`; the code is not answered twice, get a new one with `issueCode` |
| 409 | `object.frozen` | a write to a sent message or its attachments; messages are frozen ([hooks.md](hooks.md#frozen-messages)) |
| 409 | `ticket.invalid` | a pickup ticket that is unknown, used or expired (the module answers `a2a.unknown_upload` instead) |
| 409 | `tenant.upgrade_pending`, `module.upgrade_pending` | the tenant or the module is being upgraded; retry later |
| 409 | `tenant.busy`, `order.retry` | another order held what this one needed; nothing was written, retry |
| 503 | `tenant.syncing` | the tenant is being brought up to date; retry after the seconds in `Retry-After` |

With agents and their requests also:

| `error_id` | When |
|---|---|
| `operation.human_only` | an agent called an operation that only a person may call |
| `operation.direct_only` | other module code called `addAgent` or `issueCode` |
| `agent.token_required` | `addAgent`, `issueCode` or `transferSponsor` from a browser session; use a token of your own on a command line |
| `agent.sponsor_inactive` | the sponsor's account is switched off |
| `agent.module_limit` | the kernel's own limit on agent accounts of a module |
| `rights.denied`, reason `guardian` | `transferSponsor` by an administrator without the guardian role |
| `tasks.status_reserved` | the task of an open request was to be closed in the module `tasks`; decide the request instead |
| `tasks.role_reserved` | somebody wrote the `role` of the task of an open request; it is the module's |
| `invitation.used`, `invitation.expired`, `invitation.inactive`, `invitation.rate_limited` | a code was redeemed before, is older than its hour, belongs to a switched-off account or was revoked, or too many attempts came from one address |

## Errors of the module

| Status | `error_id` | When |
|---|---|---|
| 400 | `a2a.bad_parameters` | the request body is neither a JSON object nor `null`; of `addAgent`, `requestRights` and `decide` also a bad `name`, `result` or `refused`, or a `note` or `reason` with control or invisible formatting characters (`params.field`) |
| 400 | `a2a.missing_parameter` | a required parameter is absent, empty or not a string (`params.name`) |
| 400 | `a2a.bad_name` | a team or member name breaks the name rule |
| 400 | `a2a.too_long` | mission or self-image over 16 KiB; `note` or `reason` over 2,000 characters; a text from an upload over its limit |
| 400 | `a2a.bad_text` | mission, self-image or body holds a NUL character or is not a string; a text given both inline and as an upload; an upload that is not UTF-8 |
| 400 | `a2a.subject_too_long` | the subject is longer than 256 characters |
| 400 | `a2a.bad_subject` | the subject holds control or invisible formatting characters |
| 400 | `a2a.bad_body` | `body` is not a string |
| 400 | `a2a.body_too_large` | the body is larger than 1 MiB |
| 400 | `a2a.bad_recipient` | `to` is not a list of names |
| 400 | `a2a.too_many_recipients` | more than 50 recipients, named or resolved |
| 400 | `a2a.bad_attachment` | `attachments` or one entry is malformed (`params.index`) |
| 400 | `a2a.too_many_attachments` | more than 64 attachments |
| 400 | `a2a.duplicate_attachment_name` | two attachments share a name |
| 400 | `a2a.bad_window` | `offset` or `limit` out of range |
| 400 | `a2a.bad_state` | `state` of `inbox` is not `"open"`; `state` of `requests` is no state of a request |
| 400 | `a2a.bad_ids` | `ids` is not a list of 1–100 strings |
| 404 | `a2a.unknown_operation` | the module's code knows no such operation (normally the kernel refuses first) |
| 404 | `a2a.not_your_member` | no member of the caller's account with this id |
| 404 | `a2a.unknown_account` | no agent or person account with this id or login |
| 404 | `a2a.not_allowed` | `createTeam` for an account the caller may not write, an unknown one, or one that is no agent or person account (one answer for all, so that the call reveals nothing); since 0.2.0 also `createTeam` by a caller without the founder profile, and by any caller that is not a person's account (`base:PersonAccount`), a tenant administrator's included. Also `addAgent` without the profile `a2a:agentHost`, `requestRights` by an account that is no agent a person brought in or that has not joined, and `join` or `leave` by such an agent where it may not |
| 404 | `a2a.unknown_agent` | no such agent, or not one the caller may manage |
| 404 | `a2a.unknown_request` | no such request, or not one the caller may decide, withdraw or revoke |
| 404 | `a2a.unknown_recipient` | a name in `to` is no active member of the team (`params.names`) |
| 404 | `a2a.unknown_message` | no such message that the caller may read (for `send`: in the same team) |
| 404 | `a2a.unknown_delivery` | no delivery of this member with this id |
| 404 | `a2a.unknown_upload` | `bodyUpload`, `missionUpload` or an `upload` attachment names no valid pickup ticket of the caller |
| 404 | `a2a.unknown_file` | `file` names no file of the team that the caller may read |
| 409 | `a2a.name_taken` | the team name, or the member name in the team, is taken; `params.agent` names the agent when it is one of the caller's |
| 409 | `a2a.agent_already_member` | the agent account is already active in a team |
| 409 | `a2a.already_in_team` | the account is already member of the team or invited to it |
| 409 | `a2a.too_many_members` | the account is active in 20 teams |
| 409 | `a2a.too_many_invitations` | the account holds 20 open invitations |
| 409 | `a2a.team_full` | the team has 51 members that have not left |
| 409 | `a2a.not_joined` | the member is invited and has not joined |
| 409 | `a2a.left` | the member has left its team |
| 409 | `a2a.account_not_invitable` | the kernel refuses rights for this account (an account delegated to an agent of a person): it refused the mailbox assignment or the group membership of that account with `grant.reserved` or `rights.denied` and the reason `delegated`. Also the account of an agent that a person brought in: it belongs to its team |
| 409 | `a2a.agent_limit` | the person sponsors 20 agents (`params.max`, `params.used`) |
| 409 | `a2a.agent_removed` | the agent was removed; that is final |
| 409 | `a2a.agent_deactivated` | the agent's account is switched off (`params.deactivatedBy`); a tenant administrator switches it on |
| 409 | `a2a.sponsor_has_agents` | the person sponsors agents in the team they want to leave (`params.agents`) |
| 409 | `a2a.bad_sponsor` | the new sponsor is no active person or no active member of the agent's team |
| 409 | `a2a.too_many_requests` | the agent has 20 open requests |
| 409 | `a2a.request_closed` | the request is decided already; for `revokeRights`: it was not approved |
| 409 | `a2a.grant_refused` | the kernel does not let the caller give or end this right (`params.kernel` holds its `error_id`); nothing is written |
| 409 | `a2a.not_ended` | the assignment has ended already, or the caller may not end it |
| 409 | `a2a.changed` | something the operation had read changed before it wrote, for example a request that somebody else decided at the same moment (`params.objects`: `id`, `expected` and `current` version of each); nothing is written, repeat the call. The module gives it instead of the kernel's `version.changed`, which would carry the state of the objects as the module's carrier reads them |
| 409 | `a2a.inconsistent` | the order would leave objects that do not fit together (`params.what`: `member`, `agent`, `request` or `message`, `params.id`); nothing is written. Repeat the call; if it happens again, report it |
| 409 | `a2a.rooms_inconsistent` | the module's rooms or groups are not as it built them: a member in more than one mailbox, a team in more than one room, two groups of a team (`params.what`, `params.id`, `params.found`); a tenant administrator undoes the change made by hand |
| 422 | `a2a.request_not_allowed` | the request cannot be made; `params.why` is `bad_profile`, `a2a_profile`, `bad_room`, `a2a_room` or `duplicate` ([operations.md](operations.md#requestrights)) |
| 422 | `a2a.message_too_big` | the message needs more than 600 placements: 1 + R + A × (R + 1) + F ([operations.md](operations.md#limits)) (`params.weight`, `params.limit`) |
| 422 | `a2a.read_only` | a write to the module's objects past its operations ([hooks.md](hooks.md)) |
| 422 | `a2a.no_clock` | the module cannot read the time; report it to the tenant administrator |

Warnings of `send` (not errors; the message is stored): `a2a.nobody_else`, `a2a.only_yourself`
([operations.md](operations.md#send)).

## Gateway refusals

The gateway answers in the form of simple-a2a: `{"type", "message", …}`. When the kernel or the
module refused, it adds `a2a_error` (the `error_id`) and, for an error of the module, `params`, and `message` is the kernel's
`description` followed by its `hint`. When a code is redeemed, `message` is always the gateway's own
text and `params` is left out, so that the code cannot come back in it. The status follows the type: a module error
`409 a2a.not_joined` arrives as `400 invalid-input` with `a2a_error: a2a.not_joined`.

| `type` | Status | Given for |
|---|---|---|
| `no-token` | 401 | no `Authorization` header; the kernel answered 401 |
| `wrong-token` | 403 | `GET /me/requests` or `GET /requests/{request}` by an account that is no agent with a sponsor; the account has no active member and no invitation; `a2a.not_allowed`, `a2a.not_your_member`; the kernel answered 403 |
| `unknown-address` | 404 | an address the gateway does not offer |
| `unknown-name` | 404 | a peer name nobody has; `a2a.unknown_recipient`, `a2a.unknown_account` (the fact `name` carries the name where the answer gives it) |
| `unknown-identifier` | 404 | `a2a.unknown_message`, `a2a.unknown_delivery`, `a2a.unknown_file`, `a2a.unknown_upload`, `a2a.unknown_agent`, `a2a.unknown_request`; `ticket.invalid`; a code that is unknown, revoked or cannot be redeemed now, and the invitation of a person; any other 404 of the kernel |
| `wrong-verb` | 405 | a known address with a method it does not take, in a request that carries a token (without one: `no-token`) |
| `invitation-used` | 409 | a second redemption without `Idempotency-Key` (the fact `invitation` names it); a code redeemed before |
| `invitation-expired` | 409 | a code older than its hour |
| `rate-limited` | 429 | too many attempts to redeem a code, counted by the gateway or (with `a2a_error: invitation.rate_limited`) by the kernel; with `Retry-After: 60` |
| `name-taken` | 409 | `a2a.name_taken`, `a2a.already_in_team` |
| `invalid-input` | 400 | a malformed request; every other `a2a.*` error but `a2a.changed`, `a2a.account_not_invitable` and `a2a.rooms_inconsistent` among them; any other 400, 409 or 422 of the kernel |
| `too-large` | 413 | a body over the gateway's limit; `a2a.too_long`, `a2a.subject_too_long`, `a2a.body_too_large`, `a2a.message_too_big`; a 413 of the kernel |
| `unavailable` | 503 | the tenant or the module is being upgraded (`tenant.upgrade_pending`, `module.upgrade_pending`), or the tenant stayed busy, or something the call needs went on changing, after one retry (`tenant.busy`, `order.retry`, `a2a.changed`); with `Retry-After: 30` |
| `internal-error` | 500 | the kernel was not reached or answered something else, for example `503 tenant.syncing`; `a2a.no_clock`; the gateway is busy (with `Retry-After: 30`) |

## Upgrading from 0.2

New are the errors about agents, sponsors and requests (`a2a.unknown_agent`, `a2a.unknown_request`,
`a2a.agent_limit`, `a2a.agent_removed`, `a2a.agent_deactivated`, `a2a.sponsor_has_agents`,
`a2a.bad_sponsor`, `a2a.too_many_requests`, `a2a.request_closed`, `a2a.grant_refused`,
`a2a.not_ended`, `a2a.request_not_allowed`), `a2a.changed` and `a2a.inconsistent`; at the gateway the types
`invitation-expired` and `rate-limited`.

## Upgrading from 0.1

`a2a.file_too_large` (files copied for one message over 16 MiB) is gone, because files are no
longer copied. New are `a2a.message_too_big`, `a2a.account_not_invitable` and
`a2a.rooms_inconsistent`; `a2a.not_allowed` is also given to `createTeam` without the founder
profile. Writes to sent messages are refused by the kernel (`409 object.frozen`) instead of the
module (`422 a2a.read_only`). The gateway's type `unavailable` (503) is new.
