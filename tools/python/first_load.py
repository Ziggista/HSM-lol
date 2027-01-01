#!/usr/bin/env python3
"""Put the loader and the first firmware onto a new family 6 ball board.

    first_load.py LOADER IMAGE [--port /dev/ttyUSB0]

LOADER is stm32h7's `loader-h7` (the ELF file, or a flat .bin), IMAGE what
`stm32h7/image.py make` wrote.  Over the SERIAL USB port, with power from the
PC port:

1. ST's own loader, which the BOOT button starts, puts `fill-h7` into the
   chip's RAM and runs it.
2. `fill-h7` writes IMAGE to the 64 MB flash and LOADER into the chip, and
   reads both back.  It also gives the chip 192 KB of code memory (two option
   bytes, which can be changed back while the chip is open).
3. The board restarts and is asked how it is.  It then copies the firmware to
   both backup chips by itself.

It works only while the chip is open.  Keys that a board already has stay:
nothing else is written.  So it also mends a board whose
firmware is broken.

Needs `pyserial` and `cryptography` 47+.
"""
import argparse
import hashlib
import importlib.util
import pathlib
import struct
import sys
import time
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
HELPER = ROOT / "stm32h7/target/thumbv7em-none-eabihf/release/fill-h7"
CHIP_ID = 0x485
SECTOR, PAGE, LOADER_PAGES, LOADER_AT = 4096, 8192, 6, 0x08000000
ACK, NACK = 0x79, 0x1F
DONE, SAME, AGAIN, REFUSED, FAILED = range(5)
TALK = 2
W25Q512 = (bytes.fromhex("EF4020"), bytes.fromhex("EF7020"))
TEST_KEY = b"HSM-H7-TEST-KEY!"
BLINKS = "1 no good image, 2 too old, 3 the chip's flash, 4 not set up as it should be, 5 signature check, 6 working memory, 7 the loader is damaged, 8 code memory too small"


class Problem(Exception):
    """What went wrong, in words for the person at the board."""


# ─── Files ───────────────────────────────────────────────────────────────────


def flat(path):
    """(address, bytes) of what an ELF file loads; a .bin has no address."""
    e = pathlib.Path(path).read_bytes()
    if e[:4] != b"\x7fELF":
        return None, e
    table, = struct.unpack_from("<I", e, 28)
    size, count = struct.unpack_from("<2H", e, 42)
    parts = [struct.unpack_from("<5I", e, table + i * size) for i in range(count)]
    parts = [(at, e[off:off + n]) for kind, off, _, at, n in parts if kind == 1 and n]
    if not parts:
        raise Problem(f"{path} holds no program")
    first = min(at for at, _ in parts)
    out = bytearray(b"\xff" * (max(at + len(d) for at, d in parts) - first))
    for at, d in parts:
        out[at - first:at - first + len(d)] = d
    return first, bytes(out)


def read_loader(path):
    at, loader = flat(path)
    if at not in (None, LOADER_AT) or b"HSM-H7-" not in loader:
        raise Problem(f"{path} isn't the loader of this board (loader-h7)")
    # Its last 48 bytes are the SHA-384 of the rest: the loader checks itself
    # at every start.  `image.py loader` adds them, and so does this.
    size = LOADER_PAGES * PAGE
    if len(loader) > size - 48:
        if len(loader) != size:
            raise Problem(f"{path} is too large for a loader")
        if hashlib.sha384(loader[:-48]).digest() != loader[-48:]:
            raise Problem(f"{path} is damaged: its check value is wrong")
        return loader
    loader = loader.ljust(size - 48, b"\xff")
    return loader + hashlib.sha384(loader).digest()


def read_image(path, loader):
    """The image, if `loader` will start it: (bytes, security version)."""
    spec = importlib.util.spec_from_file_location("image_h7", ROOT / "stm32h7/image.py")
    tool = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(tool)
    tool = tool.image
    image = pathlib.Path(path).read_bytes()
    if image[:8] != tool.MAGIC:
        raise Problem(f"{path} isn't a firmware image; make one with stm32h7/image.py")
    signer = hashlib.sha384(image[-tool.END_PART:][:tool.PK]).digest()
    if signer not in loader:
        raise Problem("this loader doesn't accept the key that signed this firmware")
    try:
        security, _ = tool.check(image, [signer])
    except SystemExit as e:
        raise Problem(f"{path}: {e}") from None
    return image, security


# ─── ST's loader (AN3155) ────────────────────────────────────────────────────


def xor(data):
    x = 0
    for b in data:
        x ^= b
    return x


class St:
    """`port` is a pyserial port, or something like one."""

    def __init__(self, port):
        self.p = port

    def reply(self, what, timeout=3):
        self.p.timeout = timeout
        b = self.p.read(1)
        if b != bytes([ACK]):
            raise Problem(f"ST's loader {'refused' if b == bytes([NACK]) else 'gave no answer to'} {what}")

    def listening(self):
        """Whether it is there.  It measures the speed by the first byte; if
        it has done that already, it refuses two of them as a command."""
        self.p.parity, self.p.timeout = "E", 0.3
        self.p.reset_input_buffer()
        for _ in range(2):
            self.p.write(b"\x7f")
            if self.p.read(1) in (bytes([ACK]), bytes([NACK])):
                return True
        return False

    def command(self, op, what):
        self.p.write(bytes([op, op ^ 0xFF]))
        self.reply(what)

    def address(self, at, what):
        a = struct.pack(">I", at)
        self.p.write(a + bytes([xor(a)]))
        self.reply(what)

    def chip(self):
        self.command(2, "the question what it is")
        n = self.p.read(1)
        answer = self.p.read(n[0] + 1) if n else b""
        self.reply("the question what it is")
        return int.from_bytes(answer, "big")

    def write(self, at, data):
        data += b"\xff" * (-len(data) % 4)
        for i in range(0, len(data), 256):
            d = data[i:i + 256]
            self.command(0x31, "writing to memory")
            self.address(at + i, "writing to memory")
            d = bytes([len(d) - 1]) + d
            self.p.write(d + bytes([xor(d)]))
            self.reply("writing to memory")

    def read(self, at, n):
        out = b""
        while len(out) < n:
            k = min(256, n - len(out))
            self.command(0x11, "reading memory")
            self.address(at + len(out), "reading memory")
            self.p.write(bytes([k - 1, k - 1 ^ 0xFF]))
            self.reply("reading memory")
            got = self.p.read(k)
            if len(got) != k:
                raise Problem("ST's loader stopped in the middle of an answer")
            out += got
        return out

    def go(self, at):
        self.command(0x21, "starting the helper")
        self.address(at, "starting the helper")


# ─── fill-h7 ─────────────────────────────────────────────────────────────────


class Helper:
    def __init__(self, port):
        self.p = port

    def once(self, command, arg=0, data=b"", timeout=10):
        """(status, answer), or nothing if none came whole."""
        q = command + struct.pack("<IH", arg, len(data)) + data
        self.p.reset_input_buffer()
        self.p.write(b"\xa5\x5a" + q + struct.pack("<I", zlib.crc32(q)))
        self.p.timeout = timeout
        head = self.p.read(3)
        if len(head) < 3 or head[0] != 0xA5:
            return None
        rest = self.p.read(head[2] + 4)
        if len(rest) != head[2] + 4 or zlib.crc32(head[1:] + rest[:-4]) != int.from_bytes(rest[-4:], "little"):
            return None
        return head[1], rest[:-4]

    def ask(self, command, arg=0, data=b"", timeout=10):
        for _ in range(4):
            got = self.once(command, arg, data, timeout)
            if got and got[0] != AGAIN:
                return got
        raise Problem("the helper on the board doesn't answer any more; press RESET with BOOT held and start again")

    def there(self, tries=1):
        self.p.parity = "N"
        return any(self.once(b"I", timeout=0.5) for _ in range(tries))


def about(h):
    _, d = h.ask(b"I")
    talk, closed, flash, store, floor, number = struct.unpack("<BB3sBI8s", d)
    if talk != TALK:
        raise Problem("fill-h7 and this program are of different versions")
    return dict(closed=closed, flash=flash, store=store, floor=floor, number=number[::-1].hex().upper())


def send(h, command, data, size, what, say):
    """In pieces; a piece that is there already isn't written again."""
    data += b"\xff" * (-len(data) % size)
    n, written = len(data) // size, 0
    for i in range(n):
        status, _ = h.ask(command, i, data[i * size:(i + 1) * size])
        if status not in (DONE, SAME):
            raise Problem(f"{what}: piece {i + 1} of {n} wasn't taken" + (" and doesn't read back" if status == FAILED else ""))
        written += status == DONE
        say(f"\r{what}: {100 * (i + 1) // n} %", end="")
    say(f"\r{what}: done, {written} of {n} pieces written")


# ─── The whole of it ─────────────────────────────────────────────────────────


def start_helper(port, helper, say, wait_s):
    """Until `fill-h7` runs, from whatever state the board is in."""
    h = Helper(port)
    st, asked, end = St(port), False, time.monotonic() + wait_s
    while not st.listening():
        if not asked:
            # It may still run from an earlier try.  Asked only once, and not
            # first: ST's loader takes the speed from the first byte it gets,
            # so anything but its own would put it off.
            if h.there():
                return h
            say("On the board: hold BOOT, press RESET, then let go of BOOT.")
            asked = True
        if time.monotonic() > end:
            raise Problem("ST's loader doesn't answer. Is PC plugged in too, for power? Is the chip still open?")
    chip = st.chip()
    if chip != CHIP_ID:
        raise Problem(f"this is another chip (number {chip:03X}, not {CHIP_ID:03X})")
    at, code = helper
    say("Starting the helper")
    st.write(at, code)
    if st.read(at, len(code)) != code:
        raise Problem("the helper doesn't read back from the chip's memory")
    st.go(at)
    if not h.there(6):
        raise Problem("the helper doesn't start")
    return h


def ask_firmware(port, say, wait_s):
    """Wait for the firmware's prompt and print how it is."""
    port.parity, port.timeout = "N", 1
    end, seen = time.monotonic() + wait_s, b""
    while not seen.endswith(b"> "):
        if time.monotonic() > end:
            raise Problem("everything is written, but the firmware doesn't answer. Press RESET without BOOT. "
                          f"If the light blinks red, count: {BLINKS}")
        port.write(b"\r")
        seen = port.read(200)
    port.write(b"ST\r")
    port.timeout, text, end = 2, b"", time.monotonic() + 20
    while b"\r\nOK\r\n" not in text and time.monotonic() < end:
        text += port.read(64)
    text = text.decode("ascii", "replace").replace("\r", "")
    for line in text.split("\n"):
        if line.startswith(("Serial number", "Firmware", "Self-tests", "Key store", "Secure chip")):
            say("  " + line)
    if "passed" not in text:
        raise Problem("the firmware runs, but its self-tests didn't pass")


def first_load(port, loader, image, helper, say=print, wait_s=120):
    """`port` at 115200 baud.  `loader` and `image` are paths."""
    code = read_loader(loader)
    data, security = read_image(image, code)
    at, _ = helper = flat(helper)
    if at is None:
        raise Problem("the helper must be the ELF file fill-h7")
    if TEST_KEY in code:
        say("This loader takes the TEST key, which everybody has: for the bench only, never for real keys.")
    h = start_helper(port, helper, say, wait_s)
    b = about(h)
    say(f"Board {b['number']}")
    if b["closed"]:
        raise Problem("this chip is closed")
    if b["flash"] not in W25Q512:
        raise Problem(f"the 64 MB flash doesn't answer as it should ({b['flash'].hex()})")
    if security < b["floor"]:
        raise Problem(f"this board has run security version {b['floor']} and takes nothing older; the image has {security}")
    if b["store"]:
        say("This board has a key store already. It stays as it is.")
    send(h, b"S", data, SECTOR, "Firmware", say)
    _, got = h.ask(b"C", len(data), timeout=30)
    if int.from_bytes(got, "little") != zlib.crc32(data):
        raise Problem("the firmware on the flash isn't what was sent")
    send(h, b"L", code, PAGE, "Loader", say)
    if h.ask(b"O")[0] == DONE:
        say("Code memory: 192 KB")
    h.ask(b"R")
    say("Restarting")
    ask_firmware(port, say, 60)
    say("The firmware runs. Leave the board on for five minutes: it now fills both backup chips.")


def choose_port():
    from serial.tools import list_ports

    found = [p.device for p in list_ports.comports() if p.vid == 0x1A86]  # its CH340
    if len(found) != 1:
        raise Problem(f"{'no' if not found else 'more than one'} SERIAL USB port found; name it with --port")
    return found[0]


def run(a):
    try:
        import serial
    except ImportError:
        sys.exit("this needs pyserial: pip install pyserial")
    try:
        with serial.Serial(a.port or choose_port(), 115200) as port:
            first_load(port, a.loader, a.image, a.helper)
    except (Problem, OSError) as e:
        sys.exit(f"\nNOT DONE: {e}")


def arguments(p):
    p.add_argument("loader", help="loader-h7, ELF or .bin")
    p.add_argument("image", help="the signed firmware")
    p.add_argument("--port", help="the SERIAL USB port, such as /dev/ttyUSB0 or COM5")
    p.add_argument("--helper", default=HELPER, help="fill-h7, if it isn't where cargo puts it")
    p.set_defaults(run=run)


def add_command(sub):
    """`first-load`, for hsm-flash.py."""
    arguments(sub.add_parser("first-load", help="put the first firmware onto a new ball board", description=__doc__,
                             formatter_class=argparse.RawDescriptionHelpFormatter))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    arguments(parser)
    args = parser.parse_args()
    args.run(args)
