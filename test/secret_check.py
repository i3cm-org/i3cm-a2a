"""Collects the codes and tokens a test uses and looks for them where they must not stand.

Usage:
  secret_check.py run SECRETS SCRIPT ARG...   runs a test script and adds to SECRETS what it used
  secret_check.py check SECRETS FILE...       fails if one of them stands in a file ("-": input)

"run" runs the script in this process, unchanged, and looks at its HTTP requests and answers: the
tokens it sends, and every token, code and secret in a JSON body. An upload token is none of them:
it opens nothing but one upload. SECRETS is readable for its owner only; whoever calls this removes
it. What "check" prints names the file and the kind of the value, never the value. Standard library
only.
"""
import json
import os
import re
import runpy
import sys
import urllib.request

KINDS = ("token", "code", "secret")
VALUE = re.compile(r"[A-Za-z0-9_.~+/=-]{20,}")


def values(v, kind=None):
    """Every value below a key named in KINDS, with that name."""
    if isinstance(v, dict):
        for k, x in v.items():
            yield from values(x, k if k in KINDS else None if isinstance(x, str) else kind)
    elif isinstance(v, list):
        for x in v:
            yield from values(x, kind)
    elif kind and isinstance(v, str) and VALUE.fullmatch(v):
        yield kind, v


def in_json(text):
    try:
        return set(values(json.loads(text)))
    except (TypeError, ValueError):
        return set()


def run(secrets, script, args):
    found, urlopen = set(), urllib.request.urlopen

    def watched(req, *a, **kw):
        if not isinstance(req, urllib.request.Request):
            return urlopen(req, *a, **kw)
        bearer = (req.get_header("Authorization") or "").removeprefix("Bearer ")
        if VALUE.fullmatch(bearer):
            found.add(("token", bearer))
        found.update(in_json(req.data))
        answer = urlopen(req, *a, **kw)
        if "/upload-tokens" not in req.full_url:
            cookie = re.search(r"i3cm_device=([^;]+)", answer.headers.get("Set-Cookie") or "")
            if cookie:
                found.add(("token", cookie.group(1)))
            read = answer.read

            def reading(*n):
                text = read(*n)
                found.update(in_json(text))
                return text

            answer.read = reading
        return answer

    urllib.request.urlopen = watched
    sys.argv = [script, *args]
    try:
        runpy.run_path(script, run_name="__main__")
    finally:
        with os.fdopen(os.open(secrets, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600), "w") as f:
            f.writelines(f"{kind} {value}\n" for kind, value in sorted(found))


def check(secrets, files):
    known = {}
    for line in open(secrets):
        kind, value = line.split()
        known[value.encode()] = kind
    if not known:
        print("FAIL no code and no token was collected")
        return 1
    any_of = re.compile(b"|".join(re.escape(v) for v in known))
    bad = 0
    for name in files:
        kinds, size = {}, 0
        with sys.stdin.buffer if name == "-" else open(name, "rb") as f:
            for line in f:
                size += len(line)
                for hit in any_of.findall(line):
                    kinds[known[hit]] = kinds.get(known[hit], 0) + 1
        what = "the input" if name == "-" else os.path.basename(name)
        if size == 0:
            print(f"FAIL {what} is empty: nothing was checked")
            bad = 1
        elif kinds:
            print(f"FAIL {what} holds " + ", ".join(f"a {k} ({n} times)" for k, n in sorted(kinds.items())))
            bad = 1
        else:
            print(f"ok   {what} ({size} bytes) holds none of the {len(known)} codes and tokens used")
    return bad


if __name__ == "__main__":
    mode, secrets, *rest = sys.argv[1:]
    if mode == "run":
        run(secrets, rest[0], rest[1:])
    else:
        sys.exit(check(secrets, rest))
