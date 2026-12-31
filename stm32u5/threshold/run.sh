#!/usr/bin/env bash
# Does threshold ML-DSA fit board version 5?  Two measurements:
#   run.sh ram ["SUITE THRESHOLD SIGNERS ATTEMPTS" ...]
#       the threshold branch's own replay on an emulated Cortex-M33, with only
#       the RAM that the version 5 firmware leaves free.  OPT=z builds it small,
#       as the firmware is.
#   run.sh size [FEATURES]
#       the firmware of the last commit with one signer's code linked in, against
#       the slot.  FEATURES default to rsa,mldsa,applet-piv,applet-openpgp-curve25519.
# The threshold code is another branch's: it is fetched, never copied here.
set -euo pipefail
cd "$(dirname "$0")"
here=$PWD
repo=$(git rev-parse --show-toplevel)
remote=${REMOTE:-origin}
commit=5bbe8b69025e00d19d449e0696c56350eab5c6a7 # claude/project-thread-up144y
work=${WORK:-/tmp/hsm-threshold} # outside the repository, whose cargo settings would apply
target=thumbv8m.main-none-eabihf
git -C "$repo" cat-file -e "$commit" 2>/dev/null || git -C "$repo" fetch -q "$remote" claude/project-thread-up144y
what=${1:-ram}; shift || true
rm -rf "$work/src"; mkdir -p "$work/src"
git -C "$repo" archive "$commit" threshold-mldsa | tar x -C "$work/src"
cd "$work/src"

case $what in
ram)
    patch -sp1 < "$here/ram.patch"
    cd threshold-mldsa
    if [ -n "${OPT:-}" ]; then
        export CARGO_PROFILE_RELEASE_OPT_LEVEL=$OPT CARGO_PROFILE_RELEASE_LTO=true
        export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort
    fi
    [ $# -gt 0 ] || set -- "129 2 3 0" "161 3 5 15" "130 3 5 0"
    exec bash board/run.sh "$@"
    ;;
size)
    features=${1:-rsa,mldsa,applet-piv,applet-openpgp-curve25519}
    port=$work/port; rm -rf "$port" "$work/fw"; mkdir -p "$port" "$work/fw"
    python3 -I threshold-mldsa/board/port.py threshold-mldsa/vendor threshold-mldsa/Cargo.toml "$port"
    mkdir -p "$port/replay/src"; cp -r threshold-mldsa/board/replay "$port/" # port.py lists it as a member
    git -C "$repo" archive HEAD | tar x -C "$work/fw"
    cd "$work/fw/stm32u5"
    cp "$here/link.rs" app/src/threshold_link.rs
    python3 -I - "$port" "$features" <<'P'
import re, sys
port, features = sys.argv[1:]
def edit(path, *pairs):
    s = open(path).read()
    for old, new in pairs:
        assert old in s, (path, old)
        s = s.replace(old, new, 1)
    open(path, "w").write(s)
on = ", ".join(f'"{f}"' for f in ["stm32u5a5", *filter(None, features.split(","))])
edit("app/Cargo.toml",
     ('"stm32u5a5", "rsa", "mldsa", "applet-piv", "applet-openpgp-curve25519"', on),
     ("[dependencies]\n", f'[dependencies]\nrime = {{ path = "{port}/rime" }}\n'))
# As upstream builds it: overflow checks on in its own code.
open("Cargo.toml", "a").write("".join(
    f"\n[profile.release.package.{c}]\noverflow-checks = true\n" for c in ("ct", "gauss", "mldsa", "rime")))
edit("app/src/main.rs",
     ("mod board;\n", "mod board;\nmod threshold_link;\n"),
     ("    guard_stack();\n", "    guard_stack();\n    core::hint::black_box(threshold_link::run as fn(&'static [u8], &[u8; 32]) -> usize);\n"))
# Room to link even what is too big, so that its size can be read.
edit("app/build.rs", ("LENGTH = 823K", "LENGTH = 1600K"))
P
    CARGO_TARGET_DIR=$work/target cargo build -q --release -p hsm-u5 --no-default-features --features all-modules --target $target
    arm-none-eabi-objcopy -O binary "$work/target/$target/release/hsm-u5" "$work/fw.bin"
    size=$(stat -c %s "$work/fw.bin")
    room=$((823 * 1024))
    echo "firmware with threshold signing: $size bytes, $((room - size)) of $room left"
    ;;
*) sed -n '2,11p' "$here/run.sh"; exit 2 ;;
esac
