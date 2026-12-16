"""The move of a tenant from the module 0.1 (kernel 0.11) to 0.2 (kernel 0.12): cases 23 to 27.

Usage:
  transition.py prepare BASE_URL TENANT_JSON STATE_JSON   stock with the module 0.1, on kernel 0.11
  transition.py before CHECK_JSON                         `upgrade-012` on that stock, before
  transition.py after CHECK_JSON                          `upgrade-012` after `--apply`
  transition.py verify BASE_URL TENANT_JSON STATE_JSON    the tenant on kernel 0.12 with 0.2

`prepare` writes STATE_JSON: accounts with their tokens, the objects, and what each account
reads. `verify` reads the same objects again with the same tokens. Standard library only; exits
1 at the first failed check.
"""
import json
import sys
import time
import urllib.error
import urllib.request

MODE = sys.argv[1]
checks = 0


def ok(cond, what, detail=None):
    global checks
    checks += 1
    if not cond:
        print(f"FAIL {what}: {json.dumps(detail, default=str)[:1200] if detail is not None else ''}")
        sys.exit(1)
    print(f"ok   {what}")


def _send(req):
    try:
        with urllib.request.urlopen(req, timeout=120) as r:
            text = r.read()
            ctype = r.headers.get("Content-Type", "")
            return r.status, (json.loads(text) if "json" in ctype and text else text)
    except urllib.error.HTTPError as e:
        text = e.read()
        try:
            return e.code, json.loads(text)
        except ValueError:
            return e.code, text


def call(method, path, token, body=None, raw=None, headers=None):
    data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
    h = {"Authorization": "Bearer " + token} if token else {}
    if raw is None and body is not None:
        h["Content-Type"] = "application/json"
    h.update(headers or {})
    req = urllib.request.Request(BASE + path, data=data, method=method, headers=h)
    for _ in range(60):
        status, answer = _send(req)
        if isinstance(answer, dict) and answer.get("error_id") in ("tenant.syncing", "module.upgrade_pending", "tenant.upgrade_pending"):
            time.sleep(float(answer.get("params", {}).get("retryAfter", 2)))
            continue
        return status, answer
    return status, answer


def op(token, name, params):
    return call("POST", f"/v1/modules/a2a/ops/{name}", token, params)


def tenant_of(check):
    ts = check.get("tenants", [])
    t = [x for x in ts if x.get("name") == "it"] or ts
    ok(len(t) >= 1, "upgrade-012 names the tenant", check)
    return t[0]


def member_dropped(t):
    return [d for d in t.get("dropped", []) if d.get("profile") == "a2a:member"]


def no_a2a_widened(check, t):
    lists = (check.get("partsWidened") or []) + (t.get("partsWidened") or [])
    return [p for p in lists if str(p.get("part", "")).startswith("a2a:") or str(p.get("reference", "")).startswith("a2a:")]


# ---------------------------------------------------------------------------------------------
if MODE in ("before", "after"):
    check = json.load(open(sys.argv[2]))
    t = tenant_of(check)
    ok(not check.get("modules", {}).get("notLoaded"), f"{MODE}: every module loads", check.get("modules"))
    ok(no_a2a_widened(check, t) == [], f"{MODE}: no part of a2a is widened (attachments keep @inheritsRights)", no_a2a_widened(check, t))
    d = member_dropped(t)
    if MODE == "before":
        ok(len(d) == 1 and d[0].get("afterSync") == "gives_nothing" and d[0].get("needsAcceptance") is False,
           "before: a2a:member is dropped, gives nothing after the sync and needs no acceptance", t.get("dropped"))
    else:
        ok(all(x.get("afterSync") == "gives_nothing" and x.get("needsAcceptance") is False for x in d),
           "after: a2a:member still gives nothing and needs no acceptance", t.get("dropped"))
        ok(t.get("state") == "done", "after: the tenant is done", t)
        ok(not [a for a in t.get("attention", []) if "a2a" in str(a)], "after: nothing of a2a needs attention", t.get("attention"))
        skipped = t.get("frozenSkipped") or {}
        a2a_skipped = {k: v for k, v in (skipped.items() if isinstance(skipped, dict) else []) if str(k).startswith("a2a:")}
        ok(a2a_skipped == {} or all(v == 0 for v in a2a_skipped.values()),
           "case 24: the upgrade wrote nothing to frozen objects of a2a (frozenSkipped)", skipped)
    print(f"\n{checks} checks passed")
    sys.exit(0)

BASE = sys.argv[2]
ADMIN = json.load(open(sys.argv[3]))["token"]
STATE = sys.argv[4]


def rooms_by_name():
    s, rooms = call("GET", "/v1/rooms", ADMIN)
    ok(s == 200, "rooms listed", rooms)
    out = {}
    for k, v in rooms.items():
        out[k] = v.get("id") if isinstance(v, dict) else v
    return out


def readable(token, ids):
    return sorted(i for i in ids if call("GET", f"/v1/objects/{i}", token)[0] == 200)


# ---------------------------------------------------------------------------------------------
if MODE == "prepare":
    s, r = call("POST", "/v1/modules/a2a/activate", ADMIN, {})
    ok(s == 200, "module 0.1 activated", r)
    root = rooms_by_name()["root"]
    accounts = {}

    def account(login, person=False):
        types = {"base:AgentAccount": {"login": login}}
        if person:
            types = {"base:Person": {"lastName": login}, "base:PersonAccount": {"login": login}}
        s, r = call("POST", "/v1/orders", ADMIN, {"ops": [{"op": "create", "ref": "a", "room": root, "types": types}]})
        ok(s == 200, f"account {login}", r)
        acc = r["created"]["a"]
        s, r = call("POST", "/v1/assignments", ADMIN, {"profile": "a2a:member", "carrier": acc})
        ok(s in (200, 201), f"a2a:member for {login}", r)
        s, r = call("POST", "/v1/tokens", ADMIN, {"account": acc, "label": login, "ttl": 2})
        tok = r.get("token", {}).get("token") if isinstance(r.get("token"), dict) else r.get("token")
        ok(tok is not None, f"token for {login}", r)
        accounts[login] = {"id": acc, "token": tok}
        return tok

    def upload(token, data, name):
        s, up = call("POST", f"/v1/uploads?single=1&mediaType=text/plain&filename={name}", token, raw=data,
                     headers={"Content-Type": "text/plain"})
        if s not in (200, 201):
            ok(False, f"upload {name}", up)
        return up.get("upload") or up.get("id") or up.get("handle")

    teams, members, messages = {}, {}, {}

    def team(name, first):
        s, r = op(ADMIN, "createTeam", {"name": name, "memberName": first, "mission": "m", "account": first})
        ok(s == 200, f"team {name} for {first}", r)
        teams[name] = r["team"]
        members[first] = r["member"]
        s, r = op(accounts[first]["token"], "join", {"member": r["member"]})
        ok(s == 200, f"{first} joins {name}", r)

    def invite(by, login, join=True):
        s, r = op(accounts[by]["token"], "invite", {"member": members[by], "name": login, "mission": "m", "account": login})
        if s != 200:
            ok(False, f"{by} invites {login}", r)
        members[login] = r["member"]
        if join:
            s, r = op(accounts[login]["token"], "join", {"member": r["member"]})
            if s != 200:
                ok(False, f"{login} joins", r)

    def send(by, to, subject, **kw):
        s, r = op(accounts[by]["token"], "send", {"member": members[by], "to": to, "subject": subject, **kw})
        ok(s == 200, f"{by} sends {subject}", r)
        messages[subject] = r["message_id"]
        return r["message_id"]

    for login in ["alice", "bob", "carol", "dave", "eve", "fay", "gus", "hal", "olga"]:
        account(login)
    account("pat", person=True)
    # Crew: active, invited (dave) and left (eve) members, a person
    team("Crew", "alice")
    for login in ["bob", "carol", "eve", "pat"]:
        invite("alice", login)
    invite("alice", "dave", join=False)
    # Two: a second team with several members, and olga, invited
    team("Two", "fay")
    invite("fay", "gus")
    invite("fay", "hal")
    invite("fay", "olga", join=False)

    m1 = send("alice", ["bob"], "hello", body="hi bob")
    send("bob", ["alice"], "re hello", body="thanks", inReplyTo=m1)
    send("carol", [], "file to all", body="see file", attachments=[{"name": "c.txt", "upload": upload(accounts["carol"]["token"], b"carol", "c.txt")}])
    send("alice", ["bob"], "reference", attachments=[{"name": "first", "message_id": m1},
                                                      {"name": "a.txt", "upload": upload(accounts["alice"]["token"], b"alice", "a.txt")}])
    send("eve", [], "eve to all", body="bye")
    s, r = op(accounts["eve"]["token"], "leave", {"member": members["eve"]})
    ok(s == 200, "eve leaves Crew", r)
    send("pat", ["alice"], "from pat", body="x")
    send("fay", ["gus", "hal"], "two", attachments=[{"name": "f.txt", "upload": upload(accounts["fay"]["token"], b"fay", "f.txt")}])
    s, r = op(accounts["bob"]["token"], "markHandled", {"member": members["bob"], "id": m1})
    ok(s == 200, "bob handles hello", r)

    # case 26: 64 attachments to 43 recipients (weight 2,860), moved over several sections
    big = [f"big{i}" for i in range(44)]
    for login in big:
        account(login)
    team("Big", big[0])
    for login in big[1:]:
        invite(big[0], login)
    tok0 = accounts[big[0]]["token"]
    atts = [{"name": f"b{i}.txt", "upload": upload(tok0, f"b{i}".encode(), f"b{i}.txt")} for i in range(64)]
    t0 = time.time()
    send(big[0], [], "big", body="heavy", attachments=atts)
    print(f"     0.1: the big message took {time.time() - t0:.2f} s")

    # a member without an account (case 23, stats.orphans): written as the module's carrier, which
    # an administrator can do by issuing a token for it; olga's invitation loses its account
    orphans = 0
    s, r = call("GET", "/v1/types/base:AgentAccount/objects?limit=1000", ADMIN)
    items = r if isinstance(r, list) else (r.get("items") or r.get("objects") or []) if isinstance(r, dict) else []
    ours = {a["id"] for a in accounts.values()}
    carrier = [x.get("id") for x in items if isinstance(x, dict) and x.get("id") not in ours]
    for cid in carrier:
        s, t = call("POST", "/v1/tokens", ADMIN, {"account": cid, "label": "orphan", "ttl": 1})
        ctok = t.get("token", {}).get("token") if isinstance(t, dict) and isinstance(t.get("token"), dict) else (t.get("token") if isinstance(t, dict) else None)
        if not ctok:
            continue
        s, r = call("DELETE", f"/v1/references/a2a:Member.account/{members['olga']}", ctok)
        if s in (200, 204):
            orphans = 1
            break
    print(f"     members without an account prepared: {orphans}")

    # what each account reads now
    ids = sorted(set(messages.values()))
    files = []
    for subject, mid in messages.items():
        for login, a in accounts.items():
            s, r = op(a["token"], "message", {"id": mid})
            if s == 200:
                files += [x["file_id"] for x in r.get("attachments", []) if x.get("file_id")]
                break
    files = sorted(set(files))
    roster = sorted(set(teams.values()) | set(members.values()))
    reads = {}
    for login, a in accounts.items():
        reads[login] = {"messages": readable(a["token"], ids + files), "roster": readable(a["token"], roster)}
    opened = {}
    for login, a in accounts.items():
        if login in members:
            s, r = op(a["token"], "inbox", {"member": members[login], "state": "open", "limit": 100})
            opened[login] = sorted(e["delivery"] for e in r.get("entries", [])) if s == 200 else []
    json.dump({"accounts": accounts, "teams": teams, "members": members, "messages": messages, "files": files,
               "reads": reads, "open": opened, "orphans": orphans}, open(STATE, "w"), indent=1)
    ok(reads["dave"]["messages"] == [], "0.1: the invited dave reads no message")
    print(f"\n{checks} checks passed")
    sys.exit(0)

# ---------------------------------------------------------------------------------------------
if MODE == "verify":
    st = json.load(open(STATE))
    acc = st["accounts"]
    rooms = rooms_by_name()
    a2a_room = rooms.get("a2a")
    ids = sorted(set(st["messages"].values()))
    roster = sorted(set(st["teams"].values()) | set(st["members"].values()))

    # case 23: every account reads the same messages and attachments, and no more of the roster
    for login, a in acc.items():
        now = readable(a["token"], ids + st["files"])
        if now != st["reads"][login]["messages"]:
            ok(False, f"case 23: {login} reads the same messages", {"before": st["reads"][login]["messages"], "after": now})
        r = readable(a["token"], roster)
        if not set(r) <= set(st["reads"][login]["roster"]):
            ok(False, f"case 23: {login} reads no more of teams and members", {"before": st["reads"][login]["roster"], "after": r})
    ok(True, f"case 23: {len(acc)} accounts read the same messages as before and no more of the roster")
    ok(readable(acc["dave"]["token"], [st["teams"]["Crew"]]) == [], "case 23: the invited dave no longer reads the team")
    ok(readable(acc["eve"]["token"], [st["teams"]["Crew"]]) == [], "case 23: eve, who left, no longer reads the team")
    ok(readable(acc["dave"]["token"], [st["members"]["dave"]]) == [st["members"]["dave"]], "case 23: dave reads his own member")

    def obj(i, token=ADMIN):
        s, o = call("GET", f"/v1/objects/{i}", token)
        return o if s == 200 else None

    # cases 23 and 24: nothing of a message in a2a any more, every message frozen
    sender = {"hello": "alice", "re hello": "bob", "file to all": "carol", "reference": "alice", "eve to all": "eve",
              "from pat": "pat", "two": "fay", "big": "big0"}
    for subject, mid in st["messages"].items():
        o = obj(mid, acc[sender[subject]]["token"])
        ok(o is not None and o.get("frozen") is True, f"case 24: '{subject}' is frozen", o)
        o = obj(mid) or o
        ok(a2a_room not in (o.get("rooms") or []) and len(o.get("rooms") or []) == len(set(o.get("rooms") or [])),
           f"case 23/25: '{subject}' lies no more in a2a, and in no room twice", o.get("rooms"))
    for f in st["files"]:
        o = obj(f)
        if o is not None:
            ok(a2a_room not in (o.get("rooms") or []), "case 23: an attachment of 0.1 lies no more in a2a", o.get("rooms"))

    # case 25: no assignment or group twice; case 23: the member without an account
    s, r = call("GET", "/v1/assignments", ADMIN)
    items = r if isinstance(r, list) else (r.get("items") or r.get("assignments") or []) if isinstance(r, dict) else []
    ok(s == 200 and items, "assignments listed", r)
    seen = {}
    for a in items:
        if str(a.get("profile", "")).startswith("a2a:") and a.get("profile") != "a2a:member":
            k = (a.get("profile"), a.get("room"), a.get("carrier") or a.get("holder"))
            seen[k] = seen.get(k, 0) + 1
    ok(all(v == 1 for v in seen.values()), "case 25: each assignment of a2a exists once", {str(k): v for k, v in seen.items() if v > 1})
    mailboxes = [k for k in seen if k[0] == "a2a:mailbox"]
    readers = [k for k in seen if k[0] == "a2a:teamReader"]
    ok(len(readers) == len(st["teams"]), f"case 25: one team reader assignment per team ({len(st['teams'])})", readers)
    ok(len(mailboxes) == len(st["members"]) - st["orphans"],
       f"case 23: one mailbox assignment per member with an account ({len(st['members']) - st['orphans']}), none for the {st['orphans']} without",
       len(mailboxes))
    for login, mid in st["members"].items():
        o = obj(mid)
        if o is not None:
            ok(len(o.get("rooms") or []) == 2, f"case 25: member {login} lies in its team room and one mailbox", o.get("rooms"))
    print(f"     stats.orphans is not readable through the API; prepared {st['orphans']}, checked through the assignments")

    # case 27: a watcher sets up again: head, open inbox, then on from the head
    for login, opened in st["open"].items():
        if login in ("dave", "olga", "eve"):
            continue
        s, r = op(acc[login]["token"], "inbox", {"member": st["members"][login], "state": "open", "limit": 100})
        now = sorted(e["delivery"] for e in r.get("entries", [])) if s == 200 else None
        if now != opened:
            ok(False, f"case 27: {login} finds the same open deliveries", {"before": opened, "after": now, "answer": r})
    ok(True, "case 27: every member finds its open deliveries after the upgrade")
    s, r = call("GET", "/v1/filters/a2a:inbox/events", acc["bob"]["token"])
    ok(s == 200 and "next" in r, "case 27: bob takes a new head", r)
    head = r["next"]
    s, r = op(acc["alice"]["token"], "send", {"member": st["members"]["alice"], "to": ["bob"], "subject": "after", "body": "x"})
    ok(s == 200, "alice sends with her old token on 0.2", r)
    s, r = call("GET", f"/v1/filters/a2a:inbox/events?after={head}&wait=10", acc["bob"]["token"])
    ok(s == 200 and any(e["kind"] == "enter" for e in r.get("events", [])), "case 27: bob is woken from the new head", r)
    s, r = op(acc["gus"]["token"], "message", {"id": st["messages"]["big"]})
    ok(s == 404, "a member of another team does not read the big message", r)
    s, r = op(acc["big43"]["token"], "message", {"id": st["messages"]["big"]})
    ok(s == 200 and len(r.get("attachments", [])) == 64, "case 26: a recipient reads the big message with its 64 attachments", r)
    print(f"\n{checks} checks passed")
    sys.exit(0)

print("unknown mode " + MODE)
sys.exit(2)
