#!/bin/sh
# Builds everything the runtime tests need, so that the test host compiles nothing.
#
#   sh test/prebuild.sh [OUT]          OUT defaults to test/.work/prebuilt
#
# Run it on a build host with git, curl, cargo (target wasm32-wasip2), node, npm and python3. It writes:
#
#   OUT/new/i3cm-server     the kernel at $KERNEL_REF (default: the commit of its tag
#                           v0.13.0-beta.1)
#   OUT/new/i3cm            the program i3cm of that kernel
#   OUT/new/catalog.json    the catalog of that kernel's types with the module tasks and this module
#   OUT/new/typecat.json    "typecat check" of the same
#   OUT/new/a2a.json        this module's part of the catalog, as its package holds it
#   OUT/new/catalog-tasks-0.6.json
#                           the same catalog with tasks 0.6.0, which the images up to 0.13.0-alpha.4 bundle
#   OUT/a2a.wasm            this module's component
#   OUT/tasks.wasm          the component of tasks 0.8.0-alpha.3, which that kernel's image bundles (the oldest this module works with is
#                           0.8.0-alpha.1)
#   OUT/tasks-0.6.wasm      the component of tasks 0.6.0
#   OUT/a2a-gateway         the gateway
#   OUT/simple-a2a/         simple-a2a at $SA2A_REF, for the gateway test (read only)
#   OUT/mid/i3cm-server     the kernel at $MID_KERNEL_REF (default: the commit of its tag v0.12.6)
#   OUT/mid/catalog.json    that kernel's catalog with the module 0.2.0
#   OUT/mid/base.json       that kernel's catalog without any module
#   OUT/mid/a2a.wasm        the component of the module 0.2.0
#   OUT/old/i3cm-server     the kernel at $OLD_KERNEL_REF (default: the commit of its tag v0.11.3, the
#                           last kernel that loads the module 0.1 with its conditions)
#   OUT/old/catalog.json    that kernel's catalog with the module 0.1.0
#   OUT/old/a2a.wasm        the component of the module 0.1.0
#   OUT/prev/catalog.json   the catalog of the new kernel's types with tasks 0.7.0-alpha.11 and the
#                           module 0.3.0
#   OUT/prev/a2a.wasm       the component of the module 0.3.0
#   OUT/prev/tasks.wasm     the component of tasks 0.7.0-alpha.11: the module 0.3.0 refuses the mark
#                           tasks 0.8 puts on an open request
#   OUT/prev4/              the same three files for the module 0.4.0, with tasks 0.8.0-alpha.1
#   OUT/prev5/              the same for the module 0.5.1, with tasks 0.8.0-alpha.1
#   OUT/versions.txt        what was built from which commit
#
# PARTS=new leaves out OUT/mid and OUT/old, which only test/transition.sh needs.
#
# The module 0.3.0 comes from the package of its release, or from the file PREV_PACKAGE names; PREV_SHA256
# is its SHA-256 when it is another one. The way from-0.3 of test/transition.sh needs OUT/new and OUT/prev
# alone, the way from-0.4 OUT/new and OUT/prev4, the way from-0.5 OUT/new and OUT/prev5:
#
#   PARTS=new sh test/prebuild.sh
#   PREBUILT=test/.work/prebuilt sh test/transition.sh from-0.3
#   PREBUILT=test/.work/prebuilt sh test/transition.sh from-0.4
#   PREBUILT=test/.work/prebuilt sh test/transition.sh from-0.5
#
# The module 0.1.0 comes from its package: $OLD_PACKAGE, default dist/a2a-0.1.0.tar.gz, or
# test/a2a-0.1.0.tar.gz when the repository was copied without dist/. The packages of the module
# 0.2.0, of the modules 0.4.0 and 0.5.1 and of tasks come from their releases. Each is checked against the SHA-256 given here. The
# binaries need a C library at least as new as the build host's.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$here/test/.work/prebuilt}
ref=${KERNEL_REF:-b331ed393f59414ad431afbaf63e63691a972e31}
mid_ref=${MID_KERNEL_REF:-114a680486b83d58c07979291dc8bb4e724f5611}
old_ref=${OLD_KERNEL_REF:-18c3dc5dc4cad75951bb1e0b09d6408f28e33335}
sa2a_ref=${SA2A_REF:-v0.1.1}
parts=${PARTS:-all}
releases=https://github.com/i3cm-org
pkg=${OLD_PACKAGE:-}
if [ "$parts" = all ]; then
  if [ -z "$pkg" ]; then
    for p in "$here/dist/a2a-0.1.0.tar.gz" "$here/test/a2a-0.1.0.tar.gz"; do
      [ -f "$p" ] && { pkg=$p; break; }
    done
  fi
  [ -n "$pkg" ] && [ -f "$pkg" ] || { echo "no package of the module 0.1.0 (OLD_PACKAGE)" >&2; exit 1; }
  echo "5b722e32fbfc73a503d2455614881b66c76c4eb9da8c5b1c7af241971ae1b58d  $pkg" | sha256sum --check --quiet ||
    { echo "$pkg is not the package of the module 0.1.0" >&2; exit 1; }
fi
prev=${PREV_PACKAGE:-}
prev_sha=${PREV_SHA256:-d2f97642cd54152e893ee607a040129a073706edae7a8cf6972dc0907dcc6930}
if [ -n "$prev" ]; then
  [ -f "$prev" ] && [ -n "$prev_sha" ] || { echo "PREV_PACKAGE needs the file and PREV_SHA256" >&2; exit 1; }
  prev=$(cd "$(dirname "$prev")" && pwd)/$(basename "$prev")
  echo "$prev_sha  $prev" | sha256sum --check --quiet || { echo "$prev is not that package" >&2; exit 1; }
fi
work=$here/test/.work/build
mkdir -p "$work/packages" "$out/new"
out=$(cd "$out" && pwd)

checkout() { # repo dir ref
  if [ ! -d "$2/.git" ]; then git clone --quiet "$1" "$2"; fi
  git -C "$2" fetch --quiet --tags origin
  git -C "$2" -c advice.detachedHead=false checkout --quiet "$3"
}

package() { # path below the releases, sha256; sets package to the checked file
  package=$work/packages/$(basename "$1")
  echo "$2  $package" | sha256sum --check --quiet --status 2>/dev/null || curl -sSfL -o "$package" "$releases/$1"
  echo "$2  $package" | sha256sum --check --quiet
}

unpacked() { # package, dir: replaces dir by the contents of the package
  rm -rf "$2" && mkdir -p "$2"
  tar xzf "$1" -C "$2"
}

composed() { # catalog without modules, packages: the catalog with them, from the parts they hold
  # as the kernel does it; the type tool would compile the sources again, and refuses some of the earlier ones
  python3 -I -c '
import json, sys, tarfile
whole = json.load(open(sys.argv[1]))
for package in sys.argv[2:]:
    with tarfile.open(package) as t:
        part = json.load(t.extractfile("module.json"))
    for k in ("modules", "types", "references", "textTypes"):
        whole[k] += part.get(k, [])
json.dump(whole, sys.stdout)' "$@"
}

typecat_of() { # kernel checkout: installs what its type tool needs
  (cd "$1/tools/typecat" && npm ci --silent --no-audit --no-fund >/dev/null)
}

checkout https://github.com/i3cm-org/i3cm-base.git "$work/kernel" "$ref"
checkout https://github.com/schlingensiepen/simple-a2a.git "$work/simple-a2a" "$sa2a_ref"
package i3cm-tasks/releases/download/v0.8.0-alpha.3/tasks-0.8.0-alpha.3.tar.gz \
  8ac35ffa7008070bb9ebfa6971aa59b7c1b97349b4658a9541a7354fbafe025e
tasks=$package
package i3cm-tasks/releases/download/v0.8.0-alpha.1/tasks-0.8.0-alpha.1.tar.gz \
  a38512af2339568d29496038d4fa9569c7531e0040eedc3911ab0d8071331908
tasks8=$package
package i3cm-tasks/releases/download/v0.7.0-alpha.11/tasks-0.7.0-alpha.11.tar.gz \
  1dbbc0d0c70160b684bdf82280664aa1dcfd272a7f1182db43db2c8b2c94126a
tasks7=$package
package i3cm-tasks/releases/download/v0.6.0/tasks-0.6.0.tar.gz \
  9393101a23df2b95eb90a51e6f1a50397e0e4abe7f3994b88d5f6eeeaf24a44d
tasks6=$package

# the new kernel, this module with tasks, the gateway
(cd "$work/kernel" && cargo build --quiet --release -p i3cm-server -p i3cm-cli)
typecat_of "$work/kernel"
(cd "$here/ops" && cargo build --quiet --release --locked --target wasm32-wasip2 -p a2a-ops)
(cd "$here/gateway" && cargo build --quiet --release --locked)
wasm=$here/ops/target/wasm32-wasip2/release/a2a_ops.wasm
cd "$work/kernel"
node tools/typecat/typecat.mjs types --module "$tasks" --module "$here" --out "$out/new/catalog.json"
node tools/typecat/typecat.mjs types --module "$tasks6" --module "$here" --out "$out/new/catalog-tasks-0.6.json"
rc=0
node tools/typecat/typecat.mjs check types --module "$tasks" --module "$here" --server none > "$out/new/typecat.json" || rc=$?
[ $rc -le 1 ] || { echo "typecat check failed to run ($rc)" >&2; exit 1; }
# the package as the kernel loads it: its minKernel, its pages, its code against the kernel's interfaces
version=$(sed -n 's/.*name: "a2a".*version: "\([^"]*\)".*/\1/p' "$here/i3cm/module.ts")
rm -rf "$work/pack"
node tools/typecat/typecat.mjs types --out "$work/base-new.json"
node tools/typecat/pack.mjs types "$here" --wasm "$wasm" --version "$version" --out "$work/pack" --module "$tasks" > /dev/null
target/release/i3cm-server module check --catalog "$work/base-new.json" --no-bundled \
  "$tasks" "$work/pack/a2a-$version.tar.gz" > "$out/new/module-check.json" || { cat "$out/new/module-check.json" >&2; exit 1; }
unpacked "$work/pack/a2a-$version.tar.gz" "$work/a2a-new"
cp "$work/a2a-new/module.json" "$out/new/a2a.json"
cp target/release/i3cm-server target/release/i3cm "$out/new/"
cp "$wasm" "$out/a2a.wasm"
cp "$here/gateway/target/release/a2a-gateway" "$out/a2a-gateway"
unpacked "$tasks" "$work/tasks" && cp "$work/tasks/module.wasm" "$out/tasks.wasm"
unpacked "$tasks6" "$work/tasks-0.6" && cp "$work/tasks-0.6/module.wasm" "$out/tasks-0.6.wasm"

rm -rf "$out/simple-a2a"
mkdir -p "$out/simple-a2a"
git -C "$work/simple-a2a" archive HEAD | tar x -C "$out/simple-a2a"

# an earlier kernel with the module of its time, from the module's package
earlier() { # stage, ref, package
  mkdir -p "$out/$1"
  checkout https://github.com/i3cm-org/i3cm-base.git "$work/kernel-$1" "$2"
  unpacked "$3" "$work/a2a-$1"
  cd "$work/kernel-$1"
  cargo build --quiet --release -p i3cm-server
  typecat_of .
  node tools/typecat/typecat.mjs types --module "$work/a2a-$1/src" --out "$out/$1/catalog.json"
  cp target/release/i3cm-server "$out/$1/i3cm-server"
  cp "$work/a2a-$1/module.wasm" "$out/$1/a2a.wasm"
}
# an earlier module on the same kernel as the new one, with the tasks of its time
previous() { # stage, package, version, package of tasks
  mkdir -p "$out/$1"
  unpacked "$2" "$work/a2a-$1"
  grep -qF "version: \"$3\"" "$work/a2a-$1/src/module.ts" || { echo "$2 is not the module $3" >&2; exit 1; }
  composed "$work/base-new.json" "$4" "$2" > "$out/$1/catalog.json"
  cp "$work/a2a-$1/module.wasm" "$out/$1/a2a.wasm"
  unpacked "$4" "$work/tasks-$1" && cp "$work/tasks-$1/module.wasm" "$out/$1/tasks.wasm"
}
rm -rf "$out/prev" "$out/prev4" "$out/prev5"
if [ -n "$prev_sha" ]; then
  [ -n "$prev" ] || { package i3cm-a2a/releases/download/v0.3.0/a2a-0.3.0.tar.gz "$prev_sha"; prev=$package; }
  previous prev "$prev" 0.3.0 "$tasks7"
fi
package i3cm-a2a/releases/download/v0.4.0/a2a-0.4.0.tar.gz \
  228e53a46f6fcf0bbf7026bfd3e4ba8c1f73bdc39cf49113f5a25339b8ca163f
previous prev4 "$package" 0.4.0 "$tasks8"
package i3cm-a2a/releases/download/v0.5.1/a2a-0.5.1.tar.gz \
  654ca9ac96fc5e73fc7f8bbbeedf54ecd893a5fa64c69ea929e818eda8ae6cf4
previous prev5 "$package" 0.5.1 "$tasks8"
if [ "$parts" = all ]; then
  package i3cm-a2a/releases/download/v0.2.0/a2a-0.2.0.tar.gz \
    29c8b92071cfdb9e80062fed378e469e5fa6eb3a85dd1ed982ac61941395c6ee
  earlier mid "$mid_ref" "$package"
  node tools/typecat/typecat.mjs types --out "$out/mid/base.json"
  earlier old "$old_ref" "$pkg"
fi

{
  for k in kernel kernel-mid kernel-old; do
    [ "$parts" = all ] || [ $k = kernel ] || continue
    echo "$k $(git -C "$work/$k" rev-parse HEAD) $(git -C "$work/$k" describe --tags --always)"
  done
  echo "simple-a2a $(git -C "$work/simple-a2a" rev-parse HEAD) $sa2a_ref"
  echo "module $version, tasks $(basename "$tasks"), $(basename "$tasks8"), $(basename "$tasks7") and $(basename "$tasks6")"
  [ ! -f "$out/prev/a2a.wasm" ] || echo "module-prev $(sha256sum "$out/prev/a2a.wasm" | cut -d' ' -f1) 0.3.0"
  echo "module-prev4 $(sha256sum "$out/prev4/a2a.wasm" | cut -d' ' -f1) 0.4.0"
  echo "module-prev5 $(sha256sum "$out/prev5/a2a.wasm" | cut -d' ' -f1) 0.5.1"
  [ "$parts" != all ] || echo "module-old $(sha256sum "$pkg" | cut -d' ' -f1) $(basename "$pkg")"
  echo "built $(date -u +%FT%TZ) on $(uname -m), $(ldd --version 2>/dev/null | head -1)"
} > "$out/versions.txt"
echo "prebuilt into $out"
