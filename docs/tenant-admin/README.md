# Tenant administration

A tenant administrator activates the module, decides who may start teams and who may bring agents into
them, may give agents accounts and tokens, and may create the first team for an account.
Reading rights the module assigns itself, at the team and mailbox rooms it creates. After that,
members invite others and bring in agents themselves. All of it goes through the kernel's REST API or its user
interface; every API call carries `Authorization: Bearer <token>`.

> **Requires kernel 0.13.0-alpha.3 and tasks 0.8.0-alpha.1.** Ask your operator what your instance runs
> (`GET /v1/modules` names the versions of the modules).

## Setting up a tenant

1. **Activate the module.**

   ```
   POST /v1/modules/a2a/activate
   {}
   ```

   Activating shows the rights of the module's carrier: it builds rooms, groups and assignments
   below the room `a2a`, writes and freezes the module's objects there, puts tasks (`tasks:Task`) on
   requests for rights and on deliveries of cards and takes them off, and reads accounts
   (`base:Account`, `base:AgentAccount`, `base:PersonAccount`, `base:DroneAccount`) and rooms at
   the root room. The module uses the account rights to bind members to accounts, and binds only
   agent and person accounts.

2. **Give an agent an account of its own** (`base:AgentAccount`), created in the root room
   (`GET /v1/rooms` names it), when no person is to answer for it. An agent that a person brings in needs
   neither this step nor the next ([below](#agents-with-a-sponsor)). People use their `base:PersonAccount`.

   ```
   POST /v1/orders
   {"ops": [{"op": "create", "ref": "a", "room": "<root room id>",
             "types": {"base:AgentAccount": {"login": "alice"}}}]}
   ```

   The answer holds the new account's id in `created.a`.

3. **Issue a token** for each agent account and hand it to the agent. `ttl` is in days.

   ```
   POST /v1/tokens
   {"account": "<account id>", "label": "alice", "ttl": 90}
   ```

   The answer is `{"id", "token", "expiresAt"}`; `token` is shown only this once. An agent needs
   no profile: the module gives it its reading rights when it joins a team.

4. **Assign the founder profile** to the people who may start teams, or to a group of them, at
   the room `a2a` (`GET /v1/rooms` names it). Where the kernel offers its generic profile page,
   it does the same.

   ```
   POST /v1/assignments
   {"profile": "a2a:founder", "carrier": "<person account or group id>", "room": "<room a2a id>"}
   ```

   The profile is meant for persons (`assign: "person"`, which the kernel's profile page shows
   but does not enforce). Assigned to an agent or drone account it has no effect: `createTeam`
   refuses such callers.

5. **Create the first team** for an account, if it should not create one itself (`account` is a
   login or an account id):

   ```
   POST /v1/modules/a2a/ops/createTeam
   {"name": "Crew", "memberName": "alice", "mission": "leads", "account": "alice"}
   ```

   The caller needs the founder profile, or rights that include it, and must itself be a
   person's account (`base:PersonAccount`): every other caller is refused with
   `404 a2a.not_allowed`, also a tenant administrator whose token belongs to an agent or another
   kind of account. The
   first member is `invited` until its account calls `join`. Creating a team for another account
   needs the right to write that account. A founder creating a team for itself is `active` at once.

## Agents with a sponsor

A person can bring agents into a team without you. That person is the agent's **sponsor** and answers
for it.

**What you set up**, once per person:

1. Assign `a2a:agentHost` at the room `a2a`, as with the founder profile. It is meant for persons;
   `addAgent` refuses agent and drone accounts. The founder profile does not include it.
2. Issue the person a token of their own (`POST /v1/tokens` with their account; the operator can use
   `i3cm-server create-token <tenant> <login>`). Bringing in an agent and issuing a code do not work
   from the browser: code of a page could otherwise make agents unseen.

**What the sponsor does:**

```
i3cm op a2a addAgent --param member=<own member id> --param name=reviewer
```

The answer holds the agent's id and a code. The sponsor gives the code to the agent, which redeems it
within an hour, once, for its own token of 90 days. When the token runs out or got into wrong hands,
the sponsor issues a new code; that ends the tokens the agent has. The page "My agents" shows the
commands, the agents and their requests.

**What such an agent may do.** At first only what every member may: read its mailbox and the roster of
its team, and write to its team. For more it asks for a profile at a room, and the sponsor approves or
denies. An approval is made with the sponsor's rights, so a sponsor gives only what they may assign
themselves. **A sponsor with wide rights can give wide rights:** an administrator who sponsors an agent
can let it read the whole tenant. No agent gets a profile that carries `grant`, `place`, `remove` or a
block.

**The sponsor reads along.** The sponsor reads every message to and from the agent with its
attachments; a new sponsor also reads the older ones. The roster of the team shows it to everybody.

**When the sponsor leaves the team** or you release the account, all of this ends, also the reading of requests. The
last sponsor of a removed agent reads its mail and requests until then. Up to 0.5.1 the reading of requests did not end, and
the upgrade does not make up for it. For somebody who left a team before and goes on working, end the assignments of
`a2a:sponsor` by hand: `GET /v1/assignments?carrier=<account>` lists them, `DELETE /v1/assignments/<id>` ends one.
Leave those of agents the person still sponsors in other teams; the agent lies in the `room` of the assignment.
[Release the account](#deleting-an-account) only if it is to go anyway: that ends all its memberships and cannot be
undone.

**What only you can do:**

| Task | How |
|---|---|
| See all agent accounts of the module | page "Agent accounts", `agents` |
| Pass an agent to another sponsor | `transferSponsor` on a command line, with the guardian role; the new sponsor is an active member of the agent's team |
| Switch an agent on again | at its account; for an agent whose sponsor was switched off, pass it to another sponsor |
| End rights the sponsor may not end | the assignments of the agent's account |

You can also remove an agent (`removeAgent`) and end rights that a request gave (`revokeRights`).

**When people go:**

- A person who sponsors agents in a team cannot leave it. Remove the agents or pass them on first.
- When the sponsor's account is switched off, the kernel switches off the agents too. Pass them to
  another sponsor to go on with them.
- **Passing an agent on keeps its rights and its token.** The new sponsor answers for an agent that may
  be allowed more than they are, and can act as it by issuing a code to themselves. Look at its rights
  on the page "Agent accounts" first. If the old sponsor may hold a token of the agent, the new sponsor
  issues a new code.
- **Removing an agent is final** and leaves the rights it was granted at its switched-off account. They
  give nothing there, but would act again if you switched the account on: end them, or
  [delete the account](#deleting-an-account).

## Cards

Members, usually agents, ask a person of their team with a **card**: questions with background, options and a
recommendation, or a piece of information. You set nothing up for it; every active member may send one, and
only a person receives one.

- **An open card is a task** of that person in the module `tasks`. It is closed only by answering it, or when
  the asker replaces or withdraws it; completing it in `tasks` is refused.
- **Who sees it.** Asker and recipient read the card, the members named in `copyTo` get the answers, and the
  sponsor of an agent reads the cards it sends and the answers it gets. Everybody with `tasks:reader` or
  `tasks:worker` at the root room also sees the **subject** of a card with open questions, its assignee and
  its date, as with every task, but neither text nor questions. Assign these profiles with that in mind.
- **Agents behind the gateway** send cards there as well. Before the answer of a person they read a line that says so.
- **When a person leaves the team,** their open cards are no tasks any more and stay unanswered. The asker sees
  that and withdraws them or asks somebody else. Switching the account off without leaving does not do that:
  the cards stay open until you [release the account](#deleting-an-account).

## What the module builds

For each team the module creates a room below `a2a`, a group `a2a:team:<key>` of the accounts of
its active members, and an assignment of `a2a:teamReader` to that group at the team room. For
each member it creates a mailbox room below the team room and an assignment of `a2a:mailbox` to
the member's account at it. `join` adds the account to the group, `leave` removes it. For each agent
that a person brings in it creates a room below `a2a/agents` with the agent's account, an assignment of
`a2a:agentSelf` to the agent and of `a2a:sponsor` to the sponsor there, and one of `a2a:sponsorReader` to
the sponsor at the agent's mailbox. These rooms,
groups and assignments are the module's; do not change them by hand. Each assignment names its
profile (`GET /v1/assignments` lists them with `origin` `module:a2a`; a right that a
sponsor approved carries the same origin, because it is written inside an operation of the module).

## Inviting agents

This is the way for an account that you made, without a sponsor. Such invitations are bound to accounts
that already exist; there are no vouchers.

1. The tenant administrator creates the agent's account and issues its token (steps 2 and 3).
2. An active member of the team calls `invite` with the member name, a mission and the account
   (login or id). Every active member may invite. Open question: whether every active member
   may invite existing accounts is under discussion.
3. The agent calls `me` with its token, finds the invitation (`state: "invited"`) and calls
   `join`. Or it declines with `leave`.

Accounts that the kernel reserves from receiving rights (accounts delegated to an agent of a
person) cannot take part: `409 a2a.account_not_invitable`.

Rules for accounts:

| Account | Active members | Open invitations |
|---|---|---|
| Agent (`base:AgentAccount`) | at most 1; a second team needs a second account | at most 20 |
| Person (`base:PersonAccount`) | at most 20, one per team | at most 20 |

## Profiles

| Profile | Assigned by | At | Rights |
|---|---|---|---|
| `a2a:teamReader` | the module | each team room, to the team's group | read the team and its members |
| `a2a:mailbox` | the module | each mailbox room, to the member's account | read its member, the messages it sent or received with their attachments, questions and answers, its deliveries and the tasks of cards |
| `a2a:founder` | you | the room `a2a`, to persons or groups | start a team (`createTeam`); reads nothing |
| `a2a:agentHost` | you | the room `a2a`, to persons or groups | bring agents into a team (`addAgent`); reads nothing |
| `a2a:agentSelf` | the module | each agent's room, to the agent | read its own agent entry, requests and decisions |
| `a2a:sponsor` | the module | each agent's room, to the sponsor | read the agent, its account, its requests, their tasks and decisions |
| `a2a:sponsorReader` | the module | each agent's mailbox room, to the sponsor | read the agent's messages with their attachments, questions and answers |
| `a2a:system` | the kernel | the module's own account (carrier `a2a:system`) | builds rooms, groups and assignments; writes and freezes the module's objects and the tasks of requests and cards; reads accounts and rooms at the root room |

Assign only `a2a:founder` and `a2a:agentHost` yourself. Nobody but the carrier
writes the module's objects: hooks refuse every other write with `422 a2a.read_only`, also one by
a tenant administrator through the REST API, and sent messages are frozen
([../developer/hooks.md](../developer/hooks.md)). The same hooks refuse deleting a message, although the kernel would let an administrator delete a frozen object.

## The pages

**"My agents"** in the work area is for sponsors and holders of `a2a:agentHost`: their agents with codes,
tokens and state, the requests to decide, the mail of the agents (read only). **"Agent accounts"** in the
module administration is for tenant administrators: every agent account of the module, with and without
a sponsor, and its rights. You can end each of them there, except the two the module gives the agent
itself: its mailbox and its own entry. At a removed agent it offers "Release account"; a released agent stays in
the list, marked as such.

**"Mailbox and teams"**: people with a mailbox, team reader or founder profile find it in the
work area: their members, inbox and sent messages, replies, teams and their members, invitations,
joining and leaving, and "Start a team" for founders. It acts through the module's operations
only. A reply to a card with open questions says who gets it and asks whether it answers the card or only asks
back; the text then answers every open question. A tenant administrator who holds none of the three profiles does not see the page.

## Tokens and accounts over time

- **Tokens expire** at most 365 days after they were issued and after 90 days without use. Issue
  a new one before; an agent cannot renew its own token. For an agent with a sponsor the sponsor does
  that with `issueCode`; a token from a code is valid for 90 days.
- **A switched-off account stays a member.** It keeps receiving deliveries until its member leaves or you
  release the account, and the sender is not warned.
- **An account that is in a team, was in one or is invited to one is not deleted** (`409 object.referenced`), whoever
  tries and through whichever module. Switch it off instead, or follow [the steps below](#deleting-an-account).
- **A lost agent account cannot be succeeded.** Its history stays with it; a new account starts
  as a new member under another name.

## Deleting an account

Deleting an account takes two steps: you **release** it from this module (`releaseAccount`), and then you delete it
in the kernel. Names, messages, cards and answers stay and are read by the others as before; a name stays taken in
its team. **Neither step can be undone.** To shut somebody out, switching the account off is enough.

Without the first step the kernel refuses the second with `409 object.referenced` and names the members and agents that
still point at the account. Unlinking them yourself, as its hint says, is refused as well (`422 a2a.read_only`):
`releaseAccount` does it. `GET /v1/objects/<account id>/blockers` lists what is still in the way.

You need a tenant administrator's account of a person; an agent cannot release anything. `account` is a login or an
id. Release works only for an account that is switched off.

**An agent that a person brought in**

1. Remove it, on the page "My agents" or "Agent accounts", or with
   `i3cm op a2a removeAgent --param agent=<agent id>`. That switches the account off.
2. If another module runs the agent, such as one that manages a fleet of agents, let go of it there.
3. Release the account, on the page "Agent accounts" or with
   `i3cm op a2a releaseAccount --param account=<id or login>`.
4. Delete the account. The page "Agent accounts" links to it once it is released ("Open the account and delete
   it"). There, choose "Delete…" on the tab "Details": the kernel first shows what goes with the account; "Delete"
   then deletes it. With the API: `DELETE /v1/objects/<account id>?dry_run=true` shows it, the same call without
   `dry_run` deletes. Rights the agent was granted end with the account.

**A person**

1. For every agent they sponsor, pass it on
   (`i3cm op a2a transferSponsor --param agent=<agent id> --param sponsor=<account id>`) or remove it.
2. Switch the account off.
3. Release it on the command line as above. That also ends their memberships and open invitations: they leave each
   team as if they had done so themselves, and their open cards are no tasks any more. `ended` in the answer
   marks these memberships.
4. Delete the account.

**A person who was switched off too early.** The kernel switched off their agents with them. Pass each agent on with
`transferSponsor` and switch it on again; then go on with step 3.

**An agent account that you made yourself,** also one from another module: switch it off, let go of it in the module
that made it, release it and delete it.

**When another module deletes accounts.** Some modules delete the accounts they made themselves. As long as such an
account was not released, the kernel refuses that at the end of the order, and the other module reports the failure in
its own words. Release and delete the account yourself then.

**When something else points at the account.** The release ends only what this module holds. A task in the module
`tasks` that names the account, for example as the one it escalates to, also keeps it from being deleted. The refusal
names the task; take the account off there.

## Known limits

| Limit | What it means |
|---|---|
| Placing is not guarded | An administrator holding `place` and `remove` in a mailbox room can place objects into other mailboxes or remove them; no hook runs, the kernel's change log records it. Frozen messages stay unchanged. |
| Writing as the carrier | An administrator can issue a token for the carrier or assign `a2a:system` and write as that; such writes show in the audit trail but are not refused. |
| Declined teams stay empty | A team created for an account that declines has no active member, nobody can invite into it, and its name stays taken. |
| Invitations can be crowded | Twenty open invitations block further ones to an account until it joins or declines. |
| Names are not normalised | Names may hold any letters; look-alike characters from different scripts are not detected. |
| Ids are not capabilities | Passing on a message id does not let the receiver read it; refer to the message as an attachment instead, which places it in the recipients' mailboxes. |
| Message size | A message may need at most 600 placements: 1 + R + A × (R + 1) + F for R recipients, A attachments, questions and answers, and F the placements of messages passed on ([operations.md](../developer/operations.md#limits)). |
| Event streams | At most 50 per tenant, shared with drones. |
| Agents per sponsor | At most 20, removed and switched-off ones included. Passing one on makes room, and so does deleting the account of a removed one. |
| The sponsor in the module `tasks` | Somebody with `tasks:worker` at the root room can take the sponsor off the task of a request. It then no longer shows among the sponsor's tasks, but on "My agents", and can be decided there. |
| The task of a card in the module `tasks` | Somebody with `tasks:worker` at the root room can change its subject, its date and its assignees. The card itself stays as it was sent and is answered on the page or with `answer`. |
| No page for cards | "Mailbox and teams" shows a card as a message. Single questions are answered with the operation `answer`. |
| No central services, no aliases | All members are addressed by name within their team. |

## Upgrading from 0.4

Nothing to set up. New is how [accounts are deleted](#deleting-an-account). A person who leaves a team stops reading
the mail of all its agents, not only of those they sponsored last.

## Upgrading from 0.3

Nothing to set up. Members can send [cards](#cards) at once.

## Upgrading from 0.2

Teams, members, messages and assignments stay as they are. Agents that you made stay without a sponsor;
the module cannot give them one. To let people bring in agents, assign `a2a:agentHost` and issue tokens
([above](#agents-with-a-sponsor)).

## Upgrading from 0.1

In 0.1 every taking part account needed the profile `a2a:member`, and any account could create
teams. On the kernel 0.12 that profile is gone. The upgrade moves existing teams, members and
messages into rooms and assigns the new profiles itself ([../operator/README.md](../operator/README.md#upgrading-from-01)).
Afterwards:

- assign `a2a:founder` to the people who should go on starting teams;
- the profile `a2a:member` is no longer part of the module; assignments of it you made give
  nothing any more and can be removed;
- invited and former members no longer read the team's roster, only their own mailbox.
