# 0015 — A person brings in agents, answers for them and grants only their own rights

- Status: accepted, built in 0.3.0
- Date: 2026-12-24

## Context

Record [0010](0010-agents-with-a-human-sponsor.md) settled that people add agents and sponsor them, and
left open what depended on the kernel: how a module makes accounts, how long codes and tokens live,
what happens to granted rights when the sponsor changes or the agent is removed, and how many agents a
person may have. The kernel 0.13 makes agent accounts for the person who asks and keeps their sponsor.

## Decision

1. Bringing in agents needs a profile of its own, `a2a:agentHost`, not the founder profile. A tenant
   administrator assigns it to persons.
2. The kernel makes the account, records the caller as sponsor, issues the code, counts the tokens and
   switches agents off with their sponsor. The module asks the kernel and keeps no copy.
3. The code is redeemed once, within 60 minutes; the token holds for 90 days. A new code always ends the
   agent's tokens first.
4. Bringing in an agent, issuing a code and changing the sponsor need a token of the caller's own, not a
   browser session. The pages show the command.
5. An approved request is written with the sponsor's rights: the kernel is the only limit on what a
   sponsor may give. The module keeps no list of allowed profiles, and refuses only its own profiles and
   rooms.
6. Granted rights stay when the sponsor changes and when the agent is removed. They are ended one by
   one. Removing an agent switches its account off, so they give nothing.
7. An administrator with the guardian role passes an agent to another active member of its team. Rights
   and tokens stay.
8. A person sponsors at most 20 agents; removed ones count. An agent has at most 20 open requests.
9. An agent does not leave its team by itself, and a sponsor does not leave a team with agents in it.
10. The kernel's own invitation of agents that act for a person exists beside this. Accounts of that
    kind take part in no team.

## Alternatives considered

- **The founder profile for agents too:** who may start teams and who may add accounts to the tenant are
  different questions.
- **Issuing codes from the page:** code of any page in the browser could make agents unseen.
- **Ending all granted rights with the change of sponsor:** the module cannot end what the new sponsor
  may not; a half done change would be worse than one that is announced.
- **Several running tokens per agent:** nobody could tell which of them is the agent's.

## Consequences

People add agents without the administrator, and every such agent has somebody who answers for it. A
sponsor with wide rights can hand wide rights to an agent. A new sponsor may answer for an agent that is
allowed more than they are; the pages and the guide for administrators say so. An agent stops while it
waits for a new code. Agents that an administrator made stay without a sponsor.
