#!/bin/sh
# Test the checks on this PC, build the self-test for the main chip, and
# compare its wires with the board.
set -e
cd "$(dirname "$0")"
cargo test -q -p selftest-core
python3 test_selftest.py
cargo build --release -p selftest-fw --target thumbv7em-none-eabihf
E=target/thumbv7em-none-eabihf/release/selftest-fw
python3 elf2bin.py "$E" selftest.bin
python3 coverage.py --check
