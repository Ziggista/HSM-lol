#!/usr/bin/env python3
"""Show the emulated board as a smart card to pcscd.

  emulator_bridge.py [--vpcd HOST:PORT] HSMSIM_COMMAND...

Starts the emulator (`hsmsim`, pki-lab/mldsa-firmware/emulator), which takes
`apdu HEX` lines and answers `ok CYCLES HEX`, and passes on what vsmartcard's
vpcd driver sends.  Every button press is simulated, except while the file
named in PICO2HSM_SIM_NOPRESS exists.  For tests only.
"""
import os
import socket
import subprocess
import sys
import time

ATR = bytes.fromhex("3BFE1800008131FE458031815448534D31738021408107FA")


def main():
    args, where = sys.argv[1:], "127.0.0.1:35963"
    if args[:1] == ["--vpcd"]:
        where, args = args[1], args[2:]
    sim = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    print(sim.stdout.readline().strip(), flush=True)
    host, port = where.rsplit(":", 1)
    s = socket.create_connection((host, int(port)))
    f = s.makefile("rb")
    while head := f.read(2):
        m = f.read(int.from_bytes(head, "big"))
        if m == b"\4":
            out = ATR
        elif len(m) == 1:
            continue  # power off, power on, reset: the emulated board stays on
        else:
            start = time.time()
            nobody = os.path.exists(os.environ.get("PICO2HSM_SIM_NOPRESS", ""))
            sim.stdin.write(f"button {'off' if nobody else 'on'}\n")
            sim.stdin.flush()
            sim.stdout.readline()
            sim.stdin.write(f"apdu {m.hex()}\n")
            sim.stdin.flush()
            line = sim.stdout.readline().split()
            if line[:1] != ["ok"]:
                raise SystemExit(f"emulator: {line}")
            out = bytes.fromhex(line[2])
            # Never the data: it can hold a PIN.
            print(f"{m[:4].hex()} {len(m)} bytes: {out[-2:].hex()}, {len(out) - 2} bytes, "
                  f"{time.time() - start:.1f} s", flush=True)
        s.sendall(len(out).to_bytes(2, "big") + out)


if __name__ == "__main__":
    main()
