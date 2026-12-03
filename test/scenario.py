"""End-to-end scenario of the a2a module against a running kernel.

Usage: scenario.py BASE_URL TENANT_JSON  (TENANT_JSON: output of `i3cm-server init-tenant`)
Standard library only. Exits 1 at the first failed check.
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
    h = {"Authorization": "Bearer " + token}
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


def agent(login):
    s, r = call("POST", "/v1/orders", ADMIN, {"ops": [
        {"op": "create", "ref": "a", "room": root, "types": {"base:AgentAccount": {"login": login}}}]})
    ok(s == 200, f"account {login} created", r)
    acc = r["created"]["a"]
    s, r = call("POST", "/v1/assignments", ADMIN, {"profile": "a2a:member", "carrier": acc})
    ok(s in (200, 201), f"profile a2a:member for {login}", r)
    s, r = call("POST", "/v1/tokens", ADMIN, {"account": acc, "label": login, "ttl": 1})
    ok(s in (200, 201), f"token for {login}", r)
    tok = r.get("token", {}).get("token") if isinstance(r.get("token"), dict) else r.get("token")
    return acc, tok


alice_acc, ALICE = agent("alice")
bob_acc, BOB = agent("bob")
carol_acc, CAROL = agent("carol")

# --- teams and members
s, r = op(ADMIN, "createTeam", {"name": "Crew", "memberName": "alice", "mission": "leads", "account": "alice"})
ok(s == 200, "administrator creates team Crew for alice", r)
team, alice = r["team"], r["member"]

s, r = op(ALICE, "invite", {"member": alice, "name": "bob", "mission": "reviews", "account": "bob"})
ok(s == 200, "alice invites bob", r)
bob = r["member"]
s, r = op(ALICE, "invite", {"member": alice, "name": "carol", "mission": "tests", "account": carol_acc})
ok(s == 200, "alice invites carol by account id", r)
carol = r["member"]

s, r = op(ALICE, "invite", {"member": alice, "name": "BOB", "mission": "x", "account": "alice"})
ok(s == 409, "an agent account joins one team only", r)
s, r = op(BOB, "invite", {"member": alice, "name": "eve", "mission": "x", "account": "carol"})
ok(s == 404 and r.get("error_id") == "a2a.not_your_member", "bob cannot act as alice's member", r)
s, r = op(ALICE, "invite", {"member": alice, "name": "bad  name", "mission": "x", "account": "carol"})
ok(s == 400 and r.get("error_id") == "a2a.bad_name", "bad names are refused", r)

s, r = op(BOB, "me", {})
ok(s == 200 and [m["name"] for m in r["members"]] == ["bob"] and r["members"][0]["team_name"] == "Crew", "bob sees his member", r)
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

# --- everybody else
s, r = op(CAROL, "send", {"member": carol, "to": [], "subject": "To all", "body": "hello team"})
ok(s == 200 and sorted(x["name"] for x in r["recipients"]) == ["alice", "bob"], "an empty list means everybody else", r)
s, r = op(CAROL, "send", {"member": carol, "to": ["ghost"], "subject": "x"})
ok(s == 404 and r.get("error_id") == "a2a.unknown_recipient", "unknown recipients are refused", r)

# --- handled
s, r = op(BOB, "markHandled", {"member": bob, "id": first})
ok(s == 200 and r["handled"] == [delivery], "bob marks the message handled", r)
s, r = op(BOB, "inbox", {"member": bob, "state": "open"})
ok(s == 200 and [x["subject"] for x in r["entries"]] == ["To all"], "only open deliveries listed", r)
s, r = call("GET", f"/v1/filters/a2a:inbox/events?after={head}&wait=5", BOB)
ok(s == 200 and any(e["kind"] == "leave" and e["id"] == delivery for e in r["events"]), "handling ends the delivery's stay in a2a:inbox", r)

# --- attachments
s, up = call("POST", "/v1/uploads?single=1&mediaType=text/plain&filename=note.txt", ALICE, raw=b"0123456789")
ok(s in (200, 201), "alice uploads a file", up)
handle = up.get("upload") or up.get("id") or up.get("handle")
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

# --- the sender cannot be forged, the store cannot be changed past the module
s, r = op(BOB, "send", {"member": alice, "to": ["carol"], "subject": "I am alice"})
ok(s == 404 and r.get("error_id") == "a2a.not_your_member", "bob cannot send as alice", r)
s, r = call("POST", "/v1/orders", BOB, {"ops": [{"op": "create", "ref": "m", "room": rooms.get("a2a", root) if isinstance(rooms.get("a2a"), str) else root,
                                                  "types": {"a2a:Message": {"subject": "forged"}}}]})
ok(s in (400, 404, 409, 422), "bob cannot create messages directly", r)
s, r = call("PATCH", f"/v1/objects/{first}", ADMIN, {"types": {"a2a:Message": {"subject": "changed"}}})
ok(s == 422 and r.get("error_id") == "a2a.read_only", "not even an administrator changes a message", r)
s, r = call("DELETE", f"/v1/objects/{first}", ADMIN)
ok(s == 422 and r.get("error_id") == "a2a.read_only", "nor deletes it", r)
s, r = call("POST", "/v1/references", ADMIN, {"reference": "a2a:Member.account", "from": carol, "to": bob_acc})
ok(s == 422 and r.get("error_id") == "a2a.read_only", "nor rebinds a member to another account", r)
s, r = call("PATCH", f"/v1/objects/{bob}", BOB, {"types": {"a2a:Member": {"mission": "boss"}}})
ok(s in (403, 404, 422), "bob cannot change his mission", r)
s, r = op(BOB, "setSelfImage", {"member": bob, "selfImage": "reviews and answers"})
ok(s == 200, "bob sets his self-image through the module", r)

# --- a larger team: one order per message must stay within the kernel's deadline
n = 40
s, r = call("POST", "/v1/orders", ADMIN, {"ops": [
    {"op": "create", "ref": f"a{i}", "room": root, "types": {"base:AgentAccount": {"login": f"bulk{i}"}}} for i in range(n)]})
ok(s == 200, f"{n} more agent accounts", r)
for i in range(n):
    s, r2 = op(ALICE, "invite", {"member": alice, "name": f"bulk{i}", "mission": "load", "account": r["created"][f"a{i}"]})
    if s != 200:
        ok(False, f"invite bulk{i}", r2)
t0 = time.time()
s, r = op(ALICE, "send", {"member": alice, "to": [], "subject": "Broadcast", "body": "to everybody"})
took = time.time() - t0
ok(s == 200 and len(r["recipients"]) == n + 2, f"broadcast to {n + 2} recipients", r)
print(f"     send to {n + 2} recipients: {took:.2f} s")

print(f"\n{checks} checks passed")
