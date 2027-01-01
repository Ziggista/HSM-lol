# Self-test for the family 6 ball board, HSM6B

**Never run on a real board.** How to use it, and what the lights mean, is in the [factory test guide](../factory-test.md).

**Never load it on a box that holds keys.** Loading erases the main chip. The tests overwrite one small block in the main chip and in each backup chip, and a few in the 64 MB flash. They overwrite them only if they are empty or hold an earlier test, unless the operator allows more. It holds no secrets, sets no permanent locks and leaves the SE052F's keys alone.

## What it tests

| Light | Name in the report | Test |
| --- | --- | --- |
| 0 | `core-supply`, `supply` | The switching supply and its coil start. 3.3 V is 3.15 to 3.45 V |
| 0 | `main-crystal`, `time-crystal` | Both start, and agree within 200 ppm |
| 0 | `memory`, `own-flash` | The chip's memory outside the program, and the last block of its flash |
| 0 | `random`, `sha256` | The random source gives plausible bits. The hash unit gives a known answer |
| 1 | `ram-32mb` | ID, then each of the 16 data wires alone, then every one of its 32 million bytes, twice with opposite values, and once more after a second's rest |
| 2 | `flash-64mb` | ID, erase, write and read on 4 wires, in places that catch a stuck address |
| 3 | `backup-a`, `backup-b` | ID, erase, write, read. Both are written before either is read, so swapped or shared wires show |
| 3 | `backup-lock` | With the lock wire low, the chip refuses a change of its settings |
| 4 | `se052f` | Answers, and obeys its reset wire |
| 5 | `w72` | NXP's built-in loader answers. Only on a blank W72 with switch 6 on |
| 6 | `light-chip`, `approve-wire`, `screen` | They answer, and no two lights' wires touch |
| 6 | `lights-seen`, `keys`, `switches`, `case-switch`, `reset-button` | The operator's steps |
| 7 | `serial-usb`, `pc-usb`, `coin-cell` | A command arrives. A computer uses the other port at high speed, and gets 64 KB back unchanged. Clock and memory survive a power cut |

A test that couldn't run is `SKIP`, never a pass. If a test hangs, the board restarts within about 10 seconds, reports that test as failed and goes on with the others.

[coverage.md](coverage.md) has every wire and part of the board, the test that covers it, and what stays unproven. `coverage.py` makes it from the KiCad files and stops the build if a wire, a part or a pin doesn't match.

## By hand

Open `SERIAL USB` at 115200 baud. The commands are two letters, then Enter.

| Command | What it does |
| --- | --- |
| `RS` | Report again |
| `RT` | Run the tests again |
| `NW` | New start: also forget the operator's steps |
| `WD` | Run the tests again, and overwrite test blocks that hold something else |

## How it was tested

1. **The checks** (`core/`) run on a PC against models of each chip, good ones and ones with missing parts, stuck wires and swapped wires.
2. **The finished `selftest.bin`** runs on a pretend board (`emu/board.py`, with the Unicorn emulator). `test_firmware.py` plays the operator from the first plug to `ALL PASSED`, then tries one fault at a time and looks at the lights and the screen.
3. **The PC side** runs against pretend ports that disappear and come back.

The pretend board was written from data sheets by the same author as the test. **A misread data sheet could be wrong in both.** It says nothing about timing, signals, real voltages or USB. The 16-wire memory mode is the most likely place for a surprise.

## Building

`./build.sh` runs all of the above and makes `selftest.bin`. It needs Rust with the `thumbv7em-none-eabihf` target, Python and `pip install unicorn`.
