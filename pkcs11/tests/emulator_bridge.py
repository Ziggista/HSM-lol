#!/usr/bin/env python3
"""Show the emulated board as a smart card to pcscd.

  emulator_bridge.py [--vpcd HOST:PORT] HSMSIM_COMMAND...
  emulator_bridge.py [--vpcd HOST:PORT] --stm32u5 [--keys] [NUMBER]

Starts the emulator (`hsmsim`, pki-lab/mldsa-firmware/emulator), which takes
`apdu HEX` lines and answers `ok CYCLES HEX`, and passes on what vsmartcard's
vpcd driver sends.  With --stm32u5 it is board version 5 in QEMU
(stm32u5/tests/device.py; build and sign stm32u5/emu first); with --keys it has
the keys of "Large".  They type what the file named in PICO2HSM_SIM_PINS says:
lines like `USER PIN=648219` or, for one prompt only, `OLD USER PIN=…`, and
cancel where it says nothing.  NUMBER is the chip's own, 1 without.  What the PC sends then goes to the file named in
PICO2HSM_SIM_SENT, to look for PINs in.  FF 69 from pinpad_ifd.c is a PIN entry
that the reader was asked for.  Every button press is simulated, except while the file
named in PICO2HSM_SIM_NOPRESS exists.  For tests only.
"""
import os
import pathlib
import socket
import subprocess
import sys
import time

ATR = bytes.fromhex("3BFE1800008131FE458031815448534D31738021408107FA")


class Hsmsim:
    def __init__(self, command):
        self.p = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        print(self.p.stdout.readline().strip(), flush=True)

    def say(self, line):
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()
        return self.p.stdout.readline().split()

    def button(self, pressing):
        self.say(f"button {'on' if pressing else 'off'}")

    def apdu(self, command):
        line = self.say(f"apdu {command.hex()}")
        if line[:1] != ["ok"]:
            raise SystemExit(f"emulator: {line}")
        return bytes.fromhex(line[2])


class Stm32u5:
    def __init__(self, keys=False, number=1):
        sys.path.insert(0, str(pathlib.Path(__file__).parents[2] / "stm32u5/tests"))
        from device import Device
        self.d = Device(number)
        self.button = self.d.button
        self.keys = keys
        if keys:
            self.d.switches(keys=True)
            self.d.restart()
            self.d.switches(keys=True)

    def apdu(self, command):
        if not self.keys:
            return self.d.ask(b"A", command, 120)
        with open(os.environ["PICO2HSM_SIM_SENT"], "ab") as f:
            f.write(command)
        kind = b"V" if command[:2] == b"\xFF\x69" else b"A"
        self.d._send(kind, command[2:] if kind == b"V" else command)
        done = ""
        while True:
            self.d._send(b"T")
            while (got := self.d.frame(120))[0] not in (kind, b"T"):
                pass
            if got[0] == kind:
                # The answers to the last keys and the screen are still to come.
                while self.d.frame(10)[0] != b"T":
                    pass
                return got[1]
            title = got[1][:16].decode().strip()
            if title != done and title.split(" ")[0] in ("ENTER", "NEW", "REPEAT", "OLD") and title.endswith("PIN"):
                done = title
                self.type(title)
            time.sleep(0.02)

    def type(self, title):
        with open(os.environ["PICO2HSM_SIM_PINS"]) as f:
            pins = dict(line.rstrip("\n").split("=", 1) for line in f if "=" in line)
        pin = pins.get(title, pins.get(title.split(" ", 1)[1]))
        print(f"{title}: {'cancelled' if pin is None else 'typed'}", flush=True)
        self.d.type("<" if pin is None else pin + "\r")


def main():
    args, where = sys.argv[1:], "127.0.0.1:35963"
    if args[:1] == ["--vpcd"]:
        where, args = args[1], args[2:]
    if args[:1] == ["--stm32u5"]:
        sim = Stm32u5("--keys" in args, int(args[-1]) if args[-1].isdigit() else 1)
    else:
        sim = Hsmsim(args)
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
            sim.button(not os.path.exists(os.environ.get("PICO2HSM_SIM_NOPRESS", "")))
            out = sim.apdu(m)
            # Never the data: it can hold a PIN.
            print(f"{m[:4].hex()} {len(m)} bytes: {out[-2:].hex()}, {len(out) - 2} bytes, "
                  f"{time.time() - start:.1f} s", flush=True)
        s.sendall(len(out).to_bytes(2, "big") + out)


if __name__ == "__main__":
    main()
