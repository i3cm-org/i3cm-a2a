"""Cards: questions and information for one person, against a running kernel: cases 82 to 94
(test/CASES.md) as far as a kernel is needed (what must be forced runs in the logic tests).

Usage: cards.py BASE_URL TENANT_JSON

TENANT_JSON is the output of "i3cm-server init-tenant <name> --development" for a tenant of its own
(the test runs the escalation of the tasks module on demand, which only a development tenant
allows). The kernel must take the test host for a proxy (I3CM_TRUSTED_PROXIES), as for agents.py.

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
# how often each pair of calls at the same moment runs (case 93)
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


pia_acc, PIA = person("pia")
quinn_acc, QUINN = person("quinn")
rob_acc, ROB = person("rob")
wes_acc, WES = person("wes")
eve_acc, EVE = person("eve")
assign("tasks:worker", wes_acc, root)
lab = done(ADMIN, "createTeam", {"name": "Lab", "memberName": "pia", "account": "pia"}, "team Lab for pia")
team, pia = lab["team"], lab["member"]
done(PIA, "join", {"member": pia}, "pia joins")


def bring(login, token):
    m = done(PIA, "invite", {"member": pia, "name": login, "mission": "m", "account": login}, f"pia invites {login}")["member"]
    done(token, "join", {"member": m}, f"{login} joins")
    return m


quinn, rob, eve = bring("quinn", QUINN), bring("rob", ROB), bring("eve", EVE)
assign("a2a:agentHost", pia_acc, a2a_room)
x = done(PIA, "addAgent", {"member": pia, "name": "bot", "mission": "asks"}, "pia brings the agent bot")
BOT = token_of(x["code"], "it redeems its code")
bot = x["member"]
done(BOT, "join", {"member": bot}, "it joins")


def question(n, **more):
    return {"question": f"Question {n}?", "background": f"Background {n}", "example": f"Example {n}",
            "options": ["yes", "no"], "recommendation": "yes", **more}


def asking(to, questions=1, **more):
    return {"member": bot, "to": to, "subject": "Discount", "body": "It is about 12 %.", "key": "ANG-12", "kind": "question",
            "rank": 60, "topics": ["offers"], "questions": [question(n + 1) for n in range(questions)], **more}


def ask(to, questions=1, **more):
    return done(BOT, "sendCard", asking(to, questions, **more), f"bot asks {to}")["message_id"]


def tell(to, **more):
    return done(BOT, "sendCard", {"member": bot, "to": to, "subject": "Done", "body": "It is done.", "key": "I-1", "kind": "info", **more},
                f"bot informs {to}")["message_id"]


def see(token, card):
    s, r = op(token, "card", {"id": card})
    if s != 200:
        ok(False, "card read", r)
    return r


def choose(card, key, choice="yes", **more):
    return {"card": card, "answers": [{"question": key, "choice": choice, **more}]}


def reply(token, member, card, body="With care", **more):
    return op(token, "send", {"member": member, "inReplyTo": card, "subject": "Re", "body": body, **more})


def boxed(token, box, **more):
    s, r = op(token, "cards", {"box": box, **more})
    if s != 200:
        ok(False, f"cards in {box}", r)
    return [e["message_id"] for e in r["entries"]]


def reached(message, token):
    s, r = op(token, "message", {"id": message})
    if s != 200:
        ok(False, "message read", r)
    return sorted(x["name"] for x in r["recipients"])


def has_task(delivery):
    return "tasks:Task" in types_of(delivery)


def in_view(token, view, oid):
    """Whether an object stands in a view that groups its entries: one level of groups, then objects."""
    def children(node):
        s, r = call("GET", f"/v1/aspects/{view}/children?limit=1000&node={urllib.request.quote(node)}", token)
        if s != 200:
            ok(False, f"view {view} listed", r)
        return r if isinstance(r, list) else r.get("entries", [])
    return any(x.get("id") == oid for group in children("") for x in children(group["node"]))


# --- cases 82 and 83: a card comes, or nothing does
s, r = call("GET", "/v1/filters/a2a:inbox/events", QUINN)
ok(s == 200 and "next" in r, "quinn waits for mail", r)
head = r["next"]
s, sent = op(BOT, "sendCard", asking("Quinn", 2))
ok(s == 200 and sent["card"] == {"key": "ANG-12", "kind": "question"} and sent["recipients"] == [{"kind": "peer", "name": "quinn"}]
   and sent["warnings"] == [], "case 82: an agent asks a person", sent)
card = sent["message_id"]
s, r = call("GET", f"/v1/filters/a2a:inbox/events?after={head}&wait=10", QUINN)
ok(s == 200 and any(e["kind"] == "enter" for e in r["events"]), "case 82: the card wakes the person", r)
r = see(QUINN, card)
delivery = r["delivery"]["id"]
ok(r["state"] == "open" and [q["key"] for q in r["questions"]] == ["1", "2"] and r["questions"][1]["example"] == "Example 2"
   and r["questions"][0]["options"] == ["yes", "no"], "case 82: with its questions in their order", r)
o = read(card)
ok(o["frozen"] is True and len(o["rooms"]) == 2, "case 82: it is frozen and lies in both mailboxes", o)
task = types_of(delivery, QUINN)["tasks:Task"]
ok(task["status"] == "open" and task["role"] == "a2a:mailbox" and task["subject"] == "Discount" and not task.get("description"),
   "case 82: its delivery is a task of the person", task)
ok(in_view(QUINN, "tasks:mine", delivery) and in_view(QUINN, "tasks:open", delivery), "case 82: which stands among the person's tasks")
ok(not in_view(PIA, "tasks:open", delivery) and not in_view(ROB, "tasks:open", delivery), "case 82: and among nobody else's")
s, r = call("GET", f"/v1/objects/{delivery}", BOT)
ok(s == 404, "case 82: the sender does not read the delivery", r)
r = done(QUINN, "message", {"id": card, "body": True}, "case 82: it reads as a message")
ok(r["body"].startswith("It is about 12 %.\n\n## 1. Question 1?") and "1. yes **(recommended)**" in r["body"] and r["card"]["kind"] == "question",
   "case 82: whose text holds the questions", r)
count = len(boxed(BOT, "sent"))
for more, field, why in (({"questions": [question(1, recommendation="Yes")]}, "recommendation", "not_an_option"),
                         ({"questions": [question(1, options=["yes"])]}, "options", "too_few"),
                         ({"questions": [question(1, example="")]}, "example", "missing"),
                         ({"questions": [question(n) for n in range(21)]}, "questions", "too_many"),
                         ({"questions": [question(1, key="a"), question(2, key="a")]}, "key", "duplicate"),
                         ({"kind": "info"}, "questions", "not_for_info"), ({"rank": 101}, "rank", "bad_format"),
                         ({"documentId": str(uuid.uuid4())}, "documentId", "document"),
                         ({"documentId": delivery}, "documentId", "document"),
                         ({"copyTo": ["quinn"]}, "copyTo", "recipient"), ({"copyTo": ["ghost"]}, "copyTo", "unknown")):
    refused(op(BOT, "sendCard", {**asking("quinn"), **more}), "a2a.bad_card", f"case 83: {field} {why}", field=field, why=why)
for to, why in (("bot", "self"), ("ghost", "unknown")):
    refused(op(BOT, "sendCard", asking(to)), "a2a.card_recipient", f"case 83: not to {to}", why=why)
refused(op(PIA, "sendCard", {**asking("bot"), "member": pia}), "a2a.card_recipient", "case 83: nobody asks an agent with a card", why="not_a_person")
refused(op(PIA, "sendCard", asking("quinn")), "a2a.not_your_member", "case 83: nor sends one as somebody else")
ok(len(boxed(BOT, "sent")) == count, "case 83: nothing of it was written")

# --- case 84: the sponsor
r = see(PIA, card)
ok(r["state"] == "open" and r["delivery"] is None and r["sponsor_reads"] == {"name": "pia"} and r["questions"][0]["background"] == "Background 1",
   "case 84: the sponsor reads the card of the agent", r)
refused(op(PIA, "answer", choose(card, "1")), "a2a.unknown_card", "case 84: but does not answer it")
ok(boxed(PIA, "open") == [], "case 84: nor finds it among their own")
refused(op(ROB, "card", {"id": card}), "a2a.unknown_card", "case 84: others in the team do not read it")

# --- cases 85 and 86: answering
refused(op(BOT, "answer", choose(card, "1")), "operation.human_only", "case 85: an agent answers no card")
refused(op(QUINN, "answer", choose(card, "1", "maybe")), "a2a.bad_answer", "case 85: only with an option of the question", question="1", why="not_an_option")
refused(op(QUINN, "answer", choose(card, "9")), "a2a.bad_answer", "case 85: only questions of the card", why="unknown_question")
s, r = call("GET", "/v1/filters/a2a:inbox/events", BOT)
head = r["next"]
r = done(QUINN, "answer", choose(card, "1", "no", text="Too much"), "case 85: one of two questions is answered")
ok(r["answered"] == ["1"] and r["open"] == ["2"] and r["state"] == "open" and has_task(delivery), "case 85: the task stays for the other", r)
s, e = call("GET", f"/v1/filters/a2a:inbox/events?after={head}&wait=10", BOT)
ok(s == 200 and any(x["kind"] == "enter" for x in e["events"]), "case 85: the answer wakes the asker", e)
r = done(BOT, "message", {"id": r["message_id"], "body": True}, "case 85: who reads it")
ok("**Choice:** no" in r["body"] and "Too much" in r["body"] and r["in_reply_to"] == card, "case 85: as a message", r)
r = done(QUINN, "answer", choose(card, "2"), "case 85: the last answer")
ok(r["state"] == "answered" and r["open"] == [] and not has_task(delivery), "case 85: takes the task off", r)
ok(types_of(delivery)["a2a:Delivery"]["state"] == "handled" and not in_view(QUINN, "tasks:mine", delivery), "case 85: the card is dealt with")
ok(boxed(QUINN, "open") == [] and boxed(QUINN, "archive") == [card] and see(BOT, card)["state"] == "answered", "case 85: and in the archive")
r = done(QUINN, "answer", choose(card, "1"), "case 85: an answer is changed")
q = see(BOT, card)["questions"][0]
ok(q["answer"]["choice"] == "yes" and q["earlier"] == 1 and q["answer"]["message_id"] == r["message_id"], "case 85: the latest counts", q)

card = ask("quinn", 2, copyTo=["rob"])
s, r = reply(QUINN, quinn, card, "", to=[])
refused((s, r), "a2a.bad_answer", "case 86: an empty message answers nothing", why="empty")
s, r = reply(QUINN, quinn, card, "What does it cost?", query=True)
ok(s == 200 and "answered" not in r and reached(r["message_id"], QUINN) == ["bot"] and see(QUINN, card)["state"] == "open",
   "case 86: who asks back writes to the asker alone and answers nothing", r)
s, r = reply(QUINN, quinn, card)
ok(s == 200 and r["answered"] == ["1", "2"] and reached(r["message_id"], QUINN) == ["bot", "rob"], "case 86: an ordinary message answers all open questions", r)
ok(done(ROB, "message", {"id": r["message_id"], "body": True}, "case 86: the reader named gets the answer")["body"] == "With care", "case 86: word for word")
refused(op(ROB, "card", {"id": card}), "a2a.unknown_card", "case 86: and not the card")
ok(not has_task(see(QUINN, card)["delivery"]["id"]), "case 86: the task is off")
refused(op(QUINN, "send", {"member": quinn, "to": ["rob"], "subject": "x", "query": True}), "a2a.bad_parameters", "case 86: no asking back without a card", field="query")

# --- case 87: replacing and withdrawing
old = ask("quinn", 2)
new = done(BOT, "sendCard", asking("quinn", 1, replaces=old), "case 87: a card takes the place of another")
ok(new["replaced"] == old and see(QUINN, old)["state"] == "replaced" and see(QUINN, old)["replaced_by"] == new["message_id"], "case 87: which says so", new)
ok(boxed(QUINN, "open") == [new["message_id"]] and not has_task(see(QUINN, old)["delivery"]["id"]), "case 87: only the new one waits")
refused(op(QUINN, "answer", choose(old, "1")), "a2a.card_replaced", "case 87: the old one takes no answer", replaced_by=new["message_id"])
refused(op(BOT, "sendCard", asking("quinn", 1, replaces=old)), "a2a.card_replaced", "case 87: nor is it replaced twice")
refused(op(BOT, "sendCard", asking("rob", 1, replaces=new["message_id"])), "a2a.card_recipient", "case 87: not for somebody else", why="differs")
refused(op(QUINN, "withdrawCard", {"card": new["message_id"]}), "a2a.unknown_card", "case 87: only the asker withdraws")
s, r = call("GET", "/v1/filters/a2a:inbox/events", QUINN)
head = r["next"]
r = done(BOT, "withdrawCard", {"card": new["message_id"], "reason": "Settled by phone"}, "case 87: the asker withdraws")
ok(see(QUINN, new["message_id"])["state"] == "withdrawn" and boxed(QUINN, "open") == [], "case 87: nothing waits any more", r)
ok(done(QUINN, "message", {"id": r["message_id"], "body": True}, "case 87: the note")["body"] == "Settled by phone", "case 87: names the reason")
s, r = call("GET", f"/v1/filters/a2a:inbox/events?after={head}&wait=2", QUINN)
ok(s == 200 and not any(e["kind"] == "enter" for e in r["events"]), "case 87: and wakes nobody", r)
refused(op(BOT, "withdrawCard", {"card": card}), "a2a.card_answered", "case 87: an answered card is not withdrawn")

# --- case 88: information
info = tell("quinn")
d = see(QUINN, info)["delivery"]
ok(see(QUINN, info)["state"] == "open" and not has_task(d["id"]), "case 88: information is no task", d)
done(QUINN, "markHandled", {"member": quinn, "id": info}, "case 88: it is marked handled")
ok(see(QUINN, info)["state"] == "handled" and see(BOT, info)["state"] is None and see(PIA, info)["state"] is None, "case 88: which only its recipient learns")

# --- case 89: a card passed on
card = ask("quinn")
done(QUINN, "send", {"member": quinn, "to": ["rob"], "subject": "look", "attachments": [{"name": "card", "message_id": card}]}, "case 89: a card is passed on")
s, r = reply(QUINN, quinn, card, "The secret answer")
ok(s == 200, "case 89: and answered", r)
q = see(ROB, card)
ok(q["state"] == "answered" and q["questions"][0]["answered"] is True and q["questions"][0]["answer"] is None and "secret" not in json.dumps(q),
   "case 89: who only got it passed on sees that, not what", q)

# --- case 90: nobody writes past the module, and the escalation goes on
card = ask("quinn")
delivery = see(QUINN, card)["delivery"]["id"]
note = done(BOT, "send", {"member": bot, "to": ["quinn"], "subject": "plain"}, "an ordinary message")["message_id"]
plain = done(QUINN, "inbox", {"member": quinn, "limit": 1}, "in the inbox")["entries"][0]["delivery"]
late = {"subject": "late", "status": "open", "due": "2020-01-01T00:00:00Z"}
for who, token in (("a worker", WES), ("an administrator", ADMIN)):
    refused(call("POST", "/v1/modules/tasks/ops/complete", token, {"id": delivery}), "tasks.status_reserved", f"case 90: {who} does not complete the task")
    refused(call("DELETE", f"/v1/objects/{delivery}/types/tasks:Task", token), "a2a.read_only", f"case 90: {who} does not take it off")
    # a worker reads only what carries a task: the kernel says so before the module's hook runs
    refused(order(token, [{"op": "attach", "id": plain, "type": "tasks:Task", "values": late}]), "object.not_found" if token == WES else "a2a.read_only",
            f"case 90: {who} puts none on a delivery")
    # with the role the module finds its tasks: without it the card would leave the open ones
    for role in (None, "a2a:sponsor"):
        refused(call("PATCH", f"/v1/objects/{delivery}", token, {"types": {"tasks:Task": {"role": role}}}), "a2a.read_only", f"case 90: {who} does not set its role to {role}")
ok(types_of(delivery)["tasks:Task"]["role"] == "a2a:mailbox", "case 90: the role stands")
# the module lets `tasks` put its mark on the task and take it off; nobody else has the right to put it on
ok("tasks:Open" in types_of(delivery), "case 90: tasks marks the task as open")
for sent, what in ((card, "a card"), (note, "a message")):
    refused(call("DELETE", f"/v1/objects/{sent}", ADMIN), "a2a.read_only", f"case 90: nobody deletes {what}")
s, r = call("DELETE", f"/v1/objects/{delivery}/types/tasks:Open", ADMIN)
ok("tasks:Open" in types_of(delivery) and has_task(delivery), "case 90: and puts the mark back when somebody takes it off", r)
# the tenant administrator holds every right below the root, also to freeze: a caller without that right
# would be refused by the kernel, before it runs the module's hook
# the kernel itself refuses, before that hook, where the mark of `tasks` hangs, which is declared @noFreeze
for what, oid, error_id in (("the delivery of a card", delivery, "object.no_freeze"), ("another delivery", plain, "a2a.read_only"), ("a member", quinn, "a2a.read_only")):
    refused(order(ADMIN, [{"op": "freeze", "id": oid}]), error_id, f"case 90: nobody freezes {what}")
    ok(not read(oid)["frozen"], f"case 90: {what} stays as it is")
refused(call("PATCH", f"/v1/objects/{delivery}", ADMIN, {"types": {"a2a:Delivery": {"state": "handled"}}}), "a2a.read_only", "case 90: nobody changes its state")
for t, values in (("a2a:Card", {"key": "x", "kind": "info", "rank": 0, "topics": []}), ("a2a:CardQuestion", {**question(1), "key": "1", "position": 0}), ("a2a:Answer", {"text": "x"})):
    refused(order(ADMIN, [{"op": "create", "ref": "x", "room": a2a_room, "types": {t: values}}]), "a2a.read_only", f"case 90: nobody creates {t}")
refused(order(ADMIN, [{"op": "attach", "id": note, "type": "a2a:Card", "values": {"key": "x", "kind": "info", "rank": 0, "topics": []}}]),
        "a2a.read_only", "case 90: nobody makes a message a card")
s, r = order(WES, [{"op": "update", "id": delivery, "types": {"tasks:Task": {"due": "2020-01-01T00:00:00Z"}}},
                   {"op": "link", "reference": "tasks:Task.escalateTo", "from": delivery, "to": wes_acc}])
ok(s == 200, "case 90: a worker sets a date long past and whom to escalate to", r)
s, r = call("POST", "/v1/modules/tasks/schedules/escalate/run", ADMIN, {})
ok(s == 200 and types_of(delivery).get("tasks:Escalation", {}).get("escalationAt"), "case 90: the escalation runs over the card", r)
refused(op(WES, "card", {"id": card}), "a2a.unknown_card", "case 90: a worker reads the task, not the card")
ok(see(QUINN, card)["state"] == "open", "case 90: which still waits")
done(QUINN, "answer", choose(card, "1"), "case 90: the person answers all the same")
ok(not has_task(delivery) and not {"tasks:Open", "tasks:Escalation"} & set(types_of(delivery)), "case 90: and the task is off with every end, and with what `tasks` hung there")

# --- case 91: the boxes
low, high, info = ask("quinn", rank=10), ask("quinn", 3, rank=80), tell("quinn", rank=20)
whole = boxed(QUINN, "open")
ok(whole == [high, info, low], "case 91: what waits, by weight", whole)
ok(sum((boxed(QUINN, "open", offset=i, limit=1) for i in range(4)), []) == whole, "case 91: also in windows")
s, r = op(QUINN, "cards", {"box": "open", "member": quinn})
ok(r["entries"][0]["open_questions"] == 3 and r["entries"][0]["team"] == {"id": team, "name": "Lab"}, "case 91: with the number of open questions", r)
refused(op(QUINN, "cards", {"box": "open", "member": rob}), "a2a.not_your_member", "case 91: only one's own")
refused(op(QUINN, "cards", {"box": "all"}), "a2a.bad_parameters", "case 91: no other box", field="box")
s, r = op(QUINN, "inbox", {"member": quinn, "limit": 1})
ok(r["entries"][0]["card"] == {"key": "I-1", "kind": "info"}, "case 91: the inbox tells cards from messages", r)

# --- case 92: who leaves
waiting = [ask("eve", 1), ask("eve", 2)]
deliveries = [see(EVE, c)["delivery"]["id"] for c in waiting]
done(EVE, "leave", {"member": eve}, "case 92: somebody leaves with open cards")
ok(not any(map(has_task, deliveries)), "case 92: no task stays")
r = see(BOT, waiting[0])
ok(r["state"] == "open" and r["recipient_left"] is True, "case 92: the asker sees why nobody answers", r)
refused(op(EVE, "answer", choose(waiting[0], "1")), "a2a.left", "case 92: who left answers no more")
r = done(BOT, "withdrawCard", {"card": waiting[0]}, "case 92: the asker withdraws")
ok(r["recipients"] == [] and [w["warning_id"] for w in r["warnings"]] == ["a2a.recipient_left"], "case 92: which reaches nobody", r)
refused(op(BOT, "sendCard", asking("eve", replaces=waiting[1])), "a2a.card_recipient", "case 92: no new question to them", why="left")

# --- case 93: calls at the same moment
LOST = ("a2a.changed", "a2a.card_answered", "a2a.card_replaced", "a2a.card_recipient", "a2a.left", "a2a.unknown_card")


def lost(answers):
    """The errors of those that did not succeed. None shows the state of an object."""
    out = [r for s, r in answers if s != 200]
    for r in out:
        ok(r.get("error_id") in LOST and "object" not in {k for x in r.get("params", {}).get("objects", []) for k in x},
           "case 93: the loser learns that something changed, and not what", r)
    return out


def both(*calls):
    """Two calls at the same moment: their answers, and how many of them lost."""
    answers = together(*calls)
    errors = lost(answers)
    for r in errors:
        seen[r["error_id"]] = seen.get(r["error_id"], 0) + 1
    return answers, len(errors)


def contest(what, rounds):
    """Runs one round after the other without a line for each, and says how often calls lost."""
    global quiet
    seen.clear()
    quiet = True
    for i in range(ROUNDS):
        rounds(i)
    quiet = False
    ok(True, f"case 93: {what}, {ROUNDS} times")
    print(f"     refused: {seen or 'none'}")


def two_answers(i):
    card = ask("quinn", 2)
    d = see(QUINN, card)["delivery"]["id"]
    _, n = both(lambda: op(QUINN, "answer", choose(card, "1")), lambda: op(QUINN, "answer", choose(card, "2")))
    keys = [q["key"] for q in see(QUINN, card)["questions"] if not q["answered"]]
    ok(len(keys) == n and has_task(d) == (n > 0), "case 93: of two answers at once none leaves a task behind", keys)
    for key in keys:
        done(QUINN, "answer", choose(card, key), "case 93: repeated")
    ok(not has_task(d), "case 93: then the task is off")


def answer_and_withdrawal(i):
    card = ask("quinn")
    d = see(QUINN, card)["delivery"]["id"]
    answers, n = both(lambda: op(QUINN, "answer", choose(card, "1")), lambda: op(BOT, "withdrawCard", {"card": card}))
    state = "answered" if answers[0][0] == 200 else "withdrawn"
    ok(n == 1 and see(QUINN, card)["state"] == state and not has_task(d), "case 93: of an answer and the withdrawal one succeeds", answers)


def two_replacements(i):
    card = ask("quinn")
    answers, n = both(*[lambda: op(BOT, "sendCard", asking("quinn", replaces=card))] * 2)
    ok(n == 1 and see(QUINN, card)["state"] == "replaced", "case 93: a card is replaced once", answers)


def newcomer(login):
    _acc, token = person(login)
    return token, bring(login, token)


def card_and_leaving(i):
    token, m = newcomer(f"sue{i}")
    (a, b), _ = both(lambda: op(BOT, "sendCard", asking(f"sue{i}")), lambda: op(token, "leave", {"member": m}))
    ok(a[0] == 200 or b[0] == 200, "case 93: of a card and the leaving of its recipient at least one succeeds", [a, b])
    if b[0] != 200:
        done(token, "leave", {"member": m}, "case 93: leaving again")
    if a[0] == 200:
        ok(not has_task(see(token, a[1]["message_id"])["delivery"]["id"]), "case 93: nobody leaves with a task")
    else:
        refused(op(BOT, "sendCard", asking(f"sue{i}")), "a2a.card_recipient", "case 93: the card repeated finds nobody")


def answer_and_leaving(i):
    token, m = newcomer(f"tom{i}")
    card = ask(f"tom{i}")
    d = see(token, card)["delivery"]["id"]
    (a, b), _ = both(lambda: op(token, "answer", choose(card, "1")), lambda: op(token, "leave", {"member": m}))
    ok(a[0] == 200 or b[0] == 200, "case 93: of an answer and the leaving at least one succeeds", [a, b])
    if b[0] != 200:
        done(token, "leave", {"member": m}, "case 93: leaving again")
    r = see(BOT, card)
    ok(r["state"] == ("answered" if a[0] == 200 else "open") and r["recipient_left"] and not has_task(d), "case 93: what was answered stands, and no task stays", r)


def crossed(i):
    """Two people act on each other's cards. The orders lock the same members in turn, so the kernel may
    refuse one with `order.retry`, which `call` repeats."""
    def card(sender, to):
        return {**asking(to), "member": sender}

    def until_done(f):
        for _ in range(20):
            s, r = f()
            if s == 200:
                return r
            seen[r.get("error_id")] = seen.get(r.get("error_id"), 0) + 1
            if r.get("error_id") != "a2a.changed":
                break
        ok(False, "case 93: each of two calls over cross goes through when it is repeated", r)

    a, b = together(lambda: until_done(lambda: op(PIA, "sendCard", card(pia, "quinn"))), lambda: until_done(lambda: op(QUINN, "sendCard", card(quinn, "pia"))))
    to_quinn, to_pia = a["message_id"], b["message_id"]
    deliveries = [see(QUINN, to_quinn)["delivery"]["id"], see(PIA, to_pia)["delivery"]["id"]]
    ok(all(map(has_task, deliveries)), "case 93: both cards wait")
    together(lambda: until_done(lambda: op(QUINN, "answer", choose(to_quinn, "1"))), lambda: until_done(lambda: op(PIA, "answer", choose(to_pia, "1"))))
    ok(see(PIA, to_quinn)["state"] == see(QUINN, to_pia)["state"] == "answered" and not any(map(has_task, deliveries)), "case 93: both are answered")


seen = {}
contest("two answers to different questions", two_answers)
contest("an answer and the withdrawal", answer_and_withdrawal)
contest("two cards in the place of one", two_replacements)
contest("a card and the leaving of its recipient", card_and_leaving)
contest("an answer and the leaving of who answers", answer_and_leaving)
contest("two people who ask and answer each other", crossed)

# --- case 94: the largest card
start = time.monotonic()
card = ask("quinn", 20)
middle = time.monotonic()
s, r = reply(QUINN, quinn, card)
print(f"     a card with 20 questions took {middle - start:.2f} s, its answer {time.monotonic() - middle:.2f} s")
ok(s == 200 and len(r["answered"]) == 20 and see(QUINN, card)["state"] == "answered", "case 94: 20 questions are asked and answered at once", r)
people = [f"load{i}" for i in range(20)]
for name in people:
    acc, tok = person(name)
    bring(name, tok)
parts = {"member": quinn, "to": people, "subject": "all", "attachments": [{"name": f"c{i}", "message_id": c} for i, c in enumerate([card, r["message_id"]])]}
refused(op(QUINN, "send", parts), "a2a.message_too_big", "case 94: questions and answers count when a card is passed on")

print(f"\n{checks} checks passed")
