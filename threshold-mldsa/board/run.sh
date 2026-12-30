#!/usr/bin/env bash
# Runs one signer's part of key generation and of a signing session on an emulated Cortex-M33 (QEMU's mps2-an505),
# checks every answer against a PC's, and reports the memory and the instructions that each step takes.
# The vendored files stay as they are upstream: port.py patches a copy to build without std.
# Needs: rustup target add thumbv8m.main-none-eabihf, and qemu-system-arm.
# Use: run.sh ["SUITE THRESHOLD SIGNERS ATTEMPTS" ...]
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p ../target
port="$(cd ../target && pwd)/board-port"
mkdir -p "$port"
python3 -I port.py ../vendor ../Cargo.toml "$port"
cp -r replay "$port/"
cp ../rust-toolchain.toml "$port/"
[ $# -gt 0 ] || set -- "129 2 3 0" "161 2 3 4" "130 2 3 0" "129 3 5 0" "161 3 5 15" "130 3 5 0"
for what in "$@"; do
    # shellcheck disable=SC2086
    (cd .. && cargo run -q --release -p record -- $what "$port/replay/run")
    (cd "$port" && RUSTFLAGS="-Clink-arg=-Tlink.x" cargo build -q --release -p replay \
        --target thumbv8m.main-none-eabihf)
    timeout 300 qemu-system-arm -M mps2-an505 -cpu cortex-m33 -nographic -icount shift=0 \
        -semihosting-config enable=on,target=native \
        -kernel "$port/target/thumbv8m.main-none-eabihf/release/replay"
done
