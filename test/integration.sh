#!/bin/sh
# Integration test of the a2a module and its gateway against a real kernel.
#
# Starts PostgreSQL and the kernel's server with the module's code, activates the module in a
# fresh tenant and runs test/scenario.py against it, then checks the catalog check of the
# kernel's type tool against the expected list (test/typecat_check.py). Then starts the gateway
# in front of the kernel and runs test/gateway.py through it, with the watcher and the MCP client
# of simple-a2a (read only). Leaves nothing running.
#
# Two ways to get the programs:
#   - PREBUILT=<dir>: the output of test/prebuild.sh (built elsewhere, for example with CI or on a
#     build host). Nothing is cloned or compiled; the test host needs python3 and curl, and
#     docker unless DATABASE_URL is given.
#   - otherwise the script clones and builds the kernel (i3cm-org/i3cm-base at $KERNEL_REF), the
#     module and the gateway, and clones simple-a2a ($SA2A_REF): git, cargo with the target
#     wasm32-wasip2, node and npm.
#
#   PREBUILT      directory written by test/prebuild.sh
#   DATABASE_URL  an empty PostgreSQL database for this test only (default: a container)
#   KERNEL_REF    branch, tag or commit of the kernel (default: the commit of its tag v0.12.6)
#   SA2A_REF      tag or commit of simple-a2a (default v0.1.1)
#   PORT          port of the server on 127.0.0.1 (configurable default 18811)
#   PG_PORT       port of the PostgreSQL container on 127.0.0.1 (configurable default 18812)
#   GW_PORT       port of the gateway on 127.0.0.1 (configurable default 18813)
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
ref=${KERNEL_REF:-114a680486b83d58c07979291dc8bb4e724f5611}
port=${PORT:-18811}
pg_port=${PG_PORT:-18812}
gw_port=${GW_PORT:-18813}
sa2a_ref=${SA2A_REF:-v0.1.1}
work=$here/test/.work
mkdir -p "$work"
. "$here/test/lib.sh"

if [ -n "${PREBUILT:-}" ]; then
  pre=$(cd "$PREBUILT" && pwd)
  server=$pre/new/i3cm-server
  catalog=$pre/new/catalog.json
  typecat=$pre/new/typecat.json
  wasm=$pre/a2a.wasm
  gateway=$pre/a2a-gateway
  sa2a=$pre/simple-a2a
  cat "$pre/versions.txt"
else
  kernel=$work/kernel
  if [ ! -d "$kernel/.git" ]; then
    git clone --quiet https://github.com/i3cm-org/i3cm-base.git "$kernel"
  fi
  git -C "$kernel" fetch --quiet --tags origin
  git -C "$kernel" -c advice.detachedHead=false checkout --quiet "$ref"
  echo "kernel: $(git -C "$kernel" describe --tags --always)"
  sa2a=$work/simple-a2a
  if [ ! -d "$sa2a/.git" ]; then
    git clone --quiet https://github.com/schlingensiepen/simple-a2a.git "$sa2a"
  fi
  git -C "$sa2a" fetch --quiet --tags origin
  git -C "$sa2a" -c advice.detachedHead=false checkout --quiet "$sa2a_ref"
  echo "simple-a2a: $(git -C "$sa2a" describe --tags --always)"

  (cd "$kernel" && cargo build --quiet --release -p i3cm-server)
  (cd "$kernel/tools/typecat" && npm ci --silent >/dev/null)
  (cd "$here/ops" && cargo build --quiet --release --target wasm32-wasip2 -p a2a-ops)
  (cd "$here/gateway" && cargo build --quiet --release)
  catalog=$work/catalog.json
  typecat=$work/typecat.json
  (cd "$kernel" && node tools/typecat/typecat.mjs types --module "$here" --out "$catalog")
  (cd "$kernel" && node tools/typecat/typecat.mjs check types --module "$here" --server none > "$typecat") || true
  server=$kernel/target/release/i3cm-server
  wasm=$here/ops/target/wasm32-wasip2/release/a2a_ops.wasm
  gateway=$here/gateway/target/release/a2a-gateway
fi

# case 18: the type tool's findings against the expected list
python3 "$here/test/typecat_check.py" "$typecat"

rm -rf "$work/modules" "$work/data"
mkdir -p "$work/modules" "$work/data"
cp "$wasm" "$work/modules/a2a.wasm"

trap cleanup EXIT INT TERM
start_pg
export I3CM_CATALOG="$catalog"
export I3CM_MODULES_DIR="$work/modules"
export I3CM_DATA_DIR="$work/data"
export I3CM_ALLOW_DEVELOPMENT=true

"$server" init-tenant it > "$work/tenant.json"
start_server "$server" "$work/server.log"

status=0
python3 "$here/test/scenario.py" "http://127.0.0.1:$port" "$work/tenant.json" || status=$?
if [ $status -eq 0 ]; then
  A2A_GATEWAY_KERNEL="http://127.0.0.1:$port" A2A_GATEWAY_LISTEN="127.0.0.1:$gw_port" \
    "$gateway" > "$work/gateway.log" 2>&1 &
  gw_pid=$!
  i=0
  until curl -sf "http://127.0.0.1:$gw_port/health" >/dev/null; do
    i=$((i + 1)); [ $i -lt 30 ] || { echo "gateway did not start" >&2; cat "$work/gateway.log" >&2; exit 1; }
    sleep 1
  done
  python3 "$here/test/gateway.py" "http://127.0.0.1:$port" "http://127.0.0.1:$gw_port" "$work/tenant.json" "$sa2a" || status=$?
fi
if [ $status -ne 0 ]; then
  echo "--- server log (tail)" >&2
  tail -60 "$work/server.log" >&2
  echo "--- gateway log" >&2
  tail -20 "$work/gateway.log" >&2 2>/dev/null || true
fi
exit $status
