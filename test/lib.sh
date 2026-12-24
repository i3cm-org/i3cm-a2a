# Shared parts of test/integration.sh and test/transition.sh (sourced, POSIX sh).
#
# PostgreSQL: with DATABASE_URL the tests use that database, which must be empty and serve
# nothing else (the tests drop nothing); without it they start postgres:17 in a container on
# 127.0.0.1:$PG_PORT and remove it at the end. Docker is called only in that second case.
#
# Timings (case 15, the sections of case 26) need a direct connection to the database. The port
# forwarding of rootless podman (pasta) holds some answers of PostgreSQL for about 200 ms (answers
# of 8 or 16 KiB, for one); a message placed in fifty mailboxes is read with such an answer, and a
# send then takes ten times as long. Run the tests in the database container's network namespace
# (`podman unshare nsenter -t <pid of the container> -n sh test/...`, DATABASE_URL on
# 127.0.0.1:5432) or with a database that is not behind that forwarding.
#
# SQL (psql_q, test/transition.sh only): `psql` on this host with DATABASE_URL, `docker exec` into
# the container without it; PSQL replaces both with a command line that takes psql's arguments,
# e.g. PSQL="podman exec -i <container> psql -U postgres -d <database>". PG_DUMP does the same for
# pg_dump (dump_db, test/integration.sh only), e.g. PG_DUMP="podman exec <container> pg_dump -U
# postgres <database>".

pg=
server_pid=
gw_pid=
# file with the codes and tokens a test used (test/secret_check.py); removed at the end
secrets=

cleanup() {
  [ -n "$secrets" ] && rm -f "$secrets" || true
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

psql_q() { # SQL; prints the rows, fields separated by |
  if [ -n "${PSQL:-}" ]; then
    $PSQL -X -q -A -t -v ON_ERROR_STOP=1 -c "$1"
  elif [ -n "$pg" ]; then
    docker exec -i "$pg" psql -U postgres -d postgres -X -q -A -t -v ON_ERROR_STOP=1 -c "$1"
  else
    psql "$I3CM_DATABASE_URL" -X -q -A -t -v ON_ERROR_STOP=1 -c "$1"
  fi
}

can_dump() { # whether dump_db works here
  [ -n "$pg" ] || [ -n "${PG_DUMP:-}" ] || { [ -z "${PSQL:-}" ] && command -v pg_dump >/dev/null 2>&1; }
}

dump_db() { # the whole database as SQL text
  if [ -n "${PG_DUMP:-}" ]; then
    $PG_DUMP
  elif [ -n "$pg" ]; then
    docker exec "$pg" pg_dump -U postgres postgres
  else
    pg_dump "$I3CM_DATABASE_URL"
  fi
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
