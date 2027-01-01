#!/usr/bin/env python3
"""Make and check images for the STM32H7S3 (board family 6, ball version).

    image.py make ELF OUT.bin --key NAME --security N --release 2.3.0
    image.py check IMAGE.bin [--public HEX]
    image.py split IMAGE.bin           (the APDUs that send it, in hex)
    image.py loader ELF OUT.bin        (the 48 KB to write at 0x08000000, with its checksum)
    image.py new-key NAME              (writes NAME.seed)
    image.py public NAME               (what HSM_BOOT_KEYS wants)

The same format, keys and options as ../stm32u5/image.py, which does the
work; only the chip's number, the address and the room differ.  A new board
needs the image at 1 MB of each of its three memories (docs/STM32H7.md).
`make` cuts the program into the pieces that run inside the chip (inside.py)
before it signs.
With --emulator first: for the emulated board (tests/).
"""
import hashlib
import importlib.util
import pathlib
import struct
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import inside  # noqa: E402

_spec = importlib.util.spec_from_file_location("image_u5", pathlib.Path(__file__).parent / "../stm32u5/image.py")
image = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(image)
image.CHIP, image.SLOT = 0x485, 1 << 20
image.BOARD, image.FLASH = "stm32h7", 0x90000000
image.__doc__ = __doc__
_make = image.make


def make(a):
    with tempfile.TemporaryDirectory() as t:
        cut = pathlib.Path(t) / "cut"
        inside.cut(a.elf, cut, emulator=image.BOARD == "emu-h7")
        a.elf = str(cut)
        _make(a)
        pathlib.Path(a.out + ".json").write_text(pathlib.Path(f"{cut}.json").read_text())


image.make = make


LOADER_AT, LOADER = 0x08000000, 48 << 10


def loader(elf):
    """All 48 KB of it: the program, and the SHA-384 of the rest at the end."""
    out, room = bytearray(b"\xff" * LOADER), LOADER - 48
    off, = struct.unpack_from("<I", elf, 28)
    size, n = struct.unpack_from("<2H", elf, 42)
    for i in range(n):
        kind, start, _, at, length = struct.unpack_from("<5I", elf, off + i * size)
        at -= LOADER_AT
        if kind == 1 and length:
            if not 0 <= at <= at + length <= room:
                sys.exit("not the loader: outside its 48 KB")
            out[at:at + length] = elf[start:start + length]
    out[room:] = hashlib.sha384(out[:room]).digest()
    return bytes(out)


def for_emulator():
    image.BOARD, image.FLASH = "emu-h7", 0x60000000


if __name__ == "__main__":
    if "--emulator" in sys.argv:
        sys.argv.remove("--emulator")
        for_emulator()
    if "bench" in sys.argv[1:2]:
        sys.exit("no single file here: the loader goes into the chip, the image onto three memories")
    if "loader" in sys.argv[1:2]:
        if len(sys.argv) != 4:
            sys.exit("image.py loader ELF OUT.bin")
        pathlib.Path(sys.argv[3]).write_bytes(loader(pathlib.Path(sys.argv[2]).read_bytes()))
        sys.exit()
    image.main()
