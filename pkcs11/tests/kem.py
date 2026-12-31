#!/usr/bin/env python3
"""ML-KEM through the driver's own C functions, asked for as a program would.

  kem.py MODULE PIN KEY_ID_HEX

Finds the key by its ID, encapsulates and decapsulates, reads the secret's
value from the session object, and checks what has to be refused.
"""
import ctypes as c
import sys

UL, P = c.c_ulong, c.POINTER
TRUE, FALSE = b"\1", b"\0"
CLASS, TOKEN, VALUE, KEY_TYPE, ID, SENSITIVE, VALUE_LEN, EXTRACTABLE = 0, 1, 0x11, 0x100, 0x102, 0x103, 0x161, 0x162
PRIVATE, PUBLIC, SECRET, ML_KEM, GENERIC = 3, 2, 4, 0x49, 0x10


class Attribute(c.Structure):
    _fields_ = [("type", UL), ("value", c.c_void_p), ("length", UL)]


class Mechanism(c.Structure):
    _fields_ = [("mechanism", UL), ("parameter", c.c_void_p), ("length", UL)]


class Interface(c.Structure):
    _fields_ = [("name", c.c_char_p), ("functions", c.c_void_p), ("flags", UL)]


def template(**values):
    names = globals()
    out = (Attribute * len(values))()
    for a, (k, v) in zip(out, values.items()):
        v = v if isinstance(v, bytes) else bytes(UL(v))
        a.type, a.value, a.length = names[k], c.cast(c.create_string_buffer(v, len(v)), c.c_void_p), len(v)
    return out


def main():
    module, pin, key_id = sys.argv[1], sys.argv[2].encode(), bytes.fromhex(sys.argv[3])
    lib = c.CDLL(module)
    i, version = P(Interface)(), (c.c_ubyte * 2)(3, 2)
    assert lib.C_GetInterface(b"PKCS 11", version, c.byref(i), UL(0)) == 0
    # After the version: every function in the order of PKCS#11 3.2.
    table = c.cast(i.contents.functions + c.sizeof(c.c_void_p), P(c.c_void_p))

    def call(n, *args, want=0):
        r = c.CFUNCTYPE(UL, *[c.c_void_p if isinstance(a, (c.Array, type(None))) else type(a) for a in args])(table[n])(*args)
        assert r == want, f"function {n}: {r:#x}, not {want:#x}"

    INIT, SLOTS, OPEN, LOGIN, DESTROY, GET, FIND_INIT, FIND, FIND_END = 0, 4, 12, 18, 22, 24, 26, 27, 28
    ENCAPSULATE, DECAPSULATE = 92, 93
    call(INIT, None)
    n, slots = UL(8), (UL * 8)()
    call(SLOTS, c.c_ubyte(1), slots, c.pointer(n))
    s = UL()
    call(OPEN, UL(slots[0]), UL(4), None, None, c.pointer(s))     # read-only: nothing is stored
    call(LOGIN, s, UL(1), c.create_string_buffer(pin), UL(len(pin)))

    def find(kind):
        t, h, n = template(CLASS=kind, KEY_TYPE=ML_KEM, ID=key_id), UL(), UL()
        call(FIND_INIT, s, t, UL(len(t)))
        call(FIND, s, c.pointer(h), UL(1), c.pointer(n))
        call(FIND_END, s)
        assert n.value == 1, "key not found"
        return h

    def value(h, size=32, want=0):
        room = c.create_string_buffer(size)
        t = (Attribute * 1)(Attribute(VALUE, c.cast(room, c.c_void_p), size))
        call(GET, s, h, t, UL(1), want=want)
        return room.raw

    private, public = find(PRIVATE), find(PUBLIC)
    value(private, want=0x11)                                     # sensitive
    mech = c.pointer(Mechanism(0x17, None, 0))
    good = template(CLASS=SECRET, KEY_TYPE=GENERIC, TOKEN=FALSE, SENSITIVE=FALSE, EXTRACTABLE=TRUE, VALUE_LEN=32)
    size, a, b = UL(), UL(), UL()
    call(ENCAPSULATE, s, mech, public, good, UL(len(good)), None, c.pointer(size), c.pointer(a))
    ct = c.create_string_buffer(size.value)
    call(ENCAPSULATE, s, mech, public, good, UL(len(good)), ct, c.pointer(size), c.pointer(a))
    call(DECAPSULATE, s, mech, private, good, UL(len(good)), ct, size, c.pointer(b))
    assert a.value != b.value and value(a) == value(b) != bytes(32)
    for bad in (template(TOKEN=TRUE), template(SENSITIVE=TRUE), template(VALUE_LEN=16)):
        call(DECAPSULATE, s, mech, private, bad, UL(len(bad)), ct, size, c.pointer(b), want=0xD1)
    call(DECAPSULATE, s, mech, public, good, UL(len(good)), ct, size, c.pointer(b), want=0x68)
    call(DECAPSULATE, s, mech, private, good, UL(len(good)), ct, UL(size.value - 1), c.pointer(b), want=0x41)
    call(DESTROY, s, a)
    value(a, want=0x82)                                           # gone
    print("ML-KEM works")


if __name__ == "__main__":
    main()
