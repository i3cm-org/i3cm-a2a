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
# 2. stops it, waits until `upgrade-012` sees no live server, installs the module 0.2 and runs the
#    new kernel's `upgrade-012` (check);
# 3. starts `upgrade-012 --apply` and kills it once the first section of the module's upgrade hook
#    has committed (case 25); checks that the tenant is not done and messages still lie in a2a,
#    then runs `--apply` again to the end (an interrupted upgrade continues where it stopped);
# 4. reports the sections of the upgrade hook and their times (case 26), runs `upgrade-012` again
#    and starts the new server;
# 5. compares what every account reads, rooms, assignments, freezing and the watcher
#    (test/transition.py verify).
#
# Needs python3, curl and psql (see test/lib.sh), and docker unless DATABASE_URL names an empty
# database for this test.
#
#   PREBUILT      directory written by test/prebuild.sh (required)
#   DATABASE_URL  an empty PostgreSQL database for this test only (default: a container)
#   PSQL          command line for psql, when it is not on this host (see test/lib.sh)
#   ABORT_AFTER   seconds the first `--apply` may take at most before it is killed (default 300)
#   PORT, PG_PORT ports on 127.0.0.1 (configurable defaults 18814, 18815)
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
[ -n "${PREBUILT:-}" ] || { echo "PREBUILT names the output of test/prebuild.sh" >&2; exit 2; }
pre=$(cd "$PREBUILT" && pwd)
port=${PORT:-18814}
pg_port=${PG_PORT:-18815}
abort_after=${ABORT_AFTER:-300}
work=$here/test/.work/transition
rm -rf "$work"
mkdir -p "$work/modules" "$work/data"
. "$here/test/lib.sh"
cat "$pre/versions.txt"

trap cleanup EXIT INT TERM
start_pg
psql_q "SELECT 1" >/dev/null || { echo "psql does not reach the database (set PSQL, see test/lib.sh)" >&2; exit 2; }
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

# 2. the new kernel and the module 0.2: what upgrade-012 says before, once no server is live
export I3CM_CATALOG="$pre/new/catalog.json"
cp "$pre/a2a.wasm" "$work/modules/a2a.wasm"
new=$pre/new/i3cm-server
serving() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("servingInstances"))' "$1"; }
i=0
while :; do
  "$new" upgrade-012 > "$work/check-before.json" 2> "$work/check-before.log" || true
  n=$(serving "$work/check-before.json")
  [ "$n" = 0 ] || [ "$n" = None ] && break
  i=$((i + 1))
  [ $i -lt 90 ] || { echo "FAIL upgrade-012 still counts $n serving instance(s) after 90 s" >&2; exit 1; }
  sleep 1
done
stopped=
[ "$n" = None ] && stopped=--servers-stopped
echo "     servingInstances: $n"
python3 "$here/test/transition.py" before "$work/check-before.json"

# 3. --apply, cut off after the first section of the module's upgrade hook, then again to the end
sections_sql="SELECT DISTINCT a.txn, extract(epoch FROM x.at) FROM txn_audit a JOIN tenant n ON n.id = a.tenant_id
  LEFT JOIN txn x ON x.tenant_id = a.tenant_id AND x.id = a.txn
  WHERE n.name = 'it' AND a.module = 'a2a' AND a.function LIKE '%migrate' AND a.action = 'lifecycle' ORDER BY 1"
in_a2a_sql="SELECT count(*) FILTER (WHERE EXISTS (SELECT 1 FROM object_room p WHERE p.tenant_id = y.tenant_id
    AND p.object_id = y.object_id AND p.valid_to IS NULL AND p.room_id = r.room_id)), count(*)
  FROM object_type y JOIN tenant n ON n.id = y.tenant_id JOIN module_room r ON r.tenant_id = n.id AND r.name = 'a2a'
  WHERE n.name = 'it' AND y.type_name = 'a2a:Message' AND y.valid_to IS NULL AND y.deleted_at IS NULL"
sections() { psql_q "$sections_sql" 2>/dev/null | grep -c . || true; }
"$new" upgrade-012 --apply $stopped > "$work/apply-1.json" 2> "$work/apply-1.log" &
apply_pid=$!
t=0
cut=
while kill -0 "$apply_pid" 2>/dev/null; do
  if [ "$(sections)" -ge 1 ] || [ $t -ge $((abort_after * 5)) ]; then
    kill -9 "$apply_pid" 2>/dev/null && cut=yes
    break
  fi
  t=$((t + 1))
  sleep 0.2
done
wait "$apply_pid" 2>/dev/null || true
if [ -z "$cut" ]; then
  echo "FAIL case 25: the first --apply ended before a section of the upgrade hook was seen; nothing was cut off" >&2
  tail -20 "$work/apply-1.log" >&2
  exit 1
fi
first=$(sections)
"$new" upgrade-012 > "$work/check-cut.json" 2>/dev/null || true
psql_q "$in_a2a_sql" > "$work/in-a2a-cut.txt"
echo "case 25: the first --apply was killed after $first section(s) of the upgrade hook ($(awk "BEGIN{print $t/5}") s)"
python3 "$here/test/transition.py" cut "$work/check-cut.json" "$work/in-a2a-cut.txt" || exit 1
"$new" upgrade-012 --apply $stopped > "$work/apply-2.json" 2> "$work/apply-2.log" || { cat "$work/apply-2.log" >&2; exit 1; }

# case 23: the deliveries moved too; the counts are "still in a2a|all"
deliveries=$(psql_q "$(printf '%s' "$in_a2a_sql" | sed 's/a2a:Message/a2a:Delivery/')")
case $deliveries in
  "0|0" | "") echo "FAIL case 23: no delivery found ($deliveries)" >&2; exit 1 ;;
  "0|"*) echo "ok   case 23: no delivery lies in a2a any more ($deliveries)" ;;
  *) echo "FAIL case 23: deliveries still lie in a2a ($deliveries)" >&2; exit 1 ;;
esac

# case 26: the sections of the upgrade hook, from the database, the report and the log
psql_q "$sections_sql" > "$work/sections.txt"
grep -h 'tenant it' "$work/apply-1.log" "$work/apply-2.log" || true
python3 "$here/test/transition.py" sections "$work/sections.txt" "$first" "$work/apply-2.json" || exit 1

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
