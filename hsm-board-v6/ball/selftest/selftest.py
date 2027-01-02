#!/usr/bin/env python3
"""Runs the factory test of a family 6 board together with a PC: the ball board
(HSM6B) or the 100-leg board (HSM6).

    python selftest.py --load     load the self-test first, through SERIAL USB
    python selftest.py            test: plug in both USB cables and follow the words

The board tests itself and shows the result on its own lights, so this is
needed only for the two USB ports and the written report.  Needs Python 3.8
and `pip install pyserial`.  Loading needs STM32CubeProgrammer.

Prints PASS, NOT FINISHED or FAIL, and saves a report under the chip's own
number in reports/.  Ctrl+C stops early."""
import argparse
import datetime
import os
import random
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
# The name each board reports, and what it is called here.
BOARDS = {"HSM6": "the 100-leg board", "HSM6B": "the ball board"}
PC, CONSOLE = (0x1209, 0x0001), (0x1A86, 0x7523)
# Every line the board has to report.  One that is missing is a failure.
TESTS = """core-supply supply main-crystal time-crystal memory own-flash random sha256 big-ram flash-64mb
backup-a backup-b backup-lock se052f w72 light-chip approve-wire screen lights-seen keys switches case-switch
reset-button serial-usb pc-usb coin-cell""".split()
# What each light from 0 to 7 stands for, as on the board.
LIGHTS = ["main chip and power", "outside memory", "64 MB flash", "backup chips", "SE052F", "W72",
          "screen, lights, keys, switches", "USB and coin cell"]


class Trouble(Exception):
    pass


class Watch:
    """Follows what the board says on SERIAL USB, whatever happens to it."""

    def __init__(self, chip=None, show=print):
        self.chip, self.show, self.board = chip, show, None
        self.got, self.result, self.ask, self.log, self.rest = {}, None, None, [], b""
        self.changed = False

    def feed(self, data):
        *lines, self.rest = (self.rest + data).split(b"\n")
        for l in lines:
            self.line(l.decode("ascii", "replace").strip())

    def line(self, text):
        if not text:
            return
        self.log.append(text)
        t = text.split(None, 2)
        if t[0] == "SELFTEST" and len(t) == 3:
            what, chip = (t[2].split() + [""])[:2]
            if what not in BOARDS or t[1] != "2":
                raise Trouble("This board runs the self-test of another board or version: " + text)
            if self.chip and chip != self.chip:
                raise Trouble("This is another board than the one the test started with.")
            self.chip, self.got, self.result, self.board = chip, {}, None, what
        elif not self.chip:
            return  # half of an older report
        elif t[0] in ("PASS", "FAIL", "SKIP") and len(t) > 1 and t[1] in TESTS:
            new = (t[0], t[2] if len(t) > 2 else "")
            if t[0] != "SKIP" and self.got.get(t[1]) != new:
                self.show(f"{new[0]:5} {t[1]:14} {new[1]}".rstrip())
            self.got[t[1]] = new
        elif t[0] == "RESULT" and len(self.got):
            self.result = t[1] if len(t) > 1 else None
        elif t[0] == "DO":
            ask = text[2:].strip()
            if ask and ask != self.ask:
                self.show("      -> the board says: " + ask)
            self.ask = ask


def echo(port, size=65536, seed=None):
    """Send random bytes through the PC port and get the same ones back."""
    data = bytes(random.Random(seed).choices(range(256), k=size))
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
    return ("PASS", "64 KB there and back")


class Run:
    """One board, from the first plug to the verdict.

    `world` has: `console()` and `pc()`, which give an open port or None (the
    second with its serial number), `clock()` and `sleep(s)`.  A port that was
    pulled raises OSError."""

    def __init__(self, world, show=print):
        self.w, self.show = world, show
        self.watch, self.link, self.port = Watch(show=show), None, None

    def verdict(self):
        got = self.results()
        words = {w for w, _ in got.values()}
        return "FAIL" if "FAIL" in words else "NOT FINISHED" if "SKIP" in words else "PASS"

    def results(self):
        """The board's words, with what only the PC can know."""
        got = {n: self.watch.got.get(n, ("FAIL", "the board didn't report it")) for n in TESTS}
        if self.link and self.link[0] == "FAIL":
            got["pc-usb"] = self.link
        elif not self.link and got["pc-usb"][0] == "PASS":
            got["pc-usb"] = ("SKIP", "the PC hasn't sent its test bytes")
        return got

    def try_pc(self):
        """The other cable, as soon as Windows has found it."""
        if self.link or not self.watch.chip:
            return
        try:
            found = self.w.pc()
            if not found:
                return
            port, number = found
            if number and number.upper() != self.watch.chip:
                self.link = ("FAIL", "the two cables are in two different boards")
            else:
                self.link = echo(port)
            port.close()
        except OSError:
            return  # pulled in the middle; it will be back
        self.show(f"{self.link[0]:5} {'PC port':14} {self.link[1]}")

    def follow(self, patience=900):
        """Until all is passed or something failed."""
        asked = quiet = self.w.clock()
        lost = False
        while True:
            now = self.w.clock()
            if now - quiet > patience:
                raise Trouble(f"Nothing happened for {patience // 60} minutes.")
            try:
                if not self.port:
                    self.port = self.w.console()
                    if not self.port:
                        if not lost:
                            self.show("      .. waiting for SERIAL USB" + (" to come back" if self.watch.chip else
                                      ". If it never shows up, install the CH340 driver"))
                        lost = True
                        self.w.sleep(0.5)
                        continue
                    lost, asked = False, now - 100
                # A report is asked for again until a whole one has come.
                if self.watch.result is None and now - asked > 30:
                    asked = now
                    self.port.write(b"RS\r")
                data = self.port.read(256)
            except OSError:
                self.close()
                continue
            if data:
                quiet = now
                self.watch.feed(data)
            self.try_pc()
            if self.watch.result and not data:
                v = self.verdict()
                if v != "NOT FINISHED" and (self.link or v == "FAIL"):
                    return v

    def close(self):
        try:
            self.port.close()
        except OSError:
            pass
        self.port = None

    def save(self, folder):
        os.makedirs(folder, exist_ok=True)
        now = datetime.datetime.now()
        name = os.path.join(folder, f"{self.watch.chip}-{now:%Y%m%d-%H%M%S}.txt")
        with open(name, "w", encoding="utf-8") as f:
            f.write(f"{self.watch.board}, chip {self.watch.chip}, {now:%Y-%m-%d %H:%M:%S}\n{self.verdict()}\n\n")
            f.writelines(f"{w} {n} {why}".rstrip() + "\n" for n, (w, why) in self.results().items())
            f.write("\nWhat the board said:\n" + "\n".join(self.watch.log) + "\n")
        return name


def cube():
    return shutil.which("STM32_Programmer_CLI") or next((p for p in (
        r"C:\Program Files\STMicroelectronics\STM32Cube\STM32CubeProgrammer\bin\STM32_Programmer_CLI.exe",
        "/Applications/STMicroelectronics/STM32Cube/STM32CubeProgrammer/STM32CubeProgrammer.app/Contents/MacOs/bin/STM32_Programmer_CLI",
    ) if os.path.exists(p)), None)


def image(board):
    return os.path.join(HERE, f"selftest-{board}.bin")


def load_command(tool, device, board):
    """The chip's own loader, over SERIAL USB.  It always uses even parity."""
    return [tool, "-c", f"port={device}", "br=115200", "P=EVEN", "-e", "all", "-d", image(board), "0x08000000", "-v"]


def which_board(ask=input):
    """A wrong answer does no harm: the screen then says WRONG TEST."""
    while True:
        a = ask("Look at U1, the main chip. Does it have legs along its edges? (y/n) ").strip().lower()
        if a[:1] in ("y", "n"):
            return "HSM6" if a[0] == "y" else "HSM6B"


def load(device, board):
    board = board or which_board()
    if not os.path.exists(image(board)):
        raise Trouble(f"selftest-{board}.bin is missing. Build it with build.sh first.")
    tool = cube()
    if not tool:
        raise Trouble("Install STM32CubeProgrammer first.")
    print(f"Loading the test for {BOARDS[board]}, {board}.")
    print("This erases the main chip. Never do it on a box that holds keys.")
    print("Plug in SERIAL USB. Then hold BOOT, plug in PC, and let go of BOOT.")
    if input("Type ERASE to go on: ").strip() != "ERASE":
        raise Trouble("Nothing was loaded.")
    if subprocess.call(load_command(tool, device(), board)):
        raise Trouble("Loading failed. Unplug PC, hold BOOT while you plug it in again, and try once more.")
    input("Loaded. Unplug PC, plug it in again without BOOT, then press Enter. ")


class Real:
    """The computer's real ports."""

    def __init__(self):
        import serial
        from serial.tools import list_ports
        self.serial, self.list = serial, list_ports

    clock = staticmethod(time.monotonic)
    sleep = staticmethod(time.sleep)

    def found(self, kind):
        p = [p for p in self.list.comports() if (p.vid, p.pid) == kind]
        if len(p) > 1:
            raise Trouble("Two boards, or two serial cables, are plugged in. Leave one.")
        return p[0] if p else None

    def device(self):
        p = self.found(CONSOLE)
        if not p:
            raise Trouble("SERIAL USB doesn't show up on this computer. Windows may need the CH340 driver.")
        return p.device

    def console(self):
        p = self.found(CONSOLE)
        return p and self.serial.Serial(p.device, 115200, timeout=0.2)

    def pc(self):
        p = self.found(PC)
        return p and (self.serial.Serial(p.device, timeout=2, write_timeout=2), p.serial_number)


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--load", action="store_true")
    a.add_argument("--board", choices=list(BOARDS), help="which test to load, without being asked")
    a = a.parse_args()
    try:
        world = Real()
    except ImportError:
        sys.exit("Run first: pip install pyserial")
    run = Run(world)
    try:
        if a.load:
            load(world.device, a.board)
        print("The lights from 0 to 7: " + "; ".join(f"{i} {n}" for i, n in enumerate(LIGHTS)))
        run.follow()
    except KeyboardInterrupt:
        print("\nStopped.")
    except Trouble as e:
        print("\n" + str(e))
        if not run.watch.got:
            return 1
    if not run.watch.chip:
        print("FAIL: the board said nothing. No light either: check 3V3 and the main chip.")
        return 1
    print()
    for n, (w, why) in run.results().items():
        print(f"{w:5} {n:14} {why}".rstrip())
    print(f"\n{run.verdict()}   chip {run.watch.chip}\nReport: {run.save(os.path.join(HERE, 'reports'))}")
    return {"PASS": 0, "FAIL": 1}.get(run.verdict(), 2)


if __name__ == "__main__":
    sys.exit(main())
