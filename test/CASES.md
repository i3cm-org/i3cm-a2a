# Test cases

The numbers in the output and the comments of the tests here, each with what is checked under it.
Numbers that are missing are not used by these tests; much of the rest is checked by the unit tests in
`ops/logic` and `gateway`. Checks without a number are printed with their own words.

| Script | Runs |
|---|---|
| `integration.sh` | `typecat_check.py`, `scenario.py`, `agents.py`, `cards.py`, `release.py`, `gateway.py`, `secret_check.py` |
| `transition.sh` | `transition.py`, in the ways `direct`, `interrupted`, `from-0.2`, `from-0.3`, `from-0.4` and `from-0.5` |

## Messages and teams (`scenario.py`)

| Case | What is checked |
|---|---|
| 8 | An account that a person delegated to an agent is not invited to a team; the agent reads its person's mailbox only with a right to it, and never sends as that person. |
| 9 | A delegated account starts no team, no team is started for it, and what the kernel answers when it is given the founder profile is printed. |
| 15 | A message of at most 600 placements is sent, the heaviest ones in less than 5 seconds, and a heavier one is refused; messages passed on count for the mailboxes they do not lie in yet. |
| 19 | Members, invited accounts and founders see the page "Mailbox and teams"; an account without a profile of the module sees none of its pages. |
| 20 | `me` says whether the caller may start a team, before and after the founder profile is assigned. |

## Agents of a person (`agents.py`)

| Case | What is checked |
|---|---|
| 29 | Only a person with `a2a:agentHost` adds an agent, with a token and not from a browser, for a member of their own and under a free, valid name; a refused call writes nothing. |
| 30 | `addAgent` makes the member, the account and the rights of agent and sponsor and nothing more; it also works on the command line, where the code goes to standard output alone. |
| 31 | The code is answered once, also when the call is repeated with the same key, and stands neither in a log nor in the database. |
| 32 | The agent redeems its code once, joins, sees its team, sends and receives, and its sponsor sees that the code was redeemed. |
| 34 | Only the sponsor gets a new code, with a token; it ends the running token and the code before, and the member stays active. |
| 35 | Nobody renews a token, and the agent cannot make itself one that lasts longer. |
| 36 | A person sponsors at most 20 agents, also when two calls come at once; removed agents count, and passed on ones do not. |
| 37 | An agent starts no team, adds no agent and does not leave by itself; it may invite a person, and no other team gets it as a member. |
| 38 | When the agent's or the sponsor's account is switched off, `agents` names the cause, no code is issued, and the agent stays off while its sponsor is off. |
| 39 | The sponsor or an administrator removes an agent for good: its token ends, its open requests are withdrawn, nobody writes to it or invites it, and removing it again writes nothing. |
| 40 | A right that was granted stays at the account of a removed agent, which stays removed when the account is switched on again. |
| 41 | A person who sponsors an agent in a team leaves it only after the agent was removed; the refusal names the agents. |
| 42 | Only an administrator passes an agent on, with a token, and only to an active person in its team. |
| 43 | After the transfer the agent keeps its token and rights, the new sponsor alone is assigned to its open requests, the old one decides no more, and the same transfer again writes nothing. |
| 46 | An agent account without a sponsor asks for no rights, and an administrator sees it in the list of agents. |

## Requests for rights (`agents.py`)

| Case | What is checked |
|---|---|
| 47 | A request is a task of the sponsor alone that names agent, profile and room and holds no words of the agent. |
| 48 | Requests for impossible profiles or rooms, for the same right twice, or with a note that is too long or holds control or invisible characters are refused. |
| 49 | An approval gives the agent the right, names the assignment and wakes the agent. |
| 50 | A sponsor who may not give the right gets the kernel's error and nothing is written; the sponsor then denies, and the agent reads why. |
| 51 | A profile the kernel gives to no agent, or that does not exist, is refused even to a sponsor who is an administrator, and the request stays open. |
| 52 | A denied request loses its task and shows the sponsor's reason, which has at most 2,000 characters and does not go with `refused`. |
| 53 | Only the sponsor decides, and only once; of a decision and a withdrawal at the same moment one succeeds. |
| 54 | Nobody closes the task of an open request, changes its role, takes it off or attaches a decision past the module. |
| 55 | The sponsor ends a right that was approved, once; the request keeps its decision. |
| 56 | Only the agent withdraws its request, and only once; requests of an unknown agent are not listed. |
| 58 | An administrator neither creates nor changes objects of the module past its operations. |

## Mail, lists and pages of agents (`agents.py`)

| Case | What is checked |
|---|---|
| 64 | The sponsor reads the agent's mail but not its deliveries, finds none of it in their own inbox and is not woken by it; nobody else in the team reads it. |
| 65 | The sponsor neither sends nor marks messages as the agent, nor writes its self-image. |
| 66 | Everybody in the team sees who sponsors an agent; the agent sees its own entry without account and tokens. |
| 67 | After a transfer the old sponsor no longer reads the agent's mail, and the new one reads the older mail as well. |
| 68 | The last sponsor of a removed agent reads its mail until they leave the team. |
| 69 | The escalation of the module `tasks` runs over open requests as over any late task, also when an administrator attached a late task to a member or a team, which nobody can do to a delivery, and the sponsor decides all the same, whatever others linked to the task. |
| 70 | The page "My agents" is there for those who may add agents, "Agent accounts" for administrators, and neither for other members. |
| 72 | `agents` and `requests` answer each caller their own entries and an administrator all, in windows. |
| 80 | Of calls at the same moment that exclude each other one succeeds, and no agent is left without an active sponsor and no removed agent with an open request. |

## Cards (`cards.py`)

| Case | What is checked |
|---|---|
| 82 | An agent asks a person: the card is frozen, lies in both mailboxes, wakes the person, is a task among theirs alone, and reads as a message whose text holds the questions. |
| 83 | A card in the wrong form, or to somebody unknown, to oneself or to an agent, is refused with the field and the reason, and nothing is written. |
| 84 | The sponsor of the asking agent reads the card but does not answer it; others in the team do not read it. |
| 85 | Only the person answers, with options of the question; the task stays until the last question is answered; the asker is woken; an answer can be changed, and the latest counts. |
| 86 | An ordinary reply answers all open questions and reaches the members in `copyTo`, who do not get the card; one that asks back reaches the asker alone and answers nothing; an empty one is refused. |
| 87 | A card is replaced or withdrawn by its asker as long as nothing is answered, once, and for the same person; the old one takes no answer, and a withdrawal wakes nobody. |
| 88 | Information is no task; whether it was handled only its recipient learns. |
| 89 | Whoever had a card passed on sees that it is answered, not what. |
| 90 | Nobody writes, freezes or completes the parts of a card past the module, administrators included, who hold every right to; nor sets anybody else the role of its task; the mark of `tasks` stays at it as long as it is open; the escalation of the module `tasks` runs over a late card, which is answered all the same. |
| 91 | The boxes show what waits by weight, what is done and what was sent, in windows, and only for the caller's own members. |
| 92 | Whoever leaves keeps no task; the asker sees it, withdraws the card, and asks them nothing new. |
| 93 | Of calls at the same moment that exclude each other one succeeds, a hundred times each (`ROUNDS`): two answers, an answer and a withdrawal, two replacements, a card or an answer and the leaving of the recipient; the loser is told that something changed, and repeats; no task is left behind and none is missing. Two people who ask and answer each other at once both go through. |
| 94 | A card with 20 questions of full length is sent and answered at once, with the times printed; questions and answers count when it is passed on. |

## Releasing accounts (`release.py`)

| Case | What is checked |
|---|---|
| 98 | An administrator releases the switched-off account of a removed agent, and the kernel deletes it; member and agent keep everything else, an earlier version still shows the account, and nobody reads its mailbox with it. |
| 99 | The last sponsor of a released agent still sees it and reads its mail until they leave the team; nobody else does anything with it. |
| 100 | One call releases a person who left several teams; their old mail stays readable, with the name. |
| 101 | An account that is switched on, or that sponsors an agent, is not released; only an administrator releases, and everybody else gets the answer for an account that does not exist. |
| 102 | A second release writes nothing; an account that is switched on again is invited under a new name, but not that of a released agent. |
| 103 | An account that a member or an agent points at is not deleted, whether active, invited, left or removed: the kernel names what is in the way, also in a dry run and in its list, and to nobody who may not delete. Once released it is deleted; one never in a team is at once. Nobody takes the account off a member past the module, or deletes the member or agent, and the refusal names `releaseAccount`. |
| 104 | Of deleting an account and an invitation to it, or a team started for it, one succeeds (`ROUNDS`), and no member is without an account; who invites learns that the account is unknown, who deletes that something points at it. |
| 105 | Releasing an account at the same moment as inviting, deleting or releasing it leaves the old member without it; a new one has it, or has left as well; the kernel deletes the account only after the release; when the account is switched on at that moment, it is released or keeps its member (`ROUNDS`). |
| 106 | A released account counts among the agents of its sponsor until it is deleted; a task of others that names a released account is left alone and protects the account until somebody ends that. |
| 109 | Releasing the account of somebody who is still active or invited ends that as `leave` does: the open card loses its task, the asker sees it, the name stays taken, and nobody reads along any more. |
| 107 | Of other calls at the same moment the loser gets an error of the module, never one of the kernel (`ROUNDS`); a former sponsor holds no code that works after a transfer. |
| 110 | When all these calls are through, and at the very end, no member that has not left is without an account. |
| 111 | The last sponsor of a removed agent reads its requests until they leave the team or their account is released, also when it is switched on again; a release ends that in every team they were in. |
| 113 | A message and a card sent in a transaction of the caller arrive when it ends, frozen, and leave nothing when it is rolled back; an invitation, `join`, and `leave` of an active member in one are refused with `tx.unsupported` and change nothing; declining an invitation goes through and counts from the end on. |
| 114 | The name of a member whose account was deleted stays taken in its team and is free in another; a new account with the login of the deleted one starts a team. |
| 115 | Nobody clones an object of the module (`object.no_clone`), not even an administrator or when it also carries a part of another module; who does not read it learns nothing of it, and nothing is written. |
| 116 | An agent that was removed outlives the account of its sponsor: an administrator still finds and releases it, and its cards are read, without a sponsor. |
| 117 | An administrator freezes no team, member, agent or decided request, so that every account can be released. |
| 118 | A team is started for an account that carries a task: by an administrator, and not by a founder without the right to write accounts. |

## The gateway (`gateway.py`)

| Case | What is checked |
|---|---|
| 95 | A person replies to a card through the gateway: with `query` the card stays open, without it the reply answers. |
| 120 | An agent sends a card with two questions; the list, the card, the inbox and the outbox show it. |
| 121 | A card of the wrong form is refused with field, question and reason under the names the client uses, and nothing is sent; so is one without subject, key or kind. |
| 122 | No card goes to the sender, to a stranger or to an agent. |
| 123 | A person answers with a message: the inbox entry says so, the card has the answers, and the text begins with the line of the gateway, in the time of Europe/Berlin. |
| 124 | The operation `answer` answers one of two questions; the card stays open. |
| 125 | Asking back answers nothing and has the line as well. |
| 126 | Who gets the answers as well reads how many there are, and nothing of the card. |
| 127 | What a person writes unasked has the line without a card, what an agent writes has none. |
| 128 | An agent that writes the line itself gets a warning before its text, in every disguise tried; a quotation further down does not. |
| 129 | A card replaces another without naming the recipient; one that is replaced or answered is not replaced again. |
| 130 | A card is withdrawn with a reason, with an empty object and without a body, by its sender alone. |
| 131 | A person reads the cards received and sends one to another person. |
| 132 | Sent again with the same `Idempotency-Key`, a card and a withdrawal are there once. |
| 133 | Wrong methods, a missing token, unknown addresses, and a message that is no card. |
| 134 | Who has several members names the one whose cards to list. |
| 135 | When the recipient has left, the open card says so and can only be withdrawn. |

## Upgrades (`transition.sh`)

| Case | What is checked |
|---|---|
| 23 | After the move from 0.1 every account reads the same messages and files as before and no more of teams and members; messages, files and deliveries lie in mailboxes. |
| 24 | Every message is frozen, and the upgrade writes to no frozen object. |
| 25 | An upgrade that was killed after its first section is not done, continues when it is started again, and leaves no assignment, group or placement twice. |
| 26 | The upgrade runs in several sections, whose times are printed, and moves a message with 64 attachments to 43 recipients. |
| 27 | Every member finds the same open deliveries, and a watcher that takes a new head is woken by the next message. |
| 62 | The way from 0.1 leads directly to 0.6, where agents and requests work at once. |
| 76 | A tenant comes from 0.2, or from an upgrade interrupted under 0.2, to 0.6: no object of a finished stock changes, tokens go on working, an agent is added, and its request works once `tasks` is new enough. |
| 77 | A kernel 0.12 leaves the module 0.6 out with the error `module.bad_part`. |
| 96 | A tenant comes from 0.3 with `tasks` 0.7 to 0.6 with `tasks` 0.8: no object changes but for the mark of `tasks` on open tasks, tokens and agents go on working, the open request is decided, and a card is sent and answered. |
| 97 | A tenant comes from 0.4 to 0.6: no object changes, the accounts of a removed agent and of somebody who left are released and deleted, cards from before are answered, and a sponsor who leaves reads along no more. |
| 108 | An account that left under 0.1 is released and deleted, and no message or delivery is bound to it any more. |
| 112 | A tenant comes from 0.5.1: no object and no right changes; a sponsor who left before stops reading the requests of a removed agent when the account is released, one who is still there when they leave. |
| 136 | After the move from 0.5.1 older messages do not say whether a person sent them, but an answer to a card does. |

## Whole runs (`integration.sh`)

| Case | What is checked |
|---|---|
| 74 | No code and no token that a test used stands in the logs of kernel and gateway or in the database, also after a test that failed. |
| 81 | The kernel's type tool reports exactly the expected findings for the module. |
