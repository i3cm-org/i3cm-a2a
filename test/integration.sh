#!/bin/sh
# Integration test of the a2a module and its gateway against a real kernel.
#
# Starts PostgreSQL and the kernel's server with the module's code and the module tasks, activates
# the module in a fresh tenant and runs test/scenario.py against it, then test/agents.py,
# test/cards.py and test/release.py in tenants of their own, and checks the catalog check of the kernel's type tool against the expected list
# (test/typecat_check.py). Then starts the gateway in front of the kernel and runs test/gateway.py
# through it, with the watcher and the MCP client of simple-a2a (read only). At the end no code and
# no token the tests used may stand in the log of the server or of the gateway, nor in the
# database (test/secret_check.py). Leaves nothing running.
#
# The kernel takes the gateway for a proxy (I3CM_TRUSTED_PROXIES), and the gateway the test, so
# that attempts to redeem a code are counted per client.
#
#   PREBUILT      directory written by test/prebuild.sh (built elsewhere, for example with CI or on
#                 a build host): nothing is cloned or compiled, and the test host needs python3 and
#                 curl, and docker unless DATABASE_URL is given. Without it the script runs
#                 test/prebuild.sh first, which names what that needs and its settings
#   DATABASE_URL  an empty PostgreSQL database for this test only (default: a container)
#   PORT          port of the server on 127.0.0.1 (configurable default 18811)
#   PG_PORT       port of the PostgreSQL container on 127.0.0.1 (configurable default 18812)
#   GW_PORT       port of the gateway on 127.0.0.1 (configurable default 18813)
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
port=${PORT:-18811}
pg_port=${PG_PORT:-18812}
gw_port=${GW_PORT:-18813}
work=$here/test/.work
mkdir -p "$work"
. "$here/test/lib.sh"

if [ -z "${PREBUILT:-}" ]; then
  PREBUILT=$work/prebuilt
  PARTS=new sh "$here/test/prebuild.sh" "$PREBUILT"
fi
pre=$(cd "$PREBUILT" && pwd)
server=$pre/new/i3cm-server
cat "$pre/versions.txt"

# case 81: the type tool's findings against the expected list
python3 "$here/test/typecat_check.py" "$pre/new/typecat.json"

rm -rf "$work/modules" "$work/data" "$work/tenant.json" "$work/agents.json" "$work/cards.json" "$work/release.json" "$work"/*.log
mkdir -p "$work/modules" "$work/data"
cp "$pre/a2a.wasm" "$pre/tasks.wasm" "$work/modules/"

trap cleanup EXIT INT TERM
secrets=$work/secrets.txt
rm -f "$secrets"
start_pg
export I3CM_CATALOG="$pre/new/catalog.json"
export I3CM_MODULES_DIR="$work/modules"
export I3CM_DATA_DIR="$work/data"
export I3CM_ALLOW_DEVELOPMENT=true
export I3CM_TRUSTED_PROXIES=127.0.0.1

(umask 077 && "$server" init-tenant it > "$work/tenant.json" && "$server" init-tenant agents --development > "$work/agents.json" &&
  "$server" init-tenant cards --development > "$work/cards.json" && "$server" init-tenant release > "$work/release.json")
start_server "$server" "$work/server.log"
url=http://127.0.0.1:$port
used() { python3 "$here/test/secret_check.py" run "$secrets" "$@"; }

status=0
used "$here/test/scenario.py" "$url" "$work/tenant.json" || status=$?
if [ $status -eq 0 ]; then
  export A2A_SERVER="$server" A2A_CLI="$pre/new/i3cm"
  used "$here/test/agents.py" "$url" "$work/agents.json" agents || status=$?
fi
if [ $status -eq 0 ]; then
  used "$here/test/cards.py" "$url" "$work/cards.json" || status=$?
fi
if [ $status -eq 0 ]; then
  used "$here/test/release.py" "$url" "$work/release.json" || status=$?
fi
if [ $status -eq 0 ]; then
  A2A_GATEWAY_KERNEL="$url" A2A_GATEWAY_LISTEN="127.0.0.1:$gw_port" A2A_GATEWAY_TRUSTED_PROXY=127.0.0.1 \
    "$pre/a2a-gateway" > "$work/gateway.log" 2>&1 &
  gw_pid=$!
  i=0
  until curl -sf "http://127.0.0.1:$gw_port/health" >/dev/null; do
    i=$((i + 1)); [ $i -lt 30 ] || { echo "gateway did not start" >&2; cat "$work/gateway.log" >&2; exit 1; }
    sleep 1
  done
  export A2A_TEST_PROXY=1
  used "$here/test/gateway.py" "$url" "http://127.0.0.1:$gw_port" "$work/tenant.json" "$pre/simple-a2a" || status=$?
fi

# cases 31 and 74: no code and no token in the logs, nor in the database; also after a failed test
leaked=0
set -- "$work/server.log"
[ ! -s "$work/gateway.log" ] || set -- "$@" "$work/gateway.log"
python3 "$here/test/secret_check.py" check "$secrets" "$@" || leaked=1
if [ $status -eq 0 ] && [ ! -s "$work/gateway.log" ]; then
  echo "FAIL the log of the gateway is empty: nothing to check" >&2
  leaked=1
fi
if can_dump; then
  dump_db | python3 "$here/test/secret_check.py" check "$secrets" - || leaked=1
else
  echo "     the database is not checked for codes and tokens: no pg_dump on this host"
fi

if [ $leaked -ne 0 ]; then
  echo "the logs are not shown, because they may hold a code or a token" >&2
  exit 1
fi
if [ $status -ne 0 ]; then
  echo "--- server log (tail)" >&2
  tail -60 "$work/server.log" >&2
  echo "--- gateway log" >&2
  tail -20 "$work/gateway.log" >&2 2>/dev/null || true
fi
exit $status
