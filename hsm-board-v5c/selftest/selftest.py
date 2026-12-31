#!/usr/bin/env python3
"""Runs the factory test of a "Large" rev C board from a PC.

    python selftest.py --load     load the self-test first (hold BOOT while plugging in PC)
    python selftest.py            test: both USB cables plugged in
    python selftest.py --keys     also press every key, OK and the case switch
    python selftest.py --no-ask   leave out the questions about lights and screen

Needs Python 3.8 and `pip install pyserial`.  Loading needs STM32CubeProgrammer
or dfu-util.  Prints PASS, NOT FINISHED or FAIL, and saves a report under the
chip's own number in reports/."""
import argparse
import datetime
import os
import random
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
IMAGE = os.path.join(HERE, "selftest.bin")
PC, CONSOLE = (0x1209, 0x0001), (0x1A86, 0x7523)
# Every line the board has to report.  One that is missing is a failure.
TESTS = """core-supply supply main-crystal time-crystal memory own-flash random sha256 backup-a backup-b
flash-64mb se052f w72 debug-lights screen keys case-switch coin-cell usb-pc""".split()
LOOKS = [
    ("lights", "Did GREEN light up, then RED, then neither?"),
    ("debug-lights-seen", "Did lights 0 to 7 light one by one, then all together?"),
    ("approve-lights", "Did the light by APPROVE light up, and the key board's if it is fitted?"),
    ("power-lights", "Are both small green lights, ON and W72, lit?"),
    ("screen-seen", "Did the screen turn all white, then show 0O 1I 8B?"),
]


class Trouble(Exception):
    pass


class Board:
    """The console, line by line, with everything kept for the report."""

    def __init__(self, port, clock=time.monotonic):
        self.port, self.clock, self.log, self.rest = port, clock, [], b""

    def send(self, word):
        self.port.write(word.encode() + b"\r")

    def line(self, limit):
        end = self.clock() + limit
        while b"\n" not in self.rest:
            if self.clock() > end:
                raise Trouble("The board stopped talking on SERIAL USB.")
            self.rest += self.port.read(256)
        one, self.rest = self.rest.split(b"\n", 1)
        text = one.decode("ascii", "replace").strip()
        self.log.append(text)
        return text

    def tests(self):
        """Run all tests: (chip number, {name: (word, remark)})."""
        self.send("RT")
        chip, got, starts = None, {}, 0
        while True:
            t = self.line(20).split(None, 2)
            if t[:3] and t[0] == "SELFTEST":
                # A second start means that a test hung and the watchdog
                # restarted the board; it then names the test itself.
                starts += 1
                chip, got = t[2].split()[-1], {}
                if starts > len(TESTS):
                    raise Trouble("The board keeps restarting.")
            elif len(t) > 1 and t[0] in ("PASS", "FAIL", "SKIP") and chip:
                got[t[1]] = (t[0], t[2] if len(t) > 2 else "")
            elif t[:1] == ["RESULT"] and chip:
                break
        for name in TESTS:
            got.setdefault(name, ("FAIL", "the board didn't report it"))
        return chip, got

    def until(self, word, limit, show=False):
        while True:
            t = self.line(limit)
            if show:
                print("   ", t)
            if t.startswith("DONE " + word):
                return t


def echo(port, size=65536, seed=None):
    """Send random bytes through the PC port and get the same ones back."""
    data = random.Random(seed).randbytes(size) if hasattr(random.Random, "randbytes") else os.urandom(size)
    for i in range(0, size, 2048):
        want, back = data[i : i + 2048], b""
        port.write(want)
        while len(back) < len(want):
            more = port.read(len(want) - len(back))
            if not more:
                return ("FAIL", "bytes got lost")
            back += more
        if back != want:
            return ("FAIL", "bytes came back changed")
    return ("PASS", "")


def verdict(got):
    words = {w for w, _ in got.values()}
    return "FAIL" if "FAIL" in words else "NOT FINISHED" if "SKIP" in words else "PASS"


def save(chip, got, log, folder):
    os.makedirs(folder, exist_ok=True)
    now = datetime.datetime.now()
    name = os.path.join(folder, f"{chip}-{now:%Y%m%d-%H%M%S}.txt")
    with open(name, "w", encoding="utf-8") as f:
        f.write(f"HSM5c rev C, chip {chip}, {now:%Y-%m-%d %H:%M:%S}\n{verdict(got)}\n\n")
        f.writelines(f"{w} {n} {why}".rstrip() + "\n" for n, (w, why) in got.items())
        f.write("\nWhat the board said:\n" + "\n".join(log) + "\n")
    return name


def run(console, pc, pc_chip, ask=None, keys=False, folder="reports"):
    """The whole test on two open ports; `pc` is None if it wasn't found."""
    b = Board(console)
    link = echo(pc) if pc else ("FAIL", "the PC port doesn't show up on the computer")
    if keys:
        b.send("KT")
        b.until("KT", 200, show=True)
    chip, got = b.tests()
    if link[0] == "FAIL":
        got["usb-pc"] = link
    elif pc_chip and pc_chip != chip:
        got["usb-pc"] = ("FAIL", "the two cables are in two different boards")
    if ask:
        for again in range(2):
            b.send("LT")
            b.until("LT", 30)
            if again or ask("Did you see all of that? (n shows it again)"):
                break
        for name, question in LOOKS:
            got[name] = ("PASS", "") if ask(question) else ("FAIL", "the operator said no")
    else:
        got["lights"] = ("SKIP", "nobody looked")
    return chip, got, save(chip, got, b.log, folder)


def load():
    cube = shutil.which("STM32_Programmer_CLI") or next(
        (p for p in (
            r"C:\Program Files\STMicroelectronics\STM32Cube\STM32CubeProgrammer\bin\STM32_Programmer_CLI.exe",
            "/Applications/STMicroelectronics/STM32Cube/STM32CubeProgrammer/STM32CubeProgrammer.app/Contents/MacOs/bin/STM32_Programmer_CLI",
        ) if os.path.exists(p)), None)
    if not os.path.exists(IMAGE):
        raise Trouble("selftest.bin is missing. Build it with build.sh first.")
    if cube:
        cmd = [cube, "-c", "port=usb1", "-e", "all", "-d", IMAGE, "0x08000000", "-v"]
    elif shutil.which("dfu-util"):
        cmd = ["dfu-util", "-d", "0483:df11", "-a", "0", "-s", "0x08000000:mass-erase:force", "-D", IMAGE]
    else:
        raise Trouble("Install STM32CubeProgrammer or dfu-util first.")
    print("This erases the main chip. Never do it on a box that holds keys.")
    if input("Type ERASE to go on: ").strip() != "ERASE":
        raise Trouble("Nothing was loaded.")
    if subprocess.call(cmd):
        raise Trouble("Loading failed. Hold BOOT while plugging in the PC port, and try again.")
    input("Loaded. Unplug the board, plug in both USB cables without BOOT, then press Enter. ")
    time.sleep(3)


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--load", action="store_true")
    a.add_argument("--keys", action="store_true")
    a.add_argument("--no-ask", action="store_true")
    a = a.parse_args()
    try:
        import serial
        from serial.tools import list_ports
    except ImportError:
        sys.exit("Run first: pip install pyserial")
    try:
        if a.load:
            load()
        found = {PC: [], CONSOLE: []}
        for p in list_ports.comports():
            found.get((p.vid, p.pid), []).append(p)
        if len(found[CONSOLE]) != 1:
            raise Trouble(f"Found {len(found[CONSOLE])} SERIAL USB ports, need exactly 1. Plug in one board.")
        if len(found[PC]) > 1:
            raise Trouble("Two boards are plugged in. Leave one.")
        pc = found[PC][0] if found[PC] else None
        with serial.Serial(found[CONSOLE][0].device, 115200, timeout=0.2) as console:
            port = serial.Serial(pc.device, timeout=2, write_timeout=2) if pc else None
            ask = None if a.no_ask else lambda q: input(q + " [y/n] ").strip().lower().startswith("y")
            chip, got, name = run(console, port, pc and pc.serial_number, ask, a.keys, os.path.join(HERE, "reports"))
    except Trouble as e:
        print("\nFAIL:", e)
        return 1
    except OSError as e:
        print("\nFAIL: a USB port stopped working:", e)
        return 1
    print()
    for n, (w, why) in got.items():
        print(f"{w:5} {n:18} {why}")
    print(f"\n{verdict(got)}   chip {chip}\nReport: {name}")
    return {"PASS": 0, "FAIL": 1}.get(verdict(got), 2)


if __name__ == "__main__":
    sys.exit(main())
