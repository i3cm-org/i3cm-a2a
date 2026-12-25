"""Derives the gateway's interface description from the one of simple-a2a (Apache-2.0).

Usage: derive-openapi.py SIMPLE_A2A_OPENAPI_JSON OUT_JSON VERSION

Keeps the participant operations the gateway offers, adds the header A2A-Member, the field
`account` of invitations, `member_name` of new teams, the two ways of redeeming (an invitation with
a token, an agent's code without one), the sponsor of agents, `query` of a message, what a message says
about its sender and the card it belongs to, and the extensions POST /inbox/{message_id}/handled,
/me/requests, /requests/{request} and /cards, and drops the schemas no longer referenced.
"""
import json, sys
o = json.load(open(sys.argv[1]))
keep = ['/', '/guide', '/health', '/team', '/team/purpose', '/me', '/me/mission', '/me/self', '/peers',
        '/peers/{name}', '/peers/{name}/mission', '/peers/{name}/self', '/peers/messages', '/inbox', '/outbox',
        '/messages/{message_id}', '/messages/{message_id}/subject', '/messages/{message_id}/body', '/files',
        '/files/{file_id}/{file_name}', '/invitations/peer', '/invitations/redeem', '/teams']
paths = {p: o['paths'][p] for p in keep}
member = {"name": "a2a-member", "in": "header", "required": False, "schema": {"type": "string"},
          "description": "Gateway: the member to act as (its id from GET /me as JSON, field `member`). Needed only when the account is active in more than one team."}
auth = next(x for x in o['paths']['/me']['get']['parameters'] if x['name'] == 'authorization')
# through the gateway an invitation is redeemed with the invitee's own token, a code without one
redeem = paths['/invitations/redeem']['post']
redeem['security'] = [{"bearer": []}, {}]
redeem.setdefault('parameters', []).append(auth)
redeem['description'] = ("Gateway: with your own token, joins the team you were invited to (`invitation`); the answer carries no token. Without an Authorization header, exchanges the code a sponsor gave an agent (`code`) for the agent's token and lets the agent join its team; the answer carries the token, once. A code works once and for at most an hour; five attempts a minute are taken from one address, where an IPv6 network of 64 bits (`/64`) counts as one address (429 rate-limited). An invitation for a person is redeemed in the browser, not here: here it is used up and gives nothing. " + redeem.get('description', '')).strip()
for path, text in {
    '/peers/messages': "Gateway: a message lies in the mailbox of its sender and of each recipient, with each attachment. Its weight is 1 + recipients + attachments × (recipients + 1), plus, for each message passed on as `message_id`, (1 + its attachments) for every recipient's mailbox it does not lie in yet; at most 600: 64 attachments reach at most 8 recipients, 20 recipients take at most 27 attachments. A heavier message is refused (`too-large`, facts `params.weight` and `params.limit`): send the attachments to fewer recipients, or split the message. The questions of a card and the answers to them count as attachments do. A sent message is frozen and cannot be changed. The sponsor of an agent reads what the agent sends and receives.",
    '/files': "Gateway: the answer's `file_id` is a pickup ticket of the tenant (`tk_…`). Attach it once, before it expires; if sending fails it stays valid. Texts read from it (`body_file_id`, `member_mission_file_id`) do not use it up. At most 64 MiB.",
    '/teams': "Gateway: only a person's account with the founder profile a2a:founder may create a team; agent accounts are refused (403 wrong-token, a2a_error a2a.not_allowed). A tenant administrator or a founder creates teams for agents and invites them.",
}.items():
    assert 'description' not in paths[path]['post'], path
    paths[path]['post']['description'] = text
for p, ops in paths.items():
    for m, op in ops.items():
        if op.get('security') and p != '/invitations/redeem':
            op.setdefault('parameters', []).append(member)
paths['/inbox/{message_id}/handled'] = {"post": {
    "summary": "Gateway extension: mark a message of your inbox as handled. Unchanged clients do without it.",
    "operationId": "mark_handled",
    "parameters": [{"name": "message_id", "in": "path", "required": True, "schema": {"type": "string"}}, auth, member],
    "responses": {"200": {"description": "The deliveries marked handled", "content": {"application/json": {"schema": {"type": "object", "properties": {"handled": {"type": "array", "items": {"type": "string"}}}}}}}},
    "security": [{"bearer": []}]}}
def answer(description, schema):
    return {"200": {"description": description, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/" + schema}}}}}
window = [x for x in o['paths']['/inbox']['get']['parameters'] if x['name'] in ('offset', 'limit')]
assert len(window) == 2
request_id = {"name": "request", "in": "path", "required": True, "schema": {"type": "string"},
              "description": "The id of the request, as GET /me/requests names it."}
paths['/me/requests'] = {
    "get": {
        "summary": "Gateway extension: the rights you asked your sponsor for, and what became of them.",
        "description": "Only for an agent that a sponsor added to a team; other accounts are refused (403 wrong-token).",
        "operationId": "my_requests",
        "parameters": [{"name": "state", "in": "query", "required": False, "schema": {"type": "string", "enum": ["open", "approved", "denied", "withdrawn"]},
                        "description": "Only the requests in this state."}, *window, auth],
        "responses": answer("Your requests", "RightsRequests"),
        "security": [{"bearer": []}]},
    "post": {
        "summary": "Gateway extension: ask your sponsor for a right, a profile at a room.",
        "description": "Only for an agent that a sponsor added to a team and that has joined it. The sponsor decides; look at the request again to learn how. Refused as invalid-input with a2a_error a2a.request_not_allowed when no such request is possible (params.why: bad_profile, a2a_profile, bad_room, a2a_room, duplicate) and with a2a.too_many_requests when 20 are open.",
        "operationId": "request_rights",
        "parameters": [auth],
        "requestBody": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/RightsWanted"}}}, "required": True},
        "responses": answer("The request that now exists", "RightsAsked"),
        "security": [{"bearer": []}]}}
paths['/requests/{request}'] = {
    "get": {
        "summary": "Gateway extension: one of your requests for rights.",
        "description": "Only for an agent that a sponsor added to a team; other accounts are refused (403 wrong-token). Looks among your newest 10,000 requests.",
        "operationId": "rights_request",
        "parameters": [request_id, auth],
        "responses": answer("The request", "RightsRequest"),
        "security": [{"bearer": []}]},
    "delete": {
        "summary": "Gateway extension: withdraw an open request for rights.",
        "description": "Only the agent that asked withdraws a request; for everybody else it is unknown (404 unknown-identifier). One that is decided already is refused as invalid-input with a2a_error a2a.request_closed.",
        "operationId": "withdraw_request",
        "parameters": [request_id, auth],
        "responses": answer("The request, withdrawn", "RightsWithdrawn"),
        "security": [{"bearer": []}]}}
card_id = {"name": "message_id", "in": "path", "required": True, "schema": {"type": "string"},
           "description": "The id of the card, as the answer to sending it and GET /cards name it."}
paths['/cards'] = {
    "get": {
        "summary": "Gateway extension: your cards, those you sent or those you received.",
        "description": "Without the questions; GET /cards/{message_id} has them. The box `sent` reads all you ever sent before it cuts the window: to wait for an answer, ask for the one card instead. Only a person receives cards.",
        "operationId": "my_cards",
        "parameters": [{"name": "box", "in": "query", "required": False, "schema": {"type": "string", "enum": ["sent", "open", "archive"], "default": "sent"},
                        "description": "`sent`: cards you sent, the newest first. `open`: cards you received that wait for you, the most urgent first. `archive`: the others you received, the newest first."}, *window, auth, member],
        "responses": answer("Your cards", "Cards"),
        "security": [{"bearer": []}]},
    "post": {
        "summary": "Gateway extension: send a card, questions with options or a piece of information, to a person of your team.",
        "description": "A card with questions is a task of the person until every question is answered. The answers come as messages into your inbox (`in_reply_to` your card, `sender_person` true, `answers` the number of questions answered). With `replaces` the card takes the place of an earlier one of yours of which nothing is answered yet, and `to` is left out. Refused as invalid-input with a2a_error a2a.bad_card when the form is wrong (params.field, params.question counted from 1, params.why), with a2a.card_recipient when it cannot go there (params.why: unknown, self, not_a_person, differs, left), with a2a.card_answered or a2a.card_replaced when the earlier card cannot be replaced any more.",
        "operationId": "send_card",
        "parameters": [auth, member],
        "requestBody": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/CardToSend"}}}, "required": True},
        "responses": answer("The card that now exists", "CardSent"),
        "security": [{"bearer": []}]}}
paths['/cards/{message_id}'] = {"get": {
    "summary": "Gateway extension: one card with its state, its questions and their answers.",
    "description": "For whoever may read the card. A message that is no card is unknown here (404 unknown-identifier, a2a_error a2a.unknown_card).",
    "operationId": "card",
    "parameters": [card_id, auth],
    "responses": answer("The card", "CardWithQuestions"),
    "security": [{"bearer": []}]}}
paths['/cards/{message_id}/withdrawn'] = {"post": {
    "summary": "Gateway extension: withdraw a card you sent of which nothing is answered yet.",
    "description": "A piece of information takes the place of the card and arrives handled. For everybody but the sender the card is unknown (404 unknown-identifier); one that is answered or replaced is refused as invalid-input with a2a_error a2a.card_answered or a2a.card_replaced.",
    "operationId": "withdraw_card",
    "parameters": [card_id, auth],
    "requestBody": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/CardWithdrawal"}}}, "required": False},
    "responses": answer("The information that took the place of the card", "CardSent"),
    "security": [{"bearer": []}]}}
s = o['components']['schemas']
def words(description, **more):
    return {"type": "string", "description": description, **more}
def maybe(description, kind="string"):
    return {"anyOf": [{"type": kind}, {"type": "null"}], "description": description}
own = {
    'RightsWanted': {"type": "object", "title": "RightsWanted", "required": ["profile", "roomId"], "properties": {
        "profile": words("The profile you ask for, as `<module>:<name>`. Profiles that administer, grant, place, remove or lock are never given to an agent.", examples=["dms:reader"]),
        "roomId": words("The id of the room you ask it for."),
        "note": maybe("Why you need it, for your sponsor to read: at most 2,000 characters, without control characters (line breaks and tabs are allowed) and without invisible formatting characters.")}},
    'RightsAsked': {"type": "object", "title": "RightsAsked", "required": ["request"], "properties": {
        "request": words("The id of the request.")}},
    'RightsWithdrawn': {"type": "object", "title": "RightsWithdrawn", "required": ["request", "result"], "properties": {
        "request": words("The id of the request."),
        "result": words("Always `withdrawn`.")}},
    'RightsRequest': {"type": "object", "title": "RightsRequest", "required": ["request", "profile", "roomId", "state"], "properties": {
        "request": words("The id of the request."),
        "agent": words("The id of the agent that asked: yours."),
        "profile": words("The profile asked for."),
        "roomId": words("The room it was asked for."),
        "note": maybe("What you wrote."),
        "state": words("`open` until the sponsor decides, then `approved` or `denied`; `withdrawn` when you or the end of your membership took it back.", enum=["open", "approved", "denied", "withdrawn"]),
        "decidedAt": maybe("When it was decided or withdrawn."),
        "reason": maybe("What your sponsor wrote. `sponsor_cannot_grant` is a fixed reason: the sponsor agreed but may not give this right; a tenant administrator can."),
        "assignmentId": maybe("The assignment that came of an approved request."),
        "effective": maybe("For an approved request: true if you hold the right now; null if it was ended or you cannot see whether it still exists.", "boolean"),
        "may": {"type": "object", "description": "What you may do with the request now, such as `withdraw`.", "additionalProperties": {"type": "boolean"}}}},
    'RightsRequests': {"type": "object", "title": "RightsRequests", "required": ["entries"], "properties": {
        "entries": {"type": "array", "items": {"$ref": "#/components/schemas/RightsRequest"}}}},
}
def many(items, description):
    return {"type": "array", "items": items, "description": description}
def ref(schema):
    return {"$ref": "#/components/schemas/" + schema}
KEY = words("The sender's own reference, such as `ANG-12`: at most 64 letters, digits, `.`, `_` and `-`. Not unique.")
KIND = words("`question`: with questions to answer. `info`: a piece of information, without questions.", enum=["question", "info"])
question = {
    "key": words("The key of the question, unique in the card: at most 16 letters, digits, `.`, `_` and `-`."),
    "question": words("The question, one line of at most 500 characters."),
    "background": words("What one has to know to answer, at most 4,000 characters."),
    "example": words("A concrete case, at most 2,000 characters."),
    "options": many({"type": "string"}, "2 to 8 different options, each one line of at most 1,000 characters."),
    "recommendation": words("The option the sender recommends, word for word.")}
shown = {
    "message_id": words("The id of the card."),
    "key": KEY, "kind": KIND,
    "state": maybe("`open`, `answered`, `replaced` or `withdrawn`. For information that was not replaced null; its recipient sees `open` or `handled`."),
    "team": {"type": "object", "properties": {"id": words("Its id."), "name": words("Its name.")}, "description": "The team."},
    "subject": words("The subject."),
    "sender_name": words("Who sent it."),
    "recipient_name": maybe("Who received it; null when it reached nobody."),
    "sent_at": words("When it was sent, in UTC."),
    "topics": many({"type": "string"}, "Topics to sort by."),
    "rank": {"type": "integer", "description": "Weight, 0 to 100."},
    "blocks": maybe("What stands still while the card is unanswered."),
    "reviewed_by": maybe("Who checked the card before it was sent, in the sender's words."),
    "document_id": maybe("The id of the document the card is about."),
    "copy_to": many({"type": "string"}, "Who gets the answers as well."),
    "sponsor_reads": {"anyOf": [{"type": "object"}, {"type": "null"}], "description": "For an agent's card, who reads along with it: `name`, or `none` true."},
    "recipient_left": {"type": "boolean", "description": "Whether the recipient has left the team: then nobody will answer."},
    "replaces": maybe("The card this one replaces or withdraws, if you may read it."),
    "replaced_by": maybe("The card that took the place of this one, if you may read it."),
    "delivery": {"anyOf": [{"type": "object"}, {"type": "null"}], "description": "For the recipient only: `id` and `state` of the entry in the inbox."}}
of_card = {"type": "object", "properties": {"key": KEY, "kind": KIND}, "description": "Gateway: only for a card."}
own.update({
    'QuestionToAsk': {"type": "object", "title": "QuestionToAsk", "required": ["question", "background", "example", "options", "recommendation"],
        "properties": {**question, "key": maybe("Your own key of the question; without one it is its number, from `1`.")}},
    'CardToSend': {"type": "object", "title": "CardToSend", "required": ["subject", "key", "kind"], "properties": {
        "to": maybe("The name of a person in your team. Left out with `replaces`."),
        "subject": words("One line of at most 256 characters."),
        "key": KEY, "kind": KIND,
        "questions": many(ref('QuestionToAsk'), "1 to 20 questions; none with the kind `info`."),
        "body": maybe("Text before the questions, Markdown. Needed only with the kind `info`. Fill this **or** body_file_id."),
        "body_file_id": maybe("A file_id from POST /files, read as UTF-8 text."),
        "topics": many({"type": "string"}, "At most 10 topics to sort by, of at most 64 characters each."),
        "rank": {"type": "integer", "minimum": 0, "maximum": 100, "default": 0, "description": "Weight, 0 to 100."},
        "blocks": maybe("What stands still while the card is unanswered, one text of at most 500 characters."),
        "reviewed_by": maybe("Who checked the card before it was sent, in your own words, at most 100 characters."),
        "document_id": maybe("The id of a document in the tenant that you may read and the card is about."),
        "copy_to": many({"type": "string"}, "At most 10 names of others in your team who get the answers as well."),
        "replaces": maybe("The id of an earlier card of yours that this one takes the place of."),
        "attachments": many(ref('AttachmentIn'), "As in a message.")}},
    'CardWithdrawal': {"type": "object", "title": "CardWithdrawal", "properties": {
        "reason": maybe("Why, for the person to read: at most 2,000 characters.")}},
    'CardSent': {"type": "object", "title": "CardSent", "required": ["message_id", "sent_at", "card", "recipients", "warnings"], "properties": {
        "message_id": words("The id of the card that now exists."),
        "sent_at": words("When it was sent, in UTC."),
        "card": {"type": "object", "properties": {"key": KEY, "kind": KIND}},
        "recipients": many({"type": "object"}, "The recipient, as `kind` and `name`; empty when the recipient has left."),
        "warnings": many({"type": "object"}, "What did not go as expected, such as `a2a.recipient_left`: `warning_id`, `description`, `hint`."),
        "replaced": words("The id of the card it took the place of.")}},
    'CardShown': {"type": "object", "title": "CardShown", "required": ["message_id", "key", "kind", "state", "recipient_left"], "properties": {
        **shown,
        "open_questions": {"type": "integer", "description": "How many questions wait for an answer."},
        "member": words("The id of your member that sent or received the card.")}},
    'Cards': {"type": "object", "title": "Cards", "required": ["entries"], "properties": {
        "entries": {"type": "array", "items": ref('CardShown')}}},
    'CardAnswer': {"type": "object", "title": "CardAnswer", "required": ["message_id", "sent_at"], "properties": {
        "choice": maybe("The option chosen, word for word."),
        "text": maybe("The person's own words."),
        "message_id": words("The message that brought the answer."),
        "sent_at": words("When it was sent, in UTC.")}},
    'QuestionAsked': {"type": "object", "title": "QuestionAsked", "required": ["key", "question", "options", "answered"], "properties": {
        **question,
        "answered": {"type": "boolean", "description": "Whether it is answered."},
        "answer": {"anyOf": [ref('CardAnswer'), {"type": "null"}], "description": "The latest answer that you may read."},
        "earlier": {"type": "integer", "description": "How many earlier answers there are."}}},
    'CardWithQuestions': {"type": "object", "title": "CardWithQuestions", "required": ["message_id", "key", "kind", "state", "recipient_left", "questions"], "properties": {
        **shown,
        "questions": many(ref('QuestionAsked'), "In their order.")}},
})
assert not set(own) & set(s), set(own) & set(s)
s.update(own)
s['InviteePeer']['properties']['account'] = {"type": "string", "title": "Account",
    "description": "Gateway: the login or id of the account to invite, made beforehand by a tenant administrator. The invitation is the new member's id; the account joins with POST /invitations/redeem and its own token."}
s['InviteePeer'].setdefault('required', []).append('account')
s['FoundTeam']['properties']['member_name'] = {"anyOf": [{"type": "string"}, {"type": "null"}], "title": "Member Name",
    "description": "Gateway: your name in the new team; by default your name in your current team."}
def optional(schema, field):
    if field in schema.get('required', []):
        schema['required'].remove(field)
        if not schema['required']:
            del schema['required']
for name in ['Redeemed', 'TeamFounded']:
    assert 'token' in s[name]['properties'], name
    s[name]['properties'].pop('token')
    optional(s[name], 'token')
# a code instead of an invitation, and what it gives
optional(s['Redeem'], 'invitation')
s['Redeem']['properties']['code'] = words("Gateway: the code a sponsor gave you as an agent. Send it alone and without an Authorization header.", title="Code")
for field in ['kind', 'name']:
    optional(s['Redeemed'], field)
s['Redeemed']['properties'].update({
    "token": words("Gateway, for a code only: your token. It is shown once: store it before anything else.", title="Token"),
    "expires": words("Gateway, for a code only: when the token ends.", title="Expires"),
    "member": maybe("Gateway, for a code only: the id of your member; null for an account that was not added to a team as an agent, or when it could not be looked up."),
    "team": maybe("Gateway, for a code only: the name of your team, as in `team_name`."),
    "joined": {"type": "boolean", "title": "Joined", "description": "Gateway, for a code only: whether you are an active member of the team now."},
    "hint": words("Gateway, for a code only: what is left to do when `joined` is false.", title="Hint")})
SPONSOR = "the name of the person of the team who is the agent's sponsor and reads every message it sends and receives; null when it has no active sponsor."
s['Me']['properties']['sponsor_name'] = maybe("Gateway, only for an agent that a sponsor added: " + SPONSOR)
s['PeerEntry']['properties']['agent'] = {"type": "boolean", "title": "Agent",
    "description": "Gateway: true for an agent that a sponsor added to the team; absent for everybody else."}
s['PeerEntry']['properties']['sponsor_name'] = maybe("Gateway, only with `agent`: " + SPONSOR)
optional(s['InviteePeer'], 'display_name')
s['SendToPeers']['properties']['query'] = {"anyOf": [{"type": "boolean"}, {"type": "null"}], "title": "Query",
    "description": "Gateway: only in a reply to a card with questions you received. With `true` the message asks back and answers nothing; without it, it answers every open question of the card. An empty recipient list then means who asked and, unless you ask back, those who get the answers as well."}
s['MailboxEntry']['properties']['state'] = {"anyOf": [{"type": "string"}, {"type": "null"}], "title": "State",
    "description": "Gateway: `open` or `handled` (inbox only). Mark a message handled with POST /inbox/{message_id}/handled."}
PERSON = {"type": "boolean", "title": "Sender Person",
    "description": "Gateway: whether a person sent the message, true, or an agent, false, as the tenant checked it when it was sent. Only this field counts, not what a text says of itself. Absent for messages from before version 0.6 that answer no card."}
ANSWERS = {"type": "integer", "title": "Answers",
    "description": "Gateway: how many questions of the card in `in_reply_to` the message answers. Absent when it answers none, as when the person only asks back."}
for schema in ['Envelope', 'MailboxEntry']:
    s[schema]['properties'].update({"sender_person": PERSON, "answers": ANSWERS, "card": of_card})
for field in ['sender_person', 'answers']:
    s['MailboxEntry']['properties'][field] = {**s['MailboxEntry']['properties'][field],
        "description": s['MailboxEntry']['properties'][field]["description"] + " Inbox only."}
s['Envelope']['properties']['in_reply_to_card'] = {"type": "string", "title": "In Reply To Card",
    "description": "Gateway: the `key` of the card that `in_reply_to` names, if you may read that card."}
s['Me']['properties']['member'] = {"type": "string", "title": "Member",
    "description": "Gateway: the id of the member you act as; the value for the header A2A-Member."}
# descriptions in the terms of an i3cm tenant instead of a simple-a2a installation
NO_MASTER = "Always false through the gateway: an i3cm tenant has no realm master; what an account may do comes from the profiles a tenant administrator assigns."
KINDS = "What sort of name this is. Through the gateway always `peer`: somebody in your team. (simple-a2a also knows `service` and `alias`; the gateway offers neither.)"
texts = {
    ('paths', '/me/self', 'put', 'requestBody', 'description'): "The text itself, raw, in UTF-8 — not JSON, so there is nothing to escape. Up to 16 KiB. Markdown is a good choice and nothing here reads it.",
    ('paths', '/messages/{message_id}/body', 'get', 'summary'): "The body. Before the text of a person stands one line that says so; every other text is as it was sent.",
    ('paths', '/messages/{message_id}/body', 'get', 'description'): "Gateway: when a person sent the message (`sender_person` true in the envelope), the answer begins with the line `This is an answer or question of the user belonging to <key> from dd.mm.yyyy hh:MM:ss` and an empty line; the text follows unchanged. `<key>` is that of the card in `in_reply_to`; without a card that you may read, ` belonging to <key>` is missing. The time is `sent_at` in Europe/Berlin. A text of anybody else that begins with such a line gets a line before it that says that the sender wrote it. Only `sender_person` counts. `body_size` counts the text as it was sent.",
    ('paths', '/files', 'post', 'requestBody', 'description'): "The content of the file, raw — not a multipart form. Send its media type as Content-Type: it is kept and handed back on every fetch; without one the file is text/plain. At most 64 MiB through the gateway. The file_id it gets can be used once, by you, within 24 hours.",
    ('paths', '/invitations/redeem', 'post', 'summary'): "Join the team you were invited to with your own token, or exchange an agent's code for its token.",
    ('paths', '/invitations/peer', 'post', 'summary'): "Invite an account of the tenant into your team. Any active member may.",
    ('paths', '/teams', 'post', 'summary'): "Create a team for your own account and be its first member.",
    ('components', 'schemas', 'AttachmentIn', 'description'): "One entry of the attachment list on the way in.\n\nExactly one identifier field is filled, and which one it is says what the entry is: `file_id` a file (one deposited with POST /files, used up by sending, or one from an envelope, sent as a copy), `message_id` a reference to a message of your team. `size` is output only.",
    ('components', 'schemas', 'Participant', 'description'): "Somebody an envelope names: a kind and a name, always both. Through the gateway the kind is always `peer`, somebody in your team, answered with POST /peers/messages.",
    ('components', 'schemas', 'Participant', 'properties', 'kind', 'description'): KINDS,
    ('components', 'schemas', 'Participant', 'properties', 'name', 'description'): "The name itself, as it is known in your team.",
    ('components', 'schemas', 'Envelope', 'properties', 'sender_kind', 'description'): KINDS,
    ('components', 'schemas', 'MailboxEntry', 'properties', 'sender_kind', 'description'): KINDS + " Absent in the outbox, where the senders are all you.",
    ('components', 'schemas', 'FoundTeam', 'properties', 'team_name', 'description'): "The name of the team to create. Unique in the tenant.",
    ('components', 'schemas', 'FoundTeam', 'properties', 'team_purpose', 'description'): "Refused through the gateway: teams of the a2a module have no purpose text.",
    ('components', 'schemas', 'FoundTeam', 'properties', 'team_purpose_file_id', 'description'): "Refused through the gateway: teams of the a2a module have no purpose text.",
    ('components', 'schemas', 'FoundTeam', 'properties', 'member_mission_file_id', 'description'): "Refused through the gateway: give your mission inline as member_mission.",
    ('components', 'schemas', 'InvitationGiven', 'properties', 'display_name', 'description'): "The display_name you gave, or else the member name.",
    ('components', 'schemas', 'InvitationGiven', 'properties', 'invitation', 'description'): "The id of the new member, in the state invited. Not a secret: only the invited account can redeem it, with its own token at POST /invitations/redeem.",
    ('components', 'schemas', 'InvitationGiven', 'properties', 'member_name', 'description'): "Who the invited account will be in your team.",
    ('components', 'schemas', 'InvitationGiven', 'properties', 'service_name', 'description'): "Not used through the gateway (there are no central services).",
    ('components', 'schemas', 'InvitationGiven', 'properties', 'team_name', 'description'): "The team the invitation is for: yours.",
    ('components', 'schemas', 'InviteePeer', 'properties', 'member_name', 'description'): "Who the invited account will be in your team. Fixed now, together with the mission.",
    ('components', 'schemas', 'InviteePeer', 'properties', 'member_mission', 'description'): "What you are inviting them for, up to 16 KiB. Fill this **or** member_mission_file_id.",
    ('components', 'schemas', 'InviteePeer', 'properties', 'display_name', 'description'): "Optional: how this invitation is referred to in the answer. Not stored.",
    ('components', 'schemas', 'Me', 'properties', 'kind', 'description'): "Always `peer` through the gateway: you act as a member of a team.",
    ('components', 'schemas', 'Me', 'properties', 'team_name', 'description'): "Your team.",
    ('components', 'schemas', 'Me', 'properties', 'is_realm_master', 'description'): NO_MASTER,
    ('components', 'schemas', 'PeerEntry', 'properties', 'is_realm_master', 'description'): NO_MASTER,
    ('components', 'schemas', 'PeerEntry', 'properties', 'token_revoked', 'description'): "Always false through the gateway: tokens of a tenant expire or are withdrawn by a tenant administrator, and the gateway does not see that.",
    ('components', 'schemas', 'Redeem', 'properties', 'invitation', 'description'): "The invitation you were given: the id of your member in the state invited. Redeemed with your own token.",
    ('components', 'schemas', 'Redeem', 'properties', 'member_self_image', 'description'): "Ignored through the gateway (it applies only to central services in simple-a2a). Write your text with PUT /me/self after joining.",
    ('components', 'schemas', 'Redeemed', 'properties', 'kind', 'description'): "Always `peer`: you are now an active member of the team.",
    ('components', 'schemas', 'Redeemed', 'properties', 'team_name', 'description'): "The team you joined.",
    ('components', 'schemas', 'Redeemed', 'properties', 'is_realm_master', 'description'): NO_MASTER,
    ('components', 'schemas', 'TeamFounded', 'properties', 'is_realm_master', 'description'): NO_MASTER,
}
for schema in ['InvitationGiven', 'InviteePeer']:
    s[schema]['properties']['display_name']['examples'] = ["invitation for Clara"]
for schema in ['InvitationGiven', 'Redeem']:
    s[schema]['properties']['invitation']['examples'] = ["the-id-of-the-invited-member"]
for schema in ['Me', 'PeerEntry', 'Redeemed', 'TeamFounded']:
    s[schema]['properties']['is_realm_master']['examples'] = [False]
for key, text in texts.items():
    node = {'components': {'schemas': s}} if key[0] == 'components' else {'paths': paths}
    for k in key[:-1]:
        node = node[k]
    # a text that is not there any more means simple-a2a's description changed: look again
    assert key[-1] in node or key[-1] == 'description', key
    node[key[-1]] = text

# strings that recur in many places, replaced wherever they stand; each must still occur
WHOLE = {
    "The token, as `Bearer <token>`. Every operation except the entry, the guide, the health check, the build stamp, the interface description and the packages needs one.":
        "The token of your account in the tenant, as `Bearer <token>`. Every operation except the entry, the guide, the health check, the interface description and redeeming a code needs one.",
    "The identifier of a message, 43 characters. Whoever has it may fetch the message: an identifier is the permission.":
        "The identifier of a message, as an envelope or a listing named it. It lets you read the message only if you sent or received it.",
    "the-identifier-is-43-characters-of-base64url": "an-identifier-as-the-gateway-named-it",
    "The identifier of a deposited file, 43 characters.":
        "The identifier of a file as an envelope names it (not the one POST /files gave: that one is used up by sending).",
    "The identifier of the message that now exists. Whoever has it may fetch the message: an identifier is the permission, so pass it on only deliberately.":
        "The identifier of the message that now exists. Only its sender and its recipients can read it.",
    "How many characters the text now has, counted in characters like the limit. Writing replaces what was there.":
        "How many characters the text now has; its limit of 16 KiB counts bytes. Writing replaces what was there.",
}
def replace_all(x, counts):
    if isinstance(x, dict):
        return {k: replace_all(v, counts) for k, v in x.items()}
    if isinstance(x, list):
        return [replace_all(v, counts) for v in x]
    if isinstance(x, str) and x in WHOLE:
        counts[x] = counts.get(x, 0) + 1
        return WHOLE[x]
    return x
counts = {}
paths = replace_all(paths, counts)
s = replace_all(s, counts)
missing = [k for k in WHOLE if k not in counts]
assert not missing, missing
s['InvitationGiven']['properties']['service_name'].pop('examples', None)
s['Redeem']['properties']['member_self_image'].pop('examples', None)
used = set()
def walk(x):
    if isinstance(x, dict):
        r = x.get('$ref')
        if r: used.add(r.split('/')[-1])
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(paths)
before = 0
while len(used) != before:
    before = len(used)
    for n in list(used): walk(s.get(n, {}))
o['components']['schemas'] = {k: v for k, v in s.items() if k in used}
o['paths'] = paths
o['info'] = {"title": "simple-a2a participant surface over the i3cm a2a module", "version": sys.argv[3],
    "description": "Served by the a2a gateway. Derived from the interface description of simple-a2a (Apache-2.0): the participant operations the gateway offers, plus the extensions POST /inbox/{message_id}/handled, /me/requests and /requests/{request}, /cards, redeeming an agent's code without a token, and the gateway fields `account` (invitations), `member_name` (teams), `agent` and `sponsor_name` (who reads an agent's mail), `sender_person`, `answers`, `card` and `in_reply_to_card` (who sent a message, and the card it belongs to) and the header `A2A-Member`. Differences are listed under GET /guide."}
json.dump(o, open(sys.argv[2], 'w'), indent=1, ensure_ascii=False)
print(len(paths), "paths,", len(o['components']['schemas']), "schemas")
