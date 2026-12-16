#!/bin/sh
# The move of a tenant from the module 0.1 on kernel 0.11 to the module 0.2 on kernel 0.12
# (cases 23 to 27), with prebuilt programs only (test/prebuild.sh): nothing is compiled here.
#
#   PREBUILT=<dir> sh test/transition.sh
#
# 1. starts the old kernel (old/i3cm-server, kernel 0.11.3) with the module 0.1.0 in a fresh
#    tenant and builds a stock: two teams with active, invited and departed members, a person,
#    replies, files, references, a member without an account, and a message with 64 attachments
#    to 43 recipients (test/transition.py prepare);
# 2. stops it, installs the module 0.2 and runs the new kernel's `upgrade-012` (check);
# 3. starts `upgrade-012 --apply` and kills it after ABORT_AFTER seconds, then runs it again to the
#    end (an interrupted upgrade continues where it stopped);
# 4. runs `upgrade-012` again and starts the new server;
# 5. compares what every account reads, rooms, assignments, freezing and the watcher
#    (test/transition.py verify).
#
# Needs python3 and curl, and docker unless DATABASE_URL names an empty database for this test.
#
#   PREBUILT      directory written by test/prebuild.sh (required)
#   DATABASE_URL  an empty PostgreSQL database for this test only (default: a container)
#   ABORT_AFTER   seconds after which the first `--apply` is killed (default 2)
#   PORT, PG_PORT ports on 127.0.0.1 (configurable defaults 18814, 18815)
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
[ -n "${PREBUILT:-}" ] || { echo "PREBUILT names the output of test/prebuild.sh" >&2; exit 2; }
pre=$(cd "$PREBUILT" && pwd)
port=${PORT:-18814}
pg_port=${PG_PORT:-18815}
abort_after=${ABORT_AFTER:-2}
work=$here/test/.work/transition
rm -rf "$work"
mkdir -p "$work/modules" "$work/data"
. "$here/test/lib.sh"
cat "$pre/versions.txt"

trap cleanup EXIT INT TERM
start_pg
export I3CM_MODULES_DIR="$work/modules"
export I3CM_DATA_DIR="$work/data"
export I3CM_ALLOW_DEVELOPMENT=true
url="http://127.0.0.1:$port"
status=0

# 1. the stock, on the old kernel with the module 0.1.0
export I3CM_CATALOG="$pre/old/catalog.json"
cp "$pre/old/a2a.wasm" "$work/modules/a2a.wasm"
"$pre/old/i3cm-server" init-tenant it > "$work/tenant.json"
start_server "$pre/old/i3cm-server" "$work/server-old.log"
python3 "$here/test/transition.py" prepare "$url" "$work/tenant.json" "$work/state.json" || status=$?
stop_server
[ $status -eq 0 ] || { tail -40 "$work/server-old.log" >&2; exit $status; }

# 2. the new kernel and the module 0.2: what upgrade-012 says before
export I3CM_CATALOG="$pre/new/catalog.json"
cp "$pre/a2a.wasm" "$work/modules/a2a.wasm"
new=$pre/new/i3cm-server
"$new" upgrade-012 > "$work/check-before.json" 2> "$work/check-before.log" || true
python3 "$here/test/transition.py" before "$work/check-before.json"

# 3. --apply, cut off, then again to the end
"$new" upgrade-012 --apply > "$work/apply-1.json" 2> "$work/apply-1.log" &
apply_pid=$!
sleep "$abort_after"
if kill -9 "$apply_pid" 2>/dev/null; then
  echo "case 25: the first --apply was cut off after $abort_after s"
else
  echo "case 25: the first --apply ended within $abort_after s; nothing was cut off (lower ABORT_AFTER)"
fi
wait "$apply_pid" 2>/dev/null || true
"$new" upgrade-012 > "$work/check-cut.json" 2>/dev/null || true
python3 -c 'import json,sys; c=json.load(open(sys.argv[1])); t=[x for x in c.get("tenants",[]) if x.get("name")=="it"]; print("     after the cut:", "startPending", c.get("startPending"), "tenant", t[0].get("state") if t else None, t[0].get("outstanding") if t else None)' "$work/check-cut.json" || true
"$new" upgrade-012 --apply > "$work/apply-2.json" 2> "$work/apply-2.log" || { cat "$work/apply-2.log" >&2; exit 1; }
grep -h -i 'second\|a2a' "$work/apply-2.log" | head -20 || true

# 4. what upgrade-012 says after, then the new server
"$new" upgrade-012 > "$work/check-after.json" 2> "$work/check-after.log" || true
python3 "$here/test/transition.py" after "$work/check-after.json" || status=$?
if [ $status -eq 0 ]; then
  start_server "$new" "$work/server-new.log"
  # 5. the tenant on 0.2
  python3 "$here/test/transition.py" verify "$url" "$work/tenant.json" "$work/state.json" || status=$?
fi
if [ $status -ne 0 ]; then
  echo "--- server log (tail)" >&2
  tail -60 "$work/server-new.log" >&2 2>/dev/null || true
fi
exit $status
