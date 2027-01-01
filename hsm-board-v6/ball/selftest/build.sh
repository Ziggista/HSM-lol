#!/bin/sh
# Test the checks on this PC, compare them with the board's wires, build the
# self-test for the main chip, and run that on a pretend board.
set -e
cd "$(dirname "$0")"
cargo test -q -p selftest-core
python3 test_selftest.py
python3 coverage.py --check
cargo build --release -p selftest-fw --target thumbv7em-none-eabihf
E=target/thumbv7em-none-eabihf/release/selftest-fw
python3 elf2bin.py "$E" selftest.bin
python3 test_firmware.py
