"""ELF to a flat image for flash at 0x08000000.  Usage: elf2bin.py in.elf out.bin"""
import struct
import sys

d = open(sys.argv[1], "rb").read()
assert d[:6] == b"\x7fELF\x01\x01"
(off,), (size, count) = struct.unpack_from("<I", d, 28), struct.unpack_from("<HH", d, 42)
parts = []
for i in range(count):
    kind, at, _, where, n = struct.unpack_from("<5I", d, off + i * size)
    if kind == 1 and n:
        parts.append((where, d[at : at + n]))
base, end = 0x08000000, max(w + len(b) for w, b in parts)
assert min(w for w, _ in parts) == base
out = bytearray(b"\xff" * (end - base))
for w, b in parts:
    out[w - base : w - base + len(b)] = b
sp, pc = struct.unpack_from("<2I", out)
assert 0x20000000 < sp <= 0x20010000 and pc & 1 and base < pc < end
# The last sector belongs to the flash test and the coin cell's note.
assert len(out) <= 56 * 1024
open(sys.argv[2], "wb").write(out)
print(f"{sys.argv[2]}: {len(out)} bytes, starts at {pc:08X}, stack {sp:08X}")
