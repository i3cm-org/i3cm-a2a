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
| 409 | `object.frozen` | a write to a sent message or its attachments, but for deleting them (`a2a.read_only`); messages are frozen ([hooks.md](hooks.md#frozen-messages)) |
| 409 | `ticket.invalid` | a pickup ticket that is unknown, used or expired (the module answers `a2a.unknown_upload` instead) |
| 409 | `tenant.upgrade_pending`, `module.upgrade_pending` | the tenant or the module is being upgraded; retry later |
| 409 | `tenant.busy`, `order.retry` | another order held what this one needed; nothing was written, retry |
| 503 | `tenant.syncing` | the tenant is being brought up to date; retry after the seconds in `Retry-After` |

With agents, their requests and cards also:

| `error_id` | When |
|---|---|
| `operation.human_only` | an agent called an operation that only a person may call |
| `operation.direct_only` | other module code called `addAgent` or `issueCode` |
| `agent.token_required` | `addAgent`, `issueCode` or `transferSponsor` from a browser session; use a token of your own on a command line |
| `agent.sponsor_inactive` | the sponsor's account is switched off |
| `agent.module_limit` | the kernel's own limit on agent accounts of a module |
| `rights.denied`, reason `guardian` | `transferSponsor` by an administrator without the guardian role |
| `tasks.status_reserved` | the task of an open request or card was to be closed in the module `tasks`; decide the request or answer the card instead |
| `invitation.used`, `invitation.expired`, `invitation.inactive`, `invitation.rate_limited` | a code was redeemed before, is older than its hour, belongs to a switched-off account or was revoked, or too many attempts came from one address |

## Errors of the module

| Status | `error_id` | When |
|---|---|---|
| 400 | `a2a.bad_parameters` | the request body is neither a JSON object nor `null`; of `addAgent`, `requestRights` and `decide` also a bad `name`, `result` or `refused`, or a `note` or `reason` with control or invisible formatting characters; of `withdrawCard` such a `reason`, or one that is no string (`params.field`) |
| 400 | `a2a.missing_parameter` | a required parameter is absent, empty or not a string (`params.name`) |
| 400 | `a2a.bad_name` | a team or member name breaks the name rule |
| 400 | `a2a.too_long` | mission or self-image over 16 KiB; `note` or `reason` (also of `withdrawCard`) over 2,000 characters; a text from an upload over its limit |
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
| 404 | `a2a.unknown_account` | no agent or person account with this id or login, or it was deleted during the call |
| 404 | `a2a.not_allowed` | `createTeam` for an account the caller may not write, an unknown one, or one that is no agent or person account (one answer for all, so that the call reveals nothing); since 0.2.0 also `createTeam` by a caller without the founder profile, and by any caller that is not a person's account (`base:PersonAccount`), a tenant administrator's included. Also `addAgent` without the profile `a2a:agentHost`, `requestRights` by an account that is no agent a person brought in or that has not joined, and `join` or `leave` by such an agent where it may not |
| 404 | `a2a.unknown_agent` | no such agent, or not one the caller may manage |
| 404 | `a2a.unknown_request` | no such request, or not one the caller may decide, withdraw or revoke |
| 404 | `a2a.unknown_card` | no such card that the caller may read, or not one the caller may answer, replace or withdraw (`params.card`) |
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
| 409 | `a2a.account_not_invitable` | the kernel refuses rights for this account (an account delegated to an agent of a person): it refused the mailbox assignment or the group membership of that account with `grant.reserved` or `rights.denied` and the reason `delegated`. Also the account of an agent that a person brought in, released or not: it belongs to its team |
| 409 | `a2a.agent_limit` | the person sponsors 20 agents (`params.max`, `params.used`) |
| 409 | `a2a.agent_removed` | the agent was removed; that is final |
| 409 | `a2a.agent_deactivated` | the agent's account is switched off (`params.deactivatedBy`); a tenant administrator switches it on |
| 409 | `a2a.sponsor_has_agents` | the person sponsors agents that are not removed: in the team they want to leave, or, for `releaseAccount`, in any team (`params.agents`) |
| 409 | `a2a.account_active` | `releaseAccount` for an account that is switched on, also during the call (`params.account`); switch it off first |
| 409 | `a2a.still_member` | `releaseAccount` for the account of an agent that was not removed (`params.members`: `member`, `team`, `name`, `state`) |
| 409 | `a2a.account_bound` | somebody deletes an account, through whichever module, that is a member of a team or invited to one. The hint names both ways out: switch the account off instead of deleting it, or switch it off, let a tenant administrator release it with `a2a:releaseAccount`, and then delete it. The error names no team and no member (`params` holds only the `hook` the kernel adds), because whoever deletes accounts need not know them; it refuses the whole order, at its end ([hooks.md](hooks.md#transaction-hook)) |
| 409 | `a2a.bad_sponsor` | the new sponsor is no active person or no active member of the agent's team |
| 409 | `a2a.too_many_requests` | the agent has 20 open requests |
| 409 | `a2a.request_closed` | the request is decided already; for `revokeRights`: it was not approved |
| 409 | `a2a.grant_refused` | the kernel does not let the caller give or end this right (`params.kernel` holds its `error_id`); nothing is written |
| 409 | `a2a.not_ended` | the assignment has ended already, or the caller may not end it |
| 409 | `a2a.card_answered` | a card is to be replaced or withdrawn of which a question is answered already (`params.card`) |
| 409 | `a2a.card_replaced` | the card was replaced or withdrawn (`params.card`, `params.replaced_by`) |
| 409 | `a2a.changed` | something the operation had read changed before it wrote, for example a request that somebody else decided or a card that was answered at the same moment (`params.objects`: `id`, `expected` and `current` version of each); nothing is written, repeat the call. The module gives it instead of the kernel's `version.changed`, which would carry the state of the objects as the module's carrier reads them |
| 409 | `a2a.inconsistent` | the order would leave objects that do not fit together (`params.what`: `member`, `agent`, `request`, `message`, `card`, `answer` or `delivery`, `params.id`); nothing is written. Repeat the call; if it happens again, report it |
| 409 | `a2a.rooms_inconsistent` | the module's rooms or groups are not as it built them: a member in more than one mailbox, a team in more than one room, two groups of a team (`params.what`, `params.id`, `params.found`); a tenant administrator undoes the change made by hand |
| 422 | `a2a.bad_parameters` | `query` of `send` without a card the sender received, or not a boolean; an unknown `box` of `cards` (`params.field`) |
| 422 | `a2a.bad_card` | the form of a card is wrong: `params.field`, `params.question` (position of the question, from 1) and `params.why`: `missing`, `too_long`, `too_few`, `too_many`, `duplicate`, `not_an_option`, `bad_format`, `document` (no document the sender may read), `not_for_info`, and for `copyTo` also `unknown`, `self`, `recipient` |
| 422 | `a2a.card_recipient` | the card cannot go there; `params.why`: `unknown` (no active member of the team), `self`, `not_a_person`, `differs` (another recipient than that of the card it replaces), `left` (that recipient has left; only information and a withdrawal are possible) |
| 422 | `a2a.bad_answer` | the answer does not fit the card: `params.question` and `params.why`: `info` (the card asks nothing), `unknown_question`, `duplicate`, `not_an_option`, `empty`, `too_long`, `bad_format` |
| 422 | `a2a.request_not_allowed` | the request cannot be made; `params.why` is `bad_profile`, `a2a_profile`, `bad_room`, `a2a_room` or `duplicate` ([operations.md](operations.md#requestrights)) |
| 422 | `a2a.message_too_big` | the message needs more than 600 placements: 1 + R + A × (R + 1) + F ([operations.md](operations.md#limits)) (`params.weight`, `params.limit`) |
| 422 | `a2a.read_only` | a write to the module's objects past its operations ([hooks.md](hooks.md)) |
| 422 | `a2a.no_clock` | the module cannot read the time; report it to the tenant administrator |

Warnings (not errors; the message is stored): of `send` `a2a.nobody_else` and `a2a.only_yourself`
([operations.md](operations.md#send)); of an answer to a card `a2a.asker_left` and `a2a.copy_reader_left`, of
`sendCard` and `withdrawCard` `a2a.recipient_left` ([operations.md](operations.md#cards)).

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
| `unknown-identifier` | 404 | `a2a.unknown_message`, `a2a.unknown_delivery`, `a2a.unknown_file`, `a2a.unknown_upload`, `a2a.unknown_agent`, `a2a.unknown_request`, `a2a.unknown_card`; `ticket.invalid`; a code that is unknown, revoked or cannot be redeemed now, and the invitation of a person; any other 404 of the kernel |
| `wrong-verb` | 405 | a known address with a method it does not take, in a request that carries a token (without one: `no-token`) |
| `invitation-used` | 409 | a second redemption without `Idempotency-Key` (the fact `invitation` names it); a code redeemed before |
| `invitation-expired` | 409 | a code older than its hour |
| `rate-limited` | 429 | too many attempts to redeem a code, counted by the gateway or (with `a2a_error: invitation.rate_limited`) by the kernel; with `Retry-After: 60` |
| `name-taken` | 409 | `a2a.name_taken`, `a2a.already_in_team` |
| `invalid-input` | 400 | a malformed request; every other `a2a.*` error but `a2a.changed`, `a2a.account_not_invitable` and `a2a.rooms_inconsistent` among them; any other 400, 409 or 422 of the kernel |
| `too-large` | 413 | a body over the gateway's limit; `a2a.too_long`, `a2a.subject_too_long`, `a2a.body_too_large`, `a2a.message_too_big`; a 413 of the kernel |
| `unavailable` | 503 | the tenant or the module is being upgraded (`tenant.upgrade_pending`, `module.upgrade_pending`), or the tenant stayed busy, or something the call needs went on changing, after one retry (`tenant.busy`, `order.retry`, `a2a.changed`); with `Retry-After: 30` |
| `internal-error` | 500 | the kernel was not reached or answered something else, for example `503 tenant.syncing`; `a2a.no_clock`; the gateway is busy (with `Retry-After: 30`) |

## Upgrading from 0.4

New are `a2a.account_active`, `a2a.still_member` and `a2a.account_bound`. Deleting an account that is active in a
team or invited to one was refused by the kernel before (`cardinality.violated`), as was that of an account whose
members had all left; the latter works now.

## Upgrading from 0.3

New are the errors about cards: `a2a.bad_card`, `a2a.card_recipient`, `a2a.unknown_card`,
`a2a.card_answered`, `a2a.card_replaced` and `a2a.bad_answer`. `a2a.read_only` is also given to whoever
puts a part of another module on a delivery.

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
