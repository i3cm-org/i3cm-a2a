"""Releasing and deleting accounts, against a running kernel: cases 98 to 107, 109 to 111 and 113 to 117 (test/CASES.md) as far as a
kernel is needed (what must be forced, such as a member that lost its account, runs in the logic
tests).

Usage: release.py BASE_URL TENANT_JSON

TENANT_JSON is the output of "i3cm-server init-tenant <name>" for a tenant of its own. The kernel must take
the test host for a proxy (I3CM_TRUSTED_PROXIES), as for agents.py.

ROUNDS sets how often each pair of calls at the same moment runs (default 100).

Standard library only. Exits 1 at the first failed check; what it prints holds no code and no token.
"""
import json
import os
import sys
import threading
import time
import urllib.error
import urllib.request
import uuid

BASE = sys.argv[1]
TENANT = json.load(open(sys.argv[2]))
ADMIN = TENANT["token"]
# how often each pair of calls at the same moment runs (cases 104, 105 and 107)
ROUNDS = int(os.environ.get("ROUNDS", "100"))
checks = 0
addresses = 0
quiet = False


def shown(v):
    """A value as it may be printed: without codes and tokens."""
    if isinstance(v, dict):
        return {k: "(hidden)" if k in ("token", "code", "secret", "link") else shown(x) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [shown(x) for x in v]
    return v


def ok(cond, what, detail=None):
    global checks
    checks += 1
    if not cond:
        print(f"FAIL {what}: {json.dumps(shown(detail), default=str)[:1200] if detail is not None else ''}")
        sys.exit(1)
    if not quiet:
        print(f"ok   {what}")


def send(method, path, token=None, body=None, headers=None):
    data = json.dumps(body).encode() if body is not None else None
    h = {"Content-Type": "application/json"} if data else {}
    if token:
        h["Authorization"] = "Bearer " + token
    h.update(headers or {})
    req = urllib.request.Request(BASE + path, data=data, method=method, headers=h)
    try:
        with urllib.request.urlopen(req, timeout=70) as r:
            status, text, got = r.status, r.read(), r.headers
    except urllib.error.HTTPError as e:
        status, text, got = e.code, e.read(), e.headers
    try:
        return status, json.loads(text) if text else None, got
    except ValueError:
        return status, text, got


def call(method, path, token=None, body=None, headers=None):
    for _ in range(40):
        s, r, _h = send(method, path, token, body, headers)
        # a fresh tenant is synced first; a busy one asks for a repetition
        if isinstance(r, dict) and r.get("error_id") in ("tenant.syncing", "module.upgrade_pending", "tenant.busy", "order.retry"):
            time.sleep(1)
            continue
        return s, r
    return s, r


def op(token, name, params, headers=None):
    return call("POST", f"/v1/modules/a2a/ops/{name}", token, params, headers)


def done(token, name, params, what):
    s, r = op(token, name, params)
    ok(s == 200, what, r)
    return r


def refused(answer, error_id, what, **params):
    s, r = answer
    ok(s >= 400 and isinstance(r, dict) and r.get("error_id") == error_id
       and all(r.get("params", {}).get(k) == v for k, v in params.items()), f"{what} ({error_id})", {"status": s, "answer": r})
    return r


def order(token, ops):
    return call("POST", "/v1/orders", token, {"ops": ops})


def together(*calls):
    """Runs the calls at the same moment and gives their answers in order."""
    gate, out = threading.Barrier(len(calls)), [None] * len(calls)

    def run(i, f):
        gate.wait()
        out[i] = f()

    ts = [threading.Thread(target=run, args=(i, f)) for i, f in enumerate(calls)]
    for t in ts:
        t.start()
    for t in ts:
        t.join()
    return out


def from_somewhere():
    global addresses
    addresses += 1
    return {"X-I3cm-Request": "1", "X-Real-IP": f"10.9.{addresses // 250}.{addresses % 250 + 1}"}


def redeem(code):
    return call("POST", "/v1/invitations/redeem", None, {"secret": code}, from_somewhere())


def token_of(code, what):
    s, r = redeem(code)
    ok(s == 200 and r.get("token"), what, r)
    return r["token"]


# --- set-up as an administrator would do it
s, r = call("POST", "/v1/modules/a2a/activate", ADMIN, {})
ok(s == 200, "module activated", r)
s, rooms = call("GET", "/v1/rooms", ADMIN)
ok(s == 200, "rooms listed", rooms)


def room_id(name):
    return rooms[name]["id"] if isinstance(rooms.get(name), dict) else rooms.get(name)


root, a2a_room = room_id("root"), room_id("a2a")
ok(root and a2a_room and room_id("a2a/agents"), "the rooms a2a and a2a/agents are there", rooms)


def account(login, types):
    s, r = order(ADMIN, [{"op": "create", "ref": "a", "room": root, "types": types}])
    ok(s == 200, f"account {login}", r)
    acc = r["created"]["a"]
    s, r = call("POST", "/v1/tokens", ADMIN, {"account": acc, "label": login, "ttl": 1})
    ok(s in (200, 201) and r.get("token"), f"an administrator issues a token for {login}", r)
    return acc, r["token"]


def person(login):
    return account(login, {"base:Person": {"lastName": login}, "base:PersonAccount": {"login": login}})


def assign(profile, carrier, room):
    s, r = call("POST", "/v1/assignments", ADMIN, {"profile": profile, "carrier": carrier, "room": room})
    ok(s in (200, 201), f"{profile} assigned", r)


def assignments(carrier):
    s, r = call("GET", f"/v1/assignments?carrier={carrier}", ADMIN)
    if s != 200 or not isinstance(r, list):
        ok(False, "assignments listed", r)
    return r


def read(oid, token=ADMIN):
    s, o = call("GET", f"/v1/objects/{oid}", token)
    if s != 200:
        ok(False, f"object {oid} read", o)
    return o


def types_of(oid, token=ADMIN):
    return {p["type"]: p.get("attributes", {}) for p in read(oid, token)["parts"]}


def ends(oid, end, at=""):
    s, r = call("GET", f"/v1/objects/{oid}/ends/{end}?limit=500{at}", ADMIN)
    if s != 200:
        ok(False, f"{end} of {oid} listed", r)
    return [x["id"] for x in r]


def switch(acc, off=True):
    s, r = call("PATCH", f"/v1/objects/{acc}", ADMIN, {"types": {"base:Account": {"deactivated": off}}})
    if s != 200:
        ok(False, "account switched", r)


def release(acc, token=ADMIN):
    return op(token, "releaseAccount", {"account": acc})


def released(acc, what):
    s, r = release(acc)
    ok(s == 200 and r["old_links"] == 0 and r["held_by_frozen"] == 0, what, r)
    return r


def delete(oid, token=ADMIN):
    return call("DELETE", f"/v1/objects/{oid}", token)


def protected(acc, what, *holders):
    """The kernel does not delete the account, and says which objects of the tenant point at it."""
    r = refused(delete(acc), "object.referenced", what, total=len(holders), more_hidden=False)
    named = sorted((b["object"], b["type"], b["field"], b["target"]) for b in r["params"]["blockers"])
    ok(named == sorted((oid, t, field, acc) for oid, t, field in holders), f"{what}: the refusal names what points at it", r)
    return r


def cleared(acc, what, off=True):
    """The way an administrator deletes the account of somebody who left: switched off, released, deleted."""
    if off:
        switch(acc)
    released(acc, f"{what}: the account is released")
    s, r = delete(acc)
    ok(s == 200, f"{what}: and deleted", r)


def held(acc):
    """The profiles of the module the account holds."""
    return sorted(a["profile"] for a in assignments(acc) if a["profile"].startswith("a2a:"))


def state_of(member):
    return types_of(member)["a2a:Member"]["state"]


def versions(ids):
    return {i: read(i)["_version"] for i in ids}


def silently(f):
    """Runs f without a line for each check that holds."""
    global quiet
    before, quiet = quiet, True
    try:
        return f()
    finally:
        quiet = before


kay_acc, KAY = person("kay")
dan_acc, DAN = person("dan")
sue_acc, SUE = person("sue")
for host in (kay_acc, sue_acc):
    assign("a2a:agentHost", host, a2a_room)
assign("a2a:founder", kay_acc, a2a_room)


def bring(login, token, name=None, by=None):
    """A person joins a team on the invitation of kay."""
    m = done(KAY, "invite", {"member": by or kay, "name": name or login, "mission": "m", "account": login}, f"kay invites {login}")["member"]
    done(token, "join", {"member": m}, f"{login} joins")
    return m


def agent_of(token, member, name):
    x = done(token, "addAgent", {"member": member, "name": name}, f"the agent {name} is brought in")
    x["token"] = token_of(x.pop("code"), "it redeems its code")
    done(x["token"], "join", {"member": x["member"]}, "it joins")
    return x


def listed(token):
    r = done(token, "agents", {"limit": 100}, "agents listed")
    return {e["agent"]: e for e in r["entries"]}, r


def question(to, **more):
    return {"to": to, "subject": "Discount", "body": "x", "key": "Q-1", "kind": "question", "questions": [
        {"question": "Go?", "background": "All is ready.", "example": "As last week.", "options": ["yes", "no"], "recommendation": "yes"}], **more}


team = done(KAY, "createTeam", {"name": "Offers", "memberName": "kay"}, "kay starts the team Offers")
team, kay = team["team"], team["member"]
second = done(KAY, "createTeam", {"name": "Second", "memberName": "kay"}, "and a second one")["member"]
dan, sue = bring("dan", DAN), bring("sue", SUE)
checker = agent_of(KAY, kay, "checker")
asked = done(checker["token"], "sendCard", {"member": checker["member"], **question("dan")}, "it asks dan")["message_id"]


def denied(agent, token):
    """A request for rights of an agent, denied by its sponsor."""
    r = done(agent["token"], "requestRights", {"profile": "tasks:reader", "roomId": root}, "it asks for a right")["request"]
    done(token, "decide", {"request": r, "result": "denied"}, "its sponsor denies it")
    return r


def sees(oid, token):
    return call("GET", f"/v1/objects/{oid}", token)[0] == 200


wish = denied(checker, KAY)

# --- case 115: nothing of the module is cloned, by nobody
silent = done(checker["token"], "send", {"member": checker["member"], "to": ["dan"], "subject": "s", "body": "b",
                                         "attachments": [{"name": "the card", "message_id": asked}]}, "case 115: a message with an attachment")["message_id"]
again = done(checker["token"], "sendCard", {"member": checker["member"], **question("dan", key="Q-2")}, "case 115: a second card")["message_id"]
reply = done(DAN, "answer", {"card": again, "answers": [{"question": "1", "choice": "yes"}]}, "case 115: which dan answers")["message_id"]
s, r = order(ADMIN, [{"op": "attach", "id": dan, "type": "tasks:Task", "values": {"subject": "of somebody else", "status": "open"}},
                     {"op": "link", "reference": "tasks:Task.assignees", "from": dan, "to": dan_acc}])
ok(s == 200, "case 115: a member carries the task of another module", r)
things = {"a2a:Team": team, "a2a:Member": dan, "a2a:Message": silent, "a2a:Card": asked, "a2a:CardQuestion": ends(asked, "questions")[0],
          "a2a:Answer": ends(reply, "answers")[0], "a2a:Delivery": ends(asked, "deliveries")[0], "a2a:Attachment": ends(silent, "attachments")[0],
          "a2a:Agent": checker["agent"], "a2a:RightsRequest": wish}
before = versions(things.values())
for what, oid in things.items():
    ok(what in types_of(oid), f"case 115: there is a {what}")
    for room in ({}, {"room": root}):
        r = refused(order(ADMIN, [{"op": "clone", "id": oid, "ref": "c", **room}]), "object.no_clone", f"case 115: an administrator clones no {what}", id=oid)
        ok(r["params"].get("type", "").startswith("a2a:"), "case 115: because of a type of the module", r)
refused(order(SUE, [{"op": "clone", "id": asked, "ref": "c", "room": root}]), "object.not_found", "case 115: who does not read a card learns nothing of it")
refused(order(DAN, [{"op": "clone", "id": asked, "ref": "c", "room": root}]), "object.no_clone", "case 115: nor does its reader clone it")
ok(versions(things.values()) == before, "case 115: nothing was written")
s, r = order(ADMIN, [{"op": "unlink", "id": dan, "end": "assignees", "target": dan_acc}, {"op": "detach", "id": dan, "type": "tasks:Task"}])
ok(s == 200, "case 115: the task is taken off again", r)

# --- case 117: nobody freezes what must let go of an account
for what, oid in (("a team", team), ("an agent", checker["agent"]), ("a member", checker["member"]), ("a decided request", wish)):
    refused(order(ADMIN, [{"op": "freeze", "id": oid}]), "a2a.read_only", f"case 117: an administrator does not freeze {what}")
    ok(not read(oid)["frozen"], f"case 117: {what} stays as it is")

# --- case 98: the account of a removed agent
refused(release(checker["account"]), "a2a.account_active", "case 98: an account that is switched on is not released")
switch(checker["account"])
r = refused(release(checker["account"]), "a2a.still_member", "case 98: nor that of an agent that is not removed")
ok([m["member"] for m in r["params"]["members"]] == [checker["member"]], "case 98: which the refusal names", r)
switch(checker["account"], False)
done(KAY, "removeAgent", {"agent": checker["agent"]}, "kay removes the agent")
e = listed(ADMIN)[0][checker["agent"]]
ok(e["released"] is False and e["may"]["releaseAccount"] is True, "case 98: agents offers an administrator to release it", e)
ok(listed(KAY)[0][checker["agent"]]["may"]["releaseAccount"] is False, "case 98: and its sponsor not")
bound = [read(i)["_version"] for i in (checker["member"], checker["agent"])]
r = released(checker["account"], "case 98: an administrator releases the account of the removed agent")
ok(r["agent"] == checker["agent"] and r["members"] == [{"member": checker["member"], "team": team, "name": "checker", "ended": False}],
   "case 98: the answer names member and agent", r)
ok(ends(checker["member"], "account") == ends(checker["agent"], "account") == [], "case 98: neither has an account")
ok("a2a:mailbox" not in held(checker["account"]), "case 98: the account reads no mailbox any more", held(checker["account"]))
for i, v in zip((checker["member"], checker["agent"]), bound):
    ok(ends(i, "account", f"&at={v}") == [checker["account"]], "case 98: an earlier version shows it")
s, r = call("DELETE", f"/v1/objects/{checker['account']}?dry_run=true", ADMIN)
ok(s == 200, "case 98: the kernel would delete it", r)
s, r = delete(checker["account"])
ok(s == 200, "case 98: and does", r)
e = listed(ADMIN)[0][checker["agent"]]
ok(e["released"] is True and e["removed"] is True and e["account"] is None and e["name"] == "checker" and not any(e["may"].values()),
   "case 98: agents still shows the agent, without an account", e)
r = done(DAN, "peers", {"member": dan}, "case 98: peers runs")
ok(sorted(x["name"] for x in r["entries"]) == ["kay", "sue"], "case 98: and names those that have not left", r)
r = done(DAN, "inbox", {"member": dan}, "case 98: dan reads the inbox")
ok([x["sender_name"] for x in r["entries"]] == ["checker"] * 3, "case 98: with the name of the agent at all it sent", r)

# --- case 99: the last sponsor of a released agent
e = listed(KAY)[0].get(checker["agent"])
ok(e and e["released"] and e.get("mailbox"), "case 99: the last sponsor still sees it", e)
r = done(DAN, "card", {"id": asked}, "case 99: dan reads its card")
ok(r["sender_name"] == "checker" and r["sponsor_reads"] == {"name": "kay"}, "case 99: which names who reads along", r)
done(KAY, "message", {"id": asked}, "case 99: the sponsor reads its mail")
refused(op(KAY, "removeAgent", {"agent": checker["agent"]}), "a2a.unknown_agent", "case 99: it is nobody's agent any more")
before = versions([checker["member"], checker["agent"]])
done(ADMIN, "removeAgent", {"agent": checker["agent"]}, "case 99: an administrator removes it again")
ok(versions(before) == before, "case 99: which writes nothing")
for name, more in (("issueCode", {}), ("transferSponsor", {"sponsor": sue_acc})):
    refused(op(ADMIN, name, {"agent": checker["agent"], **more}), "a2a.agent_removed", f"case 99: {name} finds it removed")

# --- case 100: a person who left two teams
dan2 = bring("dan", DAN, "danny", second)
mail = done(DAN, "send", {"member": dan, "to": ["kay"], "subject": "bye", "body": "x"}, "dan writes to kay")["message_id"]
for m in (dan, dan2):
    done(DAN, "leave", {"member": m}, "dan leaves")
switch(dan_acc)
r = released("dan", "case 100: one call releases the account, named by its login")
ok(r["account"] == dan_acc and r["agent"] is None and sorted(m["member"] for m in r["members"]) == sorted([dan, dan2])
   and not any(m["ended"] for m in r["members"]), "case 100: in both teams", r)
ok("a2a:mailbox" not in held(dan_acc), "case 100: it reads neither mailbox", held(dan_acc))
r = done(KAY, "message", {"id": mail}, "case 100: kay reads the old mail")
ok(r["sender_name"] == "dan", "case 100: with the name", r)

# --- case 102: again, and back
before = versions([dan, dan2])
r = released(dan_acc, "case 102: the second call answers")
ok(r["members"] == [] and r["agent"] is None and versions(before) == before, "case 102: and writes nothing", r)
switch(dan_acc, False)
again = {"member": kay, "mission": "m", "account": "dan"}
refused(op(KAY, "invite", {**again, "name": "dan"}), "a2a.name_taken", "case 102: the old name stays taken")
back = done(KAY, "invite", {**again, "name": "dan-2"}, "case 102: under a new one dan is invited again")["member"]
done(DAN, "join", {"member": back}, "case 102: and joins")
hand_acc, HAND = account("hand", {"base:AgentAccount": {"login": "hand"}})
hand = bring("hand", HAND)
done(HAND, "leave", {"member": hand}, "an agent account invited by hand leaves")
switch(hand_acc)
r = released(hand_acc, "case 102: its account is released")
ok(r["agent"] is None and [m["member"] for m in r["members"]] == [hand], "case 102: without an agent of the module", r)
switch(hand_acc, False)
bring("hand", HAND, "hand-2")
kept = agent_of(KAY, kay, "kept")
done(KAY, "removeAgent", {"agent": kept["agent"]}, "kay removes an agent")
released(kept["account"], "case 102: it is released")
switch(kept["account"], False)
refused(op(KAY, "invite", {**again, "account": kept["account"], "name": "kept-2"}), "a2a.account_not_invitable",
        "case 102: switched on again, the account of a released agent comes into no team")
refused(op(ADMIN, "createTeam", {"name": "Kept", "memberName": "x", "account": kept["account"]}), "a2a.account_not_invitable",
        "case 102: nor starts one")

# --- case 101: who releases, and what is refused
before = versions([dan, dan2, back, sue, kay])
refused(release(sue_acc), "a2a.account_active", "case 101: a person who is switched on is not released", account=sue_acc)
nobody = str(uuid.uuid4())
told = [refused(answer, "a2a.unknown_account", what) for answer, what in (
    (release(nobody), "case 101: an administrator names no account"),
    (release(kay), "case 101: or a member"),
    (release(hand_acc, KAY), "case 101: kay is no administrator"),
    (release("hand", KAY), "case 101: also by login"),
    (release(nobody, KAY), "case 101: and learns nothing about any other"))]
carrier = [c for c in call("GET", "/v1/types/base:Carrier/objects?limit=500", ADMIN)[1]
           if types_of(c["id"]).get("base:Account", {}).get("login") == "a2a:system"]
ok(len(carrier) == 1, "the module's own account found", carrier)
told.append(refused(release(carrier[0]["id"]), "a2a.unknown_account", "case 101: the module's own account is none of them"))
ok(len({json.dumps([t["description"], t["hint"]]) for t in told}) == 1, "case 101: all with the same words", told)
refused(release(sue_acc, HAND), "operation.human_only", "case 101: an agent releases nothing")
ok(versions(before) == before, "case 101: nothing was written")
helper = agent_of(SUE, sue, "helper")
switch(sue_acc)
before = versions([sue, helper["member"], helper["agent"]])
r = refused(release(sue_acc), "a2a.sponsor_has_agents", "case 101: a person who sponsors an agent is not released")
ok([a["id"] for a in r["params"]["agents"]] == [helper["agent"]], "case 101: the refusal names it", r)
ok(versions(before) == before, "case 101: again nothing was written")
switch(sue_acc, False)
switch(helper["account"], False)

# --- case 103: deleting without releasing
x_acc, X = person("xeno")
y_acc, Y = person("yuri")
xeno = bring("xeno", X)
invited = done(KAY, "invite", {"member": kay, "name": "yuri", "mission": "m", "account": "yuri"}, "yuri is invited")["member"]
MEMBER, AGENT = ("a2a:Member", "account"), ("a2a:Agent", "account")
bound = ((x_acc, "a member", [(xeno, *MEMBER)]), (y_acc, "somebody invited", [(invited, *MEMBER)]),
         (helper["account"], "an agent", [(helper["member"], *MEMBER), (helper["agent"], *AGENT)]))
for acc, what, holders in bound:
    r = protected(acc, f"case 103: the account of {what} is not deleted", *holders)
    s, d = call("DELETE", f"/v1/objects/{acc}?dry_run=true", ADMIN)
    ok(s == 409 and d["error_id"] == "object.referenced" and d["params"] == r["params"], "case 103: a dry run says the same", d)
    s, b = call("GET", f"/v1/objects/{acc}/blockers", ADMIN)
    ok(s == 200 and b["blockers"] == r["params"]["blockers"] and b["total"] == len(holders), "case 103: and so does the list of what is in the way", b)
    s, r = delete(acc, X if acc != x_acc else Y)
    ok(s >= 400 and r["error_id"] != "object.referenced" and not r["error_id"].startswith("a2a.") and "blockers" not in json.dumps(r),
       f"case 103: who may not delete it learns nothing of the team ({r['error_id']})", r)
ok([ends(m, "account") for m in (xeno, invited, helper["member"], helper["agent"])] == [[x_acc], [y_acc], [helper["account"]], [helper["account"]]],
   "case 103: every member kept its account")
for acc, m in ((x_acc, xeno), (helper["account"], helper["member"]), (helper["account"], helper["agent"])):
    r = refused(order(ADMIN, [{"op": "unlink", "id": m, "end": "account"}]), "a2a.read_only", "case 103: an administrator does not take it off either")
    ok("a2a:releaseAccount" in r["hint"], "case 103: and learns how it is done", r)
    r = refused(delete(m), "a2a.read_only", "case 103: nor deletes what points at it")
    ok("a2a:releaseAccount" in r["hint"], "case 103: with the same hint", r)
done(X, "leave", {"member": xeno}, "xeno leaves")
r = refused(call("DELETE", f"/v1/objects/{x_acc}/types/base:PersonAccount", ADMIN), "integrity.violated", "case 103: nor does the account stop being one")
ok("reference.type_lost" in json.dumps(r) and ends(xeno, "account") == [x_acc], "case 103: the member keeps it", r)
protected(x_acc, "case 103: the account of somebody who left is not deleted before it is released", (xeno, *MEMBER))
cleared(x_acc, "case 103")
ok(ends(xeno, "account") == [] and state_of(xeno) == "left", "case 103: the member stays")
done(SUE, "removeAgent", {"agent": helper["agent"]}, "sue removes the agent")
protected(helper["account"], "case 103: nor that of a removed agent", (helper["member"], *MEMBER), (helper["agent"], *AGENT))
cleared(helper["account"], "case 103", off=False)
ok(ends(helper["agent"], "account") == [], "case 103: the agent stays")
ok(listed(SUE)[0][helper["agent"]]["released"] is True, "case 103: which reads as released")
done(KAY, "peers", {"member": kay}, "case 103: peers runs")
nobody_acc, _ = person("nobody")
s, r = call("POST", "/v1/drones", ADMIN, {"name": "station", "profiles": [], "ttl": 1})
ok(s == 200, "a drone account", r)
for acc, what in ((nobody_acc, "a person"), (r["id"], "a drone")):
    s, r = delete(acc)
    ok(s == 200, f"case 103: the account of {what} that was in no team is deleted as before", r)
for kind, name, there in (("a2a:Member", "a2a:unbound", []), ("a2a:Agent", "a2a:released", [checker["agent"], kept["agent"], helper["agent"]])):
    s, r = call("GET", f"/v1/types/{kind}/objects?where=@{name}&limit=500", ADMIN)
    ok(s == 200 and sorted(x["id"] for x in r) == sorted(there), f"case 103: the kernel runs the filter {name}", r)

# --- case 106: the limit of agents, and a task of somebody else
used = listed(KAY)[1]["limit"]["used"]
gone = agent_of(KAY, kay, "gone")
done(KAY, "removeAgent", {"agent": gone["agent"]}, "kay removes it")
released(gone["account"], "case 106: its account is released")
ok(listed(KAY)[1]["limit"]["used"] == used + 1, "case 106: a released account counts for its sponsor")
s, r = delete(gone["account"])
ok(s == 200 and listed(KAY)[1]["limit"]["used"] == used, "case 106: a deleted one does not", r)
task_of = done(DAN, "sendCard", {"member": back, **question("kay")}, "dan asks kay")["message_id"]
delivery = done(KAY, "card", {"id": task_of}, "kay reads the card")["delivery"]["id"]
fay_acc, FAY = person("fay")
fay = bring("fay", FAY)
s, r = order(ADMIN, [{"op": "link", "reference": "tasks:Task.escalateTo", "from": delivery, "to": fay_acc}])
ok(s == 200, "somebody names fay for the escalation of the task", r)
done(FAY, "leave", {"member": fay}, "fay leaves")
switch(fay_acc)
before = versions([delivery])
released(fay_acc, "case 106: fay's account is released")
ok(ends(delivery, "escalateTo") == [fay_acc] and versions(before) == before, "case 106: the task of the other card is left alone")
protected(fay_acc, "case 106: which goes on protecting the account", (delivery, "tasks:Task", "escalateTo"))
s, r = order(ADMIN, [{"op": "unlink", "id": delivery, "end": "escalateTo"}])
ok(s == 200, "case 106: an administrator ends that at the task", r)
s, r = delete(fay_acc)
ok(s == 200, "case 106: and the account is deleted", r)

# --- case 118: a team for an account that another module attached a task to. No profile of the kernel or of tasks
# lets anybody write accounts and not tasks; for such a caller there is a unit test in ops/logic/src/tests_rooms.rs
tess_acc, tim_acc = person("tess")[0], person("tim")[0]
s, r = order(ADMIN, [{"op": "attach", "id": tess_acc, "type": "tasks:Task", "values": {"subject": "call her", "status": "open"}},
                     {"op": "link", "reference": "tasks:Task.assignees", "from": tess_acc, "to": tim_acc}])
ok(s == 200 and "tasks:Task" in types_of(tess_acc), "case 118: an account carries a task", r)
start = {"name": "Tess", "memberName": "tess", "account": "tess"}
refused(op(KAY, "createTeam", start), "a2a.not_allowed", "case 118: a founder starts no team for it")
ok(done(ADMIN, "createTeam", start, "case 118: an administrator does")["state"] == "invited", "case 118: which invites the account")

# --- case 109: releasing somebody who has not left
eli_acc, ELI = person("eli")
eli = bring("eli", ELI)
invited = done(KAY, "invite", {"member": second, "name": "eli", "mission": "m", "account": "eli"}, "eli is invited to the second team")["member"]
waiting = done(DAN, "sendCard", {"member": back, **question("eli")}, "dan asks eli")["message_id"]
delivery = done(ELI, "card", {"id": waiting}, "eli reads the card")["delivery"]["id"]
ok("tasks:Task" in types_of(delivery), "case 109: which is a task")
switch(eli_acc)
r = released(eli_acc, "case 109: an administrator releases the account of an active member")
ok({m["member"]: m["ended"] for m in r["members"]} == {eli: True, invited: True}, "case 109: membership and invitation end with it", r)
ok(state_of(eli) == state_of(invited) == "left" and ends(eli, "account") == ends(invited, "account") == [], "case 109: both members have left, without an account")
ok("tasks:Task" not in types_of(delivery), "case 109: the card is no task any more")
r = done(DAN, "card", {"id": waiting}, "case 109: dan looks at the card")
ok(r["state"] == "open" and r["recipient_left"] is True, "case 109: and sees why nobody answers", r)
person("xavi")
refused(op(KAY, "invite", {**again, "account": "xavi", "name": "eli"}), "a2a.name_taken", "case 109: the name stays taken")
ok(held(eli_acc) == [], "case 109: the account holds no right of the module", held(eli_acc))
switch(eli_acc, False)
s, r = call("GET", f"/v1/objects/{team}", ELI)
ok(s == 404, "case 109: switched on again, it reads the team no more", r)
s, r = delete(eli_acc)
ok(s == 200, "case 109: and is deleted", r)
max_acc, MAX = person("max")
assign("a2a:agentHost", max_acc, a2a_room)
mates = []
for by in (kay, second):
    mate = agent_of(MAX, bring("max", MAX, by=by), "mate")
    mates.append(denied(mate, MAX))
    done(MAX, "removeAgent", {"agent": mate["agent"]}, "max removes an agent")
ok("a2a:sponsorReader" in held(max_acc), "case 109: a sponsor reads along with a removed agent", held(max_acc))
ok([held(max_acc).count(p) for p in ("a2a:sponsor", "a2a:sponsorReader")] == [2, 2] and all(sees(m, MAX) for m in mates),
   "case 111: and its requests, in both teams", held(max_acc))
switch(max_acc)
r = released(max_acc, "case 109: the sponsor is released while active")
ok([m["ended"] for m in r["members"]] == [True, True], "case 111: in both teams", r)
ok("a2a:sponsorReader" not in held(max_acc), "case 109: and reads along no more", held(max_acc))
switch(max_acc, False)
ok("a2a:sponsor" not in held(max_acc) and not any(sees(m, MAX) for m in mates), "case 111: switched on again, the released sponsor reads no request of either team",
   held(max_acc))

# --- case 114: the names a deleted account leaves
gil_acc, GIL = person("gil")
gil = bring("gil", GIL)
done(GIL, "leave", {"member": gil}, "gil leaves")
cleared(gil_acc, "case 114")
refused(op(KAY, "addAgent", {"member": kay, "name": "gil"}), "a2a.name_taken", "case 114: no agent gets the name of the member in this team")
refused(op(KAY, "addAgent", {"member": kay, "name": "checker"}), "a2a.name_taken", "case 114: nor that of an agent whose account is deleted")
for name in ("gil", "checker"):
    x = agent_of(KAY, second, name)
    ok(types_of(x["member"])["a2a:Member"]["name"] == name, f"case 114: in another team an agent is called {name}", x)
    done(KAY, "removeAgent", {"agent": x["agent"]}, "it is removed")
    cleared(x["account"], "case 114", off=False)
gil_acc, GIL = person("gil")
r = done(ADMIN, "createTeam", {"name": "Gil", "memberName": "gil", "account": "gil"}, "case 114: a team is started for a new account with the login of the deleted one")
ok(ends(r["member"], "account") == [gil_acc] and ends(gil, "account") == [], "case 114: which gets the member, and the old one stays without", r)
done(GIL, "join", {"member": r["member"]}, "case 114: and joins")

# --- case 116: a removed agent outlives the account of its sponsor
pia_acc, PIA = person("pia")
assign("a2a:agentHost", pia_acc, a2a_room)
pia = bring("pia", PIA)
orphan = agent_of(PIA, pia, "orphan")
waiting = done(orphan["token"], "sendCard", {"member": orphan["member"], **question("dan-2")}, "her agent asks dan")["message_id"]
done(PIA, "removeAgent", {"agent": orphan["agent"]}, "pia removes the agent")
done(PIA, "leave", {"member": pia}, "pia leaves")
cleared(pia_acc, "case 116")
e = listed(ADMIN)[0][orphan["agent"]]
ok(e["sponsor"] is None and e["released"] is False and e["may"]["releaseAccount"] is True, "case 116: an administrator still finds the agent, without a sponsor", e)
r = done(DAN, "card", {"id": waiting}, "case 116: dan reads its card")
ok(r["sponsor_reads"] == {"none": True}, "case 116: which nobody reads along with", r)
cleared(orphan["account"], "case 116: its own account too", off=False)


# --- case 113: operations in a transaction of the caller
def begun(token):
    s, r = call("POST", "/v1/transactions", token, {"ttl": 60})
    ok(s in (200, 201) and r["state"] == "open", "a transaction is opened", r)
    return r["id"]


def arrived():
    r = done(KAY, "inbox", {"member": kay, "limit": 100}, "kay looks into the inbox")
    return {e["message_id"] for e in r["entries"]}


for way, state in (("rollback", "rolledBack"), ("end", "committed")):
    for name, p in (("send", {"to": ["kay"], "subject": way, "body": "x"}), ("sendCard", question("kay", key=f"T-{way}"))):
        tx, before = begun(DAN), arrived()
        s, r = op(DAN, f"{name}?transaction={tx}", {"member": back, **p})
        ok(s == 200, f"case 113: dan calls {name} in it", r)
        sent = r["message_id"]
        ok(arrived() == before and not sees(sent, KAY), "case 113: before its end kay finds nothing")
        s, r = call("POST", f"/v1/transactions/{tx}/{way}", DAN, {})
        ok(s == 200, f"case 113: dan finishes the transaction with {way}", r)
        s, r = call("GET", f"/v1/transactions/{tx}", DAN)
        ok(s == 200 and r["state"] == state, f"case 113: it is {state}", r)
        if way == "rollback":
            ok(arrived() == before and not sees(sent, KAY) and not sees(sent, DAN), "case 113: discarded, nothing of it is left")
        else:
            ok(arrived() - before == {sent} and read(sent)["frozen"], "case 113: made valid, it has arrived and is frozen")
r = done(KAY, "answer", {"card": sent, "answers": [{"question": "1", "choice": "yes"}]}, "case 113: kay answers that card")
ok(r["state"] == "answered", "case 113: which is dealt with", r)
# what makes or ends rooms, rights or memberships needs an order of its own: the kernel holds none of them back
tx = begun(KAY)
_, TOM = person("tom")
s, r = op(KAY, f"invite?transaction={tx}", {"member": kay, "name": "tom", "mission": "m", "account": "tom"})
ok(s == 400 and r["error_id"] == "tx.unsupported", "case 113: nobody is invited in a transaction (tx.unsupported)", {"status": s, "answer": r})
s, r = call("GET", f"/v1/transactions/{tx}", KAY)
ok(s == 200 and r["state"] == "aborted", "case 113: which aborts it", r)
tom = done(KAY, "invite", {"member": kay, "name": "tom", "mission": "m", "account": "tom"}, "case 113: without one the invitation goes, and the name was free")["member"]
una_acc, UNA = person("una")
assign("a2a:agentHost", una_acc, a2a_room)
una = bring("una", UNA)
x = agent_of(UNA, una, "unas")
done(UNA, "removeAgent", {"agent": x["agent"]}, "una removes an agent")
rights = held(una_acc)
tx = begun(UNA)
s, r = op(UNA, f"leave?transaction={tx}", {"member": una})
ok(s == 400 and r["error_id"] == "tx.unsupported", "case 113: nor does a member leave in one whose rights as a sponsor end (tx.unsupported)", {"status": s, "answer": r})
s, r = call("GET", f"/v1/transactions/{tx}", UNA)
ok(s == 200 and r["state"] == "aborted" and state_of(una) == "active" and held(una_acc) == rights and sees(team, UNA),
   "case 113: which aborts it, and the member stays with all rights", r)
done(UNA, "leave", {"member": una}, "case 113: without one una leaves")
_, VIC = person("vic")
vic = bring("vic", VIC)
for name, token, m, was in (("join", TOM, tom, "invited"), ("leave", VIC, vic, "active")):
    tx = begun(token)
    s, r = op(token, f"{name}?transaction={tx}", {"member": m})
    ok(s == 400 and r["error_id"] == "tx.unsupported", f"case 113: {name} writes a membership and is refused as well (tx.unsupported)", {"status": s, "answer": r})
    s, r = call("GET", f"/v1/transactions/{tx}", token)
    ok(s == 200 and r["state"] == "aborted" and state_of(m) == was, f"case 113: which aborts it, and the member is still {was}", r)
ok(sees(team, VIC) and not sees(team, TOM), "case 113: nobody gained or lost the team")
tx = begun(TOM)
s, r = op(TOM, f"leave?transaction={tx}", {"member": tom})
ok(s == 200 and state_of(tom) == "invited", "case 113: an invitation is declined in a transaction, which nobody sees yet", r)
s, r = call("POST", f"/v1/transactions/{tx}/end", TOM, {})
ok(s == 200 and state_of(tom) == "left", "case 113: until it ends", r)

# --- calls at the same moment
seen = {}


def contest(case, what, rounds):
    """Runs one round after the other without a line for each, and says what was refused how often."""
    seen.clear()
    silently(lambda: [rounds(i) for i in range(ROUNDS)])
    ok(True, f"case {case}: {what}, {ROUNDS} times")
    print(f"     refused: {seen or 'none'}")


def both(case, allowed, *calls):
    """Calls at the same moment; whoever is refused gets one of the allowed errors, without the state of an object."""
    answers = together(*calls)
    for s, r in answers:
        if s != 200:
            seen[r.get("error_id")] = seen.get(r.get("error_id"), 0) + 1
            ok(r.get("error_id") in allowed and "object" not in r.get("params", {})
               and not any("object" in x for x in r.get("params", {}).get("objects", []) if isinstance(x, dict)),
               f"case {case}: who loses gets an error of the module", r)
    return answers


def later(i, f):
    """The call a little later in most rounds, so that each of two orders comes first in some of them."""
    time.sleep(i % 20 * 0.004)
    return f()


# --- case 104: deleting against an invitation
def deleted_and_invited(i, starts):
    acc, token = account(f"{'t' if starts else 'i'}{i}", {"base:Person": {"lastName": "x"}, "base:PersonAccount": {"login": f"{'t' if starts else 'i'}{i}"}})
    if starts:
        bind = lambda: op(ADMIN, "createTeam", {"name": f"Team{i}", "memberName": "x", "account": acc})
    else:
        bind = lambda: op(KAY, "invite", {"member": kay, "name": f"i{i}", "mission": "m", "account": acc})
    a, b = together(lambda: later(i, lambda: delete(acc)), bind)
    for s, r in (a, b):
        if s != 200:
            by = f"{'deleting' if r is a[1] else 'inviting'}: {r.get('error_id')}"
            seen[by] = seen.get(by, 0) + 1
    ok((a[0] == 200) != (b[0] == 200), "case 104: of deleting and inviting one succeeds", [a, b])
    ok(a[0] == 200 or a[1].get("error_id") == "object.referenced", "case 104: who deletes learns that something points at the account", a)
    ok(b[0] == 200 or b[1].get("error_id") not in ("object.not_found", "object.deleted"), "case 104: who invites learns that the account is gone, not that an object is missing", b)
    if b[0] == 200:
        ok(ends(b[1]["member"], "account") == [acc], "case 104: the new member has its account", b)
        done(token, "leave", {"member": b[1]["member"]}, "case 104: it declines, so that the team does not fill up")


contest(104, "deleting an account and an invitation to it", lambda i: deleted_and_invited(i, False))
contest(104, "deleting an account and a team started for it", lambda i: deleted_and_invited(i, True))


# --- case 105: releasing against other calls
def parted(login):
    """An account that left the team, switched off."""
    acc, token = person(login)
    m = bring(login, token)
    done(token, "leave", {"member": m}, "it leaves")
    switch(acc)
    return acc, m, token


def released_and_invited(i):
    acc, old, token = parted(f"r{i}")
    a, b = both(105, ("a2a.changed",), lambda: later(i, lambda: release(acc)),
                lambda: op(KAY, "invite", {"member": kay, "name": f"r{i}b", "mission": "m", "account": acc}))
    ok(a[0] == b[0] == 200 and ends(old, "account") == [], "case 105: both succeed", [a, b])
    new = b[1]["member"]
    if new in [m["member"] for m in a[1]["members"]]:
        ok(state_of(new) == "left" and ends(new, "account") == [], "case 105: an invitation that came first ends as well", a)
    else:
        protected(acc, "case 105: the account is a member again", (new, *MEMBER))
        ok(ends(new, "account") == [acc], "case 105: the new member has its account", b)
        switch(acc, False)
        done(token, "leave", {"member": new}, "case 105: it declines")


def released_and_deleted(i):
    acc, old, _ = parted(f"d{i}")
    # the kernel deletes the account only when the release is through, so the release always finds it
    a, b = both(105, ("object.referenced",), lambda: later(i, lambda: release(acc)), lambda: delete(acc))
    ok(a[0] == 200, "case 105: the release succeeds", [a, b])
    if b[0] != 200:
        s, b = delete(acc)
        ok(s == 200, "case 105: deleting again", b)
    ok(ends(old, "account") == [], "case 105: the member is without it")


def released_twice(i):
    acc, old, _ = parted(f"w{i}")
    answers = both(105, ("a2a.changed",), *[lambda: release(acc)] * 2)
    ok(200 in [s for s, _ in answers] and ends(old, "account") == [], "case 105: of two releases one succeeds", answers)


def released_and_switched_on(i):
    acc, old, _ = parted(f"s{i}")
    on = lambda: call("PATCH", f"/v1/objects/{acc}", ADMIN, {"types": {"base:Account": {"deactivated": False}}})
    a, b = both(105, ("a2a.changed", "a2a.account_active"), lambda: later(i, lambda: release(acc)), on)
    ok(b[0] == 200, "case 105: switching on succeeds", b)
    ok(ends(old, "account") == ([] if a[0] == 200 else [acc]), "case 105: a refused release leaves the member its account", a)


contest(105, "releasing an account and an invitation to it", released_and_invited)
contest(105, "releasing an account and deleting it", released_and_deleted)
contest(105, "releasing an account twice", released_twice)
contest(105, "releasing an account and switching it on", released_and_switched_on)
robot = agent_of(KAY, kay, "robot")
lea_acc, LEA = person("lea")
bring("lea", LEA)
switch(lea_acc)
refused(op(ADMIN, "transferSponsor", {"agent": robot["agent"], "sponsor": lea_acc}), "a2a.bad_sponsor",
        "case 105: whoever is switched off becomes no sponsor, so releasing never meets a new agent")


# --- case 107: no error of the kernel reaches the caller
def card_and_leaving(i):
    acc, token = person(f"c{i}")
    m = bring(f"c{i}", token)
    both(107, ("a2a.changed", "a2a.card_recipient"), lambda: op(DAN, "sendCard", {"member": back, **question(f"c{i}")}), lambda: op(token, "leave", {"member": m}))
    done(token, "leave", {"member": m}, "case 107: it leaves for certain")


def two_joins(i):
    acc, token = person(f"j{i}")
    m = done(KAY, "invite", {"member": kay, "name": f"j{i}", "mission": "m", "account": acc}, "kay invites")["member"]
    a, b = both(107, ("a2a.changed",), *[lambda: op(token, "join", {"member": m})] * 2)
    ok(200 in (a[0], b[0]) and state_of(m) == "active", "case 107: of two joins one succeeds", [a, b])
    done(token, "leave", {"member": m}, "case 107: it leaves")


def request_and_removal(i):
    x = agent_of(KAY, kay, f"q{i}")
    a, b = both(107, ("a2a.changed", "a2a.agent_removed", "a2a.unknown_agent", "a2a.not_allowed", "a2a.left"),
                lambda: op(x["token"], "requestRights", {"profile": "tasks:reader", "roomId": root}), lambda: op(KAY, "removeAgent", {"agent": x["agent"]}))
    done(KAY, "removeAgent", {"agent": x["agent"]}, "case 107: removed again")
    cleared(x["account"], "case 107: so that the next one fits the limit", off=False)


def transfer_and_leaving(i):
    acc, token = person(f"n{i}")
    m = bring(f"n{i}", token)
    a, b = both(107, ("a2a.changed", "a2a.bad_sponsor", "a2a.sponsor_has_agents", "a2a.inconsistent"),
                lambda: op(ADMIN, "transferSponsor", {"agent": robot["agent"], "sponsor": acc}), lambda: op(token, "leave", {"member": m}))
    ok(200 in (a[0], b[0]), "case 107: of the transfer and the leaving at least one succeeds", [a, b])
    if a[0] == 200:
        done(ADMIN, "transferSponsor", {"agent": robot["agent"], "sponsor": kay_acc}, "case 107: it goes back to kay")
    done(token, "leave", {"member": m}, "case 107: it leaves for certain")


def code_and_transfer(i):
    to, old, token = (sue_acc, "kay", KAY) if i % 2 == 0 else (kay_acc, "sue", SUE)
    first, then = (0, i // 2) if i % 4 < 2 else (i // 2, 0)
    a, b = both(107, ("a2a.changed", "a2a.unknown_agent"), lambda: later(first, lambda: op(token, "issueCode", {"agent": robot["agent"]})),
                lambda: later(then, lambda: op(ADMIN, "transferSponsor", {"agent": robot["agent"], "sponsor": to})))
    if b[0] != 200:
        done(ADMIN, "transferSponsor", {"agent": robot["agent"], "sponsor": to}, "case 107: the transfer again")
    if a[0] == 200:
        s, _r = redeem(a[1]["code"])
        ok(s != 200, f"case 107: {old} holds no code that works after the transfer")


contest(107, "a card and the leaving of its recipient", card_and_leaving)
contest(107, "two joins", two_joins)
contest(107, "a request and the removal of the agent", request_and_removal)
contest(107, "a transfer and the leaving of the new sponsor", transfer_and_leaving)
contest(107, "a new code and the transfer of the agent", code_and_transfer)


def nobody_unbound(when):
    s, r = call("GET", "/v1/types/a2a:Member/objects?where=@a2a:unbound&limit=500", ADMIN)
    ok(s == 200 and r == [], f"case 110: {when} no member that has not left is without an account", r)


nobody_unbound("after all of it")

# --- case 99, continued: the last sponsor leaves
done(ADMIN, "transferSponsor", {"agent": robot["agent"], "sponsor": sue_acc}, "robot passes to sue")
ok("a2a:sponsorReader" in held(kay_acc), "case 99: kay reads along with removed agents")
ok("a2a:sponsor" in held(kay_acc) and sees(wish, KAY), "case 111: and the requests of one whose account is deleted")
for m in (kay, second):
    done(KAY, "leave", {"member": m}, "kay leaves")
ok("a2a:sponsorReader" not in held(kay_acc), "case 99: which ends when kay leaves", held(kay_acc))
ok("a2a:sponsor" not in held(kay_acc) and not sees(wish, KAY), "case 111: and so does that", held(kay_acc))
ok(listed(KAY)[0] == {}, "case 99: the agents are gone from the list")
refused(op(KAY, "message", {"id": asked}), "a2a.unknown_message", "case 99: and their mail")
nobody_unbound("at the very end")

print(f"\n{checks} checks passed")
