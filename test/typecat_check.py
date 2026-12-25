"""The findings of the kernel's type tool for this module against the expected list.

Usage: typecat_check.py REPORT  (REPORT: the JSON of `typecat check <types> --module <repo>`)

Expected for the module a2a: no error; the warning `operation.grants_without_human` for exactly
the operations that act as its carrier without being `humanOnly` (the carrier may grant rights);
an older type tool also names the operations that only hooks run (`hookOnly`), later ones do not; the note `inheritsRights.redundant` for each part of a
message (attachment, question, answer); nothing else, in
particular no `partOf.rights_widened`. Findings of other modules (the kernel's sample modules)
are listed but not judged. Standard library only; exits 1 on a difference.
"""
import json
import sys

CARRIER_OPS = {"createTeam", "invite", "join", "leave", "send", "setSelfImage", "markHandled",
               "requestRights", "withdraw", "sendCard", "withdrawCard", "peers", "agents", "requests", "cards", "card"}
PARTS = ["a2a:Answer", "a2a:Attachment", "a2a:CardQuestion"]  # each inherits the rights of its message
HOOK_OPS = {"guard", "check", "migrate"}  # hookOnly: reported by older type tools

report = json.load(open(sys.argv[1]))
issues = report.get("issues", [])


def ours(i):
    p = i.get("params") or {}
    if p.get("module") == "a2a":
        return True
    for k in ("type", "profile", "rule", "reference", "operation"):
        v = p.get(k)
        if isinstance(v, str) and v.startswith("a2a:"):
            return True
    return "/a2a" in str(p.get("file", "")) or "i3cm/" in str(p.get("file", ""))


mine = [i for i in issues if ours(i)]
for i in issues:
    print(f"{'a2a  ' if ours(i) else 'other'} {i.get('severity')}: {i.get('error_id')} {json.dumps(i.get('params') or {})}")

failed = []
errors = [i for i in mine if i.get("severity") == "error"]
if errors:
    failed.append(f"errors: {[i['error_id'] for i in errors]}")
grants = {(i.get("params") or {}).get("operation") for i in mine if i.get("error_id") == "operation.grants_without_human"}
if grants not in (CARRIER_OPS, CARRIER_OPS | HOOK_OPS):
    failed.append(f"grants_without_human for {sorted(x for x in grants if x)}, expected {sorted(CARRIER_OPS)}, with or without {sorted(HOOK_OPS)}")
redundant = [i for i in mine if i.get("error_id") == "inheritsRights.redundant"]
if sorted(str((i.get("params") or {}).get("type")) for i in redundant) != PARTS:
    failed.append(f"inheritsRights.redundant: {[i.get('params') for i in redundant]}, expected {PARTS}, each once")
known = {"operation.grants_without_human", "inheritsRights.redundant"}
other = [i["error_id"] for i in mine if i.get("error_id") not in known and i.get("severity") != "error"]
if other:
    failed.append(f"unexpected findings: {other}")

if failed:
    for f in failed:
        print("FAIL typecat (case 81): " + f)
    sys.exit(1)
print(f"ok   typecat (case 81): {len(mine)} findings of a2a as expected, {len(issues) - len(mine)} of other modules")
