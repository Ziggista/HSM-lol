#!/usr/bin/env bash
# Tests the vault, then runs one real threshold signer with its large memory blocks in sealed pages, and attacks it.
# Needs: Linux on x86-64 with setarch, Rust (rust-toolchain.toml picks the version), and for the last part `rustup target add
# thumbv7em-none-eabihf` and qemu-system-arm. Test keys only. Takes about two minutes the first time.
# Use: run.sh ["SUITE THRESHOLD SIGNERS ATTEMPTS" ...]    131 is ML-DSA-87, 129 is ML-DSA-65.
set -euo pipefail
cd "$(dirname "$0")"
# The threshold prototype isn't on main. This is the last commit of the branch claude/project-thread-up144y.
from=4089940ca7e567144672586fb6edc2d246303d5e
got=target/threshold/threshold-mldsa
stamp="$from $(sha256sum < signer.patch)"
if [ "$(cat target/threshold/stamp 2>/dev/null)" != "$stamp" ]; then
    top=$(git rev-parse --show-toplevel)
    git -C "$top" cat-file -e "$from^{commit}" 2>/dev/null || git -C "$top" fetch -q origin "$from"
    rm -rf target/threshold
    mkdir -p target/threshold
    git -C "$top" archive "$from" threshold-mldsa | tar x -C target/threshold
    patch -s -d target/threshold -p1 < signer.patch
    echo "$stamp" > target/threshold/stamp
fi
[ $# -gt 0 ] || set -- "131 3 5 0" "131 2 3 0" "129 3 5 0"

cargo test -q --release -p vault 2>&1 | grep "test result" | head -1
cargo build -q --release
(cd "$got" && cargo build -q --release -p record)
# The same signer with other keys, to compare which pages it touches.
sed 's/"board replay {name}/"other keys {name}/' "$got/board/record/src/main.rs" > target/other.rs
mkdir -p target/other/src
cp "$got/board/record/Cargo.toml" target/other/ && mv target/other.rs target/other/src/main.rs
rm -rf "$got/board/other" && cp -r target/other "$got/board/other"
sed -i 's/^name = .*/name = "other"/' "$got/board/other/Cargo.toml"
grep -q '"board/other"' "$got/Cargo.toml" || sed -i 's#"board/record"#"board/record", "board/other"#' "$got/Cargo.toml"
(cd "$got" && cargo build -q --release -p other)

# Fixed addresses: the PC's own copy routine goes forwards or backwards depending on where the stack lies, which
# changes the order of a few pages in Sign from run to run.
run="setarch -R ./target/release/harness"
for what in "$@"; do
    dir="target/run/${what// /-}"
    # shellcheck disable=SC2086
    "$got/target/release/record" $what "$dir"
    for window in 8 16 24 32; do $run "$dir" $window > "$dir/window-$window.txt" & done
    wait
    cat "$dir/window-16.txt"
    echo "pages sealed + opened, by window:"
    for window in 8 16 24 32; do
        grep -q "every answer" "$dir/window-$window.txt" || { echo "window $window failed"; exit 1; }
        awk -F'|' -v w=$((window * 4)) '/sealed room/ {split($4, a, " "); gsub(/ +$/, "", $1); s = s ", " $1 " " a[1] + a[3]}
            END {print "  " w " KiB" s}' "$dir/window-$window.txt"
    done
done

# shellcheck disable=SC2086
"$got/target/release/other" $1 target/run/other
$run target/run/other 16 > target/run/other/window-16.txt
echo "pages touched with other keys, against the first run above:"
paste -d'|' <(grep trace "target/run/${1// /-}/window-16.txt") <(grep trace target/run/other/window-16.txt) |
    awk -F'|' '{print "  " $1 ($5 == $10 ? "the same pages in the same order" : "differ")}'

echo "attacks from outside, each at the first chance in a step:"
for step in "keygen last" load commit reveal sign; do
    for attack in flip replay swap; do
        code=0
        $run "target/run/${1// /-}" 16 $attack "$step" > target/attack.txt 2>&1 || code=$?
        [ $code = 3 ] && grep -q "^REFUSED" target/attack.txt || { echo "  $attack in $step NOT CAUGHT"; exit 1; }
        ! grep -q "^$step  *|" target/attack.txt || { echo "  $step gave a value"; exit 1; }
        echo "  $attack in $step: refused, and the step gave nothing"
    done
done

if command -v qemu-system-arm > /dev/null; then
    echo "on an emulated Cortex-M7, with software AES:"
    (cd m7 && RUSTFLAGS="-Clink-arg=-Tlink.x" cargo build -q --release --target thumbv7em-none-eabihf \
        --target-dir ../target/m7)
    timeout 60 qemu-system-arm -M mps2-an500 -cpu cortex-m7 -nographic -icount shift=0 \
        -semihosting-config enable=on,target=native -kernel target/m7/thumbv7em-none-eabihf/release/m7 | sed 's/^/  /'
fi
echo "all passed"
