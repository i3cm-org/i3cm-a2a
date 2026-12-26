"""The move of a tenant to the module 0.6 (kernel 0.13): cases 23 to 27, 62, 76, 77, 96, 97, 108, 112 and 136
(test/CASES.md).

Usage:
  transition.py prepare BASE_URL TENANT_JSON STATE_JSON   stock with the module 0.1, on kernel 0.11
  transition.py before CHECK_JSON                         "upgrade-012" on that stock, before
  transition.py cut CHECK_JSON IN_A2A                     after the first "--apply" was killed
  transition.py sections SECTIONS FIRST APPLY_JSON        the sections of the upgrade hook
  transition.py after CHECK_JSON                          "upgrade-012" after "--apply"
  transition.py verify BASE_URL TENANT_JSON STATE_JSON    the tenant on kernel 0.13 with 0.6
  transition.py refused BASE_URL TENANT_JSON              kernel 0.12 with the module 0.6 in place
  transition.py stock BASE_URL TENANT_JSON STATE_JSON     stock with the module 0.2, on kernel 0.12
  transition.py old-tasks BASE_URL TENANT_JSON STATE_JSON that stock on 0.6, with tasks 0.6.0
  transition.py finished BASE_URL TENANT_JSON STATE_JSON  the same with the tasks module 0.6 needs
  transition.py agents BASE_URL TENANT_JSON STATE_JSON    stock with the module 0.3, on kernel 0.13
  transition.py cards BASE_URL TENANT_JSON STATE_JSON     that stock on 0.6
  transition.py parted BASE_URL TENANT_JSON STATE_JSON    stock with the module 0.4, on kernel 0.13
  transition.py release BASE_URL TENANT_JSON STATE_JSON   that stock on 0.6
  transition.py sponsored BASE_URL TENANT_JSON STATE_JSON stock with the module 0.5.1, on kernel 0.13
  transition.py reading BASE_URL TENANT_JSON STATE_JSON   that stock on 0.6

`prepare` writes STATE_JSON: accounts with their tokens, the objects, and what each account
reads. `verify` reads the same objects again with the same tokens. `stock`, `agents`, `parted` and `sponsored` write the objects as
an administrator reads them, with their versions, and the assignments. Standard library only; exits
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
    t = [x for x in ts if x.get("tenant", x.get("name")) == "it"]
    ok(len(t) == 1, "upgrade-012 names the tenant", check)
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
        ok(len(d) == 1 and d[0].get("afterSync") == "gives_nothing" and d[0].get("needsAcceptance") is False,
           "after: a2a:member is named as dropped, gives nothing and needs no acceptance", t.get("dropped"))
        ok(t.get("state") == "done", "after: the tenant is done", t)
        ok(not [a for a in t.get("attention", []) if "a2a" in str(a)], "after: nothing of a2a needs attention", t.get("attention"))
        ok(isinstance(t.get("frozenSkipped"), dict), "after: upgrade-012 reports frozenSkipped for the tenant", t)
        skipped = t["frozenSkipped"]
        a2a_skipped = {k: v for k, v in skipped.items() if str(k).startswith("a2a:") and v != 0}
        ok(a2a_skipped == {}, "case 24: the upgrade wrote nothing to frozen objects of a2a (frozenSkipped)", skipped)
    print(f"\n{checks} checks passed")
    sys.exit(0)

if MODE == "cut":
    t = tenant_of(json.load(open(sys.argv[2])))
    fields = open(sys.argv[3]).read().strip().split("|")
    ok(len(fields) == 2 and all(f.isdigit() for f in fields), "case 25: the messages in a2a counted", fields)
    in_a2a, total = int(fields[0]), int(fields[1])
    print(f"     after the cut: tenant {t.get('state')}, outstanding {t.get('outstanding')}; {in_a2a} of {total} messages still in a2a")
    ok(t.get("state") != "done", "case 25: after the cut the tenant is not done", t)
    ok(total > 0 and 0 < in_a2a, "case 25: after the cut messages still lie in a2a", fields)
    print(f"\n{checks} checks passed")
    sys.exit(0)

if MODE == "sections":
    rows = [r.split("|") for r in open(sys.argv[2]).read().split("\n") if r.strip()]
    first = int(sys.argv[3])
    at = [float(r[1]) for r in rows if len(r) > 1 and r[1]]
    steps = [b - a for a, b in zip(at, at[1:])]
    print(f"case 26: the upgrade hook ran in {len(rows)} section(s), {first} before the cut and {len(rows) - first} after")
    if steps:
        print(f"     between the starts of consecutive sections: max {max(steps):.2f} s, mean {sum(steps) / len(steps):.2f} s, "
              f"first to last start {at[-1] - at[0]:.2f} s")
        print("     per section (s): " + " ".join(f"{x:.2f}" for x in steps))

    def find(v):
        if isinstance(v, dict):
            if "syncSeconds" in v:
                return v
        for x in (v.values() if isinstance(v, dict) else v if isinstance(v, list) else []):
            f = find(x)
            if f is not None:
                return f
        return None

    e = find(json.load(open(sys.argv[4])))
    ok(e is not None, "case 26: the second --apply reports the tenant", None)
    print(f"     second --apply: sync {e.get('syncSeconds', 0):.2f} s, tenant {e.get('seconds', 0):.2f} s, sync {e.get('sync')}")
    ok(len(rows) > 1, "case 26: the upgrade hook ran in more than one section", rows)
    ok(len(rows) - first >= 1, "case 25: the second --apply continued the upgrade hook in sections of its own", rows)
    print(f"\n{checks} checks passed")
    sys.exit(0)

BASE = sys.argv[2]
ADMIN = json.load(open(sys.argv[3]))["token"]
STATE = sys.argv[4] if len(sys.argv) > 4 else None


def rooms_by_name():
    s, rooms = call("GET", "/v1/rooms", ADMIN)
    ok(s == 200, "rooms listed", rooms)
    out = {}
    for k, v in rooms.items():
        out[k] = v.get("id") if isinstance(v, dict) else v
    return out


def new_account(root, login, person=False):
    """An account with a token; gives both."""
    types = {"base:AgentAccount": {"login": login}}
    if person:
        types = {"base:Person": {"lastName": login}, "base:PersonAccount": {"login": login}}
    s, r = call("POST", "/v1/orders", ADMIN, {"ops": [{"op": "create", "ref": "a", "room": root, "types": types}]})
    ok(s == 200, f"account {login}", r)
    acc = r["created"]["a"]
    s, r = call("POST", "/v1/tokens", ADMIN, {"account": acc, "label": login, "ttl": 2})
    tok = r.get("token", {}).get("token") if isinstance(r.get("token"), dict) else r.get("token")
    ok(tok is not None, f"token for {login}", None)
    return acc, tok


def switch_off(acc, off=True):
    s, r = call("PATCH", f"/v1/objects/{acc}", ADMIN, {"types": {"base:Account": {"deactivated": off}}})
    ok(s == 200, f"an account is switched {'off' if off else 'on'}", r)


def assigned():
    """Every assignment the administrator lists, by id."""
    s, r = call("GET", "/v1/assignments", ADMIN)
    items = r if isinstance(r, list) else (r.get("items") or r.get("assignments") or []) if isinstance(r, dict) else []
    ok(s == 200 and items, "assignments listed", r)
    return {a["id"]: a for a in items}


def an_agent_comes(when, person, token, member, name):
    """What 0.3 brings is there: its room, its profiles, and an agent a person brings in. Gives the
    agent with its token, after it joined."""
    rooms = rooms_by_name()
    ok(rooms.get("a2a/agents"), f"case 76 ({when}): the room a2a/agents is there", rooms)
    s, r = call("POST", "/v1/assignments", ADMIN, {"profile": "a2a:agentHost", "carrier": person, "room": rooms["a2a"]})
    ok(s in (200, 201), f"case 76 ({when}): the profile a2a:agentHost is there", r)
    s, agent = op(token, "addAgent", {"member": member, "name": name})
    ok(s == 200, f"case 76 ({when}): a person brings an agent", None if s == 200 else agent)
    s, r = call("POST", "/v1/invitations/redeem", None, {"secret": agent.pop("code")}, headers={"X-I3cm-Request": "1"})
    ok(s == 200 and r.get("token"), f"case 76 ({when}): it redeems its code", None if s == 200 else r)
    agent["token"] = r["token"]
    s, r = op(agent["token"], "join", {"member": agent["member"]})
    ok(s == 200 and r["state"] == "active", f"case 76 ({when}): it joins", r)
    return agent


def readable(token, ids):
    """The ids the token reads: 200 reads, 403 and 404 do not; anything else (401 for a token that
    no longer works, 5xx) fails the test instead of counting as "does not read"."""
    out = []
    for i in ids:
        s, r = call("GET", f"/v1/objects/{i}", token)
        if s == 200:
            out.append(i)
        elif s not in (403, 404):
            ok(False, f"reading {i} answers 200, 403 or 404", {"status": s, "answer": r})
    return sorted(out)


def expect_reads(st, when):
    """Fixed expectations, the same before and after: bob reads \"hello\", carol does not, big43
    reads \"big\" and its 64 files."""
    acc, msg = st["accounts"], st["messages"]
    ok(readable(acc["bob"]["token"], [msg["hello"]]) == [msg["hello"]], f"case 23 ({when}): bob reads 'hello'")
    ok(readable(acc["carol"]["token"], [msg["hello"]]) == [], f"case 23 ({when}): carol does not read 'hello'")
    big = [msg["big"]] + st["files_of"]["big"]
    ok(len(st["files_of"]["big"]) == 64 and readable(acc["big43"]["token"], big) == sorted(big),
       f"case 23 ({when}): big43 reads 'big' and its 64 files", len(st["files_of"]["big"]))


def unchanged(st, case):
    """The upgrade wrote to no object of the stock and gave no new right. `tasks` 0.8 puts its mark on the
    tasks that are open, and changes nothing else at them."""
    # `rooms` and `parts` in any order; what a newer kernel adds to an answer is no change
    def essence(o, marked):
        return {"version": None if marked else o["_version"], "rooms": sorted(o["rooms"]), "frozen": o["frozen"],
                "parts": sorted(json.dumps(p, sort_keys=True) for p in o["parts"] if not (marked and p["type"] == "tasks:Open"))}
    carries = lambda o, t: any(p["type"] == t for p in o.get("parts", []))
    for i, before in st["objects"].items():
        s, o = call("GET", f"/v1/objects/{i}", ADMIN)
        marked = carries(before, "tasks:Task") and carries(o, "tasks:Open")
        if s != 200 or essence(o, marked) != essence(before, marked):
            ok(False, f"{case}: the upgrade changes no object", {"before": before, "after": o})
        if carries(before, "tasks:Task"):
            ok(marked, f"{case}: tasks marks the open task at an object of the stock", o)
    ok(True, f"{case}: the upgrade wrote to none of the {len(st['objects'])} objects of the stock")
    now = assigned()
    ours = {i: a for i, a in now.items() if a["profile"].startswith("a2a:") and i not in st["assignments"]}
    ok(set(st["assignments"]) <= set(now) and ours == {}, f"{case}: every assignment is there, and none of a2a is new", ours)


# ---------------------------------------------------------------------------------------------
if MODE == "prepare":
    s, r = call("POST", "/v1/modules/a2a/activate", ADMIN, {})
    ok(s == 200, "module 0.1 activated", r)
    root = rooms_by_name()["root"]
    accounts = {}

    def account(login, person=False):
        acc, tok = new_account(root, login, person)
        s, r = call("POST", "/v1/assignments", ADMIN, {"profile": "a2a:member", "carrier": acc})
        ok(s in (200, 201), f"a2a:member for {login}", r)
        accounts[login] = {"id": acc, "token": tok}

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

    # a member without an account (case 23, stats.orphans): the module's carrier, which its guard
    # lets write, unlinks olga's account. Member.account is required ("1") in 0.1, so the kernel
    # refuses it with cardinality.violated: 0.1 cannot leave a member without an account. Either
    # answer is checked; any other one fails.
    # the carrier: a base:Carrier whose login is "a2a:system" (kernel 0.11 lists only ids and
    # types; the object itself carries login and purpose in its parts)
    s, r = call("GET", "/v1/types/base:Carrier/objects?limit=500", ADMIN)
    items = r if isinstance(r, list) else (r.get("items") or r.get("objects") or []) if isinstance(r, dict) else []
    ok(s == 200 and items, "carriers listed", r)

    def login_of(cid):
        s, o = call("GET", f"/v1/objects/{cid}", ADMIN)
        ok(s == 200, f"carrier {cid} read", o)
        return [p.get("attributes", {}).get("login") for p in o.get("parts", []) if p.get("type") == "base:Account"]

    carrier = [x["id"] for x in items if login_of(x["id"]) == ["a2a:system"]]
    ok(len(carrier) == 1, "the carrier of a2a 0.1 found (login a2a:system)", items)
    s, t = call("POST", "/v1/tokens", ADMIN, {"account": carrier[0], "label": "orphan", "ttl": 1})
    ctok = t.get("token", {}).get("token") if isinstance(t.get("token"), dict) else t.get("token")
    ok(s in (200, 201) and ctok, "a token for the carrier", t)
    s, r = call("POST", "/v1/orders", ctok, {"ops": [{"op": "unlink", "id": members["olga"], "end": "account"}]})
    if s == 200:
        orphans = 1
        ok(True, "olga's member lost its account (unlinked by the carrier)")
    else:
        orphans = 0
        ok("cardinality.violated" in json.dumps(r), "0.1 cannot leave a member without an account: unlinking olga's "
           "account as the carrier is refused with cardinality.violated", {"status": s, "answer": r})
    print(f"     members without an account prepared: {orphans}")

    # what each account reads now
    ids = sorted(set(messages.values()))
    files_of = {}
    for subject, mid in messages.items():
        for login, a in accounts.items():
            s, r = op(a["token"], "message", {"id": mid})
            if s == 200:
                files_of[subject] = sorted(x["file_id"] for x in r.get("attachments", []) if x.get("file_id"))
                break
        ok(subject in files_of, f"0.1: somebody reads '{subject}'")
    files = sorted({f for fs in files_of.values() for f in fs})
    roster = sorted(set(teams.values()) | set(members.values()))
    reads = {}
    for login, a in accounts.items():
        reads[login] = {"messages": readable(a["token"], ids + files), "roster": readable(a["token"], roster)}
    opened = {}
    for login, a in accounts.items():
        if login in members:
            s, r = op(a["token"], "inbox", {"member": members[login], "state": "open", "limit": 100})
            opened[login] = sorted(e["delivery"] for e in r.get("entries", [])) if s == 200 else []
    st = {"accounts": accounts, "teams": teams, "members": members, "messages": messages, "files": files,
          "files_of": files_of, "reads": reads, "open": opened, "orphans": orphans}
    json.dump(st, open(STATE, "w"), indent=1)
    ok(reads["dave"]["messages"] == [], "0.1: the invited dave reads no message")
    expect_reads(st, "0.1")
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
    expect_reads(st, "0.6")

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
        ok(o is not None and a2a_room not in (o.get("rooms") or []), "case 23: an attachment of 0.1 lies no more in a2a",
           o and o.get("rooms"))

    # case 25: no assignment or group twice; case 23: the member without an account
    seen = {}
    for a in assigned().values():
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
        ok(o is not None and len(o.get("rooms") or []) == 2, f"case 25: member {login} lies in its team room and one mailbox",
           o and o.get("rooms"))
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
    ok(s == 200, "alice sends with her old token on 0.6", r)
    s, r = call("GET", f"/v1/filters/a2a:inbox/events?after={head}&wait=10", acc["bob"]["token"])
    ok(s == 200 and any(e["kind"] == "enter" for e in r.get("events", [])), "case 27: bob is woken from the new head", r)
    s, r = op(acc["gus"]["token"], "message", {"id": st["messages"]["big"]})
    ok(s == 404, "a member of another team does not read the big message", r)
    s, r = op(acc["big43"]["token"], "message", {"id": st["messages"]["big"]})
    ok(s == 200 and len(r.get("attachments", [])) == 64, "case 26: a recipient reads the big message with its 64 attachments", r)
    agent = an_agent_comes("after 0.1", acc["pat"]["id"], acc["pat"]["token"], st["members"]["pat"], "pats-agent")
    s, r = op(agent["token"], "requestRights", {"profile": "tasks:reader", "roomId": rooms["root"]})
    ok(s == 200, "case 76: its request for rights goes", r)

    # case 108: 0.1 bound messages and deliveries to accounts; the upgrade left none of these links
    eve = acc["eve"]["id"]
    switch_off(eve)
    s, r = op(ADMIN, "releaseAccount", {"account": eve})
    ok(s == 200 and [m["member"] for m in r["members"]] == [st["members"]["eve"]], "case 108: an account that left under 0.1 is released", r)
    ok(r["old_links"] == 0 and r["held_by_frozen"] == 0, "case 108: 0.1 left no link of a message or a delivery to it", r)
    s, r = call("DELETE", f"/v1/objects/{eve}", ADMIN)
    ok(s == 200, "case 108: and it is deleted", r)
    s, r = op(acc["carol"]["token"], "message", {"id": st["messages"]["eve to all"]})
    ok(s == 200 and r["sender_name"] == "eve", "case 108: its mail stays readable, with the name", r)
    print(f"\n{checks} checks passed")
    sys.exit(0)

# ---------------------------------------------------------------------------------------------
if MODE == "refused":
    s, r = call("GET", "/v1/modules", ADMIN)
    m = next((x for x in r if x.get("name") == "a2a"), None) if isinstance(r, list) else None
    # A kernel 0.12 maps the module's part before it looks at minKernel, and its hooks have one kind in
    # `on` where the transaction hook of this module has a list. So the refusal is module.bad_part, with
    # the hint for a part made for a later kernel (merged_catalog_checked in the kernel's install.rs).
    e = (m or {}).get("loadError") or {}
    ok(m is not None and m.get("loaded") is False and m.get("active") is False and e.get("error_id") == "module.bad_part"
       and "a version of the module made for kernel 0.12.6" in e.get("hint", ""),
       "case 77: a kernel 0.12 leaves the module 0.6 out, as made for a later kernel (module.bad_part)", m or r)
    print(f"\n{checks} checks passed")
    sys.exit(0)

if MODE == "stock":
    s, r = call("POST", "/v1/modules/a2a/activate", ADMIN, {})
    ok(s == 200, "module 0.2 activated", r)
    root = rooms_by_name()["root"]
    accounts = {login: dict(zip(("id", "token"), new_account(root, login, login == "pat"))) for login in ("alice", "bob", "pat")}
    token = lambda login: accounts[login]["token"]
    s, r = op(ADMIN, "createTeam", {"name": "Crew", "memberName": "alice", "account": "alice"})
    ok(s == 200, "team Crew for alice", r)
    ids, members = [r["team"]], {"alice": r["member"]}
    s, r = op(token("alice"), "join", {"member": members["alice"]})
    ok(s == 200, "alice joins", r)
    for login in ("bob", "pat"):
        s, r = op(token("alice"), "invite", {"member": members["alice"], "name": login, "mission": "m", "account": login})
        ok(s == 200, f"alice invites {login}", r)
        members[login] = r["member"]
        s, r = op(token(login), "join", {"member": r["member"]})
        ok(s == 200, f"{login} joins", r)
    for by in ("alice", "bob", "pat"):
        s, r = op(token(by), "send", {"member": members[by], "to": [], "subject": f"from {by}", "body": "x"})
        ok(s == 200, f"{by} writes to everybody else", r)
        ids.append(r["message_id"])
    for login, m in members.items():
        s, r = op(token(login), "inbox", {"member": m, "limit": 100})
        ok(s == 200 and len(r["entries"]) == 2, f"{login} has two messages", r)
        ids += [m] + [e["delivery"] for e in r["entries"]]
    objects = {}
    for i in ids:
        s, objects[i] = call("GET", f"/v1/objects/{i}", ADMIN)
        ok(s == 200, "an object of the stock read", objects[i])
    json.dump({"accounts": accounts, "members": members, "objects": objects, "assignments": assigned()}, open(STATE, "w"), indent=1)
    print(f"\n{checks} checks passed")
    sys.exit(0)

if MODE in ("old-tasks", "finished"):
    st = json.load(open(STATE))
    pat = st["accounts"]["pat"]
    if MODE == "old-tasks":
        unchanged(st, "case 76")
        s, r = op(st["accounts"]["bob"]["token"], "send", {"member": st["members"]["bob"], "to": ["alice"], "subject": "after", "body": "x"})
        ok(s == 200, "case 76: bob writes with his old token", r)
        agent = an_agent_comes("after 0.2", pat["id"], pat["token"], st["members"]["pat"], "pats-agent")
        s, r = op(agent["token"], "requestRights", {"profile": "tasks:reader", "roomId": rooms_by_name()["root"]})
        ok(s == 400 and r.get("error_id") == "path.unknown_attribute" and r.get("params", {}).get("type") == "tasks:Task"
           and r["params"].get("name") == "role", "case 76: with tasks 0.6.0 a request for rights fails (path.unknown_attribute)", {"status": s, "answer": r})
        st["agent"] = agent
        json.dump(st, open(STATE, "w"), indent=1)
    else:
        agent = st["agent"]
        s, r = op(agent["token"], "requests", {})
        ok(s == 200 and r["entries"] == [], "case 76: the failed request wrote nothing", r)
        s, r = op(agent["token"], "requestRights", {"profile": "tasks:reader", "roomId": rooms_by_name()["root"]})
        ok(s == 200, "case 76: with the tasks module it needs the request goes", r)
        s, r = op(pat["token"], "requests", {"state": "open"})
        ok(s == 200 and len(r["entries"]) == 1, "case 76: its sponsor sees it", r)
    print(f"\n{checks} checks passed")
    sys.exit(0)

if MODE == "agents":
    s, r = call("POST", "/v1/modules/a2a/activate", ADMIN, {})
    ok(s == 200, "module 0.3 activated", r)
    root = rooms_by_name()["root"]
    accounts = {login: dict(zip(("id", "token"), new_account(root, login, True))) for login in ("pat", "sue", "wes")}
    token = lambda login: accounts[login]["token"]
    s, r = call("POST", "/v1/assignments", ADMIN, {"profile": "tasks:worker", "carrier": accounts["wes"]["id"], "room": root})
    ok(s in (200, 201), "wes works on tasks", r)
    s, r = op(ADMIN, "createTeam", {"name": "Crew", "memberName": "pat", "account": "pat"})
    ok(s == 200, "team Crew for pat", r)
    ids, members = [r["team"]], {"pat": r["member"]}
    s, r = op(token("pat"), "join", {"member": members["pat"]})
    ok(s == 200, "pat joins", r)
    s, r = op(token("pat"), "invite", {"member": members["pat"], "name": "sue", "mission": "m", "account": "sue"})
    ok(s == 200, "pat invites sue", r)
    members["sue"] = r["member"]
    s, r = op(token("sue"), "join", {"member": members["sue"]})
    ok(s == 200, "sue joins", r)
    agent = an_agent_comes("on 0.3", accounts["pat"]["id"], token("pat"), members["pat"], "pats-agent")
    s, r = op(agent["token"], "requestRights", {"profile": "tasks:reader", "roomId": root})
    ok(s == 200, "it asks for a right", r)
    ids += [agent["agent"], agent["member"], r["request"], *members.values()]
    s, r = op(agent["token"], "send", {"member": agent["member"], "to": [], "subject": "hello", "body": "x"})
    ok(s == 200, "it writes to everybody else", r)
    hello = r["message_id"]
    s, r = op(token("sue"), "inbox", {"member": members["sue"], "limit": 1})
    ok(s == 200 and len(r["entries"]) == 1, "sue has the message", r)
    delivery = r["entries"][0]["delivery"]
    # an administrator: since 0.13.0-alpha.2 the kernel lets nobody attach where they do not read, as a worker here
    s, r = call("POST", "/v1/orders", ADMIN, {"ops": [
        {"op": "attach", "id": delivery, "type": "tasks:Task", "values": {"subject": "late", "status": "open"}}]})
    ok(s == 200, "0.3: an administrator puts a task on the delivery", r)
    objects = {}
    for i in [*ids, hello, delivery]:
        s, objects[i] = call("GET", f"/v1/objects/{i}", ADMIN)
        ok(s == 200, "an object of the stock read", objects[i])
    json.dump({"accounts": accounts, "members": members, "objects": objects, "assignments": assigned(), "agent": agent,
               "hello": hello, "delivery": delivery}, open(STATE, "w"), indent=1)
    print(f"\n{checks} checks passed")
    sys.exit(0)

if MODE == "cards":
    st = json.load(open(STATE))
    unchanged(st, "case 96")
    agent, members = st["agent"], st["members"]
    token = lambda login: st["accounts"][login]["token"]
    detach = [{"op": "detach", "id": st["delivery"], "type": "tasks:Task"}]
    # since 0.7.0-alpha.12 `tasks` lets only whoever may write the whole object take its task off; since
    # 0.8.0-alpha.3 a worker holds `delete` on tasks only in the rooms of `tasks`, so the kernel refuses it before (rights.denied)
    s, r = call("POST", "/v1/orders", token("wes"), {"ops": detach})
    ok(s >= 400 and r.get("error_id") == "rights.denied", "case 96: a worker does not take the task of 0.3 off the delivery (rights.denied)", r)
    s, r = call("POST", "/v1/orders", ADMIN, {"ops": detach})
    ok(s == 200, "case 96: an administrator does", r)
    s, r = op(token("pat"), "requests", {"state": "open"})
    ok(s == 200 and len(r["entries"]) == 1, "case 96: the request of 0.3 waits for its sponsor", r)
    s, r = op(token("pat"), "decide", {"request": r["entries"][0]["request"], "result": "denied"})
    ok(s == 200, "case 96: who decides it", r)
    for t, why in ((ADMIN, "a2a.read_only"), (token("wes"), "object.not_found")):
        s, r = call("POST", "/v1/orders", t, {"ops": [
            {"op": "attach", "id": st["delivery"], "type": "tasks:Task", "values": {"subject": "late", "status": "open"}}]})
        ok(s >= 400 and r.get("error_id") == why, f"case 96: and nobody puts one there any more ({why})", r)
    s, card = op(agent["token"], "sendCard", {"member": agent["member"], "to": "sue", "subject": "First", "key": "C-1", "kind": "question", "questions": [
        {"question": "Go?", "background": "All is ready.", "example": "As last week.", "options": ["yes", "no"], "recommendation": "yes"}]})
    ok(s == 200, "case 96: the agent of 0.3 sends a card with its old token", card)
    s, r = op(token("sue"), "cards", {"box": "open"})
    ok(s == 200 and [e["message_id"] for e in r["entries"]] == [card["message_id"]], "case 96: sue finds it, and the older mail is no card", r)
    s, r = op(token("pat"), "card", {"id": card["message_id"]})
    ok(s == 200 and r["state"] == "open", "case 96: the sponsor reads it with the right of 0.3", r)
    s, r = op(token("sue"), "card", {"id": card["message_id"]})
    d = r["delivery"]["id"]
    s, o = call("GET", f"/v1/objects/{d}", token("sue"))
    ok(s == 200 and any(p["type"] == "tasks:Task" for p in o["parts"]), "case 96: sue reads the task at it with the right of 0.3", o)
    s, r = op(token("sue"), "answer", {"card": card["message_id"], "answers": [{"question": "1", "choice": "yes"}]})
    ok(s == 200 and r["state"] == "answered", "case 96: and answers", r)
    print(f"\n{checks} checks passed")
    sys.exit(0)

if MODE == "parted":
    s, r = call("POST", "/v1/modules/a2a/activate", ADMIN, {})
    ok(s == 200, "module 0.4 activated", r)
    root = rooms_by_name()["root"]
    accounts = {login: dict(zip(("id", "token"), new_account(root, login, True))) for login in ("pat", "sue", "dan")}
    token = lambda login: accounts[login]["token"]
    s, r = op(ADMIN, "createTeam", {"name": "Crew", "memberName": "pat", "account": "pat"})
    ok(s == 200, "team Crew for pat", r)
    team, members = r["team"], {"pat": r["member"]}
    for login in ("pat", "sue", "dan"):
        if login != "pat":
            s, r = op(token("pat"), "invite", {"member": members["pat"], "name": login, "mission": "m", "account": login})
            ok(s == 200, f"pat invites {login}", r)
            members[login] = r["member"]
        s, r = op(token(login), "join", {"member": members[login]})
        ok(s == 200, f"{login} joins", r)
    gone = an_agent_comes("on 0.4", accounts["pat"]["id"], token("pat"), members["pat"], "gone")
    s, stays = op(token("pat"), "addAgent", {"member": members["pat"], "name": "stays"})
    ok(s == 200, "pat brings a second agent", None if s == 200 else stays)
    s, r = call("POST", "/v1/invitations/redeem", None, {"secret": stays.pop("code")}, headers={"X-I3cm-Request": "1"})
    ok(s == 200 and r.get("token"), "it redeems its code", None if s == 200 else r)
    stays["token"] = r["token"]
    s, r = op(stays["token"], "join", {"member": stays["member"]})
    ok(s == 200, "it joins", r)
    card = {"to": "sue", "subject": "First", "key": "C-1", "kind": "question", "questions": [
        {"question": "Go?", "background": "All is ready.", "example": "As last week.", "options": ["yes", "no"], "recommendation": "yes"}]}
    cards = {}
    for name, tok, m in (("gone", gone["token"], gone["member"]), ("stays", stays["token"], stays["member"]), ("dan", token("dan"), members["dan"])):
        s, r = op(tok, "sendCard", {"member": m, **card})
        ok(s == 200, f"{name} asks sue", r)
        cards[name] = r["message_id"]
    ids = [team, gone["agent"], gone["member"], stays["agent"], stays["member"], *members.values(), *cards.values()]
    for c in cards.values():
        s, r = op(token("sue"), "card", {"id": c})
        ok(s == 200, "sue reads the card", r)
        ids.append(r["delivery"]["id"])
    s, r = op(token("pat"), "removeAgent", {"agent": gone["agent"]})
    ok(s == 200, "pat removes an agent", r)
    s, r = op(token("dan"), "leave", {"member": members["dan"]})
    ok(s == 200, "dan leaves", r)
    objects = {}
    for i in ids:
        s, objects[i] = call("GET", f"/v1/objects/{i}", ADMIN)
        ok(s == 200, "an object of the stock read", objects[i])
    json.dump({"accounts": accounts, "members": members, "objects": objects, "assignments": assigned(), "cards": cards,
               "gone": gone, "stays": stays}, open(STATE, "w"), indent=1)
    print(f"\n{checks} checks passed")
    sys.exit(0)

if MODE == "release":
    st = json.load(open(STATE))
    unchanged(st, "case 97")
    gone, stays, members, cards = st["gone"], st["stays"], st["members"], st["cards"]
    token = lambda login: st["accounts"][login]["token"]
    dan = st["accounts"]["dan"]["id"]
    switch_off(dan)
    for acc, member, agent in ((gone["account"], gone["member"], gone["agent"]), (dan, members["dan"], None)):
        s, r = op(ADMIN, "releaseAccount", {"account": acc})
        ok(s == 200 and [m["member"] for m in r["members"]] == [member] and r["agent"] == agent, "case 97: an account that is gone since 0.4 is released", r)
        s, r = call("DELETE", f"/v1/objects/{acc}", ADMIN)
        ok(s == 200, "case 97: and deleted", r)
    for name in ("gone", "dan"):
        s, r = op(token("sue"), "answer", {"card": cards[name], "answers": [{"question": "1", "choice": "yes"}]})
        ok(s == 200 and [w["warning_id"] for w in r["warnings"]] == ["a2a.asker_left"], f"case 97: the card of {name} is answered, though nobody hears of it", r)
    s, r = op(token("sue"), "answer", {"card": cards["stays"], "answers": [{"question": "1", "choice": "yes"}]})
    ok(s == 200 and r["warnings"] == [], "case 97: the agent of 0.4 that stays gets its answer", r)
    s, r = op(stays["token"], "inbox", {"member": stays["member"], "limit": 10})
    ok(s == 200 and len(r["entries"]) == 1, "case 97: with its old token", r)
    s, r = op(token("pat"), "agents", {})
    ok(s == 200 and {e["name"]: e["released"] for e in r["entries"]} == {"gone": True, "stays": False}, "case 97: the sponsor still sees both agents", r)
    along = lambda: [a for a in assigned().values() if a["profile"] == "a2a:sponsorReader"
                     and (a.get("carrier") or a.get("holder")) == st["accounts"]["pat"]["id"]]
    ok(len(along()) == 2, "case 97: and reads along with both", along())
    s, r = op(ADMIN, "transferSponsor", {"agent": stays["agent"], "sponsor": st["accounts"]["sue"]["id"]})
    ok(s == 200, "case 97: the one that stays passes to sue", r)
    s, r = op(token("pat"), "leave", {"member": members["pat"]})
    ok(s == 200 and along() == [], "case 97: and pat, who leaves, reads along no more", r)
    print(f"\n{checks} checks passed")
    sys.exit(0)

if MODE == "sponsored":
    s, r = call("POST", "/v1/modules/a2a/activate", ADMIN, {})
    ok(s == 200, "module 0.5.1 activated", r)
    root = rooms_by_name()["root"]
    accounts = {login: dict(zip(("id", "token"), new_account(root, login, True))) for login in ("pat", "sue")}
    token = lambda login: accounts[login]["token"]
    s, r = op(ADMIN, "createTeam", {"name": "Crew", "memberName": "pat", "account": "pat"})
    ok(s == 200, "team Crew for pat", r)
    team, members = r["team"], {"pat": r["member"]}
    s, r = op(token("pat"), "join", {"member": members["pat"]})
    ok(s == 200, "pat joins", r)
    s, r = op(token("pat"), "invite", {"member": members["pat"], "name": "sue", "mission": "m", "account": "sue"})
    ok(s == 200, "pat invites sue", r)
    members["sue"] = r["member"]
    s, r = op(token("sue"), "join", {"member": members["sue"]})
    ok(s == 200, "sue joins", r)
    agents, requests = {}, {}
    for login in ("pat", "sue"):
        a = agents[login] = an_agent_comes("on 0.5.1", accounts[login]["id"], token(login), members[login], f"{login}s-agent")
        s, r = op(a["token"], "requestRights", {"profile": "tasks:reader", "roomId": root})
        ok(s == 200, "it asks for a right", r)
        requests[login] = r["request"]
        s, r = op(token(login), "decide", {"request": requests[login], "result": "denied"})
        ok(s == 200, f"{login} denies it", r)
        s, r = op(a["token"], "send", {"member": a["member"], "to": [login], "subject": "Hello", "body": "b"})
        ok(s == 200, "it sends a message", r)
        s, r = op(a["token"], "sendCard", {"member": a["member"], "to": login, "subject": "A choice", "key": "Q-1", "kind": "question", "questions": [
            {"question": "Which?", "background": "b", "example": "e", "options": ["yes", "no"], "recommendation": "yes"}]})
        ok(s == 200, "and a card", r)
        s, r = op(token(login), "answer", {"card": r["message_id"], "answers": [{"question": "1", "choice": "yes"}]})
        ok(s == 200, f"{login} answers it", r)
        s, r = op(token(login), "removeAgent", {"agent": a["agent"]})
        ok(s == 200, f"{login} removes the agent", r)
    s, r = op(token("pat"), "leave", {"member": members["pat"]})
    ok(s == 200, "pat leaves", r)
    for login in ("pat", "sue"):
        ok(readable(token(login), [requests[login]]) == [requests[login]], f"0.5.1: {login} reads the request of the removed agent")
    objects = {}
    for i in [team, *members.values(), *requests.values(), *(a[k] for a in agents.values() for k in ("agent", "member"))]:
        s, objects[i] = call("GET", f"/v1/objects/{i}", ADMIN)
        ok(s == 200, "an object of the stock read", objects[i])
    json.dump({"accounts": accounts, "members": members, "objects": objects, "assignments": assigned(), "requests": requests},
              open(STATE, "w"), indent=1)
    print(f"\n{checks} checks passed")
    sys.exit(0)

if MODE == "reading":
    st = json.load(open(STATE))
    unchanged(st, "case 112")
    accounts, members, requests = st["accounts"], st["members"], st["requests"]
    reads = lambda login: readable(accounts[login]["token"], [requests[login]]) == [requests[login]]
    as_sponsor = lambda login: sorted(a["profile"] for a in assigned().values() if a["profile"].startswith("a2a:sponsor")
                                      and (a.get("carrier") or a.get("holder")) == accounts[login]["id"])
    s, received = op(accounts["sue"]["token"], "inbox", {"member": members["sue"]})
    s, sent = op(accounts["sue"]["token"], "outbox", {"member": members["sue"]})
    ok(len(received["entries"]) == 2 and not any("sender_person" in e for e in received["entries"]),
       "case 136: messages from before do not say whether a person sent them", received)
    ok([(e.get("sender_person"), e.get("answers")) for e in sent["entries"]] == [(True, 1)], "case 136: but the answer to a card does", sent)
    # the upgrade ends no right by itself: who left before it goes on reading until an administrator releases the account
    ok(as_sponsor("pat") == ["a2a:sponsor"] and reads("pat"), "case 112: pat, who left under 0.5.1, still reads the request", as_sponsor("pat"))
    pat = accounts["pat"]["id"]
    switch_off(pat)
    s, r = op(ADMIN, "releaseAccount", {"account": pat})
    ok(s == 200 and [m["member"] for m in r["members"]] == [members["pat"]], "case 112: the account is released", r)
    switch_off(pat, False)
    ok(as_sponsor("pat") == [] and not reads("pat"), "case 112: switched on again, it reads the request no more", as_sponsor("pat"))
    ok(as_sponsor("sue") == ["a2a:sponsor", "a2a:sponsorReader"] and reads("sue"), "case 112: sue, who is still there, reads the other one", as_sponsor("sue"))
    s, r = op(accounts["sue"]["token"], "leave", {"member": members["sue"]})
    ok(s == 200 and as_sponsor("sue") == [] and not reads("sue"), "case 112: until sue leaves as well", r)
    print(f"\n{checks} checks passed")
    sys.exit(0)

print("unknown mode " + MODE)
sys.exit(2)
