# Factory test plan, "Large" rev C

**Draft. The [self-test firmware](selftest/) is written and builds, but has never run on a real board.** Its checks were tried on a PC against simulated chips, good and faulty. The aim is that every function is tested before a box is closed, with a plain PASS or FAIL.

## Short version

1. **The factory checks the soldering** by camera and by X-ray for chips with hidden pads. A flying probe can add checks for shorts, gaps and wrong small parts.
2. **The factory loads our self-test firmware** and runs it. A steady green light means everything passed, blinking green means something wasn't tested yet, and red means a failure. The serial port says which part failed.
3. **You load the real firmware at home** and make all keys there. The factory never gets a key, a signing key or the real firmware.

For the first 5 boards, do step 2 yourself. A self-test that has never run on a good board can't tell a bad board from a bad test. Use the factory for step 2 once 5 boards have passed at home.

## What each part needs

| Part | Test | Who can do it |
| --- | --- | --- |
| Power | No short from `3V3` to `GND`. `3V3` is 3.2 to 3.4 V. Current is under a limit set from the first good boards | Factory |
| Main chip | Runs, reads back its flash, tests its RAM, crypto engines and random source | Factory, self-test |
| 16 MHz and clock crystals | Main chip compares both against its own clock | Factory, self-test |
| `PC` USB | Loads the self-test, then answers at high speed | Factory |
| `SERIAL USB` | The report arrives through it | Factory |
| 64 MB flash | Reads its ID, then writes, reads and erases test blocks at full speed on all 4 data lines | Factory, self-test |
| Both backup chips | The same, one at a time, so swapped wires show up | Factory, self-test |
| SE052F | Restarts its link and answers with its description, and obeys its reset wire. **Its keys aren't touched.** Its random numbers aren't tested here | Factory, self-test |
| W72 wiring | NXP's built-in loader answers over its wires, and its ready line idles high. This works only while the W72 is blank and DIP switch 6 is on | Factory, self-test |
| W72 signing | Signs a test message with a throwaway key | You, after loading its own firmware |
| W72 supply | `1.8V` is 1.71 to 1.98 V, `1.1V` is 1.0 to 1.15 V | Factory, with a meter |
| Lights | Green, then red, then the 8 debug lights, the `APPROVE` light, and both power lights | Factory, by eye |
| DIP switches 6 to 8 | The report shows which are on. The W72 test proves switch 6. The lock itself, switch 8, isn't tested | Factory |
| RESET button | Pressing it starts the report again | Factory |
| BOOT button | Used to load the self-test | Factory |
| Key wires, DIP switches 1 to 4 | With all 4 on, a test plug in the 12-hole row joins the wires in a known pattern | Factory, with a plug you supply |
| DIP switch 5, zeroise arm | Turned on and off while the key test runs | You or factory |
| Screen socket and power order | A screen shows `0O 1I 8B` and a full white page | Factory with a screen you supply, or you |
| Coin cell and clock | Clock keeps time with USB unplugged | You, after fitting the holder |
| Case switch | Joining `CASE` and `GND` changes the reading | You or factory |
| All 20 keys and APPROVE | Press each one; the screen shows it | You, after soldering the key board |

## What the operator does

About 5 minutes a board, my guess. The PC needs Python with `pyserial`, and STM32CubeProgrammer or `dfu-util`.

1. Measure `3V3` to `GND` with nothing plugged in. Stop if it is under 100 ohm.
2. Switch DIP 1 to 4 on, and 5 to 8 off. Fit the test plug, test screen and coin cell.
3. Hold BOOT, plug `PC` into the computer, let go. Run `load-test.bat` in [`selftest/`](selftest/) and type `ERASE`.
4. When it says so, unplug, then plug in **both** USB cables without holding BOOT.
5. Measure `3V3`, which should be 3.2 to 3.4 V. Unplug both cables, turn DIP 6 on, plug both in again, then measure `1.8V` and `1.1V`. Unplug at once if either is above the limit in the table.
6. Press Enter. Watch the lights and the screen, and answer the five questions.
7. Unplug both cables for 10 seconds, plug in again and run `python selftest.py`. This proves the coin cell.
8. The window shows **PASS**, **NOT FINISHED** or **FAIL** with each part's name, and saves a report under the chip's own number.

At home, with the key board fitted instead of the test plug, run `python selftest.py --keys` and press every key, turn DIP switch 5 on and off, then open and close the case switch. Without that step the case switch counts as not tested, so the best a factory run can show is **NOT FINISHED** with only `case-switch` left.

The test plug joins `1A R1 3A`, `1B R2`, `2A R3`, `2B R4` and `OK GND`.

## What has to be made first

- [x] Self-test firmware for the main chip. The W72 needs none for the wiring test
- [x] `load-test.bat` and the test program
- [ ] **Try all of it on the first real board.** Limits such as 200 ppm for the crystals and 3.15 to 3.45 V are my choices
- [ ] The test plug for the key row, and one spare screen
- [ ] Photos and a short video of a good board being tested. JLCPCB prefers a video
- [x] A way for the factory to turn the W72 on. It is DIP switch 6 now, with no soldering
- [ ] A way to load the W72's real firmware. Today that needs a debug probe on `W72 DEBUG`

## What the factories offer

Read on 31 December 2026.

| | JLCPCB | PCBWay |
| --- | --- | --- |
| Camera check | Included | Included |
| X-ray for hidden pads | Automatic, US$1.64 a chip for up to 10, US$0.82 for 11 to 50 | Offered |
| Flying probe | US$14.15 set-up, then by size | Offered |
| Loading firmware | About US$8 set-up plus US$8 an hour | Offered, quoted per job |
| Running our test | About US$16 set-up plus US$8 an hour | Offered, charged by time used |
| Catch | Loading and testing need its dearer Standard assembly | Needs our instructions and any special tools |

One JLCPCB page describes the [test service](https://jlcpcb.com/help/article/functional-test-service) and its [prices](https://jlcpcb.com/help/article/pcb-assembly-price). A [JLCPCB blog post](https://jlcpcb.com/blog/pcb-functional-testing-guide) from July 2026 says it doesn't run functional tests at all. The help page is newer, September 2026, but **ask JLCPCB before relying on it**. PCBWay's [test page](https://www.pcbway.com/pcb-assembly/pcb-assembly-testing.html) lists USB, serial, button, light and screen tests.

**Cost, my estimate:** loading and testing add about US$120 to an order of 5 at JLCPCB, roughly A$200 with GST, or A$40 a box. Most of it is fixed, so in a run of 20 it is nearer A$15 a box.

## Safety of keys

- The self-test holds no secrets and sets no permanent locks.
- At home, erase the whole main chip, both backup chips, the 64 MB flash and the W72 before loading the real firmware. A factory could in theory leave something behind.
- The SE052F's factory keys are replaced at home, at first set-up.
