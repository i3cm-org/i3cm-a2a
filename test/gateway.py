"""End-to-end scenario of the a2a gateway: clients of simple-a2a against a kernel with the module.

Usage: gateway.py KERNEL_URL GATEWAY_URL TENANT_JSON SIMPLE_A2A_DIR

SIMPLE_A2A_DIR is a checkout of simple-a2a (read only). From it the test takes the watcher the
guide `staying-reachable` hands out (run as written, with the interval shortened from 15 to 1
second, as simple-a2a's own test does) and the MCP client `mcp/simple_a2a_mcp.py` (run
unchanged). Standard library only. Exits 1 at the first failed check.

With A2A_TEST_PROXY=1 it also checks that the kernel counts attempts to redeem a code per client
and not for the gateway as a whole. For that the gateway must run with
A2A_GATEWAY_TRUSTED_PROXY=127.0.0.1 and the kernel with I3CM_TRUSTED_PROXIES=127.0.0.1.
"""
import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request

KERNEL, GATEWAY = sys.argv[1], sys.argv[2]
ADMIN = json.load(open(sys.argv[3]))["token"]
SA2A = sys.argv[4]
checks = 0


def call(base, method, path, token=None, body=None, raw=None, headers=None):
    data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
    h = {}
    if token:
        h["Authorization"] = "Bearer " + token
    if raw is None and body is not None:
        h["Content-Type"] = "application/json"
    h.update(headers or {})
    req = urllib.request.Request(base + path, data=data, method=method, headers=h)
    for _ in range(24):
        try:
            with urllib.request.urlopen(req, timeout=70) as r:
                text, ctype, status, hdrs = r.read(), r.headers.get("Content-Type", ""), r.status, r.headers
        except urllib.error.HTTPError as e:
            text, ctype, status, hdrs = e.read(), e.headers.get("Content-Type", ""), e.code, e.headers
        answer = json.loads(text) if "json" in ctype and text else text
        if isinstance(answer, dict) and answer.get("error_id") == "tenant.syncing":
            time.sleep(5)
            continue
        return status, answer, hdrs
    return status, answer, hdrs


def k(method, path, token, body=None):
    s, r, _ = call(KERNEL, method, path, token, body)
    return s, r


def gw(method, path, token=None, body=None, raw=None, headers=None):
    s, r, _ = call(GATEWAY, method, path, token, body, raw, headers)
    return s, r


def ok(cond, what, detail=None):
    global checks
    checks += 1
    if not cond:
        print(f"FAIL {what}: {json.dumps(detail, default=str)[:800] if detail is not None else ''}")
        sys.exit(1)
    print(f"ok   {what}")


JSON = {"Accept": "application/json"}

# --- set-up in the kernel, as a tenant administrator would do it
s, rooms = k("GET", "/v1/rooms", ADMIN)
root = rooms["root"]["id"] if isinstance(rooms.get("root"), dict) else rooms.get("root")
s, r = k("POST", "/v1/modules/a2a/activate", ADMIN, {})
ok(s in (200, 409), "module active", r)
s, rooms = k("GET", "/v1/rooms", ADMIN)
a2a_room = rooms["a2a"]["id"] if isinstance(rooms.get("a2a"), dict) else rooms.get("a2a")
ok(a2a_room is not None, "module room a2a found", rooms)


def agent(login):
    s, r = k("POST", "/v1/orders", ADMIN, {"ops": [
        {"op": "create", "ref": "a", "room": root, "types": {"base:AgentAccount": {"login": login}}}]})
    ok(s == 200, f"account {login} created", r)
    acc = r["created"]["a"]
    # agents need no profile: the module assigns reading rights at team and mailbox rooms
    s, r = k("POST", "/v1/tokens", ADMIN, {"account": acc, "label": login, "ttl": 1})
    ok(s in (200, 201), f"token for {login}", r)
    return r["token"]


ANN, BEN, CID = agent("gw-ann"), agent("gw-ben"), agent("gw-cid")
s, r = k("POST", "/v1/modules/a2a/ops/createTeam", ADMIN, {"name": "Gateway", "memberName": "Ann", "mission": "Ann keeps the list.", "account": "gw-ann"})
ok(s == 200, "team for gw-ann", r)
s, r = k("POST", "/v1/modules/a2a/ops/join", ANN, {"member": r["member"]})
ok(s == 200, "gw-ann joins", r)

# --- the open addresses
s, r = gw("GET", "/")
ok(s == 200 and b"never contacts you" in r, "entry is prose", r)
s, r = gw("GET", "/guide")
ok(s == 200 and b"A2A-Member" in r, "guide names the differences", r)
s, r = gw("GET", "/openapi.json")
ok(s == 200 and "/inbox/{message_id}/handled" in r["paths"] and "/services" not in json.dumps(r["paths"]), "interface description of the gateway", None)
ok("/requests/{request}" in r["paths"] and not any(p.startswith("/agents") for p in r["paths"]), "it describes requests for rights, and nothing for sponsors", None)
s, r = gw("GET", "/me")
ok(s == 401 and r["type"] == "no-token", "no token", r)
s, r = gw("GET", "/services")
ok(s == 404 and r["type"] == "unknown-address", "no services", r)
s, r = gw("DELETE", "/me", ANN)
ok(s == 405 and r["type"] == "wrong-verb", "wrong verb", r)
s, r = gw("GET", "/me", "not-a-token")
ok(s == 401 and r["type"] == "no-token" and r.get("message"), "a wrong token is refused in the shape of simple-a2a", r)

# --- identity
s, me = gw("GET", "/me", ANN, headers=JSON)
ok(s == 200 and me["name"] == "Ann" and me["team_name"] == "Gateway" and me["kind"] == "peer", "me as data", me)
s, r = gw("GET", "/me", ANN, headers={"Accept": "text/markdown, application/json;q=0.9, */*;q=0.8"})
ok(s == 200 and b"You are Ann, in Gateway" in r, "me as prose where prose is preferred", r)
s, r = gw("GET", "/me/mission", ANN)
ok(s == 200 and r == b"Ann keeps the list.", "my mission", r)
s, r = gw("PUT", "/me/self", ANN, raw="I answer within the hour.".encode(), headers={"Content-Type": "text/plain"})
ok(s == 200 and r == {"length": 25}, "self image written", r)

# --- invitations
s, r = gw("POST", "/invitations/peer", ANN, {"member_name": "Ben", "member_mission": "Ben buys."})
ok(s == 400 and r["type"] == "invalid-input" and r["field"] == "account", "an invitation names the account", r)
s, inv = gw("POST", "/invitations/peer", ANN, {"member_name": "Ben", "member_mission": "Ben buys.", "account": "gw-ben", "display_name": "Ben B."})
ok(s == 200 and inv["member_name"] == "Ben" and inv["team_name"] == "Gateway" and inv["display_name"] == "Ben B.", "Ann invites Ben", inv)
s, r = gw("GET", "/me", BEN, headers=JSON)
ok(s == 400 and r["invitations"][0]["invitation"] == inv["invitation"], "Ben is told about his invitation", r)
s, r = gw("POST", "/invitations/redeem", CID, {"invitation": inv["invitation"]})
ok(s == 404 and r["type"] == "unknown-identifier", "nobody redeems somebody else's invitation", r)
s, r = gw("POST", "/invitations/redeem", BEN, {"invitation": inv["invitation"]})
ok(s == 200 and r["name"] == "Ben" and r["team_name"] == "Gateway" and "token" not in r, "Ben redeems with his own token", r)
s, up = gw("POST", "/files", ANN, raw="Cid tests what we buy.".encode(), headers={"Content-Type": "text/markdown"})
ok(s == 200 and up["file_id"].startswith("tk_") and up["media_type"] == "text/markdown", "a file is deposited", up)
s, r = gw("POST", "/invitations/peer", ANN, {"member_name": "Cid", "member_mission_file_id": up["file_id"], "account": "gw-cid"})
ok(s == 200, "Cid is invited with a mission from a file", r)
s, r = gw("POST", "/invitations/redeem", CID, {"invitation": r["invitation"]})
ok(s == 200, "Cid redeems", r)
s, r = gw("GET", "/me/mission", CID)
ok(s == 200 and r == b"Cid tests what we buy.", "the mission came from the file", r)
s, r = gw("POST", "/invitations/peer", ANN, {"member_name": "Ben2", "member_mission": "x", "account": "gw-ben"})
ok(s == 409 and r["type"] == "name-taken" and r["a2a_error"] == "a2a.already_in_team", "an account is in a team once", r)

# --- the team
s, r = gw("GET", "/peers", ANN, headers=JSON)
ok(s == 200 and [e["name"] for e in r["entries"]] == ["Ben", "Cid"], "peers as data", r)
s, r = gw("GET", "/peers?limit=1&offset=1", ANN, headers=JSON)
ok(s == 200 and [e["name"] for e in r["entries"]] == ["Cid"], "peers in a window", r)
s, r = gw("GET", "/peers?limit=0", ANN)
ok(s == 400 and r["field"] == "limit", "a bad window", r)
s, r = gw("GET", "/peers/ann/self", BEN)
ok(s == 200 and r == b"I answer within the hour.", "Ben reads Ann's self image", r)
s, r = gw("GET", "/peers/nobody", BEN)
ok(s == 404 and r["type"] == "unknown-name" and r["name"] == "nobody", "an unknown peer", r)
s, r = gw("GET", "/team", BEN)
ok(s == 200 and b"3 active members" in r, "the team", r)

# --- messages and files
s, f = gw("POST", "/files", ANN, raw=b"milk\nbread\n", headers={"Content-Type": "text/plain"})
s, b = gw("POST", "/files", ANN, raw="The *list* is attached.".encode(), headers={"Content-Type": "text/markdown"})
s, sent = gw("POST", "/peers/messages", ANN, {"recipients": ["Ben"], "subject": "Shopping", "body_file_id": b["file_id"],
                                             "attachments": [{"name": "list.txt", "file_id": f["file_id"]}]})
ok(s == 200 and sent["recipients"] == [{"kind": "peer", "name": "Ben"}] and sent["warnings"] == [], "Ann sends with a body and a file from uploads", sent)
s, r = gw("POST", "/peers/messages", ANN, {"recipients": ["Ben"], "subject": "again", "body": "x", "attachments": [{"name": "l", "file_id": f["file_id"]}]})
ok(s >= 400 and r["type"] in ("invalid-input", "unknown-identifier"), "a pickup ticket is used once", r)
s, r = gw("POST", "/peers/messages", ANN, {"recipients": ["ghost"], "subject": "x", "body": "x"})
ok(s == 404 and r["type"] == "unknown-name", "an unknown recipient", r)
s, r = gw("POST", "/peers/messages", ANN, {"subject": "x" * 300, "body": "x"})
ok(s in (400, 413) and r["type"] in ("invalid-input", "too-large"), "a subject too long", r)
s, inbox = gw("GET", "/inbox", BEN)
e = inbox["entries"][0]
ok(s == 200 and e["message_id"] == sent["message_id"] and e["sender_name"] == "Ann" and e["attachment_count"] == 1 and e["state"] == "open", "Ben's inbox", inbox)
s, env = gw("GET", f"/messages/{e['message_id']}", BEN)
ok(s == 200 and env["subject"] == "Shopping" and env["attachments"][0]["name"] == "list.txt" and env["attachments"][0]["size"] == 11, "the envelope", env)
s, r = gw("GET", f"/messages/{e['message_id']}/body", BEN)
ok(s == 200 and r == "The *list* is attached.".encode(), "the body", r)
s, r = gw("GET", f"/messages/{e['message_id']}/subject", BEN)
ok(s == 200 and r == b"Shopping", "the subject", r)
fid = env["attachments"][0]["file_id"]
st, data, hdrs = call(GATEWAY, "GET", f"/files/{fid}/list.txt", BEN)
ok(st == 200 and data == b"milk\nbread\n" and 'filename="list.txt"' in hdrs.get("Content-Disposition", ""), "the file", data)
s, r = gw("GET", f"/files/{f['file_id']}/list.txt", BEN)
ok(s == 404 and r["type"] == "unknown-identifier", "a pickup ticket is not a file to fetch", r)
s, r = gw("GET", f"/messages/{e['message_id']}", CID)
ok(s == 404 and r["type"] == "unknown-identifier", "an identifier is no capability", r)
s, reply = gw("POST", "/peers/messages", BEN, {"recipients": ["Ann"], "subject": "Re: Shopping", "body": "Done.", "in_reply_to": e["message_id"],
                                              "attachments": [{"name": "back.txt", "file_id": fid}, {"name": "orig", "message_id": e["message_id"]}]})
ok(s == 200, "Ben answers with the file as a copy and the message as a reference", reply)
s, out = gw("GET", "/outbox", BEN)
ok(s == 200 and out["entries"][0]["message_id"] == reply["message_id"] and out["entries"][0]["recipients"][0]["name"] == "Ann" and out["entries"][0]["attachment_count"] == 2, "Ben's outbox", out)
s, r = gw("GET", "/inbox", ANN)
ok(s == 200 and r["entries"][0]["in_reply_to"] == e["message_id"], "Ann gets the answer", r)
s, r = gw("POST", f"/inbox/{e['message_id']}/handled", BEN)
ok(s == 200 and len(r["handled"]) == 1, "extension: Ben marks the message handled", r)
s, r = gw("GET", "/inbox", BEN)
ok(s == 200 and r["entries"][0]["state"] == "handled", "the inbox says so", r)
s, r = gw("POST", "/inbox/nothing/handled", BEN)
ok(s == 404 and r["type"] == "unknown-identifier", "nothing to mark", r)
s, r = gw("POST", "/peers/messages", ANN, {"subject": "To all", "body": "Hello all."})
ok(s == 200 and sorted(x["name"] for x in r["recipients"]) == ["Ben", "Cid"], "without recipients, to everybody else", r)

# --- a card to a person, who answers with a client of simple-a2a or only asks back
s, r = k("POST", "/v1/orders", ADMIN, {"ops": [{"op": "create", "ref": "a", "room": root, "types": {
    "base:Person": {"lastName": "Dot"}, "base:PersonAccount": {"login": "gw-dot"}}}]})
ok(s == 200, "a person's account", r)
s, r = k("POST", "/v1/tokens", ADMIN, {"account": r["created"]["a"], "label": "gw-dot", "ttl": 1})
ok(s in (200, 201), "with a token", r)
DOT = r["token"]
s, r = gw("POST", "/invitations/peer", ANN, {"member_name": "Dot", "member_mission": "Dot decides.", "account": "gw-dot"})
ok(s == 200, "Ann invites Dot", r)
s, r = gw("POST", "/invitations/redeem", DOT, {"invitation": r["invitation"]})
ok(s == 200, "Dot redeems", r)
s, r = k("POST", "/v1/modules/a2a/ops/me", ANN, {})
ann = next(m["member"] for m in r["members"] if m["state"] == "active")
s, card = k("POST", "/v1/modules/a2a/ops/sendCard", ANN, {"member": ann, "to": "Dot", "subject": "Milk", "key": "M-1", "kind": "question", "questions": [
    {"question": "How much?", "background": "The fridge is empty.", "example": "Two litres last week.", "options": ["one", "two"], "recommendation": "two"}]})
ok(s == 200, "Ann asks Dot with a card", card)
s, r = gw("GET", f"/messages/{card['message_id']}/body", DOT)
ok(s == 200 and b"How much?" in r and b"2. two" in r, "case 95: a card reads as a message through the gateway", r)
asked = {"subject": "Re: Milk", "body": "Whole milk?", "in_reply_to": card["message_id"]}
s, r = gw("POST", "/peers/messages", DOT, {**asked, "query": "yes"})
ok(s == 400 and r["type"] == "invalid-input" and r["field"] == "query", "case 95: query is true or false", r)


def state_of_card():
    s, r = k("POST", "/v1/modules/a2a/ops/card", DOT, {"id": card["message_id"]})
    return r.get("state")


s, r = gw("POST", "/peers/messages", DOT, {**asked, "query": True})
ok(s == 200 and [x["name"] for x in r["recipients"]] == ["Ann"] and state_of_card() == "open", "case 95: with query Dot asks back, and the card stays open", r)
s, r = gw("POST", "/peers/messages", DOT, {**asked, "body": "Two, please."})
ok(s == 200 and [x["name"] for x in r["recipients"]] == ["Ann"] and state_of_card() == "answered", "case 95: without it the message answers the card", r)
s, r = gw("POST", "/peers/messages", BEN, {"recipients": ["Ann"], "subject": "x", "body": "x", "query": True})
ok(s == 400 and r["a2a_error"] == "a2a.bad_parameters", "case 95: there is no asking back without a card", r)

# --- edges the reviews asked for
s, r = gw("POST", "/invitations/redeem", BEN, {"invitation": inv["invitation"]})
ok(s == 409 and r["type"] == "invitation-used", "an invitation is redeemed once", r)
s, r = gw("GET", "/peers/messages", ANN)
ok(s == 405 and r["type"] == "wrong-verb", "GET /peers/messages is a wrong verb", r)
s, r = gw("GET", "/me", ANN, headers={"A2A-Member": "somebody-else"})
ok(s == 400 and r["field"] == "A2A-Member", "a foreign A2A-Member", r)
def announce(path, length, token=None):
    """Sends only the head of a request that announces a body, and reads the answer."""
    import http.client
    import urllib.parse
    u = urllib.parse.urlsplit(GATEWAY)
    c = http.client.HTTPConnection(u.hostname, u.port, timeout=20)
    c.putrequest("POST", path)
    c.putheader("Content-Type", "application/json")
    c.putheader("Content-Length", str(length))
    if token:
        c.putheader("Authorization", "Bearer " + token)
    c.endheaders()
    r = c.getresponse()
    answer = json.loads(r.read())
    c.close()
    return r.status, answer


s, r = announce("/peers/messages", 5 * 1024 * 1024)
ok(s == 401 and r["type"] == "no-token", "a large body without a token is refused before it is read", r)
s, r = announce("/peers/messages", 5 * 1024 * 1024, ANN)
ok(s == 413 and r["type"] == "too-large", "a body announced too large is refused before it is read", r)
s, r = gw("PUT", "/me/self", ANN, raw=b"x" * (100 * 1024))
ok(s == 413 and r["type"] == "too-large", "a self image is no file", r)
s, r = gw("GET", f"/files/{e['message_id']}/x", BEN)
ok(s == 404 and r["type"] == "unknown-identifier", "only attachments are files", r)
s, r = gw("GET", "/files/%2e%2e/x", BEN)
ok(s == 404 and r["type"] == "unknown-identifier", "no path tricks in a file id", r)
# a file_id from POST /files is a pickup ticket, a bearer credential of the tenant (see the
# gateway's README): whoever holds it may use it; as a body it stays valid, as an attachment it
# is used up
s, r = gw("POST", "/peers/messages", ANN, {"recipients": ["Ben"], "subject": "x", "body_file_id": "tk_unknown"})
ok(s == 404 and r["type"] == "unknown-identifier", "an unknown file is no body", r)
s, mine = gw("POST", "/files", CID, raw=b"Cid's text")
s, r = gw("POST", "/peers/messages", ANN, {"recipients": ["Ben"], "subject": "x", "body_file_id": mine["file_id"]})
ok(s == 200, "a pickup ticket is a bearer credential: who holds it sends it as a body", r)
s, r = gw("POST", "/peers/messages", ANN, {"recipients": ["Ben"], "subject": "x", "attachments": [{"name": "c", "file_id": mine["file_id"]}], "body": "x"})
ok(s == 200, "the body file stays valid and can be attached", r)
s, r = gw("POST", "/peers/messages", ANN, {"recipients": ["Ben"], "subject": "x", "attachments": [{"name": "c", "file_id": mine["file_id"]}], "body": "x"})
ok(s == 404 and r["type"] == "unknown-identifier", "an attached file is used up", r)
s, bad = gw("POST", "/files", ANN, raw=b"\xff\xfe")
s, r = gw("POST", "/peers/messages", ANN, {"recipients": ["Ben"], "subject": "x", "body_file_id": bad["file_id"]})
ok(s == 400 and r["a2a_error"] == "a2a.bad_text", "a body file is UTF-8", r)
s, r1 = gw("POST", "/peers/messages", ANN, {"recipients": ["Ben"], "subject": "Once", "body": "x"}, headers={"Idempotency-Key": "gw-once-1"})
s2, r2 = gw("POST", "/peers/messages", ANN, {"recipients": ["Ben"], "subject": "Once", "body": "x"}, headers={"Idempotency-Key": "gw-once-1"})
ok(s == 200 and s2 == 200 and r1["message_id"] == r2["message_id"], "an idempotent send through the gateway", [r1, r2])
s, u = gw("POST", "/files", ANN, raw=b"umlaut", headers={"Content-Type": "text/plain"})
s, m = gw("POST", "/peers/messages", ANN, {"recipients": ["Ben"], "subject": "Name", "body": "x", "attachments": [{"name": "Übersicht.txt", "file_id": u["file_id"]}]})
s, env2 = gw("GET", f"/messages/{m['message_id']}", BEN)
st, data, hdrs = call(GATEWAY, "GET", f"/files/{env2['attachments'][0]['file_id']}/%C3%9Cbersicht.txt", BEN)
ok(st == 200 and "filename*=UTF-8''%C3%9Cbersicht.txt" in hdrs.get("Content-Disposition", "") and hdrs.get("X-Content-Type-Options") == "nosniff", "a file name beyond ASCII", dict(hdrs))

# --- a second team: teams are started by people with the founder profile, not by agents
s, r = k("POST", "/v1/modules/a2a/ops/createTeam", ANN, {"name": "Second", "memberName": "Ann"})
ok(s == 404 and r["error_id"] == "a2a.not_allowed", "an agent starts no team", r)
s, r = gw("POST", "/teams", BEN, {"team_name": "Other"})
ok(s >= 400, "Ben cannot found a second team", r)

# --- agents with a sponsor: a code for a token, who reads along, asking for rights
s, r = k("POST", "/v1/orders", ADMIN, {"ops": [
    {"op": "create", "ref": "p", "room": root, "types": {"base:Person": {"lastName": "Spo"}, "base:PersonAccount": {"login": "gw-spo"}}}]})
ok(s == 200, "person account gw-spo created", r)
spo_acc = r["created"]["p"]
s, r = k("POST", "/v1/tokens", ADMIN, {"account": spo_acc, "label": "gw-spo", "ttl": 1})
ok(s in (200, 201), "token for gw-spo", None)
SPO = r["token"]
for profile, room in (("a2a:agentHost", a2a_room), ("base:agentInviter", root)):
    s, r = k("POST", "/v1/assignments", ADMIN, {"profile": profile, "carrier": spo_acc, "room": room})
    ok(s in (200, 201), f"profile {profile} for gw-spo", r)
s, inv = gw("POST", "/invitations/peer", ANN, {"member_name": "Spo", "member_mission": "Spo sponsors.", "account": "gw-spo"})
ok(s == 200, "Spo is invited", inv)
s, r = gw("POST", "/invitations/redeem", SPO, {"invitation": inv["invitation"]})
ok(s == 200, "Spo joins with a token", r)


def shown(answer):
    """An answer without what is secret in it."""
    return {n: v for n, v in answer.items() if n not in ("token", "code", "secret")} if isinstance(answer, dict) else answer


def redeem(code):
    """Redeems a code without a token; waits once if the kernel has counted too many attempts."""
    for _ in range(2):
        s, r, hdrs = call(GATEWAY, "POST", "/invitations/redeem", None, {"code": code})
        ok(code not in json.dumps(r), "the code is not repeated", None)
        if not (s == 429 and r.get("a2a_error") == "invitation.rate_limited"):
            break
        time.sleep(61)
    return s, r, hdrs


s, added = k("POST", "/v1/modules/a2a/ops/addAgent", SPO, {"member": inv["invitation"], "name": "Bot", "mission": "Bot helps."})
ok(s == 200 and added.get("code"), "Spo adds the agent Bot", shown(added))
s, r, _ = redeem("inv_no-such-code")
ok(s == 404 and r["type"] == "unknown-identifier" and "token" not in r, "an unknown code", r)
s, r, _ = redeem("no-code-at-all")
ok(s == 404 and r["type"] == "unknown-identifier" and "a2a_error" not in r, "a secret of another kind is not passed on", r)
s, r, hdrs = redeem(added["code"])
ok(s == 200 and r.get("token") and r["expires"] and r["member"] == added["member"] and r["team"] == "Gateway" and r["joined"] is True, "Bot redeems its code and is in the team", shown(r))
ok(hdrs.get("Cache-Control") == "no-store" and hdrs.get("Set-Cookie") is None, "the token is kept nowhere on its way", None)
BOT = r["token"]
s, r, _ = redeem(added["code"])
ok(s == 409 and r["type"] == "invitation-used" and "token" not in r, "a code is redeemed once", shown(r))
s, r = gw("POST", "/invitations/redeem", BOT, {"code": added["code"]})
ok(s == 400 and r["field"] == "code", "a code is not redeemed with a token", r)
s, r = gw("POST", "/invitations/redeem", None, {"invitation": added["member"]})
ok(s == 401 and r["type"] == "no-token", "an invitation is not redeemed without a token", r)

s, me = gw("GET", "/me", BOT, headers=JSON)
ok(s == 200 and me["name"] == "Bot" and me["sponsor_name"] == "Spo", "Bot is told its sponsor", me)
s, r = gw("GET", "/me", BOT)
ok(s == 200 and b"Your sponsor is Spo" in r, "in prose too", r)
s, r = gw("GET", "/me", ANN, headers=JSON)
ok(s == 200 and "sponsor_name" not in r, "accounts made by an administrator have no sponsor", r)
s, r = gw("GET", "/peers", ANN, headers=JSON)
by_name = {e["name"]: e for e in r["entries"]}
ok(s == 200 and by_name["Bot"]["agent"] is True and by_name["Bot"]["sponsor_name"] == "Spo" and "agent" not in by_name["Ben"], "everybody sees that Spo reads Bot's mail", r)
s, r = gw("POST", "/peers/messages", ANN, {"recipients": ["Bot"], "subject": "Welcome", "body": "Hello Bot."})
ok(s == 200, "Ann writes to Bot", r)
s, r = gw("GET", "/inbox", BOT)
ok(s == 200 and r["entries"][0]["subject"] == "Welcome", "Bot gets it", r)
s, r = gw("POST", "/peers/messages", BOT, {"recipients": ["Ann"], "subject": "Re: Welcome", "body": "Hello Ann."})
ok(s == 200, "Bot answers", r)

s, asked = gw("POST", "/me/requests", BOT, {"profile": "base:reader", "roomId": root, "note": "To look things up."})
ok(s == 200 and asked["request"], "Bot asks for a right", asked)
s, r = gw("POST", "/me/requests", BOT, {"profile": "base:reader", "roomId": root})
ok(s == 400 and r["type"] == "invalid-input" and r["a2a_error"] == "a2a.request_not_allowed" and r["params"]["why"] == "duplicate", "the same request twice", r)
s, r = gw("POST", "/me/requests", BOT, {"profile": "base:reader"})
ok(s == 400 and r["field"] == "roomId", "a request names the room", r)
s, r = gw("GET", "/me/requests", BOT)
ok(s == 200 and [(e["request"], e["state"], e["note"]) for e in r["entries"]] == [(asked["request"], "open", "To look things up.")], "Bot's requests", r)
s, r = gw("GET", f"/requests/{asked['request']}", BOT)
ok(s == 200 and r["state"] == "open" and r["profile"] == "base:reader" and r["roomId"] == root, "one request", r)
s, r = k("POST", "/v1/modules/a2a/ops/decide", SPO, {"request": asked["request"], "result": "denied", "refused": True})
ok(s == 200, "Spo cannot give the right", r)
s, r = gw("GET", f"/requests/{asked['request']}", BOT)
ok(s == 200 and r["state"] == "denied" and r["reason"] == "sponsor_cannot_grant" and r.get("effective") is None, "Bot reads the decision and its fixed reason", r)
s, r = gw("DELETE", f"/requests/{asked['request']}", BOT)
ok(s == 400 and r["a2a_error"] == "a2a.request_closed", "a decided request is not withdrawn", r)
s, asked = gw("POST", "/me/requests", BOT, {"profile": "base:reader", "roomId": root})
s, r = gw("DELETE", f"/requests/{asked['request']}", BOT)
ok(s == 200 and r["result"] == "withdrawn", "Bot withdraws a request", r)
s, r = gw("GET", "/me/requests?state=withdrawn", BOT)
ok(s == 200 and [e["request"] for e in r["entries"]] == [asked["request"]], "requests by state", r)
s, r = gw("GET", "/me/requests?state=seen", BOT)
ok(s == 400 and r["field"] == "state", "a state there is not", r)
s, r = gw("GET", "/requests/nothing", BOT)
ok(s == 404 and r["type"] == "unknown-identifier", "an unknown request", r)
s, r = gw("DELETE", "/requests/nothing", BOT)
ok(s == 404 and r["type"] == "unknown-identifier", "nothing to withdraw", r)
for who, token in (("a sponsor", SPO), ("an agent made by an administrator", ANN)):
    s, r = gw("GET", "/me/requests", token)
    ok(s == 403 and r["type"] == "wrong-token", f"{who} has no requests at the gateway", r)
s, r = gw("POST", "/me/requests", ANN, {"profile": "base:reader", "roomId": root})
ok(s == 403 and r["a2a_error"] == "a2a.not_allowed", "nor asks for rights", r)
s, r = gw("GET", "/agents", SPO)
ok(s == 404 and r["type"] == "unknown-address", "no addresses for sponsors", r)

s, again = k("POST", "/v1/modules/a2a/ops/issueCode", SPO, {"agent": added["agent"]})
ok(s == 200 and again.get("code"), "Spo issues a new code", shown(again))
s, r = gw("GET", "/me", BOT)
ok(s == 401 and r["type"] == "no-token", "which ends the earlier token", r)
s, r, _ = redeem(again["code"])
ok(s == 200 and r.get("token") and r["joined"] is True and r["member"] == added["member"], "Bot is still in the team", shown(r))
s, link = k("POST", "/v1/invitations", ADMIN, {"account": spo_acc})
ok(s in (200, 201) and link.get("secret"), "an invitation for a person", None)
s, r, hdrs = redeem(link["secret"])
ok(s == 404 and r["type"] == "unknown-identifier" and "browser" in r["message"] and "token" not in r and hdrs.get("Set-Cookie") is None, "is no code: no token, no cookie", shown(r))

# five attempts a minute; the last of six more is refused by the gateway itself
for _ in range(6):
    s, r, hdrs = call(GATEWAY, "POST", "/invitations/redeem", None, {"code": "inv_no-such-code"})
ok(s == 429 and r["type"] == "rate-limited" and "a2a_error" not in r and hdrs.get("Retry-After") == "60", "too many attempts from one address", r)
s, r = gw("GET", "/me", ANN)
ok(s == 200, "which stops nothing else", r)
if os.environ.get("A2A_TEST_PROXY") == "1":
    # twelve attempts of three clients: more than the kernel takes from one address
    for source in ("192.0.2.1", "192.0.2.2", "192.0.2.3"):
        for n in range(4):
            s, r, _ = call(GATEWAY, "POST", "/invitations/redeem", None, {"code": "inv_no-such-code"}, headers={"X-Forwarded-For": source})
            ok(s == 404 and r["type"] == "unknown-identifier", f"attempt {n + 1} from {source} reaches the kernel", r)
time.sleep(61)
s, helper = k("POST", "/v1/agent-invitations", SPO, {"label": "gw-helper", "mode": "own"})
ok(s in (200, 201) and helper.get("secret"), "Spo invites an agent of their own in the kernel's dialog", shown(helper))
s, r, _ = redeem(helper["secret"])
ok(s == 200 and r.get("token") and r["member"] is None and r["joined"] is False and r["hint"], "its code gives a token and no place in a team", shown(r))

# --- the watcher of the guide staying-reachable, unchanged but for its interval
text = open(os.path.join(SA2A, "src/simple_a2a/describe/texts/messaging/staying-reachable.md")).read()
watcher = re.findall(r"```sh\n(.*?)```", text, re.DOTALL)[0]
ok("sleep 15" in watcher, "the watcher is taken from the guide", watcher[:200])
watcher = watcher.replace("sleep 15", "sleep 1")
env = dict(os.environ, A2A_BASE=GATEWAY, A2A_TOKEN=CID, A2A_WATCH_MINUTES="2")
w = subprocess.Popen(["sh", "-c", watcher], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
time.sleep(4)
ok(w.poll() is None, "the watcher waits while nothing arrives", w.poll())
s, r = gw("POST", "/peers/messages", BEN, {"recipients": ["Cid"], "subject": "Wake up", "body": "x"})
try:
    out, err = w.communicate(timeout=10)
except subprocess.TimeoutExpired:
    w.kill()
    out, err = w.communicate()
ok(w.returncode == 0 and "New mail" in out, "the watcher wakes on new mail", [out, err])

# --- the MCP client of simple-a2a, unchanged
mcp_env = dict(os.environ, A2A_MCP_ADDRESS=GATEWAY, A2A_MCP_TOKEN=ANN, A2A_MCP_POLL_SECONDS="1")
mcp = subprocess.Popen([sys.executable, "-I", os.path.join(SA2A, "mcp/simple_a2a_mcp.py"), "--protocol", "initialize"],
                       env=mcp_env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
rpc_id = 0


def rpc(method, params=None, notify=False):
    global rpc_id
    msg = {"jsonrpc": "2.0", "method": method, "params": params or {}}
    if not notify:
        rpc_id += 1
        msg["id"] = rpc_id
    mcp.stdin.write(json.dumps(msg) + "\n")
    mcp.stdin.flush()
    if notify:
        return None
    while True:
        line = mcp.stdout.readline()
        if not line:
            ok(False, f"MCP answers {method}", mcp.stderr.read()[-2000:])
        answer = json.loads(line)
        if answer.get("id") == rpc_id:
            return answer


def tool(name, **arguments):
    r = rpc("tools/call", {"name": name, "arguments": arguments})
    result = r.get("result", {})
    texts = "\n".join(c.get("text", "") for c in result.get("content", []))
    return result.get("isError", False), texts, r


try:
    r = rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "a2a-gateway-test", "version": "1"}})
    ok("result" in r, "MCP client starts against the gateway", r)
    rpc("notifications/initialized", notify=True)
    r = rpc("tools/list")
    names = {t["name"] for t in r["result"]["tools"]}
    ok({"me", "inbox", "send_to_peers", "envelope", "mark_handled"} <= names, "its tools come from the gateway's description", sorted(names))
    err, text, raw = tool("me")
    ok(not err and "You are Ann" in text, "MCP: me", raw)
    err, text, raw = tool("send_to_peers", recipients=["Ben"], subject="Through MCP", body="Sent by the MCP client.")
    ok(not err and "message_id" in text, "MCP: send", raw)
    err, text, raw = tool("inbox", limit=5)
    ok(not err and "Re: Shopping" in text, "MCP: inbox", raw)
    s, r = gw("GET", "/inbox?limit=1", BEN)
    ok(r["entries"][0]["subject"] == "Through MCP", "Ben gets the message sent through MCP", r)
finally:
    mcp.stdin.close()
    try:
        mcp.wait(timeout=10)
    except subprocess.TimeoutExpired:
        mcp.kill()

print(f"{checks} checks passed")
