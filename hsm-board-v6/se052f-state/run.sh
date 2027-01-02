#!/bin/bash
# Run the family 6 prototype on a PC, against the family 5a driver's model of
# the SE052F.  The firmware branch itself is not changed: this works on a copy.
#   run.sh [all]     "all": the whole library's tests, not only the chip's
# Needs git, Rust and network access for the crates; about a minute.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
BASE=ee88c77    # the firmware branch when this was written
FILTER=secure_chip; [ "${1:-}" = all ] && FILTER=
git -C "$HERE" cat-file -e "$BASE^{commit}" 2>/dev/null || git -C "$HERE" fetch -q origin firmware
T=$(mktemp -d)
trap 'git -C "$HERE" worktree remove --force "$T/fw"; rm -rf "$T"' EXIT
git -C "$HERE" worktree add -q --detach "$T/fw" "$BASE"
cd "$T/fw"
git apply "$HERE/driver.patch"
cp "$HERE/state.rs" firmware/src/secure_chip/se05x/state.rs
cp "$HERE/tests.rs" firmware/src/secure_chip/se05x/state_tests.rs
CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$T/target} RUSTFLAGS=-Awarnings \
  cargo test -q -p pico2hsm-firmware --lib --target "$(rustc -vV | sed -n 's/^host: //p')" \
  --no-default-features --features stm32u5a5,mldsa,applet-piv,applet-openpgp \
  -- $FILTER --nocapture
