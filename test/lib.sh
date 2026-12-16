# Shared parts of test/integration.sh and test/transition.sh (sourced, POSIX sh).
#
# PostgreSQL: with DATABASE_URL the tests use that database, which must be empty and serve
# nothing else (the tests drop nothing); without it they start postgres:17 in a container on
# 127.0.0.1:$PG_PORT and remove it at the end.

pg=
server_pid=
gw_pid=

cleanup() {
  [ -n "$gw_pid" ] && kill "$gw_pid" 2>/dev/null || true
  [ -n "$server_pid" ] && kill "$server_pid" 2>/dev/null || true
  [ -n "$pg" ] && docker rm -f "$pg" >/dev/null 2>&1 || true
}

start_pg() { # sets I3CM_DATABASE_URL
  if [ -n "${DATABASE_URL:-}" ]; then
    I3CM_DATABASE_URL=$DATABASE_URL
  else
    pg=a2a-it-pg-$$
    docker run -d --rm --name "$pg" -e POSTGRES_PASSWORD=it -p "127.0.0.1:$pg_port:5432" postgres:17@sha256:97fb53376be3e4fb1a8a61421daa69dcc3bf2fa39bda3259f5245f9a455af1a9 >/dev/null
    i=0
    until docker exec "$pg" pg_isready -U postgres >/dev/null 2>&1; do
      i=$((i + 1)); [ $i -lt 60 ] || { echo "PostgreSQL did not start" >&2; exit 1; }
      sleep 1
    done
    # the image restarts the server once after its first initialisation
    sleep 2
    I3CM_DATABASE_URL="postgres://postgres:it@127.0.0.1:$pg_port/postgres"
  fi
  export I3CM_DATABASE_URL
}

start_server() { # binary log; sets server_pid
  "$1" serve --listen "127.0.0.1:$port" > "$2" 2>&1 &
  server_pid=$!
  i=0
  until curl -sf "http://127.0.0.1:$port/v1/version" >/dev/null; do
    i=$((i + 1))
    if [ $i -ge 120 ] || ! kill -0 "$server_pid" 2>/dev/null; then
      echo "server did not start" >&2; tail -40 "$2" >&2; exit 1
    fi
    sleep 1
  done
}

stop_server() {
  [ -n "$server_pid" ] && kill "$server_pid" 2>/dev/null || true
  [ -n "$server_pid" ] && wait "$server_pid" 2>/dev/null || true
  server_pid=
}
