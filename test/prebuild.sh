#!/bin/sh
# Builds everything the runtime tests need, so that the test host compiles nothing.
#
#   sh test/prebuild.sh [OUT]          OUT defaults to test/.work/prebuilt
#
# Run it on a build host with git, cargo (target wasm32-wasip2), node and npm. It writes:
#
#   OUT/new/i3cm-server     the kernel at $KERNEL_REF (default: the commit of its tag v0.12.6)
#   OUT/new/catalog.json    the catalog of that kernel's types with this module
#   OUT/new/typecat.json    `typecat check` of that kernel's types with this module
#   OUT/a2a.wasm            this module's component
#   OUT/a2a-gateway         the gateway
#   OUT/old/i3cm-server     the kernel at $OLD_KERNEL_REF (default: the commit of its tag v0.11.3, the
#                           last kernel that loads the module 0.1 with its conditions)
#   OUT/old/catalog.json    that kernel's catalog with the module 0.1.0
#   OUT/old/a2a.wasm        the component of the module 0.1.0
#   OUT/simple-a2a/         simple-a2a at $SA2A_REF, for the gateway test (read only)
#   OUT/versions.txt        what was built from which commit
#
# The module 0.1.0 comes from its package: $OLD_PACKAGE, default dist/a2a-0.1.0.tar.gz, or
# test/a2a-0.1.0.tar.gz when the repository was copied without dist/. The binaries need a C
# library at least as new as the build host's.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$here/test/.work/prebuilt}
ref=${KERNEL_REF:-114a680486b83d58c07979291dc8bb4e724f5611}
old_ref=${OLD_KERNEL_REF:-18c3dc5dc4cad75951bb1e0b09d6408f28e33335}
sa2a_ref=${SA2A_REF:-v0.1.1}
pkg=${OLD_PACKAGE:-}
if [ -z "$pkg" ]; then
  for p in "$here/dist/a2a-0.1.0.tar.gz" "$here/test/a2a-0.1.0.tar.gz"; do
    [ -f "$p" ] && { pkg=$p; break; }
  done
fi
[ -n "$pkg" ] && [ -f "$pkg" ] || { echo "no package of the module 0.1.0 (OLD_PACKAGE)" >&2; exit 1; }
work=$here/test/.work/build
mkdir -p "$work" "$out/new" "$out/old"

checkout() { # repo dir ref
  if [ ! -d "$2/.git" ]; then git clone --quiet "$1" "$2"; fi
  git -C "$2" fetch --quiet --tags origin
  git -C "$2" -c advice.detachedHead=false checkout --quiet "$3"
}

checkout https://github.com/i3cm-org/i3cm-base.git "$work/kernel" "$ref"
checkout https://github.com/i3cm-org/i3cm-base.git "$work/kernel-old" "$old_ref"
checkout https://github.com/schlingensiepen/simple-a2a.git "$work/simple-a2a" "$sa2a_ref"

# the new kernel, this module, the gateway
(cd "$work/kernel" && cargo build --quiet --release -p i3cm-server)
(cd "$work/kernel/tools/typecat" && npm ci --silent --no-audit --no-fund >/dev/null)
(cd "$here/ops" && cargo build --quiet --release --locked --target wasm32-wasip2 -p a2a-ops)
(cd "$here/gateway" && cargo build --quiet --release --locked)
(cd "$work/kernel" && node tools/typecat/typecat.mjs types --module "$here" --out "$out/new/catalog.json")
rc=0
(cd "$work/kernel" && node tools/typecat/typecat.mjs check types --module "$here" --server none > "$out/new/typecat.json") || rc=$?
[ $rc -le 1 ] || { echo "typecat check failed to run ($rc)" >&2; exit 1; }
cp "$work/kernel/target/release/i3cm-server" "$out/new/i3cm-server"
cp "$here/ops/target/wasm32-wasip2/release/a2a_ops.wasm" "$out/a2a.wasm"
cp "$here/gateway/target/release/a2a-gateway" "$out/a2a-gateway"

# the old kernel with the module 0.1.0 from its package (module.wasm and its sources)
rm -rf "$work/a2a-0.1.0" && mkdir -p "$work/a2a-0.1.0"
tar xzf "$pkg" -C "$work/a2a-0.1.0"
(cd "$work/kernel-old" && cargo build --quiet --release -p i3cm-server)
(cd "$work/kernel-old/tools/typecat" && npm ci --silent --no-audit --no-fund >/dev/null)
(cd "$work/kernel-old" && node tools/typecat/typecat.mjs types --module "$work/a2a-0.1.0/src" --out "$out/old/catalog.json")
cp "$work/kernel-old/target/release/i3cm-server" "$out/old/i3cm-server"
cp "$work/a2a-0.1.0/module.wasm" "$out/old/a2a.wasm"

rm -rf "$out/simple-a2a"
mkdir -p "$out/simple-a2a"
git -C "$work/simple-a2a" archive HEAD | tar x -C "$out/simple-a2a"

{
  echo "kernel $(git -C "$work/kernel" rev-parse HEAD) $(git -C "$work/kernel" describe --tags --always)"
  echo "kernel-old $(git -C "$work/kernel-old" rev-parse HEAD) $(git -C "$work/kernel-old" describe --tags --always)"
  echo "simple-a2a $(git -C "$work/simple-a2a" rev-parse HEAD) $sa2a_ref"
  echo "module-old $(sha256sum "$pkg" | cut -d' ' -f1) $(basename "$pkg")"
  echo "built $(date -u +%FT%TZ) on $(uname -m), $(ldd --version 2>/dev/null | head -1)"
} > "$out/versions.txt"
echo "prebuilt into $out"
