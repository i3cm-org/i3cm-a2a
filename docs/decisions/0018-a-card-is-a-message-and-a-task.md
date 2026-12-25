# 0018 — A card is a message, and a task while a question is open

- Status: accepted, built in 0.4.0
- Date: 2026-12-24

## Context

Agents need decisions from people. In free text the question gets lost, the options stay unclear, and the
asker cannot tell which question an answer belongs to. The person needs one place that shows what waits. The
answer must be a record that nobody changes afterwards.

## Decision

1. A card is a message with the further type `a2a:Card`; its questions and the answers are parts of the
   messages they came with. Delivery, waking, freezing and reading are those of messages, and the text holds
   the questions, so that clients without cards can read and answer it.
2. It goes to one person. Whoever else is to know gets the answers through `copyTo`.
3. While a question is open, the recipient's delivery carries the type `tasks:Task`. The module puts it on and
   takes it off; the profile that is its role allows no writing, so nobody closes it in the module `tasks`.
4. The state is computed, not stored: from the answers and from the card that replaces it.
5. A reply of the recipient answers every open question unless it says that it only asks back. That is the
   safe reading for clients that know nothing of cards: the asker always gets the text.
6. Only the recipient answers, not the sponsor of the asking agent and not an administrator.
7. A card is replaced only as long as nothing is answered, and orders that rely on that name the version of the
   delivery.

## Alternatives considered

- **A task of its own that points to the message:** two objects that can disagree.
- **The task on the message:** a message is frozen, and its task could never come off.
- **A state field:** a second truth beside the answers; the card is frozen.
- **A separate kind of object for questions:** a second delivery, a second stream of events, a second set of
  rights.
- **Leaving a reply to a card open until the person confirms it:** clients without cards could never answer.

## Consequences

The task hangs where the asker reads nothing. The module therefore needs a `tasks` that checks tasks as its own
account, not as the one that called the operation: 0.8.0-alpha.1 or later. Letting the asker read a part of the
delivery instead would work with older versions, but would also wake the asker, whose filter `a2a:inbox`
reports every delivery it reads anything of. `tasks` keeps a mark of its own at each open task; the hooks let it
pass.

Nobody but the module may put a part on a delivery, or a card's task could not be told from another. Whoever
reads all tasks of the tenant reads the subjects of open cards. A reply that was meant as a question back but
did not say so counts as an answer; the person can answer again, and the latest counts. Reading a box of cards
costs more than reading an inbox, because the state is computed for each.
