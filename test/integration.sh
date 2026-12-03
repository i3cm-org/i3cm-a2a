#!/bin/sh
# Integration test of the a2a module against a real kernel.
#
# Builds the kernel (i3cm-org/i3cm-base at $KERNEL_REF, public, over HTTPS) and the module,
# starts PostgreSQL in a container and the kernel's server with the module's code, activates the
# module in a fresh tenant and runs test/scenario.py against it. Leaves nothing running.
#
#   KERNEL_REF  tag or commit of the kernel (default v0.11.2)
#   PORT        port of the server on 127.0.0.1 (default 18811)
#   PG_PORT     port of PostgreSQL on 127.0.0.1 (default 18812)
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
ref=${KERNEL_REF:-v0.11.2}
port=${PORT:-18811}
pg_port=${PG_PORT:-18812}
work=$here/test/.work
kernel=$work/kernel
mkdir -p "$work"

if [ ! -d "$kernel/.git" ]; then
  git clone --quiet https://github.com/i3cm-org/i3cm-base.git "$kernel"
fi
git -C "$kernel" fetch --quiet --tags origin
git -C "$kernel" -c advice.detachedHead=false checkout --quiet "$ref"
echo "kernel: $(git -C "$kernel" describe --tags --always)"

(cd "$kernel" && cargo build --quiet --release -p i3cm-server)
(cd "$kernel/tools/typecat" && npm ci --silent >/dev/null)
(cd "$here/ops" && cargo build --quiet --release --target wasm32-wasip2 -p a2a-ops)

rm -rf "$work/modules" "$work/data"
mkdir -p "$work/modules" "$work/data"
(cd "$kernel" && node tools/typecat/typecat.mjs types --module "$here" --out "$work/catalog.json")
cp "$here/ops/target/wasm32-wasip2/release/a2a_ops.wasm" "$work/modules/a2a.wasm"

pg=a2a-it-pg-$$
server_pid=
cleanup() {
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
if [ $status -ne 0 ]; then
  echo "--- server log (tail)" >&2
  tail -60 "$work/server.log" >&2
fi
exit $status
