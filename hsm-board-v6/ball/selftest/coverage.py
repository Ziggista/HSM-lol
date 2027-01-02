#!/usr/bin/env python3
"""Compares the self-test with both boards' wiring.

    python3 coverage.py           write coverage.md and coverage-100-leg.md
    python3 coverage.py --check   only check, and that both are up to date

Every wire and every part of a board has to appear in its table once, so
nothing can be forgotten silently, and every pin the program uses has to be
the pin that the board connects."""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
# Board: its KiCad files, its page, and its place among the lists in pins.rs.
BOARDS = {
    "HSM6B": (os.path.join(HERE, "..", "kicad", "HSM6B.kicad_"), "coverage.md", 1, "ball board"),
    "HSM6": (os.path.join(HERE, "..", "..", "kicad", "HSM6.kicad_"), "coverage-100-leg.md", 2, "100-leg board"),
}

# (what, wires, parts, how, what stays unproven)
# `how` is a test's name in the report, or:
#   load    the program arrives in the chip at all
#   meter   the operator measures it
#   eye     the operator sees it during the show of lights
#   none    nothing in this test finds a fault there
GROUPS = [
    ("Power from `PC` USB", "VBUS_USB VBUS", "J1 F1 U5 C42", "load", "The surge parts' protection"),
    ("3.3 V supply", r"\+3V3 GND SW33 FB33", "U2 L1 R61 R62 TP5 TP6", "supply meter", "Ripple, and its limit under full load"),
    ("Main chip's core supply", "VCORE SW12", "L2 C52 C11 C12 C35 C37 C54 C55", "core-supply", "Its exact voltage, and one missing capacitor of several"),
    ("Main chip", "", "U1", "load memory own-flash random sha256", "Its other built-in units, and work at full speed"),
    ("24 MHz crystal", "OSC_IN OSC_OUT", "Y1 C9 C10", "main-crystal", ""),
    ("Clock crystal", "LSE_IN LSE_OUT", "Y2 C47 C48", "time-crystal", "Exact time: the limit is 200 ppm"),
    ("32 MB memory's 1.8 V", "1V8", "U14", "big-ram meter", ""),
    ("32 MB memory", r"M_CLK M_CS M_D\d+ M_DQS[01]", "U13 R66", "big-ram", "Its speed: tested at 50 MHz, far below its limit"),
    ("64 MB flash", r"F_\w+", "U7 R70", "flash-64mb", "Most of its cells, and its speed: 50 MHz"),
    ("Backup chip A", "A_CS A_MISO A_MOSI A_SCK U3_HOLD", "U3 R55 R57", "backup-a", "Most of its cells. R57 missing may not show"),
    ("Backup chip B", "B_CS B_MISO B_MOSI B_SCK U4_HOLD", "U4 R58 R60", "backup-b", "Most of its cells. R60 missing may not show"),
    ("Backup lock", "BK_W", "R56 R59", "backup-lock switches", "One of R56 and R59 missing, since either does the job"),
    ("SE052F", "SE_RST SE_SCL SE_SDA SE_VDD", "U6 R63 R64 R65 C46", "se052f", "Its keys and its insides are left alone"),
    ("W72 power and switch 6", "W72_EN W72_G W72_3V3", "Q1 R111 R112 C84", "w72 switches", ""),
    ("W72 and its wires", "W_CS W_SCK W_MOSI W_MISO W_IRQ W_RST W_BOOT", "U10 JP6 R92 R93 R94 R95 C31", "w72", "Its insides, and signing with it"),
    ("W72's own two supplies", "W_SYS W_CORE", "TP3 TP4 C26 C27 C28 C29 C85", "w72 meter", ""),
    ("W72's pull-up on a spare leg", "W_NMI", "R91", "none", "The loader doesn't use that leg"),
    ("W72 radio crystal, left off", "W_XA W_XB", "Y3", "none", "Not fitted"),
    ("Light chip", "SPARE", "U12", "light-chip", ""),
    ("Eight debug lights", r"L[0-7] LK[0-7]", r"D1[1-8] R10[1-8]", "light-chip eye", "The chip finds joined wires, only the eye finds a dead light"),
    ("Main light", "LED LG LR", "D1 D2 R41 R42", "eye", ""),
    ("Light by APPROVE", "AP_LIT LA", "D21 R114 R117", "approve-wire eye", ""),
    ("Key board's APPROVE light", "KEY_LED", "Q2 R115 R116", "eye", "Needs the key board. The test plug doesn't show it"),
    ("Power lights, ON and W72", "LP LW", "D19 D20 R109 R110", "eye", ""),
    ("Screen", "SCR_SCL SCR_SDA SCR_P1 SCR_P2", "J3 JP1 JP2 R71 R72", "screen eye", "The chip finds a missing screen, only the eye finds bad dots"),
    ("Keys and switches 1 to 4", r"COL[1-3] ROW[1-4] K1A K1B K2A K2B K3A KD3A KCOL[12] KBTN_OK", "J7 D5 D6 D7 SW4", "keys",
     "A surge part, D5 to D7, that is missing on a wire it only protects"),
    ("Switch 5, erase arm", "ZERO", "", "switches", ""),
    ("Switch 7, spare", "SET7", "", "switches", ""),
    ("APPROVE button on the board", "BTN_OK", "SW2", "lights-seen", "The chip can't tell it from the key board's own. Use this one to answer the lights"),
    ("Case switch", "CASE", "J11", "case-switch", ""),
    ("RESET", "NRST", "SW3 C13", "reset-button", ""),
    ("BOOT", "BOOT0", "SW1 R10", "load", ""),
    ("`PC` USB data", "USB_DM USB_DP", "", "pc-usb", "Long cables and hubs"),
    ("`PC` USB-C plug sense", "CC1 CC2", "R52 R53", "pc-usb", "Only a C-to-C cable needs them, so use one, and try it both ways up"),
    ("`SERIAL USB`", "SER_DM SER_DP SER_RX SER_TX CH_RX CH_TX VBUS_SER", "J4 U8 U11 R83 R84", "load serial-usb", ""),
    ("`SERIAL USB` plug sense", "SER_CC1 SER_CC2", "R81 R82", "serial-usb", "As for the other port"),
    ("Coin cell", "BATT BATT_R VBAT", "BT1 D8 D9 R47 C6 C86", "coin-cell", "A slow leak: it is off for ten seconds only"),
    ("Debug pins", "SWDIO SWCLK SWO W_DIO W_CLK", "J2 J8", "none", "Nothing in normal use needs them"),
    ("Spare holes beside chips", "", "J9 J10", "none", "The wires on them are tested, the holes aren't"),
    ("Smoothing capacitors", "", r"C1 C[2-5] C7 C8 C1[4-9] C2[0-5] C30 C33 C34 C36 C38 C39 C4[01345] C5[01367] C58 C70 C8[123]", "none",
     "One missing out of many shows at most as an odd failure. The factory's camera finds it"),
    ("Left off on purpose", "", r"R12[1-8]", "none", "Only for a board without the 8-way switch"),
    ("Screw holes", "", "H[1-4]", "none", ""),
]

# What the 100-leg board has instead.  None: it has no such thing.
LEGS = {
    "Main chip's core supply": ("VCORE", "C11 C12 C35 C37", "core-supply", "Its exact voltage, and one missing capacitor of several"),
    "32 MB memory's 1.8 V": None,
    "32 MB memory": ("8 MB memory", r"M_CLK M_CS M_D\d+ M_DQS", "U13 R66", "big-ram", "Its speed: tested at 50 MHz, far below its limit"),
    "64 MB flash": (r"F_\w+", "U7 R67 R68 R70", "flash-64mb", "Most of its cells, and its speed: 8 MHz. R67 or R68 missing may not show"),
    "Keys and switches 1 to 4": (r"COL[1-3] ROW[1-4] K1A K1B K2A K2B K3A KD3A KCOL[12] KBTN_OK", "J7 J12 D5 D6 D7 SW4", "keys",
                                 "A surge part, D5 to D7, that is missing on a wire it only protects. Through the key board and its cable it tests `J12`, through the test plug only the holes `J7`"),
    "Key board's APPROVE light": ("KEY_LED", "Q2 R115 R116", "eye", "Needs the key board and its cable. The test plug doesn't show it"),
    "Smoothing capacitors": ("", r"C1 C[2-5] C7 C8 C1[4-9] C2[0-5] C3[02-4] C36 C38 C39 C4[01345] C70 C8[123]", "none",
                             "One missing out of many shows at most as an odd failure. The factory's camera finds it"),
}


def groups(board):
    for g in GROUPS:
        new = LEGS.get(g[0], g) if board == "HSM6" else g
        if new is not None:
            yield new if len(new) == 5 else (g[0], *new)


def parse(name):
    """A KiCad file as nested lists."""
    st = [[]]
    with open(name, encoding="utf-8") as f:
        for m in re.finditer(r'"((?:[^"\\]|\\.)*)"|([()])|([^\s()"]+)', f.read()):
            if m[2] == "(":
                st.append([])
            elif m[2] == ")":
                x = st.pop()
                st[-1].append(x)
            else:
                st[-1].append(m[1] if m[1] is not None else m[3])
    return st[0][0]


def kids(n, k):
    return [x for x in n if isinstance(x, list) and x[:1] == [k]]


def wiring(kicad):
    """Wires, parts, and {wire: main chip's pin}."""
    lib = kids(parse(kicad + "sch"), "lib_symbols")[0]
    chip = next(x for x in kids(lib, "symbol") if "H7S3" in x[1])
    ball = {kids(p, "number")[0][1]: kids(p, "name")[0][1] for s in kids(chip, "symbol") for p in kids(s, "pin")}
    nets, parts, pins = set(), set(), {}
    for f in kids(parse(kicad + "pcb"), "footprint"):
        ref = next(p[2] for p in kids(f, "property") if p[1] == "Reference")
        parts.add(ref)
        for p in kids(f, "pad"):
            for n in kids(p, "net"):
                net = n[-1].lstrip("/")
                if net.startswith("unconnected"):
                    continue
                nets.add(net)
                if ref == "U1" and re.match(r"P[A-P]\d", ball[p[1]]):
                    pins[net] = re.match(r"P[A-P]\d+", ball[p[1]])[0]
    return nets, parts, pins


def read(name):
    with open(os.path.join(HERE, name), encoding="utf-8") as f:
        return f.read()


def check(name):
    bad = []
    kicad, _, nth, _ = BOARDS[name]
    table = list(groups(name))
    nets, parts, pins = wiring(kicad)
    src = read("fw/src/pins.rs")
    ours = dict(re.findall(r"(\w+) (P[A-P]\d+)", re.sub(r"//.*", "", src.split("\npins! {")[nth].split("\n}")[0])))
    for n in sorted(set(ours) | set(pins)):
        # The crystals and the debug pins have fixed jobs.
        if ours.get(n) != pins.get(n) and n not in "OSC_IN OSC_OUT LSE_IN LSE_OUT SWDIO SWCLK SWO".split():
            bad.append(f"{n}: the program uses {ours.get(n)}, the board connects {pins.get(n)}")
    tests = re.findall(r'^    \w+ "([^"]+)" \d "', read("core/src/list.rs"), re.M)
    used = {h for g in table for h in g[3].split()}
    bad += [f"no such test: {h}" for h in used - set(tests) - {"load", "meter", "eye", "none"}]
    bad += [f"no wire or part says it needs the test {t}" for t in tests if t not in used]
    for kind, have, at in (("wire", nets, 1), ("part", parts, 2)):
        every = [p for g in table for p in g[at].split()]
        for x in sorted(have):
            n = sum(x == p or bool(re.fullmatch(p, x)) for p in every)
            if n != 1:
                bad.append(f"{kind} {x} appears {n} times")
        for p in every:
            if p not in have and not any(re.fullmatch(p, x) for x in have):
                bad.append(f"the board has no {kind} {p}")
    bad += [f"{g[0]}: says nothing finds a fault, but not why" for g in table if g[3] == "none" and not g[4] and "holes" not in g[0]]
    return bad, nets, parts, tests


def page(name, nets, parts, tests):
    names = {"load": "the program loads and runs", "meter": "**meter**", "eye": "`lights-seen`, **by eye**", "none": "**not tested**"}
    out = [
        f"# What the factory test covers on the {BOARDS[name][3]}, {name}",
        "",
        f"Made by [`coverage.py`](coverage.py) from the board's own files. All {len(nets)} wires and {len(parts)} parts are in this table, "
        f"and the program's pins match the board's. The names are those of the {len(tests)} tests in the report.",
        "",
        "| On the board | Tested by | What stays unproven |",
        "| --- | --- | --- |",
    ]
    for what, _, _, how, rest in groups(name):
        out.append(f"| {what} | {', '.join(names.get(h, f'`{h}`') for h in how.split())} | {rest} |")
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    checking, wrong = sys.argv[1:] == ["--check"], False
    for name, (_, out, _, _) in BOARDS.items():
        bad, *rest = check(name)
        text = page(name, *rest)
        if checking:
            try:
                if read(out) != text:
                    bad.append(f"{out} is out of date: run coverage.py")
            except OSError:
                bad.append(f"{out} is missing: run coverage.py")
        elif not bad:
            with open(os.path.join(HERE, out), "w", encoding="utf-8") as f:
                f.write(text)
        wrong = wrong or bool(bad)
        print("\n".join(f"{name}: {b}" for b in bad) or
              f"{name}: wiring matches, {len(rest[0])} wires, {len(rest[1])} parts, {len(rest[2])} tests")
    sys.exit(wrong)
