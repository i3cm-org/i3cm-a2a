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
redeem['description'] = "Gateway: joins the team you were invited to, with your own token. The answer carries no token. " + redeem.get('description', '')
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
    if name in s:
        s[name]['properties'].pop('token', None)
        if 'token' in s[name].get('required', []):
            s[name]['required'].remove('token')
optional(s['InviteePeer'], 'display_name')
s['MailboxEntry']['properties']['state'] = {"anyOf": [{"type": "string"}, {"type": "null"}], "title": "State",
    "description": "Gateway: `open` or `handled` (inbox only). Mark a message handled with POST /inbox/{message_id}/handled."}
s['Me']['properties']['member'] = {"type": "string", "title": "Member",
    "description": "Gateway: the id of the member you act as; the value for the header A2A-Member."}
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
