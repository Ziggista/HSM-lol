# Self-test for the "Large" rev C main board

**Never run on a real board.** The program builds for the main chip. Its checks ran on a PC against simulated chips, both good ones and ones with missing parts, stuck wires and swapped wires.

**Never load it on a box that holds keys.** Loading erases the main chip, and the tests overwrite blocks in both backup chips and the 64 MB flash. It holds no secrets, sets no permanent locks and leaves the SE052F's keys alone.

How to use it is in the [factory test plan](../factory-test.md#what-the-operator-does).

## What it tests

| Name in the report | Test |
| --- | --- |
| `core-supply`, `supply` | The switching supply and its coil start. 3.3 V is 3.15 to 3.45 V |
| `main-crystal`, `time-crystal` | Both start, and agree within 200 ppm |
| `memory`, `own-flash` | All memory outside the program's 64 KB. The last page of flash |
| `random`, `sha256` | The random source gives plausible bits. The hash engine gives a known answer |
| `backup-a`, `backup-b` | ID, erase, write, read. Both are written before either is read, so swapped or shared wires show |
| `flash-64mb` | ID, erase, write and read on 4 data lines, in 5 places that catch a stuck address |
| `se052f` | Answers, and obeys its reset wire |
| `w72` | NXP's built-in loader answers. Only on a blank W72 with DIP switch 6 on |
| `debug-lights` | The expander answers, no two lights' wires touch, the APPROVE lights' wire goes high and low, and the board is marked rev C |
| `screen`, `keys` | A screen answers. The test plug's wires read right, or every key was pressed and DIP switch 5 was seen on and off |
| `case-switch`, `coin-cell` | Seen open and closed. Memory and clock survived a power cut |
| `usb-pc` | 64 KB sent to the board and back at high speed, unchanged |

A test that couldn't run is reported as `SKIP`, never as a pass. If a test hangs, the board restarts within about 10 seconds, reports that test as failed, and carries on with the others.

**What it can't find:** weak solder joints that still conduct, a slow leak on the coin cell, wrong small parts that still work, and faults in the W72's or SE052F's insides.

## By hand

Open `SERIAL USB` at 115200 baud. The commands are two letters: `RT` runs all tests, `KT` waits for every key, DIP switch 5 and the case switch, and `LT` steps through the lights and screen. The tests also run by themselves at every start.

## Building

`./build.sh` runs the PC tests and makes `selftest.bin`. It needs Rust with the `thumbv8m.main-none-eabihf` target, and Python. `core/` has the checks, `fw/` the main chip's wiring, `selftest.py` the PC side.
