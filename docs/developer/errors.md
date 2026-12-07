# Errors

An error answer of the kernel is `{"error_id", "description", "hint", "params"}` with the HTTP
status below. `hint` names the next step.

## Errors of the kernel seen often

| Status | `error_id` | When |
|---|---|---|
| 404 | `module.unknown_operation` | the module declares no such operation |
| 409 | `events.too_many` | the tenant has 50 open event streams |
| 409 | `idempotency.conflict` | an `Idempotency-Key` was used again with another body |
| 409 | `object.frozen` | a write to a sent message or its attachments; messages are frozen ([hooks.md](hooks.md#frozen-messages)) |
| 409 | `ticket.invalid` | a pickup ticket that is unknown, used or expired (the module answers `a2a.unknown_upload` instead) |
| 409 | `tenant.upgrade_pending`, `module.upgrade_pending` | the tenant or the module is being upgraded; retry later |
| 409 | `tenant.busy`, `order.retry` | another order held what this one needed; nothing was written, retry |
| 503 | `tenant.syncing` | the tenant is being brought up to date; retry after the seconds in `Retry-After` |

## Errors of the module

| Status | `error_id` | When |
|---|---|---|
| 400 | `a2a.bad_parameters` | the request body is neither a JSON object nor `null` |
| 400 | `a2a.missing_parameter` | a required parameter is absent, empty or not a string (`params.name`) |
| 400 | `a2a.bad_name` | a team or member name breaks the name rule |
| 400 | `a2a.too_long` | mission or self-image over 16 KiB; a text from an upload over its limit |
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
| 400 | `a2a.bad_state` | `state` of `inbox` is not `"open"` |
| 400 | `a2a.bad_ids` | `ids` is not a list of 1–100 strings |
| 404 | `a2a.unknown_operation` | the module's code knows no such operation (normally the kernel refuses first) |
| 404 | `a2a.not_your_member` | no member of the caller's account with this id |
| 404 | `a2a.unknown_account` | no agent or person account with this id or login |
| 404 | `a2a.not_allowed` | `createTeam` for an account the caller may not write, an unknown one, or one that is no agent or person account (one answer for all, so that the call reveals nothing); since 0.2.0 also `createTeam` by a caller without the founder profile, and by any caller that is not a person's account (`base:PersonAccount`), a tenant administrator's included |
| 404 | `a2a.unknown_recipient` | a name in `to` is no active member of the team (`params.names`) |
| 404 | `a2a.unknown_message` | no such message that the caller may read (for `send`: in the same team) |
| 404 | `a2a.unknown_delivery` | no delivery of this member with this id |
| 404 | `a2a.unknown_upload` | `bodyUpload`, `missionUpload` or an `upload` attachment names no valid pickup ticket of the caller |
| 404 | `a2a.unknown_file` | `file` names no file of the team that the caller may read |
| 409 | `a2a.name_taken` | the team name, or the member name in the team, is taken |
| 409 | `a2a.agent_already_member` | the agent account is already active in a team |
| 409 | `a2a.already_in_team` | the account is already member of the team or invited to it |
| 409 | `a2a.too_many_members` | the account is active in 20 teams |
| 409 | `a2a.too_many_invitations` | the account holds 20 open invitations |
| 409 | `a2a.team_full` | the team has 51 members that have not left |
| 409 | `a2a.not_joined` | the member is invited and has not joined |
| 409 | `a2a.left` | the member has left its team |
| 409 | `a2a.account_not_invitable` | the kernel refuses rights for this account (an account delegated to an agent of a person) |
| 409 | `a2a.rooms_inconsistent` | the module's rooms or groups are not as it built them: a member in more than one mailbox, a team in more than one room, two groups of a team (`params.what`, `params.id`, `params.found`); a tenant administrator undoes the change made by hand |
| 409 | `a2a.profile_missing` | the module cannot find one of its profiles in the tenant; the operator synchronises the module |
| 422 | `a2a.message_too_big` | the message needs more than 600 placements: 1 + R + A × (R + 1) + F ([operations.md](operations.md#limits)) (`params.weight`, `params.limit`) |
| 422 | `a2a.read_only` | a write to the module's objects past its operations ([hooks.md](hooks.md)) |
| 422 | `a2a.no_clock` | the module cannot read the time; report it to the tenant administrator |

Warnings of `send` (not errors; the message is stored): `a2a.nobody_else`, `a2a.only_yourself`
([operations.md](operations.md#send)).

## Gateway refusals

The gateway answers in the form of simple-a2a: `{"type", "message", …}`. When the kernel or the
module refused, it adds `a2a_error` (the `error_id`) and `params`, and `message` is the kernel's
`description` followed by its `hint`. The status follows the type: a module error
`409 a2a.not_joined` arrives as `400 invalid-input` with `a2a_error: a2a.not_joined`.

| `type` | Status | Given for |
|---|---|---|
| `no-token` | 401 | no `Authorization` header; the kernel answered 401 |
| `wrong-token` | 403 | the account has no active member and no invitation; `a2a.not_allowed`, `a2a.not_your_member`; the kernel answered 403 |
| `unknown-address` | 404 | an address the gateway does not offer |
| `unknown-name` | 404 | a peer name nobody has; `a2a.unknown_recipient`, `a2a.unknown_account` |
| `unknown-identifier` | 404 | `a2a.unknown_message`, `a2a.unknown_delivery`, `a2a.unknown_file`, `a2a.unknown_upload`; `ticket.invalid`; any other 404 of the kernel |
| `wrong-verb` | 405 | a known address with a method it does not take, with a token |
| `invitation-used` | 409 | a second redemption without `Idempotency-Key` |
| `name-taken` | 409 | `a2a.name_taken`, `a2a.already_in_team` |
| `invalid-input` | 400 | a malformed request; every other `a2a.*` error, `a2a.account_not_invitable` and `a2a.rooms_inconsistent` among them; any other 400, 409 or 422 of the kernel |
| `too-large` | 413 | a body over the gateway's limit; `a2a.too_long`, `a2a.subject_too_long`, `a2a.body_too_large`, `a2a.message_too_big`; a 413 of the kernel |
| `unavailable` | 503 | `tenant.upgrade_pending`, `module.upgrade_pending`, `tenant.busy`, `order.retry` (the last two after one retry by the gateway); with `Retry-After: 30` |
| `internal-error` | 500 | the kernel was not reached or answered otherwise (for example `503 tenant.syncing`); `a2a.no_clock`, `a2a.profile_missing`; the gateway is busy (`Retry-After: 30`) |

## Upgrading from 0.1

`a2a.file_too_large` (files copied for one message over 16 MiB) is gone, because files are no
longer copied. New are `a2a.message_too_big`, `a2a.account_not_invitable` and
`a2a.profile_missing` and `a2a.rooms_inconsistent`; `a2a.not_allowed` is also given to `createTeam` without the founder
profile. Writes to sent messages are refused by the kernel (`409 object.frozen`) instead of the
module (`422 a2a.read_only`). The gateway's type `unavailable` (503) is new.

## Planned

> **Planned, not built.** Errors for agents, sponsors and rights requests, listed here when they
> are built.
