#!/bin/sh
# Integration test of the a2a module and its gateway against a real kernel.
#
# Builds the kernel (i3cm-org/i3cm-base at $KERNEL_REF, public, over HTTPS), the module and the
# gateway, starts PostgreSQL in a container and the kernel's server with the module's code,
# activates the module in a fresh tenant and runs test/scenario.py against it. Then starts the
# gateway in front of the kernel and runs test/gateway.py through it, with the watcher and the
# MCP client of simple-a2a (schlingensiepen/simple-a2a at $SA2A_REF, public, read only).
# Leaves nothing running.
#
#   KERNEL_REF  branch, tag or commit of the kernel (default: the pinned commit of the kernel's
#               0.12 line that this version was built against)
#   SA2A_REF    tag or commit of simple-a2a (default v0.1.1)
#   PORT        port of the server on 127.0.0.1 (configurable default 18811)
#   PG_PORT     port of PostgreSQL on 127.0.0.1 (configurable default 18812)
#   GW_PORT     port of the gateway on 127.0.0.1 (configurable default 18813)
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
ref=${KERNEL_REF:-03098c1302dd7ca35dd35dba8e1d244f574dd719}
port=${PORT:-18811}
pg_port=${PG_PORT:-18812}
gw_port=${GW_PORT:-18813}
sa2a_ref=${SA2A_REF:-v0.1.1}
work=$here/test/.work
kernel=$work/kernel
mkdir -p "$work"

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

rm -rf "$work/modules" "$work/data"
mkdir -p "$work/modules" "$work/data"
(cd "$kernel" && node tools/typecat/typecat.mjs types --module "$here" --out "$work/catalog.json")
cp "$here/ops/target/wasm32-wasip2/release/a2a_ops.wasm" "$work/modules/a2a.wasm"

pg=a2a-it-pg-$$
server_pid=
gw_pid=
cleanup() {
  [ -n "$gw_pid" ] && kill "$gw_pid" 2>/dev/null || true
  [ -n "$server_pid" ] && kill "$server_pid" 2>/dev/null || true
  docker rm -f "$pg" >/dev/null 2>&1 || true
}
trap cleanup EXIT INT TERM
docker run -d --rm --name "$pg" -e POSTGRES_PASSWORD=it -p "127.0.0.1:$pg_port:5432" postgres:17@sha256:97fb53376be3e4fb1a8a61421daa69dcc3bf2fa39bda3259f5245f9a455af1a9 >/dev/null
i=0
until docker exec "$pg" pg_isready -U postgres >/dev/null 2>&1; do
  i=$((i + 1)); [ $i -lt 60 ] || { echo "PostgreSQL did not start" >&2; exit 1; }
  sleep 1
done
# the image restarts the server once after its first initialisation
sleep 2

export I3CM_DATABASE_URL="postgres://postgres:it@127.0.0.1:$pg_port/postgres"
export I3CM_CATALOG="$work/catalog.json"
export I3CM_MODULES_DIR="$work/modules"
export I3CM_DATA_DIR="$work/data"
export I3CM_ALLOW_DEVELOPMENT=true
server=$kernel/target/release/i3cm-server

"$server" init-tenant it > "$work/tenant.json"
"$server" serve --listen "127.0.0.1:$port" > "$work/server.log" 2>&1 &
server_pid=$!
i=0
until curl -sf "http://127.0.0.1:$port/v1/version" >/dev/null; do
  i=$((i + 1)); [ $i -lt 60 ] || { echo "server did not start" >&2; tail -40 "$work/server.log" >&2; exit 1; }
  sleep 1
done

status=0
python3 "$here/test/scenario.py" "http://127.0.0.1:$port" "$work/tenant.json" || status=$?
if [ $status -eq 0 ]; then
  A2A_GATEWAY_KERNEL="http://127.0.0.1:$port" A2A_GATEWAY_LISTEN="127.0.0.1:$gw_port" \
    "$here/gateway/target/release/a2a-gateway" > "$work/gateway.log" 2>&1 &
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
