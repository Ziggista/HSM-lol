"""An emulated version 5 board: QEMU running stm32u5/emu, and the serial
protocol to talk to it."""
import os
import pathlib
import select
import struct
import subprocess
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
ELF = os.environ.get("EMU_ELF", str(HERE / "../target/thumbv8m.main-none-eabihf/release/emu"))
sys.path.insert(0, str(HERE / ".."))

PIN, SO_PIN = b"648219", bytes.fromhex("3537363231383830")


class Dead(Exception):
    """The device went away: restarted, or crashed."""


class Device:
    def __init__(self, number=1, seed=None, elf=ELF):
        # The emulator's memory for what the host sets: seed, number.
        seed = int.from_bytes(os.urandom(8), "little") if seed is None else seed
        args = ["qemu-system-arm", "-M", "mps2-an505", "-cpu", "cortex-m33", "-display", "none", "-monitor", "none"]
        args += ["-serial", "stdio", "-kernel", elf]
        for at, v in ((0, seed & 0xFFFFFFFF), (4, seed >> 32), (8, number)):
            args += ["-device", f"loader,addr={0x80700000 + at:#x},data={v:#x},data-len=4"]
        # An emulator left behind would take a whole processor.
        args = ["setpriv", "--pdeathsig", "KILL"] + args
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
        self.buf = b""
        self.said = ""
        self.version = self.wait_up()

    def close(self):
        self.p.kill()
        self.p.wait()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def _fill(self, n, end):
        while len(self.buf) < n:
            left = end - time.time()
            if left <= 0 or not select.select([self.p.stdout], [], [], left)[0]:
                raise TimeoutError(f"no answer; it said: {self.said!r}")
            got = os.read(self.p.stdout.fileno(), 65536)
            if not got:
                raise Dead("the emulator ended")
            self.buf += got

    def frame(self, timeout):
        end = time.time() + timeout
        self._fill(3, end)
        kind, n = self.buf[0:1], struct.unpack_from("<H", self.buf, 1)[0]
        self._fill(3 + n, end)
        data, self.buf = self.buf[3 : 3 + n], self.buf[3 + n :]
        if kind == b"!":
            self.said += data.decode(errors="replace")
            return self.frame(end - time.time())
        if kind == b"X":
            raise Dead(self.said)
        return kind, data

    def wait_up(self, timeout=60):
        """Until the firmware runs; what the loader's logic said was there."""
        while True:
            kind, data = self.frame(timeout)
            if kind == b"U":
                return struct.unpack("<I", data)[0]

    def _send(self, kind, data=b""):
        self.p.stdin.write(kind + struct.pack("<H", len(data)) + data)

    def ask(self, kind, data=b"", timeout=60):
        self._send(kind, data)
        got, answer = self.frame(timeout)
        if got == b"U":
            self.version = struct.unpack("<I", answer)[0]
            raise Dead("restarted")
        assert got == kind, (got, answer)
        return answer

    # What a person or the host's USB port does.
    def button(self, pressing):
        self.ask(b"B", bytes([pressing]))

    def replug(self):
        """USB out and in again, without losing power."""
        self.ask(b"S")

    def restart(self):
        self._send(b"R")
        self.version = self.wait_up()

    def cut_after(self, writes):
        self.ask(b"C", struct.pack("<I", writes))

    def info(self):
        return dict(zip(("refused", "writes", "stack", "lights"), struct.unpack("<4I", self.ask(b"I"))))

    # The front panel of "Large" rev C.
    def switches(self, **on):
        """DIP switches: arm (5), w72 (6), lock (8); and what is broken."""
        bits = dict(arm=1, lock=2, w72=4, no_expander=8, no_chip_b=16)
        self.ask(b"P", bytes([sum(bits[k] for k, v in on.items() if v)]))

    def screen(self):
        t = self.ask(b"T").decode()
        return [t[i : i + 16].rstrip() for i in range(0, 64, 16)]

    def wait_screen(self, text, timeout=60):
        end = time.time() + timeout
        while text not in " ".join(seen := self.screen()):
            assert time.time() < end, f"{text!r} never came: {seen}"
            time.sleep(0.05)
        return seen

    def approve_light(self):
        """Is it on, and was it since the screen was last read?"""
        lights = self.info()["lights"]
        return bool(lights & 4), bool(lights & 8)

    def debug_lights(self):
        """Lights 0 to 7, once the firmware has looked again."""
        time.sleep(0.5)
        return self.info()["lights"] >> 8

    def left(self):
        """Bytes that aren't blank: main chip, backups A and B, big flash."""
        return struct.unpack("<4I", self.ask(b"L"))

    def wait_wipe(self, timeout=60):
        """The board has restarted into the wipe."""
        kind, _ = self.frame(timeout)
        assert kind == b"W", kind

    # Commands.
    def select(self):
        """The SmartCard-HSM applet."""
        self.ok(0x00, 0xA4, 0x04, 0x00, bytes.fromhex("E82B0601040181C31F0201"))

    def raw(self, apdu, timeout=120):
        r = self.ask(b"A", apdu, timeout)
        data = r[:-2]
        while r[-2] == 0x61:  # an ML-DSA-87 signature comes in two parts
            r = self.ask(b"A", bytes.fromhex("00C00000000000"), timeout)
            data += r[:-2]
        return data, int.from_bytes(r[-2:], "big")

    def send(self, cla, ins, p1, p2, data=b"", timeout=120):
        lc = b"\0" + struct.pack(">H", len(data)) if data else b"\0"
        return self.raw(bytes([cla, ins, p1, p2]) + lc + data + b"\0\0", timeout)

    def ok(self, *a, **k):
        data, sw = self.send(*a, **k)
        assert sw == 0x9000, f"{a[:4]}: {sw:04X}"
        return data

    def login(self, so=False):
        return self.send(0x00, 0x20, 0x00, 0x88 if so else 0x81, SO_PIN if so else PIN)[1]

    def initialize(self):
        """A new device: set the PINs."""
        tlv = lambda t, v: bytes([t, len(v)]) + v
        self.ok(0x80, 0x50, 0, 0, tlv(0x80, b"\0\1") + tlv(0x81, PIN) + tlv(0x82, SO_PIN) + tlv(0x91, b"\3"))
