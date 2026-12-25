"""End-to-end scenario of the a2a module against a running kernel.

Usage: scenario.py BASE_URL TENANT_JSON  (TENANT_JSON: output of `i3cm-server init-tenant`)
Standard library only. Exits 1 at the first failed check. The cases are listed in test/CASES.md.
"""
import json
import sys
import time
import urllib.error
import urllib.request

BASE = sys.argv[1]
TENANT = json.load(open(sys.argv[2]))
ADMIN = TENANT["token"]
checks = 0


def call(method, path, token, body=None, raw=None, headers=None):
    data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
    h = {"Authorization": "Bearer " + token} if token else {}
    if raw is None and body is not None:
        h["Content-Type"] = "application/json"
    h.update(headers or {})
    req = urllib.request.Request(BASE + path, data=data, method=method, headers=h)
    for _ in range(24):
        status, answer = _send(req)
        # a fresh tenant is brought to the installed module versions first
        if isinstance(answer, dict) and answer.get("error_id") == "tenant.syncing":
            time.sleep(float(answer.get("params", {}).get("retryAfter", 5)))
            continue
        return status, answer
    return status, answer


def _send(req):
    try:
        with urllib.request.urlopen(req, timeout=70) as r:
            text = r.read()
            ctype = r.headers.get("Content-Type", "")
            return r.status, (json.loads(text) if "json" in ctype and text else text)
    except urllib.error.HTTPError as e:
        text = e.read()
        try:
            return e.code, json.loads(text)
        except ValueError:
            return e.code, text


def ok(cond, what, detail=None):
    global checks
    checks += 1
    if not cond:
        print(f"FAIL {what}: {json.dumps(detail, default=str)[:800] if detail is not None else ''}")
        sys.exit(1)
    print(f"ok   {what}")


def op(token, name, params):
    return call("POST", f"/v1/modules/a2a/ops/{name}", token, params)


# --- tenant set-up as an administrator would do it
s, rooms = call("GET", "/v1/rooms", ADMIN)
ok(s == 200, "rooms listed", rooms)
root = rooms.get("root") if isinstance(rooms, dict) else None
if isinstance(root, dict):
    root = root.get("id")
ok(root is not None, "root room found", rooms)

s, r = call("POST", "/v1/modules/a2a/activate", ADMIN, {})
ok(s == 200, "module activated", r)
s, rooms = call("GET", "/v1/rooms", ADMIN)
a2a_room = rooms.get("a2a") if isinstance(rooms, dict) else None
if isinstance(a2a_room, dict):
    a2a_room = a2a_room.get("id")
ok(a2a_room is not None, "module room a2a found", rooms)


def founder(acc, login):
    # starting a team needs the founder profile at the module room; reading comes from the rooms
    s, r = call("POST", "/v1/assignments", ADMIN, {"profile": "a2a:founder", "carrier": acc, "room": a2a_room})
    ok(s in (200, 201), f"profile a2a:founder for {login}", r)


def upload(token, data, media, name):
    # the kernel's upload path: an upload token, then the bytes; the answer carries a pickup ticket
    s, t = call("POST", "/v1/upload-tokens", token, {})
    ok(s in (200, 201) and t.get("token"), "upload token", t)
    url = t["url"]
    path = url[url.index("/upload/"):] if "/upload/" in url else url
    s, r = call("POST", f"{path}?single=1&mediaType={media}", None, raw=data,
                headers={"Authorization": "Upload " + t["token"], "X-Filename": name, "Content-Type": media})
    ok(s in (200, 201) and str(r.get("ticket", "")).startswith("tk_"), f"{name} uploaded", r)
    return r["ticket"]


def agent(login):
    s, r = call("POST", "/v1/orders", ADMIN, {"ops": [
        {"op": "create", "ref": "a", "room": root, "types": {"base:AgentAccount": {"login": login}}}]})
    ok(s == 200, f"account {login} created", r)
    acc = r["created"]["a"]
    s, r = call("POST", "/v1/tokens", ADMIN, {"account": acc, "label": login, "ttl": 1})
    ok(s in (200, 201), f"token for {login}", r)
    tok = r.get("token", {}).get("token") if isinstance(r.get("token"), dict) else r.get("token")
    return acc, tok


def person(login, last):
    s, r = call("POST", "/v1/orders", ADMIN, {"ops": [
        {"op": "create", "ref": "p", "room": root, "types": {"base:Person": {"lastName": last}, "base:PersonAccount": {"login": login}}}]})
    ok(s == 200, f"person account {login} created", r)
    acc = r["created"]["p"]
    s, r = call("POST", "/v1/tokens", ADMIN, {"account": acc, "label": login, "ttl": 1})
    tok = r.get("token", {}).get("token") if isinstance(r.get("token"), dict) else r.get("token")
    ok(tok is not None, f"token for {login}", r)
    return acc, tok


def a2a_pages(token):
    s, r = call("GET", "/v1/ui/pages", token)
    ok(s == 200 and isinstance(r, list), "pages listed", r)
    return sorted(f"{p['level']}:{p['name']}" for p in r if p.get("module") == "a2a")


alice_acc, ALICE = agent("alice")
bob_acc, BOB = agent("bob")
carol_acc, CAROL = agent("carol")
dave_acc, DAVE = agent("dave")

# --- teams and members
s, r = op(ADMIN, "createTeam", {"name": "Crew", "memberName": "alice", "mission": "leads", "account": "alice"})
ok(s == 200 and r["state"] == "invited", "administrator creates team Crew for alice, who is invited", r)
team, alice = r["team"], r["member"]
s, r = op(ALICE, "join", {"member": alice})
ok(s == 200 and r["state"] == "active", "alice joins her team", r)

s, r = op(ALICE, "invite", {"member": alice, "name": "bob", "mission": "reviews", "account": "bob"})
ok(s == 200 and r["state"] == "invited", "alice invites bob", r)
bob = r["member"]
s, r = op(ALICE, "invite", {"member": alice, "name": "carol", "mission": "tests", "account": carol_acc})
ok(s == 200, "alice invites carol by account id", r)
carol = r["member"]
s, r = op(BOB, "send", {"member": bob, "to": ["alice"], "subject": "early"})
ok(s == 409 and r.get("error_id") == "a2a.not_joined", "an invited member sends nothing before joining", r)
s, r = op(BOB, "peers", {"member": bob})
ok(s == 409 and r.get("error_id") == "a2a.not_joined", "an invited member lists no peers before joining", r)
s, r = op(BOB, "join", {"member": bob})
ok(s == 200 and r["state"] == "active", "bob joins", r)
s, r = op(CAROL, "join", {"member": carol})
ok(s == 200, "carol joins", r)
s, r = op(CAROL, "join", {"member": bob})
ok(s == 404 and r.get("error_id") == "a2a.not_your_member", "nobody joins for somebody else", r)

s, r = op(ALICE, "invite", {"member": alice, "name": "BOB", "mission": "x", "account": "alice"})
ok(s == 409 and r.get("error_id") == "a2a.already_in_team", "an account is in a team once", r)
s, r = op(ALICE, "invite", {"member": alice, "name": "x", "mission": "x", "account": "al'ice"})
ok(s == 404 and r.get("error_id") == "a2a.unknown_account", "a quote in a login finds nothing", r)
s, r = op(ALICE, "invite", {"member": alice, "name": "x", "mission": "x", "account": "system"})
ok(s == 404 and r.get("error_id") == "a2a.unknown_account", "the module's own account cannot be invited", r)
s, r = op(BOB, "createTeam", {"name": "Bobs", "memberName": "carol", "account": "carol"})
ok(s == 404 and r.get("error_id") == "a2a.not_allowed", "nobody creates a team for a foreign account", r)
s, r = op(ADMIN, "createTeam", {"name": "crew", "memberName": "dave", "account": "dave"})
ok(s == 409 and r.get("error_id") == "a2a.name_taken", "team names are unique without regard to case", r)

# --- a second team: dave's
s, r = op(ADMIN, "createTeam", {"name": "Other", "memberName": "dave", "mission": "elsewhere", "account": "dave"})
ok(s == 200, "administrator creates team Other for dave", r)
dave = r["member"]
s, r = op(DAVE, "join", {"member": dave})
ok(s == 200, "dave joins", r)
s, r = op(DAVE, "invite", {"member": dave, "name": "bob", "mission": "poach", "account": "bob"})
ok(s == 200, "dave invites bob, who is active in Crew", r)
bob_other = r["member"]
s, r = op(BOB, "join", {"member": bob_other})
ok(s == 409 and r.get("error_id") == "a2a.agent_already_member", "an agent account is active in one team only", r)
s, r = op(BOB, "leave", {"member": bob_other})
ok(s == 200 and r["state"] == "left", "bob declines the invitation", r)
s, r = op(DAVE, "peers", {"member": dave})
ok(s == 200 and r["entries"] == [], "a declined invitation is no peer", r)
s, r = op(BOB, "join", {"member": bob_other})
ok(s == 409 and r.get("error_id") == "a2a.left", "a declined invitation cannot be joined later", r)
s, r = op(BOB, "leave", {"member": bob_other})
ok(s == 200 and r["state"] == "left", "leaving twice changes nothing", r)

# --- a person: own team without `account`, and member of a second team
s, r = call("POST", "/v1/orders", ADMIN, {"ops": [
    {"op": "create", "ref": "p", "room": root, "types": {"base:Person": {"lastName": "Pat"}, "base:PersonAccount": {"login": "pat"}}}]})
ok(s == 200, "person account pat created", r)
pat_acc = r["created"]["p"]
s, r = call("POST", "/v1/tokens", ADMIN, {"account": pat_acc, "label": "pat", "ttl": 1})
PAT = r.get("token", {}).get("token") if isinstance(r.get("token"), dict) else r.get("token")
ok(PAT is not None, "token for pat", r)
founder(pat_acc, "pat")
s, r = op(PAT, "createTeam", {"name": "Pats", "memberName": "pat"})
ok(s == 200 and r["state"] == "active", "pat creates a team of her own", r)
# one operation, several orders: the rooms and the group first, then the mailbox assignment and the
# membership of her account each in an order of its own, which name the rooms and the group by the
# local names of the first order
pats = r["member"]
s, r = op(PAT, "peers", {"member": pats})
ok(s == 200 and r["entries"] == [], "pat reads her team through the group membership (local names across orders)", r)
s, r = call("GET", f"/v1/assignments?carrier={pat_acc}", ADMIN)
items = r if isinstance(r, list) else r.get("items", r.get("assignments", [])) if isinstance(r, dict) else []
ok(s == 200 and any(a.get("profile") == "a2a:mailbox" and a.get("origin") == "module:a2a" for a in items),
   "her mailbox assignment names its profile and comes from the module", r)
s, r = op(PAT, "createTeam", {"name": "Pats Two", "memberName": "pat", "account": "pat"})
ok(s == 200 and r["state"] == "active", "her own login names her own account", r)
s, r = op(BOB, "invite", {"member": alice, "name": "eve", "mission": "x", "account": "carol"})
ok(s == 404 and r.get("error_id") == "a2a.not_your_member", "bob cannot act as alice's member", r)
s, r = op(ALICE, "invite", {"member": alice, "name": "bad  name", "mission": "x", "account": "carol"})
ok(s == 400 and r.get("error_id") == "a2a.bad_name", "bad names are refused", r)

s, r = op(BOB, "me", {})
active = [m for m in r.get("members", []) if m["state"] == "active"]
ok(s == 200 and [m["name"] for m in active] == ["bob"] and active[0]["team_name"] == "Crew", "bob sees his members", r)
s, r = op(BOB, "peers", {"member": bob})
ok(s == 200 and sorted(e["name"] for e in r["entries"]) == ["alice", "carol"], "bob sees his peers", r)

# --- waking up: bob takes the head of his event stream
s, r = call("GET", "/v1/filters/a2a:inbox/events", BOB)
ok(s == 200 and "next" in r, "bob may subscribe to a2a:inbox", r)
head = r["next"]

# --- sending
t0 = time.time()
s, r = op(ALICE, "send", {"member": alice, "to": ["Bob"], "subject": "Hello", "body": "Hi **bob**"})
ok(s == 200 and [x["name"] for x in r["recipients"]] == ["bob"], "alice sends to bob (name without case)", r)
first = r["message_id"]
print(f"     send to 1 recipient: {time.time() - t0:.2f} s")

s, r = call("GET", f"/v1/filters/a2a:inbox/events?after={head}&wait=10", BOB)
ok(s == 200 and any(e["kind"] == "enter" for e in r["events"]), "bob is woken by an event", r)
delivery = [e for e in r["events"] if e["kind"] == "enter"][0]["id"]
head = r["next"]

s, r = call("GET", f"/v1/filters/a2a:inbox/events", CAROL)
s, r = op(CAROL, "inbox", {"member": carol})
ok(s == 200 and r["entries"] == [], "carol's inbox stays empty", r)
s, r = call("GET", f"/v1/objects/{first}", CAROL)
ok(s == 404, "carol cannot read a message not meant for her", r)
s, r = call("GET", f"/v1/objects/{delivery}", CAROL)
ok(s == 404, "carol cannot read bob's delivery", r)

s, r = op(BOB, "inbox", {"member": bob})
ok(s == 200 and len(r["entries"]) == 1, "bob's inbox has one entry", r)
e = r["entries"][0]
ok(e["sender_name"] == "alice" and e["subject"] == "Hello" and e["state"] == "open" and e["delivery"] == delivery, "envelope as in simple-a2a", e)
ok(e["body_size"] == len("Hi **bob**".encode()) and e["sent_at"].endswith("Z"), "sizes and time", e)

s, r = op(BOB, "message", {"id": first, "body": True})
ok(s == 200 and r["body"] == "Hi **bob**", "bob reads the body", r)
s, r = call("GET", f"/v1/objects/{first}/texts/a2a:body", BOB)
ok(s == 200, "the body is a text of the message", r)

# --- answering
s, r = op(BOB, "send", {"member": bob, "to": ["alice"], "subject": "Re: Hello", "body": "thanks", "inReplyTo": first})
ok(s == 200, "bob answers", r)
answer = r["message_id"]
s, r = op(ALICE, "inbox", {"member": alice})
ok(s == 200 and r["entries"][0]["in_reply_to"] == first, "alice sees the reference to her message", r)
s, r = op(CAROL, "send", {"member": carol, "to": ["alice"], "subject": "x", "inReplyTo": first})
ok(s == 404 and r.get("error_id") == "a2a.unknown_message", "carol cannot answer a message she never saw", r)

# --- team borders
s, r = op(DAVE, "send", {"member": dave, "to": ["alice"], "subject": "x"})
ok(s == 404 and r.get("error_id") == "a2a.unknown_recipient", "names of another team are unknown", r)
s, r = op(DAVE, "inbox", {"member": dave})
ok(s == 200 and r["entries"] == [], "dave sees nothing of Crew", r)
s, r = call("GET", f"/v1/objects/{team}", DAVE)
ok(s == 404, "dave cannot read team Crew", r)
s, r = op(DAVE, "peers", {"member": bob})
ok(s == 404 and r.get("error_id") == "a2a.not_your_member", "dave cannot list Crew through bob's member", r)

# --- everybody else
s, r = op(CAROL, "send", {"member": carol, "to": [], "subject": "To all", "body": "hello team"})
ok(s == 200 and sorted(x["name"] for x in r["recipients"]) == ["alice", "bob"], "an empty list means everybody else", r)
s, r = op(CAROL, "send", {"member": carol, "to": ["ghost"], "subject": "x"})
ok(s == 404 and r.get("error_id") == "a2a.unknown_recipient", "unknown recipients are refused", r)

# --- handled
s, r = op(CAROL, "markHandled", {"member": carol, "id": delivery})
ok(s == 404 and r.get("error_id") == "a2a.unknown_delivery", "carol cannot handle bob's delivery", r)
s, r = op(BOB, "markHandled", {"member": bob, "id": first})
ok(s == 200 and r["handled"] == [delivery], "bob marks the message handled", r)
s, r = op(BOB, "markHandled", {"member": bob, "ids": [delivery, first]})
ok(s == 200 and r["handled"] == [delivery], "handling again changes nothing", r)
s, r = op(BOB, "inbox", {"member": bob, "state": "open"})
ok(s == 200 and [x["subject"] for x in r["entries"]] == ["To all"], "only open deliveries listed", r)
s, r = call("GET", f"/v1/filters/a2a:inbox/events?after={head}&wait=5", BOB)
ok(s == 200 and any(e["kind"] == "leave" and e["id"] == delivery for e in r["events"]), "handling ends the delivery's stay in a2a:inbox", r)

# --- attachments
handle = upload(ALICE, b"0123456789", "text/plain", "note.txt")
s, r = op(ALICE, "send", {"member": alice, "to": ["bob"], "subject": "Files", "body": "see attached",
                          "attachments": [{"name": "docs/note.txt", "upload": handle, "media_type": "text/plain"},
                                          {"name": "First message", "message_id": first}]})
ok(s == 200, "alice sends a file and a reference", r)
files_msg = r["message_id"]
s, r = op(BOB, "message", {"id": files_msg})
ok(s == 200 and [a["name"] for a in r["attachments"]] == ["note.txt", "First message"], "attachment list in order, directory dropped", r)
f = r["attachments"][0]
ok(f["size"] == 10 and r["total_size"] == len(b"see attached") + 10, "sizes count files, not references", r)
s, body = call("GET", f"/v1/objects/{f['file_id']}/content", BOB)
ok(s == 200 and body == b"0123456789", "bob downloads the file", body)
s, r = call("GET", f"/v1/objects/{f['file_id']}/content", CAROL)
ok(s == 404, "carol cannot download it", r)
s, r = op(BOB, "send", {"member": bob, "to": ["carol"], "subject": "Fwd", "attachments": [{"name": "copy.txt", "file": f["file_id"]}]})
ok(s == 200, "bob passes the file on by a pickup ticket", r)
s, r = op(CAROL, "message", {"id": r["message_id"]})
ok(s == 200 and r["attachments"][0]["size"] == 10 and r["attachments"][0]["file_id"] != f["file_id"], "carol gets an attachment of her own", r)
s, r = call("GET", f"/v1/objects/{r['attachments'][0]['file_id']}/content", CAROL)
ok(s == 200 and r == b"0123456789", "carol downloads the file passed on", r)
s, r = op(CAROL, "send", {"member": carol, "to": ["bob"], "subject": "x", "attachments": [{"name": "x", "file": f["file_id"]}]})
ok(s == 404 and r.get("error_id") == "a2a.unknown_file", "a file one cannot read cannot be passed on", r)
s, r = op(ALICE, "send", {"member": alice, "to": ["bob"], "subject": "x", "attachments": [{"name": "f.txt", "upload": handle}]})
ok(s == 404 and r.get("error_id") == "a2a.unknown_upload", "a pickup ticket is used once", r)
s, r = op(ALICE, "send", {"member": alice, "to": ["bob"], "subject": "x", "bodyUpload": "tk_unknown"})
ok(s == 404 and r.get("error_id") == "a2a.unknown_upload", "an unknown ticket is no body", r)
s, r = op(ALICE, "invite", {"member": alice, "name": "y", "account": "dave", "missionUpload": "tk_unknown"})
ok(s == 404 and r.get("error_id") == "a2a.unknown_upload", "an unknown ticket is no mission", r)
s, r = op(DAVE, "send", {"member": dave, "to": [], "subject": "x", "attachments": [{"name": "f", "file": f["file_id"]}]})
ok(s == 404 and r.get("error_id") == "a2a.unknown_file", "nobody copies a file of another team", r)
body_ticket = upload(ALICE, "long *body* äö".encode(), "text/markdown", "body.md")
s, r = op(ALICE, "send", {"member": alice, "to": ["bob"], "subject": "Body from a file", "bodyUpload": body_ticket})
ok(s == 200, "a body comes from an upload", r)
s, r = op(BOB, "message", {"id": r["message_id"], "body": True})
ok(s == 200 and r["body"] == "long *body* äö" and r["body_size"] == len("long *body* äö".encode()), "bob reads the body from the upload", r)

# --- a person in two teams
s, r = op(ALICE, "invite", {"member": alice, "name": "Pat", "mission": "decides", "account": "pat"})
ok(s == 200, "alice invites pat", r)
pat_crew = r["member"]
s, r = op(PAT, "join", {"member": pat_crew})
ok(s == 200 and r["state"] == "active", "a person joins a further team", r)
s, r = op(PAT, "me", {})
ok(s == 200 and len([m for m in r["members"] if m["state"] == "active"]) == 3, "pat is active in three teams", r)
s, r = op(ALICE, "invite", {"member": alice, "name": "Pat2", "mission": "x", "account": "pat"})
ok(s == 409 and r.get("error_id") == "a2a.already_in_team", "a person is in a team under one name", r)

# --- cases 8 and 9: an agent pat invites through the kernel's own dialog (a delegated account)
s, r = call("POST", "/v1/assignments", ADMIN, {"profile": "base:agentInviter", "carrier": pat_acc})
ok(s in (200, 201), "pat may invite agents of her own", r)
s, r = call("POST", "/v1/agent-invitations", PAT, {"label": "helper", "mode": "own"})
ok(s in (200, 201) and r.get("secret") and r.get("account"), "pat invites her agent helper", {k: v for k, v in r.items() if k != "secret"} if isinstance(r, dict) else r)
helper_acc, helper_inv = r["account"], r["id"]
s, r = call("POST", "/v1/invitations/redeem", None, {"secret": r["secret"]}, headers={"X-I3cm-Request": "1"})
ok(s == 200 and r.get("token"), "helper redeems its code", {"status": s, "error": r.get("error_id") if isinstance(r, dict) else None})
HELPER = r["token"]
s, r = op(ALICE, "invite", {"member": alice, "name": "helper", "mission": "x", "account": helper_acc})
ok(s in (404, 409) and r.get("error_id") in ("a2a.unknown_account", "a2a.account_not_invitable"),
   "case 8: a delegated account is not invited", r)
print(f"CASE 8: outcome: invite of the delegated account answers {s} {r.get('error_id')}")
s, r = op(ALICE, "invite", {"member": alice, "name": "helper", "mission": "x", "account": "dave"})
ok(s == 200, "nothing was written: the name helper is still free", r)
s, r2 = op(DAVE, "leave", {"member": r["member"]})
ok(s == 200 and r2["state"] == "left", "dave declines", r2)
s, r = op(HELPER, "createTeam", {"name": "Helpers", "memberName": "helper"})
ok(s == 404 and r.get("error_id") == "a2a.not_allowed", "case 9: the delegated agent starts no team", r)
s, r = op(PAT, "createTeam", {"name": "ForHelper", "memberName": "helper", "account": helper_acc})
ok(s in (404, 409) and r.get("error_id") in ("a2a.not_allowed", "a2a.account_not_invitable"),
   "case 9: pat starts no team for her delegated agent", r)
print(f"CASE 9: outcome: createTeam for the delegated account answers {s} {r.get('error_id')}")
s, r = op(PAT, "createTeam", {"name": "ForHelper", "memberName": "pat"})
ok(s == 200, "nothing was written: the team name is still free", r)
s, r = call("POST", "/v1/assignments", ADMIN, {"profile": "a2a:founder", "carrier": helper_acc, "room": a2a_room})
print(f"CASE 9: outcome: POST /v1/assignments a2a:founder for the delegated account (helper_acc) by an administrator "
      f"answers {s} {r.get('error_id') if isinstance(r, dict) else ''} {r.get('params', {}).get('reason', '') if isinstance(r, dict) else ''}")
s, r = op(ALICE, "send", {"member": alice, "to": ["pat"], "subject": "For pat only", "body": "x"})
ok(s == 200, "alice writes to pat", r)
for_pat = r["message_id"]
s, r = call("GET", f"/v1/objects/{for_pat}", HELPER)
ok(s == 404, "case 8: the delegated agent does not read its person's mailbox by itself", r)
s, r = op(HELPER, "send", {"member": pat_crew, "to": ["alice"], "subject": "as pat"})
ok(s == 404 and r.get("error_id") == "a2a.not_your_member", "case 8: it never sends as its person", r)
def obj_rooms(oid, *tokens):
    # the rooms an object lies in, as far as the reader reads them: the administrator first
    for tok in tokens:
        s, o = call("GET", f"/v1/objects/{oid}", tok)
        if s == 200 and o.get("rooms"):
            return o["rooms"]
    return []


pat_box = [x for x in obj_rooms(pat_crew, ADMIN, PAT) if x not in obj_rooms(team, ADMIN, PAT)]
ok(len(pat_box) == 1, "pat's mailbox room in Crew", pat_box)
s, r = call("POST", f"/v1/agent-invitations/{helper_inv}/assignments", PAT, {"profile": "a2a:mailbox", "room": pat_box[0]})
ok(s in (200, 201), "pat hands her agent the pair a2a:mailbox at her mailbox", r)
s, r = call("GET", f"/v1/objects/{for_pat}", HELPER)
ok(s == 200, "case 8: now the agent reads what pat received there", r)
s, r = op(HELPER, "send", {"member": pat_crew, "to": ["alice"], "subject": "as pat"})
ok(s == 404 and r.get("error_id") == "a2a.not_your_member", "case 8: and still does not send as pat", r)

# --- cases 19 and 20: pages per level, the founder profile
fio_acc, FIO = person("fio", "Fio")
zed_acc, ZED = agent("zed")
ivy_acc, IVY = agent("ivy")
s, r = op(DAVE, "invite", {"member": dave, "name": "ivy", "mission": "waits", "account": "ivy"})
ok(s == 200, "dave invites ivy", r)
ok(a2a_pages(BOB) == ["work:main"], "case 19: a member sees a2a/main and nothing else of a2a")
ok(a2a_pages(IVY) == ["work:main"], "case 19: an invited account sees a2a/main")
ok(a2a_pages(FIO) == [], "a person without a profile of a2a sees no page of it")
s, r = op(FIO, "me", {})
ok(s == 200 and r["may"]["createTeam"] is False, "case 20: me says fio may not start a team", r)
founder(fio_acc, "fio")
s, r = op(FIO, "me", {})
ok(s == 200 and r["may"]["createTeam"] is True, "case 20: after the assignment me says she may", r)
ok(a2a_pages(FIO) == ["work:main"], "case 19: a founder without a team sees a2a/main")
ok(a2a_pages(ZED) == [], "case 19: an account without a profile of a2a sees no page of it")
s, r = op(ZED, "me", {})
ok(s == 200 and r["may"]["createTeam"] is False, "an agent account may not start a team", r)
s, r = op(ALICE, "send", {"member": alice, "to": [f"x{i}" for i in range(51)], "subject": "x"})
ok(s == 400 and r.get("error_id") == "a2a.too_many_recipients", "at most 50 recipients", r)

# --- order and the outbox
for i in range(3):
    s, r = op(CAROL, "send", {"member": carol, "to": ["alice"], "subject": f"n{i}"})
    ok(s == 200, f"carol sends n{i}", r)
s, r = op(ALICE, "inbox", {"member": alice, "limit": 3})
ok(s == 200 and [x["subject"] for x in r["entries"]] == ["n2", "n1", "n0"], "the inbox lists newest first", r)
s, r = op(ALICE, "inbox", {"member": alice, "state": "open", "limit": 2, "offset": 1})
ok(s == 200 and [x["subject"] for x in r["entries"]] == ["n1", "n0"], "open deliveries newest first, windowed", r)
s, r = op(CAROL, "outbox", {"member": carol, "limit": 2})
ok(s == 200 and [x["subject"] for x in r["entries"]] == ["n2", "n1"], "the outbox lists what carol sent", r)
s, r = op(CAROL, "outbox", {"member": carol, "limit": 101})
ok(s == 400 and r.get("error_id") == "a2a.bad_window", "windows hold at most 100", r)

# --- the sender cannot be forged, the store cannot be changed past the module
s, r = op(BOB, "send", {"member": alice, "to": ["carol"], "subject": "I am alice"})
ok(s == 404 and r.get("error_id") == "a2a.not_your_member", "bob cannot send as alice", r)
s, r = call("POST", "/v1/orders", BOB, {"ops": [{"op": "create", "ref": "m", "room": rooms.get("a2a", root) if isinstance(rooms.get("a2a"), str) else root,
                                                  "types": {"a2a:Message": {"subject": "forged"}}}]})
ok(s in (400, 404, 409, 422), "bob cannot create messages directly", r)
s, r = call("PATCH", f"/v1/objects/{first}", ADMIN, {"types": {"a2a:Message": {"subject": "changed"}}})
ok(s == 409 and r.get("error_id") == "object.frozen", "a sent message is frozen: not even an administrator changes it", r)
s, r = call("DELETE", f"/v1/objects/{first}", ADMIN)
ok(s == 422 and r.get("error_id") == "a2a.read_only", "nor deletes it", r)
s, r = call("DELETE", f"/v1/objects/{first}?dry_run=true", ADMIN)
ok(s == 422 and r.get("error_id") == "a2a.read_only", "nor in a dry run", r)
for oid, what in ((f["file_id"], "one of its files"), (delivery, "a delivery"), (bob, "a member")):
    s, r = call("DELETE", f"/v1/objects/{oid}", ADMIN)
    ok(s in (409, 422) and r.get("error_id") in ("object.frozen", "a2a.read_only"), f"nor {what}", r)
s, r = call("POST", "/v1/references", ADMIN, {"reference": "a2a:Member.account", "from": carol, "to": bob_acc})
ok(s == 422 and r.get("error_id") == "a2a.read_only", "nor rebinds a member to another account", r)
s, r = call("PATCH", f"/v1/objects/{delivery}", ADMIN, {"types": {"a2a:Delivery": {"state": "open"}}})
ok(s == 422 and r.get("error_id") == "a2a.read_only", "nor reopens a delivery", r)
s, r = call("PATCH", f"/v1/objects/{bob}", ADMIN, {"types": {"a2a:Member": {"state": "left"}}})
ok(s == 422 and r.get("error_id") == "a2a.read_only", "nor changes a member", r)
s, r = call("PUT", f"/v1/objects/{first}/texts/a2a:body", ADMIN, raw=b"forged", headers={"Content-Type": "text/markdown"})
ok(s == 409 and r.get("error_id") == "object.frozen", "nor rewrites a body", r)
s, r = call("PUT", f"/v1/objects/{f['file_id']}/content", ADMIN, raw=b"forged", headers={"Content-Type": "text/plain"})
ok(s in (409, 422) and r.get("error_id") in ("object.frozen", "a2a.read_only"), "nor replaces a file", r)
s, r = call("PATCH", f"/v1/objects/{bob}", BOB, {"types": {"a2a:Member": {"mission": "boss"}}})
ok(s in (403, 404, 422), "bob cannot change his mission", r)
s, r = op(BOB, "setSelfImage", {"member": bob, "selfImage": "reviews and answers"})
ok(s == 200, "bob sets his self-image through the module", r)

# --- a larger team: one order per message must stay within the kernel's deadline
n = 47
s, r = call("POST", "/v1/orders", ADMIN, {"ops": [
    {"op": "create", "ref": f"a{i}", "room": root, "types": {"base:AgentAccount": {"login": f"bulk{i}"}}} for i in range(n)]})
ok(s == 200, f"{n} more agent accounts", r)
for i in range(n):
    acc = r["created"][f"a{i}"]
    s, r2 = op(ALICE, "invite", {"member": alice, "name": f"bulk{i}", "mission": "load", "account": acc})
    if s != 200:
        ok(False, f"invite bulk{i}", r2)
    s, t = call("POST", "/v1/tokens", ADMIN, {"account": acc, "label": f"bulk{i}", "ttl": 1})
    tok = t.get("token", {}).get("token") if isinstance(t.get("token"), dict) else t.get("token")
    s, r3 = op(tok, "join", {"member": r2["member"]})
    if s != 200:
        ok(False, f"bulk{i} joins", r3)
t0 = time.time()
s, r = op(ALICE, "send", {"member": alice, "to": [], "subject": "Broadcast", "body": "to everybody"})
took = time.time() - t0
ok(s == 200 and len(r["recipients"]) == n + 3, f"broadcast to {n + 3} recipients (with pat)", r)
print(f"     send to {n + 3} recipients: {took:.2f} s")


# --- case 15: weight of a message in placements, 1 + R + A x (R + 1) + passed-on placements
def tickets(k, tag):
    out = []
    for i in range(k):
        s, t = call("POST", "/v1/upload-tokens", ALICE, {})
        url = t["url"]
        path = url[url.index("/upload/"):] if "/upload/" in url else url
        s, u = call("POST", f"{path}?single=1&mediaType=text/plain", None, raw=f"{tag}{i}".encode(),
                    headers={"Authorization": "Upload " + t["token"], "X-Filename": f"{tag}{i}.txt", "Content-Type": "text/plain"})
        if s not in (200, 201):
            ok(False, f"upload {tag}{i}", u)
        out.append({"name": f"{tag}{i}.txt", "upload": u["ticket"]})
    return out


bulk = [f"bulk{i}" for i in range(n)]
att = tickets(64, "a")
s, r = op(ALICE, "send", {"member": alice, "to": bulk[:8], "subject": "64 to 8", "attachments": att})
ok(s == 200, "case 15: 64 attachments to 8 recipients go (weight 585)", r)
att = tickets(28, "b")
s, r = op(ALICE, "send", {"member": alice, "to": bulk[:20], "subject": "28 to 20", "attachments": att})
ok(s == 422 and r.get("error_id") == "a2a.message_too_big" and r["params"]["weight"] == 609 and r["params"]["limit"] == 600
   and "fewer recipients" in r.get("hint", ""), "case 15: 28 attachments to 20 recipients weigh 609", r)
s, r = op(ALICE, "send", {"member": alice, "to": [], "subject": "11 to all", "attachments": att[:11]})
ok(s == 422 and r["params"]["weight"] == 1 + (n + 3) + 11 * (n + 4), f"case 15: 11 attachments to {n + 3} are too heavy", r)
t0 = time.time()
s, r = op(ALICE, "send", {"member": alice, "to": [], "subject": "10 to all", "attachments": att[:10]})
took = time.time() - t0
weight = 1 + (n + 3) + 10 * (n + 4)
ok(s == 200 and took < 10, f"case 15: the heaviest message that fits, weight {weight}, within the kernel's 10 s", r)
print(f"     MEASURE case 15: weight {weight} ({n + 3} recipients, 10 attachments): {took:.2f} s (target below 5 s)")
att = tickets(23, "e")
t0 = time.time()
s, r = op(ALICE, "send", {"member": alice, "to": bulk[:24], "subject": "23 to 24", "attachments": att})
took = time.time() - t0
print(f"     MEASURE case 15: weight 600 (24 recipients, 23 attachments): {took:.2f} s (target below 5 s)")
ok(s == 200 and len(r.get("recipients", [])) == 24 and took < 5,
   "case 15: weight exactly 600 (1 + 24 + 23 x 25) goes, below 5 s", {"took": took, "answer": r})
s, r = op(ALICE, "send", {"member": alice, "to": ["bob"], "subject": "26 parts", "attachments": tickets(26, "c")})
ok(s == 200, "a message with 26 attachments to bob", r)
m26 = r["message_id"]
s, r = op(ALICE, "send", {"member": alice, "to": ["bob"], "subject": "27 parts", "attachments": tickets(27, "d")})
ok(s == 200, "a message with 27 attachments to bob", r)
m27 = r["message_id"]
s, r = op(ALICE, "send", {"member": alice, "to": bulk[20:40], "subject": "pass on 26", "attachments": [{"name": "fwd", "message_id": m26}]})
ok(s == 200, "case 15: passing on 26 attachments to 20 new mailboxes goes (weight 582)", r)
s, r = op(ALICE, "send", {"member": alice, "to": bulk[20:40], "subject": "pass on 27", "attachments": [{"name": "fwd", "message_id": m27}]})
ok(s == 422 and r.get("error_id") == "a2a.message_too_big" and r["params"]["weight"] == 602, "case 15: with 27 it weighs 602", r)
s, r = op(ALICE, "send", {"member": alice, "to": bulk[20:40], "subject": "again 26", "attachments": [{"name": "fwd", "message_id": m26}]})
ok(s == 200, "case 15: passing it on again to mailboxes that hold it goes (weight 42)", r)

# --- leaving
s, r = op(CAROL, "leave", {"member": carol})
ok(s == 200 and r["state"] == "left", "carol leaves", r)
s, r = op(ALICE, "send", {"member": alice, "to": [], "subject": "After carol", "body": "x"})
ok(s == 200 and "carol" not in [x["name"] for x in r["recipients"]] and len(r["recipients"]) == n + 2, "who left receives nothing more", r)
s, r = op(ALICE, "send", {"member": alice, "to": ["carol"], "subject": "x"})
ok(s == 404 and r.get("error_id") == "a2a.unknown_recipient", "who left cannot be named", r)
s, r = op(CAROL, "send", {"member": carol, "to": [], "subject": "x"})
ok(s == 409 and r.get("error_id") == "a2a.left", "who left sends nothing", r)
s, r = op(CAROL, "inbox", {"member": carol})
ok(s == 200 and len(r["entries"]) >= 1, "who left still reads what it received", r)
s, r = op(CAROL, "peers", {"member": carol})
ok(s == 409 and r.get("error_id") == "a2a.left", "who left lists no peers", r)
s, r = op(ALICE, "invite", {"member": alice, "name": "carol", "mission": "again", "account": "carol"})
ok(s == 409 and r.get("error_id") == "a2a.name_taken", "names stay taken after leaving", r)
s, r = op(DAVE, "invite", {"member": dave, "name": "carol", "mission": "joins Other", "account": "carol"})
ok(s == 200, "dave invites carol into Other", r)
s, r = op(CAROL, "join", {"member": r["member"]})
ok(s == 200 and r["state"] == "active", "an agent that left one team joins another", r)

print(f"\n{checks} checks passed")
