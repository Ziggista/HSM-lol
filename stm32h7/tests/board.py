"""An emulated board of family 6 (ball version): QEMU running the loader's and
the firmware's code, and the model of the SE052F from the firmware's own tests
on the other end of a serial port.  Each part can be damaged, replaced or put
back to an older state."""
import importlib.util
import json
import os
import pathlib
import struct
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE / "../.."
BUILD = pathlib.Path(os.environ.get("EMU_DIR", HERE / "../target/thumbv7em-none-eabihf/release"))
KEY = os.environ.get("U5_BOOT_KEY", "/mnt/project-files/keys-test-only/u5-boot-key0")


def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    m = importlib.util.module_from_spec(spec)
    sys.modules[name] = m
    spec.loader.exec_module(m)
    return m


_h7 = _load("image_h7", HERE / "../image.py")
_h7.for_emulator()
image = sys.modules["image"] = _h7.image
base = _load("device", ROOT / "stm32u5/tests/device.py")
Dead, PIN, SO_PIN = base.Dead, base.PIN, base.SO_PIN

FLASH, A, B = range(3)
MEMORIES = [0x60100000, 0x60600000, 0x60A00000]
SIZE, IMAGE_AT = 4 << 20, 1 << 20
SECTOR = 4096
# As in emu/build.rs and app/build.rs.  Interrupts come on top of whatever a
# command has on the stack: on a real board that is USB, which no emulated or
# modelled board has.  So every command has to leave this much free, and
# test_whole.py checks that USB needs less.
STACK, FOR_USB = 128 << 10, 12 << 10


def _model():
    """The test program that holds the SE052F model."""
    cmd = ["cargo", "test", "-p", "pico2hsm-firmware", "--lib", "--target", "x86_64-unknown-linux-gnu"]
    cmd += ["--no-default-features", "--features", "stm32h7s3,mldsa", "--no-run", "--message-format=json"]
    out = subprocess.run(cmd, cwd=ROOT, check=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout
    found = [json.loads(x).get("executable") for x in out.splitlines() if x.startswith(b"{")]
    return [f for f in found if f][-1]


MODEL = os.environ.get("SE05X_MODEL") or _model()


class SecureChip:
    """One SE052F; it keeps what it knows when a board restarts."""

    def __init__(self):
        self.dir = tempfile.TemporaryDirectory(prefix="se05x-")
        self.path = self.dir.name + "/wires"
        env = dict(os.environ, SE05X_SOCKET=self.path)
        args = ["setpriv", "--pdeathsig", "KILL", MODEL, "--ignored", "--exact", "secure_chip::se05x::model::serve"]
        self.p = subprocess.Popen(args, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        while not os.path.exists(self.path):
            assert self.p.poll() is None, "the model ended"
            time.sleep(0.01)

    def close(self):
        self.p.kill()
        self.p.wait()
        self.dir.cleanup()


def make(security, release="2.3.0", key=None, elf=None):
    """The firmware as an image of this security version."""
    with tempfile.TemporaryDirectory() as t:
        out = t + "/image"
        cmd = [sys.executable, str(HERE / "../image.py"), "--emulator", "make", str(elf or BUILD / "emu-h7"), out]
        cmd += ["--key", key or KEY, "--security", str(security), "--release", release]
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
        return pathlib.Path(out).read_bytes()


class Board(base.Device):
    def __init__(self, img, number=1, chip=None, starts=True):
        """`chip`: an SE052F that lives longer than this board."""
        self.monitor = tempfile.mktemp(prefix="hsm-qemu-")
        self.port = self.monitor + "-serial"  # this emulator has none
        self.own_chip = chip is None
        self.chip = chip or SecureChip()
        self.factory = tempfile.NamedTemporaryFile(prefix="hsm-image-")
        self.factory.write(img.ljust(IMAGE_AT, b"\xff"))
        self.factory.flush()
        seed = int.from_bytes(os.urandom(8), "little")
        args = ["qemu-system-arm", "-M", "mps2-an500", "-cpu", "cortex-m7", "-display", "none"]
        args += ["-monitor", f"unix:{self.monitor},server,nowait", "-serial", "stdio", "-serial", f"unix:{self.chip.path}"]
        args += ["-kernel", str(BUILD / "emu-loader-h7")]
        args += ["-device", f"loader,file={self.factory.name},addr=0x20100000,force-raw=on"]
        for at, v in ((0, seed & 0xFFFFFFFF), (4, seed >> 32), (8, number)):
            args += ["-device", f"loader,addr={0x60E20000 + at:#x},data={v:#x},data-len=4"]
        args = ["setpriv", "--pdeathsig", "KILL"] + args
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
        self.buf, self.said, self.sent = b"", "", b""
        self.version = self.source = None
        if starts:
            self.wait_up()

    def close(self):
        super().close()
        self.factory.close()
        if self.own_chip:
            self.chip.close()

    def wait_up(self, timeout=60):
        """The security version that runs; `source`: the memory it came from."""
        while True:
            kind, data = self.frame(timeout)
            if kind == b"U":
                self.version, self.source = struct.unpack("<IB", data)
                return self.version

    def ask(self, kind, data=b"", timeout=60):
        self._send(kind, data)
        got, answer = self.frame(timeout)
        if got == b"U":
            self.version, self.source = struct.unpack("<IB", answer)
            raise Dead("restarted")
        assert got == kind, (got, answer)
        return answer

    def cut_after(self, writes):
        self.ask(b"C", struct.pack("<I", writes))

    def left(self):
        """Bytes of the key store that aren't blank: flash, A, B."""
        return struct.unpack("<3I", self.ask(b"L"))

    def faults(self, *gone, **on):
        """Memories that don't answer, and DIP switches: arm (5), lock (8)."""
        bits = dict(arm=1, lock=2, w72=4, no_expander=8, keys=128)
        self.ask(b"P", bytes([sum(bits[k] for k, v in on.items() if v) | sum(16 << m for m in gone)]))

    def switches(self, **on):
        self.faults(**on)

    def haste(self, times):
        self.ask(b"H", bytes([times]))

    def content(self, which):
        return self.memory(MEMORIES[which], SIZE, tempfile.mktemp(prefix="hsm-mem-"))

    def freeze(self):
        """No more writes in the background; only a restart ends it."""
        self.ask(b"F")

    def put(self, which, at, data):
        self.ask(b"M", struct.pack("<BI", which, at) + data)

    def put_back(self, which, old):
        """Someone swaps the chip for a copy made earlier."""
        now = self.content(which)
        for at in range(0, SIZE, SECTOR):
            if old[at : at + SECTOR] != now[at : at + SECTOR]:
                self.put(which, at, old[at : at + SECTOR])

    def spoil(self, which, store=True, firmware=False):
        """Garbage over a memory."""
        self.freeze()
        image, end = IMAGE_AT // SECTOR, SIZE // SECTOR
        for first, last, wanted in ((0, image, store), (image, 2 * image, firmware), (2 * image, end, store)):
            if wanted:
                self.ask(b"G", struct.pack("<BHH", which, first, last - first))
