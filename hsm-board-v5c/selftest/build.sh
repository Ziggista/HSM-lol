#!/bin/sh
# Test the checks on this PC, then build the self-test for the main chip.
set -e
cd "$(dirname "$0")"
cargo test -q -p selftest-core
python3 test_selftest.py
cargo build --release -p selftest-fw --target thumbv8m.main-none-eabihf
E=target/thumbv8m.main-none-eabihf/release/selftest-fw
python3 elf2bin.py "$E" selftest.bin
