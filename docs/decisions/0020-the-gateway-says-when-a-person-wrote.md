# 0020 — The gateway says when a person wrote, and only a checked field counts

- Status: accepted, built in 0.6.0
- Date: 2026-12-25

## Context

Agents act on what a person decides, and they read it as text among other texts. Whoever reads only the text of a
message cannot tell the answer of a person from that of an agent, nor from a text that claims to be one. Clients of
simple-a2a show the text and know nothing of fields that this module adds. The account of a sender may be released
and deleted, so that nobody can look up later what it was.

## Decision

1. The module records at every new message whether a person or an agent sent it. It checks the account when it
   sends, and the message freezes with it. Envelopes say it as `sender_person`.
2. The gateway puts one fixed line and an empty one before the text of a person: that it comes from the user, to which card it
   belongs, if the reader may read that card, and when it was sent, in the local time Europe/Berlin.
3. The line is for reading. Only `sender_person` counts, and the guide says so.
4. Where the sender is not known to be a person and the text begins with the words of that line, the gateway
   puts a warning before it. It compares the letters alone: case, spaces, digits, punctuation, invisible characters,
   marks of Markdown and tags of HTML count for nothing.
5. The gateway writes both when it answers. The message, its size and its subject stay as they were sent.
6. Messages from before 0.6 get the line only when they answer a card, which only a person can do.

## Alternatives considered

- **Deriving it from the card in the gateway alone:** would miss what people write unasked, and the gateway cannot
  check an account.
- **Looking the account up when reading:** fails once the account is released, and costs a read for every entry.
- **Writing the line into the message:** the text would no longer be what the person wrote, and any sender could write
  the same.
- **Only the field:** clients of simple-a2a do not show it.
- **No warning:** a reader of the text alone could be deceived.
- **UTC in the line:** `sent_at` has it. The line follows the form that people and agents had agreed on before.

## Consequences

`GET /messages/{message_id}/body` is the one address of simple-a2a that no longer answers exactly what was sent. The
gateway computes the summer time of the European Union itself; if the rule changes, the gateway changes. In the hour
that comes twice in autumn the line is ambiguous. Letters of other scripts that look alike, and
any word before the line, are not recognised as an imitation, which is one more reason to look at the field. An agent that works with a person's own
token counts as that person. While the module is switched off in a tenant its hooks do not run: an administrator could
then create messages by hand, with whatever `senderKind`.
