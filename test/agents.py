"""Agents of a person and requests for rights, against a running kernel: cases 29 to 72 and 80
(test/CASES.md) as far as a kernel is needed (what must be forced, such as a failing step, runs in the logic tests).

Usage: agents.py BASE_URL TENANT_JSON TENANT_NAME

TENANT_JSON is the output of "i3cm-server init-tenant <name> --development" for a tenant of its own
(the test runs the escalation of the tasks module on demand, which only a development tenant
allows). The kernel must take the test host for a proxy (I3CM_TRUSTED_PROXIES): each code is
redeemed from an address of its own, so that the kernel's limit per address does not count.

  A2A_SERVER   the kernel's program, to issue a token on the command line (skipped without it)
  A2A_CLI      the program i3cm, to bring in an agent on the command line (skipped without it)

Standard library only. Exits 1 at the first failed check; what it prints holds no code and no token.
"""
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
import uuid

BASE = sys.argv[1]
TENANT = json.load(open(sys.argv[2]))
TENANT_NAME = sys.argv[3]
ADMIN = TENANT["token"]
checks = 0
addresses = 0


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


def with_cookie(token):
    """A browser session of the person who holds the token; gives a function that runs an operation in it."""
    s, inv = call("POST", "/v1/invitations", token, {})
    ok(s == 200, "a browser session is prepared", inv)
    s, r, h = send("POST", "/v1/invitations/redeem", None, {"secret": inv["secret"], "deviceName": "test"}, from_somewhere())
    ok(s == 200 and h.get("Set-Cookie"), "the browser is signed in", r)
    session = {"Cookie": h["Set-Cookie"].split(";")[0], "X-I3cm-Request": "1"}
    return lambda name, params: op(None, name, params, session)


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


pia_acc, PIA = person("pia")
quinn_acc, QUINN = person("quinn")
rob_acc, ROB = person("rob")
gina_acc, GINA = person("gina")
wes_acc, WES = person("wes")
zoe_acc, ZOE = person("zoe")
old_acc, OLD = account("old", {"base:AgentAccount": {"login": "old"}})
# gina administers the tenant as well, so she may give rights; wes works on every task
s, r = order(ADMIN, [
    {"op": "create", "ref": "m", "room": root, "types": {"base:GroupMembership": {}}},
    {"op": "link", "reference": "base:GroupMembership.group", "from": "m", "to": TENANT["admin_group"]},
    {"op": "link", "reference": "base:GroupMembership.member", "from": "m", "to": gina_acc}])
ok(s == 200, "gina becomes an administrator", r)
assign("tasks:worker", wes_acc, root)

lab = done(ADMIN, "createTeam", {"name": "Lab", "memberName": "pia", "account": "pia"}, "team Lab for pia")
team, pia = lab["team"], lab["member"]
done(PIA, "join", {"member": pia}, "pia joins")


def bring(login, token):
    m = done(PIA, "invite", {"member": pia, "name": login, "mission": "m", "account": login}, f"pia invites {login}")["member"]
    done(token, "join", {"member": m}, f"{login} joins")
    return m


quinn, rob, gina, old = bring("quinn", QUINN), bring("rob", ROB), bring("gina", GINA), bring("old", OLD)


def listed(token):
    s, r = op(token, "agents", {"limit": 100})
    if s != 200:
        ok(False, "agents listed", r)
    return {e["agent"]: e for e in r["entries"]}, r


# --- case 29: who brings agents
add = {"member": pia, "name": "bot", "mission": "helps"}
refused(op(PIA, "addAgent", add), "a2a.not_allowed", "case 29: without a2a:agentHost nobody brings an agent")
assign("a2a:founder", pia_acc, a2a_room)
refused(op(PIA, "addAgent", add), "a2a.not_allowed", "case 29: a2a:founder does not suffice")
for acc in (pia_acc, quinn_acc, rob_acc):
    assign("a2a:agentHost", acc, a2a_room)
refused(op(OLD, "addAgent", {"member": old, "name": "bot"}), "operation.human_only", "case 29: no agent account brings an agent")
browser = with_cookie(PIA)
refused(browser("addAgent", add), "agent.token_required", "case 29: not from a browser")
refused(op(PIA, "addAgent", {"member": quinn, "name": "bot"}), "a2a.not_your_member", "case 29: not for somebody else's member")
refused(op(PIA, "addAgent", {"member": pia, "name": "bad  name"}), "a2a.bad_parameters", "case 29: not under a bad name")
refused(op(PIA, "addAgent", {"member": pia, "name": "quinn"}), "a2a.name_taken", "case 29: not under a taken name")
s, r = op(PIA, "peers", {"member": pia, "limit": 100})
ok(s == 200 and sorted(e["name"] for e in r["entries"]) == ["gina", "old", "quinn", "rob"] and listed(PIA)[0] == {},
   "case 29: none of this wrote anything", r)

# --- cases 30 and 31: an agent comes
key = {"Idempotency-Key": "bot-1"}
s, bot = op(PIA, "addAgent", add, key)
ok(s == 200 and bot.get("code") and bot.get("expires") and bot["account"] and bot["member"], "case 30: pia brings an agent", bot)
refused(op(PIA, "addAgent", add, key), "idempotency.secret_result", "case 31: the answer is not given a second time")
entries, r = listed(PIA)
e = entries[bot["agent"]]
ok(list(entries) == [bot["agent"]] and r["limit"] == {"max": 20, "used": 1} and r["may"]["addAgent"] is True, "case 31: there is one agent", r)
ok(e["active"] is True and e["removed"] is False and not e.get("redeemedAt") and e["sponsor"]["name"] == "pia",
   "case 32: before redeeming it has not redeemed", e)
mailbox = e["mailbox"]
t = types_of(bot["account"])
ok(t["base:AgentAccount"].get("origin") == "module:a2a", "case 30: its account comes from the module", t)
t = types_of(bot["member"])["a2a:Member"]
ok(t["state"] == "invited" and t["slot"] == f"team:{team}:{bot['account']}", "case 30: its member is invited and holds its slot", t)
held = sorted(a["profile"] for a in assignments(bot["account"]))
ok(held == ["a2a:agentSelf", "a2a:mailbox"], "case 30: the agent holds its mailbox and its room, nothing else", held)
held = [a for a in assignments(pia_acc) if a["profile"] in ("a2a:sponsor", "a2a:sponsorReader")]
ok(len(held) == 2 and all(a["origin"] == "module:a2a" for a in held) and mailbox in [a["room"] for a in held],
   "case 30: the sponsor holds a2a:sponsor and a2a:sponsorReader", held)
refused(op(PIA, "addAgent", add), "a2a.name_taken", "case 29: a taken name names the agent to its sponsor", agent=bot["agent"])
r = refused(op(QUINN, "addAgent", {"member": quinn, "name": "bot"}), "a2a.name_taken", "case 29: it is taken for others, too")
ok("agent" not in r["params"], "case 29: who learn nothing of the agent", r)

BOT = token_of(bot["code"], "case 32: the agent redeems its code")
s, r = redeem(bot["code"])
ok(s == 401 and "token" not in r, "case 32: a code works once", r)
s, r = op(BOT, "join", {"member": bot["member"]})
ok(s == 200 and r["state"] == "active", "case 32: the agent joins", r)
s, r = op(BOT, "me", {})
ok(s == 200 and r["agent"] == {"agent": bot["agent"], "member": bot["member"]}, "case 32: me names its agent and member", r)
s, r = op(BOT, "peers", {"member": bot["member"]})
ok(s == 200 and len(r["entries"]) == 5, "case 32: it sees the team", r)
hello = done(BOT, "send", {"member": bot["member"], "to": ["quinn"], "subject": "from bot", "body": "I am here"}, "case 32: it sends")["message_id"]
note = done(QUINN, "send", {"member": quinn, "to": ["bot"], "subject": "to bot", "body": "welcome"}, "case 32: quinn writes to it")["message_id"]
s, r = op(BOT, "inbox", {"member": bot["member"]})
ok(s == 200 and [x["subject"] for x in r["entries"]] == ["to bot"], "case 32: it receives", r)
delivery = r["entries"][0]["delivery"]
e = listed(PIA)[0][bot["agent"]]
ok(e.get("redeemedAt") and e["tokens"] == 1 and e.get("tokenExpires"), "case 32: the sponsor sees that it redeemed", e)

# --- case 30 on the command line
server, cli = os.environ.get("A2A_SERVER"), os.environ.get("A2A_CLI")
if server:
    with tempfile.TemporaryDirectory() as tmp:
        path = os.path.join(tmp, "pia")
        p = subprocess.run([server, "create-token", TENANT_NAME, "pia", "--ttl", "1", "--out", path], capture_output=True, text=True)
        ok(p.returncode == 0, "case 30: the operator issues a token on the command line", {"exit": p.returncode})
        PIA_CLI = open(path).read().strip()
        ok(PIA_CLI and PIA_CLI not in p.stdout + p.stderr, "case 30: it stands in the file alone")
        done(PIA_CLI, "addAgent", {"member": pia, "name": "from-token"}, "case 30: an agent comes with that token")
        if cli:
            env = dict(os.environ, I3CM_SERVER=BASE, I3CM_TENANT=TENANT_NAME, I3CM_TOKEN_FILE=path, XDG_CONFIG_HOME=tmp)
            p = subprocess.run([cli, "op", "a2a", "addAgent", "--param", f"member={pia}", "--param", "name=from-cli"], env=env, capture_output=True, text=True)
            ok(p.returncode == 0, "case 30: i3cm op a2a addAgent", {"exit": p.returncode})
            code = json.loads(p.stdout)["code"]
            ok(code not in p.stderr, "case 30: the code goes to standard output alone")
            token_of(code, "case 30: that code gives a token")

# --- case 34: a new code
refused(op(QUINN, "issueCode", {"agent": bot["agent"]}), "a2a.unknown_agent", "case 34: no other person gets a code")
refused(op(ADMIN, "issueCode", {"agent": bot["agent"]}), "a2a.unknown_agent", "case 34: nor an administrator")
refused(op(BOT, "issueCode", {"agent": bot["agent"]}), "operation.human_only", "case 34: nor the agent")
refused(browser("issueCode", {"agent": bot["agent"]}), "agent.token_required", "case 34: nor a browser")
done(BOT, "me", {}, "case 34: the agent works on after these refusals")
first = done(PIA, "issueCode", {"agent": bot["agent"]}, "case 34: the sponsor gets a code")["code"]
s, r = op(BOT, "me", {})
ok(s == 401, "case 34: the running token ended with it", r)
second = done(PIA, "issueCode", {"agent": bot["agent"]}, "case 34: and another")["code"]
s, r = redeem(first)
ok(s >= 400 and "token" not in r, "case 34: the code before is void", r)
BOT = token_of(second, "case 34: the new code gives a token")
r = done(BOT, "me", {}, "case 34: which works")
ok(r["members"][0]["state"] == "active", "case 34: the member stayed active", r)

# --- case 35: no token outlives the one it was made with
s, r = op(PIA, "renewToken", {"agent": bot["agent"]})
ok(s in (400, 404), "case 35: there is no renewToken", r)
until = listed(PIA)[0][bot["agent"]]["tokenExpires"]
s, r = call("POST", "/v1/tokens", BOT, {"label": "longer", "ttl": 365})
e = listed(PIA)[0][bot["agent"]]
ok(e["tokenExpires"][:16] <= until[:16], "case 35: the agent cannot lengthen its access", {"before": until, "after": e["tokenExpires"], "status": s})

# --- case 37: what an agent does not do
refused(op(BOT, "createTeam", {"name": "Bots", "memberName": "bot"}), "a2a.not_allowed", "case 37: an agent starts no team")
refused(op(BOT, "addAgent", {"member": bot["member"], "name": "child"}), "operation.human_only", "case 37: it brings no agent")
refused(op(BOT, "leave", {"member": bot["member"]}), "a2a.not_allowed", "case 37: it does not leave by itself")
done(BOT, "invite", {"member": bot["member"], "name": "zoe", "mission": "m", "account": "zoe"}, "case 37: it invites a person")
other = done(ADMIN, "createTeam", {"name": "Other", "memberName": "zoe", "account": "zoe"}, "a second team, for zoe")
done(ZOE, "join", {"member": other["member"]}, "zoe joins it")
refused(op(ZOE, "invite", {"member": other["member"], "name": "bot", "mission": "m", "account": bot["account"]}), "a2a.account_not_invitable",
        "case 37: another team cannot invite an agent of the module")
refused(op(ADMIN, "createTeam", {"name": "Third", "memberName": "bot", "account": bot["account"]}), "a2a.account_not_invitable",
        "case 37: nor is a team made for it")

# --- cases 64 to 66: the sponsor reads along
s, r = call("GET", f"/v1/rooms/{mailbox}/objects?limit=1000", PIA)
seen = {x["id"] for x in r} if s == 200 else set()
ok({hello, note} <= seen and delivery not in seen, "case 64: the sponsor lists the mail of the agent, not its deliveries", r)
r = done(PIA, "message", {"id": note, "body": True}, "case 64: and reads it")
ok(r["body"] == "welcome", "case 64: with its text", r)
s, r = call("GET", f"/v1/objects/{note}", ROB)
ok(s == 404, "case 64: nobody else in the team does", r)
r = done(PIA, "inbox", {"member": pia}, "the sponsor's own inbox")
ok(r["entries"] == [], "case 64: the agent's mail is not in it", r)
s, r = call("GET", "/v1/filters/a2a:inbox/events", PIA)
ok(s == 200 and "next" in r, "the sponsor waits for mail of their own", r)
head = r["next"]
before = read(delivery, BOT)
for name, params in (("markHandled", {"id": note}), ("send", {"to": ["rob"], "subject": "x"}), ("setSelfImage", {"selfImage": "x"})):
    refused(op(PIA, name, {"member": bot["member"], **params}), "a2a.not_your_member", f"case 65: {name} is not for the sponsor")
ok(read(delivery, BOT) == before, "case 65: the delivery is unchanged, its version too")
done(ROB, "send", {"member": rob, "to": ["bot"], "subject": "again"}, "rob writes to the agent")
s, r = call("GET", f"/v1/filters/a2a:inbox/events?after={head}&wait=2", PIA)
ok(s == 200 and r["events"] == [], "case 64: which does not wake the sponsor", r)


def peer(token, member, name):
    r = done(token, "peers", {"member": member, "limit": 100}, "peers listed")
    return next((x for x in r["entries"] if x["name"] == name), None)


p = peer(ROB, rob, "bot")
ok(p["agent"] is True and p["sponsor"] == {"member": pia, "name": "pia"}, "case 66: everybody in the team sees who reads along", p)
r = done(BOT, "agents", {}, "the agent lists agents")
ok(len(r["entries"]) == 1 and r["entries"][0]["sponsor"]["name"] == "pia"
   and not {"account", "tokens", "tokenExpires", "mailbox"} & set(r["entries"][0]), "cases 66 and 72: it sees its own entry, without account and tokens", r)

# --- cases 47 to 56: requests
s, r = order(ADMIN, [{"op": "create", "ref": "t", "room": root, "types": {"tasks:Task": {"subject": "tenant task", "status": "open"}}}])
ok(s == 200, "a task of the tenant", r)
tenant_task = r["created"]["t"]


def ask(token, profile="tasks:reader", room=None, **more):
    return done(token, "requestRights", {"profile": profile, "roomId": room or root, **more}, f"the agent asks for {profile}")["request"]


def request_of(token, rid):
    s, r = op(token, "requests", {"limit": 100})
    if s != 200:
        ok(False, "requests listed", r)
    return next((x for x in r["entries"] if x["request"] == rid), None)


def in_view(token, view, oid):
    """Whether an object stands in a view that groups its entries: one level of groups, then objects."""
    def children(node):
        s, r = call("GET", f"/v1/aspects/{view}/children?limit=1000&node={urllib.request.quote(node)}", token)
        if s != 200:
            ok(False, f"view {view} listed", r)
        return r if isinstance(r, list) else r.get("entries", [])
    return any(x.get("id") == oid for group in children("") for x in children(group["node"]))


r = done(BOT, "requests", {}, "the agent lists its requests")
# (the kernel adds "_written" to every answer of an operation)
ok(r["entries"] == [] and set(r) - {"_written"} == {"entries"}, "case 72: there is none yet", r)
text = "please <script>alert(1)</script>"
req = ask(BOT, note=text)
t = types_of(req)
task = t["tasks:Task"]
ok(task["status"] == "open" and task["role"] == "a2a:sponsor" and "script" not in task["subject"] and not task.get("description")
   and "bot" in task["subject"] and t["a2a:RightsRequest"]["note"] == text, "case 47: the task names agent, profile and room and no words of the agent", t)
s, r = call("GET", f"/v1/objects/{req}", QUINN)
ok(s == 404, "case 47: nobody else reads the request", r)
ok(in_view(PIA, "tasks:mine", req) and in_view(PIA, "tasks:open", req) and in_view(PIA, "tasks:roles", req), "case 47: it stands among the sponsor's tasks")
ok(not in_view(QUINN, "tasks:open", req), "case 47: and among nobody else's")
e = request_of(PIA, req)
ok(e["state"] == "open" and e["may"]["decide"] is True and request_of(BOT, req)["may"]["withdraw"] is True, "case 47: both see it open", e)
for why, profile, room in (("a2a_profile", "a2a:founder", root), ("bad_profile", "reader", root), ("a2a_room", "tasks:worker", a2a_room),
                           ("bad_room", "tasks:worker", "root"), ("duplicate", "tasks:reader", root)):
    refused(op(BOT, "requestRights", {"profile": profile, "roomId": room}), "a2a.request_not_allowed", f"case 48: {why}", why=why)
wish = {"profile": "tasks:worker", "roomId": root}
refused(op(BOT, "requestRights", {**wish, "note": "a" + chr(7) + "b"}), "a2a.bad_parameters", "case 48: no control characters")
refused(op(BOT, "requestRights", {**wish, "note": "a" + chr(0x202E) + "b"}), "a2a.bad_parameters", "case 48: nor invisible ones that turn the text around")
refused(op(BOT, "requestRights", {**wish, "note": "x" * 2001}), "a2a.too_long", "case 48: at most 2,000 characters")
refused(op(OLD, "requestRights", wish), "a2a.not_allowed", "cases 46 and 48: not for an account without a sponsor")

# who decides; a sponsor who cannot give the right
yes, no = {"request": req, "result": "approved"}, {"request": req, "result": "denied"}
refused(op(QUINN, "decide", yes), "a2a.unknown_request", "case 53: another person does not decide")
refused(op(ADMIN, "decide", yes), "a2a.unknown_request", "case 53: nor an administrator")
refused(op(BOT, "decide", yes), "operation.human_only", "case 53: nor the agent")
r = refused(op(PIA, "decide", yes), "a2a.grant_refused", "case 50: the sponsor may not give this right")
ok(r["params"].get("kernel"), "case 50: the answer names the kernel's error", r)
ok(request_of(PIA, req)["state"] == "open" and "tasks:Task" in types_of(req), "case 50: nothing is written")
refused(op(PIA, "decide", {**no, "refused": True, "reason": "x"}), "a2a.bad_parameters", "case 51: refused takes no reason")
refused(op(PIA, "decide", {**yes, "refused": True}), "a2a.bad_parameters", "case 52: refused goes with denied")
refused(op(PIA, "decide", {**no, "reason": "x" * 2001}), "a2a.too_long", "case 52: a reason has at most 2,000 characters")
s, r = call("GET", "/v1/filters/a2a:decisions/events", BOT)
ok(s == 200 and "next" in r, "the agent waits for decisions", r)
head = r["next"]
done(PIA, "decide", {**no, "refused": True}, "case 50: the second call denies")
e = request_of(BOT, req)
ok(e["state"] == "denied" and e["reason"] == "sponsor_cannot_grant" and e["decidedAt"] and not e["assignmentId"], "case 50: the agent reads why", e)
s, r = call("GET", f"/v1/filters/a2a:decisions/events?after={head}&wait=10", BOT)
ok(s == 200 and any(x["id"] == req for x in r["events"]), "case 49: the agent is woken by the decision", r)
print(f"     a decision reaches the filter as: {[x['kind'] for x in r['events'] if x['id'] == req]}")
ok("tasks:Task" not in types_of(req) and not in_view(PIA, "tasks:mine", req), "case 52: the task is off")
refused(op(PIA, "decide", no), "a2a.request_closed", "case 53: a request is decided once")
refused(op(PIA, "revokeRights", {"request": req}), "a2a.request_closed", "case 55: nothing to end at a denied request")
req = ask(BOT, room=str(uuid.uuid4()))
refused(op(PIA, "decide", {"request": req, "result": "approved"}), "a2a.grant_refused", "case 50: nor at a room the sponsor does not read")
done(PIA, "decide", {"request": req, "result": "denied", "reason": "not now"}, "case 52: denied with a reason")
ok(request_of(BOT, req)["reason"] == "not now", "case 52: the agent reads the sponsor's words")

# withdrawing; others at the task
req = ask(BOT)
refused(op(PIA, "withdraw", {"request": req}), "a2a.unknown_request", "case 56: only the agent withdraws")
done(BOT, "withdraw", {"request": req}, "case 56: the agent withdraws")
refused(op(BOT, "withdraw", {"request": req}), "a2a.request_closed", "case 56: once")
refused(op(BOT, "requests", {"agent": str(uuid.uuid4())}), "a2a.unknown_agent", "case 56: no requests of an unknown agent")
req = ask(BOT)
for who, token in (("a worker", WES), ("an administrator", ADMIN)):
    refused(call("POST", "/v1/modules/tasks/ops/complete", token, {"id": req}), "tasks.status_reserved", f"case 54: {who} does not complete the task")
    for state in ("done", "cancelled"):
        refused(call("PATCH", f"/v1/objects/{req}", token, {"types": {"tasks:Task": {"status": state}}}), "tasks.status_reserved", f"case 54: nor sets it {state}")
# the role is the module's: with another one, or none, the request would leave the sponsor's open tasks
for who, token, role in (("a worker", WES, None), ("an administrator", ADMIN, None), ("an administrator", ADMIN, "a2a:mailbox")):
    refused(call("PATCH", f"/v1/objects/{req}", token, {"types": {"tasks:Task": {"role": role}}}), "a2a.read_only", f"case 54: {who} does not set its role to {role}")
ok(types_of(req)["tasks:Task"]["role"] == "a2a:sponsor", "case 54: the role stands")
s, r = call("POST", "/v1/modules/tasks/ops/complete", PIA, {"id": req})
ok(s >= 400, "case 54: nor does the sponsor", r)
print(f"     the sponsor completing the task gets {r.get('error_id')}")
refused(call("DELETE", f"/v1/objects/{req}/types/tasks:Task", ADMIN), "a2a.read_only", "case 54: nobody takes the task off")
refused(order(ADMIN, [{"op": "attach", "id": req, "type": "a2a:Decision", "values": {"result": "approved", "decidedAt": "2026-01-01T00:00:00Z"}}]),
        "a2a.read_only", "case 54: nobody puts a decision on")


def strangers_at(rid):
    s, r = order(WES, [{"op": "link", "reference": f"tasks:Task.{end}", "from": rid, "to": wes_acc} for end in ("editor", "escalateTo")]
                 + [{"op": "link", "reference": "tasks:Task.concerns", "from": rid, "to": tenant_task},
                    {"op": "update", "id": rid, "types": {"tasks:Task": {"due": "2020-01-01T00:00:00Z"}}}])
    ok(s == 200, "a worker sets editor, escalateTo, concerns and an old due date at the task", r)


strangers_at(req)
s, r = order(ADMIN, [{"op": "create", "ref": "t", "room": root, "types": {"tasks:Task": {"subject": "late", "status": "open", "due": "2020-01-01T00:00:00Z"}}}])
ok(s == 200, "another late task of the tenant", r)
late = r["created"]["t"]
# an administrator may put a task on other objects of the module too: one of them would stop the run for the
# tenant. Not on a delivery: a card's task belongs there (test/cards.py). Since 0.7.0-alpha.12 `tasks` refuses
# whoever may not write the whole object, and since 0.13.0-alpha.2 the kernel answers a worker, who reads only what
# carries a task, before any hook runs
for who, token, why in (("a worker", WES, "object.not_found"), ("an administrator", ADMIN, "a2a.read_only")):
    refused(order(token, [{"op": "attach", "id": delivery, "type": "tasks:Task", "values": {"subject": "late", "status": "open"}}]), why,
            f"case 69: {who} puts no task on a delivery")
carrying = {"a member": bot["member"], "a team": team}
for what, oid in carrying.items():
    attach = [{"op": "attach", "id": oid, "type": "tasks:Task", "values": {"subject": "late", "status": "open", "due": "2020-01-01T00:00:00Z"}},
              {"op": "link", "reference": "tasks:Task.assignees", "from": oid, "to": wes_acc}]
    refused(order(WES, attach), "object.not_found", f"case 69: a worker attaches none to {what}")
    s, r = order(ADMIN, attach)
    ok(s == 200, f"case 69: an administrator attaches a late task to {what}", r)
s, r = call("POST", "/v1/modules/tasks/schedules/escalate/run", ADMIN, {})
ok(s == 200, "case 69: the escalation runs", r)
# since 0.8.0-alpha.2 `tasks` records an escalation in a facet of its own instead of `escalatedAt`
ok(all(types_of(x).get("tasks:Escalation", {}).get("escalationAt") for x in (req, late)), "case 69: it escalated the request and the other task", r)
for what, oid in carrying.items():
    ok(types_of(oid, WES).get("tasks:Escalation", {}).get("escalationAt"), f"case 69: and the task of {what}", r)
    refused(call("PATCH", f"/v1/objects/{oid}", WES, {"types": {"tasks:Task": {}}}), "a2a.read_only", f"case 69: an update of {what} without attributes is refused")
    s, r = order(ADMIN, [{"op": "unlink", "id": oid, "end": "assignees", "target": wes_acc}, {"op": "detach", "id": oid, "type": "tasks:Task"}])
    ok(s == 200, f"case 69: the administrator takes the task off {what}", r)
refused(call("PATCH", f"/v1/objects/{bot['member']}", ADMIN, {"types": {"tasks:Task": {"waitingFor": "x"}, "a2a:Member": {"state": "left"}}}),
        "a2a.read_only", "case 69: nothing of the module is written along with a task")
s, r = order(WES, [{"op": "unlink", "id": req, "end": "assignees", "target": pia_acc}])
ok(s == 200, "case 54: a worker can take the sponsor off the task", r)
done(PIA, "decide", {"request": req, "result": "denied"}, "case 69: the sponsor decides all the same")
ok("tasks:Task" not in types_of(req), "case 69: the task is off with every end")

for _ in range(5):
    req = ask(BOT)
    a, b = together(lambda: op(PIA, "decide", {"request": req, "result": "denied"}), lambda: op(BOT, "withdraw", {"request": req}))
    won = [x[0] == 200 for x in (a, b)]
    lost = b if won[0] else a
    ok(sum(won) == 1 and lost[1].get("error_id") in ("a2a.request_closed", "a2a.changed")
       and "object" not in {k for x in lost[1].get("params", {}).get("objects", []) for k in x}
       and request_of(BOT, req)["state"] == ("denied" if won[0] else "withdrawn"), "case 53: of decide and withdraw at once one wins", [a, b])

# --- cases 42, 43 and 67: the sponsor changes
req1, req2 = ask(BOT), ask(BOT, "tasks:worker")
move = {"agent": bot["agent"], "sponsor": gina_acc}
refused(op(PIA, "transferSponsor", move), "a2a.unknown_agent", "case 42: a sponsor does not pass the agent on")
refused(op(BOT, "transferSponsor", move), "operation.human_only", "case 42: nor the agent")
refused(with_cookie(ADMIN)("transferSponsor", move), "agent.token_required", "case 42: nor an administrator in the browser")
for who, bad in (("an agent account", old_acc), ("nobody", str(uuid.uuid4())), ("a person invited only", zoe_acc), ("a person outside the team", wes_acc)):
    refused(op(ADMIN, "transferSponsor", {"agent": bot["agent"], "sponsor": bad}), "a2a.bad_sponsor", f"case 42: not to {who}")
ok(listed(PIA)[0][bot["agent"]]["sponsor"]["account"] == pia_acc, "case 42: pia is still the sponsor")
# one request lost its sponsor, the other has the new one already
s, r = order(WES, [{"op": "unlink", "id": req1, "end": "assignees", "target": pia_acc}])
ok(s == 200, "a worker takes the sponsor off one task", r)
# wes does not read gina's account, and a link needs that
s, r = order(ADMIN, [{"op": "link", "reference": "tasks:Task.assignees", "from": req2, "to": gina_acc}])
ok(s == 200, "an administrator assigns the other to gina as well", r)
rights = sorted(a["id"] for a in assignments(bot["account"]))
done(ADMIN, "transferSponsor", move, "case 43: an administrator passes the agent to gina")
done(BOT, "me", {}, "case 43: its token works on")
ok(sorted(a["id"] for a in assignments(bot["account"])) == rights, "case 43: it keeps every right")
ok(bot["agent"] not in listed(PIA)[0] and listed(GINA)[0][bot["agent"]]["sponsor"]["account"] == gina_acc, "case 43: gina is the sponsor")
s, r = call("GET", f"/v1/objects/{note}", PIA)
ok(s == 404, "case 67: pia no longer reads the agent's mail", r)
s, r = call("GET", f"/v1/rooms/{mailbox}/objects", PIA)
# a room lists what the caller reads by any room; the member itself lies in the team room as well
ok(s >= 400 or [x["id"] for x in r] in ([], [bot["member"]]), "case 67: nor lists its mail, only the member everybody in the team sees", r)
ok((s, r) == call("GET", f"/v1/rooms/{mailbox}/objects", OLD), "case 67: exactly what others in the team get who never wrote to it", r)
done(GINA, "message", {"id": note}, "case 67: gina reads the mail from before")
ok(peer(ROB, rob, "bot")["sponsor"]["name"] == "gina", "case 67: the team sees the new name")
for rid in (req1, req2):
    s, r = call("GET", f"/v1/objects/{rid}/ends/assignees", ADMIN)
    ok(s == 200 and [x["id"] for x in r] == [gina_acc], "case 43: gina alone is assigned to the open request, once", r)
    refused(op(PIA, "decide", {"request": rid, "result": "denied"}), "a2a.unknown_request", "case 43: pia decides no more")
version = read(bot["member"])["_version"]
done(ADMIN, "transferSponsor", move, "case 43: the same transfer again")
ok(read(bot["member"])["_version"] == version, "case 43: writes nothing")

# --- cases 49, 51 and 55: a sponsor who may give rights
s, r = call("GET", f"/v1/objects/{tenant_task}", BOT)
ok(s == 404, "before the approval the agent does not read the task of the tenant", r)
done(GINA, "decide", {"request": req1, "result": "approved"}, "case 49: gina approves")
e = request_of(GINA, req1)
ok(e["state"] == "approved" and e["effective"] is True and e["assignmentId"], "case 49: the request names the assignment", e)
s, r = call("GET", f"/v1/objects/{tenant_task}", BOT)
ok(s == 200, "case 49: the agent has the right", r)
given = next((a for a in assignments(bot["account"]) if a["id"] == e["assignmentId"]), {})
ok(given.get("profile") == "tasks:reader" and given.get("room") == root and given.get("origin") == "module:a2a", "case 49: given in an order of the module; that it was gina's right to give, case 51 shows", given)
for profile in ("base:admin", "tasks:nonsense"):
    rid = ask(BOT, profile)
    r = refused(op(GINA, "decide", {"request": rid, "result": "approved"}), "a2a.grant_refused", f"case 51: {profile}")
    print(f"     the kernel's error for {profile}: {r['params'].get('kernel')}")
    ok(request_of(BOT, rid)["state"] == "open" and "tasks:Task" in types_of(rid), "case 51: the request is open and carries its task")
    done(GINA, "decide", {"request": rid, "result": "denied", "refused": True}, "case 51: the second call denies")
refused(op(QUINN, "revokeRights", {"request": req1}), "a2a.unknown_request", "case 55: another person ends nothing")
refused(op(GINA, "revokeRights", {"request": req2}), "a2a.request_closed", "case 55: nothing to end at an open request")
done(GINA, "revokeRights", {"request": req1}, "case 55: gina ends the right")
s, r = call("GET", f"/v1/objects/{tenant_task}", BOT)
ok(s == 404 and request_of(BOT, req1)["state"] == "approved", "case 55: the agent has lost it; the request stays as it is", r)
refused(op(GINA, "revokeRights", {"request": req1}), "a2a.not_ended", "case 55: a second time")


# --- cases 38 and 46: switched off; accounts without a sponsor
def switch(acc, off):
    return call("PATCH", f"/v1/objects/{acc}", ADMIN, {"types": {"base:Account": {"deactivated": off}}})


s, r = switch(bot["account"], True)
ok(s == 200, "an administrator switches the account off", r)
e = listed(GINA)[0][bot["agent"]]
ok(e["active"] is False and e["deactivatedBy"] == "admin", "case 38: agents shows who did it", e)
refused(op(GINA, "issueCode", {"agent": bot["agent"]}), "a2a.agent_deactivated", "case 38: no code for it")
s, r = switch(bot["account"], False)
ok(s == 200, "the administrator switches it on", r)
done(BOT, "me", {}, "case 38: the token works again")
robot = done(ROB, "addAgent", {"member": rob, "name": "robot"}, "rob brings an agent")
s, r = switch(rob_acc, True)
ok(s == 200, "rob's account is switched off", r)
e = listed(ADMIN)[0][robot["agent"]]
ok(e["active"] is False and e["deactivatedBy"] == "sponsor", "case 38: the agent with it", e)
ok(peer(QUINN, quinn, "robot")["sponsor"] is None, "cases 38 and 66: the team sees it without a sponsor")
refused(switch(robot["account"], False), "agent.sponsor_inactive", "case 38: it stays off while the sponsor is off")
s, r = switch(rob_acc, False)
ok(s == 200, "rob is back", r)
r = listed(ADMIN)[1]
ok(any(e["agent"] is None and e["account"] == old_acc and e["sponsor"] is None for e in r["entries"]), "case 46: an administrator sees accounts without a sponsor", r)

# --- cases 39 to 41 and 68: leaving and removing
r = refused(op(ROB, "leave", {"member": rob}), "a2a.sponsor_has_agents", "case 41: a sponsor does not leave the team")
ok([a["name"] for a in r["params"]["agents"]] == ["robot"], "case 41: the answer names the agent", r)
refused(op(QUINN, "removeAgent", {"agent": bot["agent"]}), "a2a.unknown_agent", "case 39: nobody else removes an agent")
done(GINA, "decide", {"request": ask(BOT), "result": "approved"}, "gina approves once more")
last = ask(BOT)
strangers_at(last)
s, r = with_cookie(GINA)("removeAgent", {"agent": bot["agent"]})
ok(s == 200 and r["removed"] is True, "case 39: the sponsor removes it, also in the browser", r)
s, r = op(BOT, "me", {})
ok(s == 401, "case 39: its token ended", r)
e = listed(GINA)[0][bot["agent"]]
ok(e["removed"] is True and e["active"] is False and e["deactivatedBy"] == "module" and e["openRequests"] == 0, "case 39: it is removed for good", e)
states = [request_of(GINA, rid)["state"] for rid in (req2, last)]
ok(states == ["withdrawn", "withdrawn"] and "tasks:Task" not in types_of(last), "case 39: its open requests are withdrawn", states)
ok(any(a["profile"] == "tasks:reader" for a in assignments(bot["account"])), "case 40: a granted right stays at the account")
version = read(bot["member"])["_version"]
done(ADMIN, "removeAgent", {"agent": bot["agent"]}, "case 39: removing again")
ok(read(bot["member"])["_version"] == version, "case 39: writes nothing")
refused(op(QUINN, "send", {"member": quinn, "to": ["bot"], "subject": "x"}), "a2a.unknown_recipient", "case 39: nobody writes to it any more")
refused(op(PIA, "invite", {"member": pia, "name": "again", "mission": "m", "account": bot["account"]}), "a2a.account_not_invitable", "case 39: nor invites it")
refused(op(ADMIN, "transferSponsor", {"agent": bot["agent"], "sponsor": pia_acc}), "a2a.agent_removed", "case 42: nor passes it on")
s, r = switch(bot["account"], False)
ok(s == 200, "an administrator switches the account on again", r)
refused(op(GINA, "issueCode", {"agent": bot["agent"]}), "a2a.agent_removed", "case 40: it stays removed")
ok(any(a["profile"] == "a2a:sponsorReader" for a in assignments(gina_acc)), "case 68: the last sponsor still reads the mail")
done(GINA, "leave", {"member": gina}, "case 41: with the agent removed gina leaves")
ok(not any(a["profile"] == "a2a:sponsorReader" for a in assignments(gina_acc)), "case 68: after leaving no more")


# --- case 70: pages
def pages(token):
    s, r = call("GET", "/v1/ui/pages", token)
    ok(s == 200, "pages listed", r)
    return sorted(f"{p['level']}:{p['name']}" for p in r if p.get("module") == "a2a")


ok(pages(QUINN) == ["work:agents", "work:main"], "case 70: a host without an agent sees a2a/agents")
ok(pages(ZOE) == ["work:main"], "case 70: a member who is neither host nor sponsor does not")
ok("moduleadmin:accounts" in pages(ADMIN), "case 70: an administrator sees a2a/accounts")

# --- case 58: nobody writes past the module
for what, types in (("a2a:Agent", {"a2a:Agent": {}}), ("a2a:Hosting", {"a2a:Hosting": {}}),
                    ("a2a:RightsRequest", {"a2a:RightsRequest": {"profile": "tasks:reader", "roomId": root}})):
    refused(order(ADMIN, [{"op": "create", "ref": "x", "room": a2a_room, "types": types}]), "a2a.read_only", f"case 58: an administrator creates no {what}")
refused(call("PATCH", f"/v1/objects/{req1}", ADMIN, {"types": {"a2a:RightsRequest": {"profile": "tasks:worker"}}}), "a2a.read_only", "case 58: nor changes a request")

# --- case 80: calls at the same moment
LOST = ("a2a.changed", "a2a.bad_sponsor", "a2a.agent_removed", "a2a.sponsor_has_agents", "a2a.inconsistent", "a2a.left", "a2a.not_joined")
for i in range(3):
    acc, tok = person(f"sue{i}")
    m = bring(f"sue{i}", tok)
    a, b = together(lambda: op(ADMIN, "transferSponsor", {"agent": robot["agent"], "sponsor": acc}), lambda: op(tok, "leave", {"member": m}))
    errors = [x[1].get("error_id") for x in (a, b) if x[0] != 200]
    ok(len(errors) == 1 and errors[0] in LOST, "case 80: of transferSponsor and the leaving of the new sponsor one succeeds", [a, b])
    e = listed(ADMIN)[0][robot["agent"]]
    ok(e["sponsor"]["member"], "case 80: the sponsor is an active member of the team", e)
for i in range(3):
    x = done(PIA, "addAgent", {"member": pia, "name": f"race{i}"}, "pia brings an agent")
    tok = token_of(x["code"], "it redeems")
    done(tok, "join", {"member": x["member"]}, "it joins")
    a, b = together(lambda: op(tok, "requestRights", {"profile": "tasks:reader", "roomId": root}), lambda: op(PIA, "removeAgent", {"agent": x["agent"]}))
    ok(b[0] == 200 or b[1].get("error_id") in LOST, "case 80: removeAgent against requestRights", [a, b])
    done(PIA, "removeAgent", {"agent": x["agent"]}, "case 80: a second removeAgent")
    r = done(PIA, "requests", {"agent": x["agent"], "state": "open"}, "its open requests")
    ok(r["entries"] == [], "case 80: no request is left open", r)

# --- case 36: at most 20 agents for one person
second = done(PIA, "createTeam", {"name": "Pias", "memberName": "pia"}, "pia starts a team of her own")["member"]
used = listed(PIA)[1]["limit"]["used"]
while used < 19:
    used += 1
    done(PIA, "addAgent", {"member": pia if used % 2 else second, "name": f"load{used}"}, f"case 36: agent {used}")
a, b = together(lambda: op(PIA, "addAgent", {"member": pia, "name": "twenty-a"}), lambda: op(PIA, "addAgent", {"member": second, "name": "twenty-b"}))
errors = [x[1].get("error_id") for x in (a, b) if x[0] != 200]
ok(len(errors) == 1 and errors[0] in ("a2a.agent_limit", "agent.module_limit"), "case 36: of two at once after 19 one succeeds", [a, b])
more = {"member": pia, "name": "one-more"}
refused(op(PIA, "addAgent", more), "a2a.agent_limit", "case 36: the 21st is refused", max=20, used=20)
r = listed(PIA)[1]
ok(r["limit"] == {"max": 20, "used": 20} and r["may"]["addAgent"] is False, "case 36: agents says so", r["limit"])
gone, moved = [e["agent"] for e in r["entries"] if e["name"].startswith("load") and e["team"] == team][:2]
done(PIA, "removeAgent", {"agent": gone}, "case 36: one is removed")
refused(op(PIA, "addAgent", more), "a2a.agent_limit", "case 36: a removed agent counts")
done(ADMIN, "transferSponsor", {"agent": moved, "sponsor": quinn_acc}, "case 36: one passes to quinn")
done(PIA, "addAgent", more, "case 36: then there is room for one")
r = done(ADMIN, "agents", {"offset": 2, "limit": 3}, "case 72: an administrator reads all agents in windows")
ok(len(r["entries"]) == 3, "case 72: a window holds what was asked for", r)

print(f"\n{checks} checks passed")
