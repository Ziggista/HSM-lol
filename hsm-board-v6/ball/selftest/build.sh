#!/bin/sh
# Test the checks on this PC, compare them with both boards' wires, build the
# self-test for both, and run those on pretend boards.
set -e
cd "$(dirname "$0")"
cargo test -q -p selftest-core
cargo test -q -p selftest-core --features legs --lib
python3 test_selftest.py
python3 coverage.py --check
build() { # board, features
    cargo build --release -p selftest-fw --target thumbv7em-none-eabihf $2
    cp target/thumbv7em-none-eabihf/release/selftest-fw "target/$1.elf"
    python3 elf2bin.py "target/$1.elf" "selftest-$1.bin"
}
build HSM6B ""
build HSM6 "--no-default-features --features legs"
python3 test_firmware.py
