#!/usr/bin/env bash
# Runs one box's part of making a key and of signing on an emulated Cortex-M7, the kind of processor of the ball board's
# STM32H7S3, and prints the memory and the instructions that they take.
# Needs qemu-system-arm, arm-none-eabi-gcc and: rustup target add thumbv7em-none-eabihf
# Use: run.sh ["T N" ...]
set -euo pipefail
cd "$(dirname "$0")"
[ $# -gt 0 ] || set -- "2 3" "3 5"
target=thumbv7em-none-eabihf
for what in "$@"; do
    read -r t n <<<"$what"
    for job in keygen signing; do
        echo "== $job, $t of $n"
        (cd ../pc && RUSTFLAGS='' T=$t N=$n OUT="$PWD/../board/run.dat" \
            cargo test -q --release --test "$job" record -- --ignored >/dev/null)
        RUSTFLAGS="-Clink-arg=-Tlink.x -Clink-arg=--nmagic -Ctarget-cpu=cortex-m7" cargo build -q --release --target "$target"
        timeout 600 qemu-system-arm -M mps2-an500 -cpu cortex-m7 -nographic -icount shift=0 \
            -semihosting-config enable=on,target=native -kernel "target/$target/release/threshold-board"
    done
done
