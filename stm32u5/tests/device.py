"""An emulated version 5 board: QEMU running stm32u5/emu, and the serial
protocol to talk to it."""
import os
import pathlib
import select
import struct
import socket
import subprocess
import sys
import tempfile
import threading
import time

HERE = pathlib.Path(__file__).resolve().parent
ELF = os.environ.get("EMU_ELF", str(HERE / "../target/thumbv8m.main-none-eabihf/release/emu"))
sys.path.insert(0, str(HERE / ".."))

PIN, SO_PIN = b"648219", bytes.fromhex("3537363231383830")


class Dead(Exception):
    """The device went away: restarted, or crashed."""


class Device:
    port = None     # the emulated ball board (stm32h7/tests) has no serial port

    def __init__(self, number=1, seed=None, elf=ELF):
        self.monitor = tempfile.mktemp(prefix="hsm-qemu-")
        # The emulator's memory for what the host sets: seed, number.
        seed = int.from_bytes(os.urandom(8), "little") if seed is None else seed
        args = ["qemu-system-arm", "-M", "mps2-an505", "-cpu", "cortex-m33", "-display", "none", "-monitor", f"unix:{self.monitor},server,nowait"]
        args += ["-serial", "stdio", "-kernel", elf]
        # The board's own serial port; what it says with nobody there is lost.
        self.port = tempfile.mktemp(prefix="hsm-serial-")
        args += ["-serial", f"unix:{self.port},server=on,wait=off"]
        for at, v in ((0, seed & 0xFFFFFFFF), (4, seed >> 32), (8, number)):
            args += ["-device", f"loader,addr={0x80700000 + at:#x},data={v:#x},data-len=4"]
        # An emulator left behind would take a whole processor.
        args = ["setpriv", "--pdeathsig", "KILL"] + args
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
        self.buf = b""
        self.said = ""
        self.sent = b""  # everything the board has sent
        self.version = self.wait_up()

    def close(self):
        self.p.kill()
        self.p.wait()
        for path in filter(None, (self.monitor, self.port)):
            pathlib.Path(path).unlink(missing_ok=True)

    def memory(self, at, size, path):
        """The board's memory as it is now."""
        with socket.socket(socket.AF_UNIX) as s:
            s.connect(self.monitor)
            f = s.makefile("rwb")
            f.write(f'memsave {at:#x} {size} "{path}"\nquit_not\n'.encode())
            f.flush()
            while b"unknown command: 'quit_not'" not in f.readline():
                pass
        data = pathlib.Path(path).read_bytes()
        os.unlink(path)
        assert len(data) == size
        return data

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
            self.sent += got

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

    def cut_after(self, writes, only_tries=False):
        """Pull the plug in the middle of that write from now; `only_tries`:
        of a PIN's tries, since the RSA stock writes when it likes."""
        self.ask(b"C", struct.pack("<IB", writes, only_tries))

    def info(self):
        return dict(zip(("refused", "writes", "stack", "lights"), struct.unpack("<4I", self.ask(b"I"))))

    # The front panel of "Large" rev C.
    def switches(self, **on):
        """DIP switches: arm (5), w72 (6), lock (8); and what is broken."""
        bits = dict(arm=1, lock=2, w72=4, no_expander=8, no_chip_b=16, keys=32)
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

    # The keys: `down` holds those of `KEYS` that are in it, all at once.
    KEYS = "0ABC\r123Dv456E^789F<"

    def down(self, keys=""):
        self._send(b"K", struct.pack("<I", sum(1 << self.KEYS.index(k) for k in keys)))

    def type(self, text):
        """While a command waits for it, so the answers come later."""
        time.sleep(0.1)  # all keys are seen up first
        for k in text:
            self.down(k)
            time.sleep(0.05)
            self.down()
            time.sleep(0.05)

    def after(self, kind=b"A", timeout=30):
        """The answer that comes among those to what a person did."""
        while (got := self.frame(timeout))[0] != kind:
            if got[0] == b"U":
                raise Dead("restarted")
            assert got[0] in b"KTPB", got
        return got[1]

    def reads(self, text, timeout=10):
        """Wait for a text on the screen while a command runs."""
        end = time.time() + timeout
        while True:
            self._send(b"T")
            seen = self.after(b"T").decode()
            if text in seen:
                return seen
            assert time.time() < end, f"{text!r} never came: {seen}"
            time.sleep(0.02)

    def ask_pins(self, command, *prompts, kind=b"A"):
        """A command whose PINs come from the keys: (title, what to type)."""
        self._send(kind, command)
        for title, text in prompts:
            self.reads(title)
            self.type(text + "\r")
        r = self.after(kind)
        return int.from_bytes(r[-2:], "big") if len(r) > 1 else r[0]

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


class Terminal:
    """A terminal program on the board's serial port (docs/SERIAL_CLI.md).
    Lines end in CR, as the Enter key sends it."""

    def __init__(self, d):
        self.s = socket.socket(socket.AF_UNIX)
        self.s.connect(d.port)
        self.seen = b""   # everything
        self.read = 0     # how much of it a test has looked at
        # A terminal never makes the board wait.
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        try:
            while got := self.s.recv(65536):
                self.seen += got
        except OSError:
            pass  # closed

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.s.close()

    def _wait(self, good, timeout):
        """Until `good` of what is new; that much of it."""
        end = time.time() + timeout
        while not good(new := self.seen[self.read :]):
            if time.time() > end:
                raise TimeoutError(new.decode(errors="replace"))
            time.sleep(0.01)
        return new

    def type(self, text):
        self.s.sendall(text.replace("\r\n", "\r").replace("\n", "\r").encode())

    def until(self, *ends, timeout=60):
        """What comes until one of these ends it."""
        new = self._wait(lambda new: new.endswith(tuple(e.encode() for e in ends)), timeout)
        self.read += len(new)
        return new.decode().replace("\r\n", "\n")

    def wait_for(self, text, timeout=60):
        """What comes until this has come, and maybe more; `until` has it again."""
        return self._wait(lambda new: text.encode() in new, timeout).decode().replace("\r\n", "\n")

    def say(self, command, timeout=60):
        """Run a command: all that it says."""
        self.type(command + "\r")
        return self.until("OK\r\n> ", "OK\r\nuser> ", "OK\r\nofficer> ", "OK\r\nuser+officer> ", timeout=timeout)

    def refused(self, command, why, timeout=60):
        self.type(command + "\r")
        out = self.wait_for("\nNO: ", timeout)
        out = self.until("\n> ", "\nuser> ", "\nofficer> ", "\nuser+officer> ", timeout=timeout)
        assert why in out.split("\nNO: ")[1], out
        return out


def block(out, label):
    """The PEM block that somebody would copy off the screen."""
    begin, end = f"-----BEGIN {label}-----", f"-----END {label}-----"
    return out[out.index(begin) : out.index(end) + len(end)]
