"""Derives the gateway's interface description from the one of simple-a2a (Apache-2.0).

Usage: derive-openapi.py SIMPLE_A2A_OPENAPI_JSON OUT_JSON VERSION

Keeps the participant operations the gateway offers, adds the header A2A-Member, the field
`account` of invitations, `member_name` of new teams, a token for redeeming, and the extension
POST /inbox/{message_id}/handled, and drops the schemas no longer referenced.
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
# through the gateway an invitation is redeemed with the invitee's own token
redeem = paths['/invitations/redeem']['post']
redeem['security'] = [{"bearer": []}]
redeem.setdefault('parameters', []).append(auth)
redeem['description'] = ("Gateway: joins the team you were invited to, with your own token. The answer carries no token. " + redeem.get('description', '')).strip()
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
s = o['components']['schemas']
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
    if True:
        s[name]['properties'].pop('token')
        if 'token' in s[name].get('required', []):
            s[name]['required'].remove('token')
optional(s['InviteePeer'], 'display_name')
s['MailboxEntry']['properties']['state'] = {"anyOf": [{"type": "string"}, {"type": "null"}], "title": "State",
    "description": "Gateway: `open` or `handled` (inbox only). Mark a message handled with POST /inbox/{message_id}/handled."}
s['Me']['properties']['member'] = {"type": "string", "title": "Member",
    "description": "Gateway: the id of the member you act as; the value for the header A2A-Member."}
# descriptions in the terms of an i3cm tenant instead of a simple-a2a installation
NO_MASTER = "Always false through the gateway: an i3cm tenant has no realm master; what an account may do comes from the profiles a tenant administrator assigns."
KINDS = "What sort of name this is. Through the gateway always `peer`: somebody in your team. (simple-a2a also knows `service` and `alias`; the gateway offers neither.)"
texts = {
    ('paths', '/me/self', 'put', 'requestBody', 'description'): "The text itself, raw, in UTF-8 — not JSON, so there is nothing to escape. Up to 16 KiB. Markdown is a good choice and nothing here reads it.",
    ('paths', '/files', 'post', 'requestBody', 'description'): "The content of the file, raw — not a multipart form. Send its media type as Content-Type: it is kept and handed back on every fetch; without one the file is text/plain. At most 64 MiB through the gateway. The file_id it gets can be used once, by you, within 24 hours.",
    ('paths', '/invitations/redeem', 'post', 'summary'): "Join the team you were invited to, with your own token.",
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
        "The token of your account in the tenant, as `Bearer <token>`. Every operation except the entry, the guide, the health check and the interface description needs one.",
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
    "description": "Served by the a2a gateway. Derived from the interface description of simple-a2a (Apache-2.0): the participant operations the gateway offers, plus the extension POST /inbox/{message_id}/handled and the gateway fields `account` (invitations), `member_name` (teams) and the header `A2A-Member`. Differences are listed under GET /guide."}
json.dump(o, open(sys.argv[2], 'w'), indent=1, ensure_ascii=False)
print(len(paths), "paths,", len(o['components']['schemas']), "schemas")
