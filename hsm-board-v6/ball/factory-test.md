# Factory test, family 6

For both boards: the **ball board** (HSM6B), whose main chip has hidden balls, and the **100-leg board** (HSM6), whose main chip has legs along its edges. The steps are the same except where this page names one of them.

The board tests itself and shows the result on its lights. A PC is needed only to load the test, to check the two USB ports and to save a report.

**Draft: no board exists yet, so this has never run on a real one.** The finished programs were run on a [pretend board of each kind](selftest/README.md#how-it-was-tested), good and with one fault at a time.

**Never do this on a box that holds keys.** Loading the test erases the main chip.

## What the lights mean

| Main light | Meaning | What to do |
| --- | --- | --- |
| Steady green | **Everything passed** | Done |
| Blinking green | Nothing failed so far, but your part isn't finished | Do what the screen says |
| Steady red | **Something failed** | Find the blinking light below. Put the board aside. If the screen says `WRONG TEST`, load the test for the other board |
| Blinking red | The chip that drives lights 0 to 7 failed | Put the board aside. Ignore lights 0 to 7 |
| No light for over a minute | The main chip isn't running | Check `3V3`, then `U1`, the loading, and on the ball board the coil `L2` |

| Light | What it stands for |
| --- | --- |
| 0 | Main chip, its power and both clocks |
| 1 | Memory `U13`: 32 MB on the ball board, 8 MB on the 100-leg board |
| 2 | 64 MB flash |
| 3 | Both backup chips and their lock |
| 4 | SE052F |
| 5 | W72 |
| 6 | Screen, lights, keys, switches, case switch, RESET |
| 7 | Both USB ports and the coin cell |

For lights 0 to 7: **steady means passed, blinking means failed, off means not tested yet.** All eight end up steady on a good board.

The light by `APPROVE` blinks whenever it is your turn. After a failure the screen names the test and the part to look at, such as `FAILED: BACKUP A LOOK AT U3`. **A board without a working screen fails**, with light 6 blinking, so fit the screen first.

## What you need

- A PC with two USB ports, Python with `pyserial`, and [STM32CubeProgrammer](https://www.st.com/en/development-tools/stm32cubeprog.html)
- The [`selftest`](selftest/) folder with `selftest-HSM6B.bin` and `selftest-HSM6.bin` in it
- Two USB cables. Use a C-to-C cable for each port if the PC has USB-C, because an A-to-C cable doesn't test all of the plug
- A multimeter, a screen, a CR2032 cell, and the key board or a test plug. The screen is a 1.3 inch SH1106 with pins in the order `GND VCC SCL SDA`. One that has `VCC` first would be powered backwards

The **test plug** is a 12-hole plug with these holes joined: `1A R1 3A`, `1B R2`, `2A R3`, `2B R4`, `OK GND`. Use it when the key board isn't fitted.

On the **100-leg board** the key board joins through the flat cable at `J12`. Its 12 holes, `J7`, are wired the same but empty, so a test plug needs 12 pins that press into bare holes. With the plug, `J12` and the cable stay untested. The key board with its switches soldered in is the better test.

## Steps

About 5 minutes a board, my guess.

**Power, with a meter**

1. With nothing plugged in, measure `3V3` to `GND`. Stop if it is under 100 ohm.
2. Set DIP switches 1 to 4 on and 5 to 8 off. Fit the screen and the coin cell, but not the key board or test plug.
3. Plug in `PC`. The board takes its power only from there. `3V3` must read 3.2 to 3.45 V. On the ball board, pin 5 of `U14` must also read 1.75 to 1.85 V. The 100-leg board has no `U14`. Unplug at once if either is higher.
4. Unplug, turn switch 6 on and plug in again. The W72's `1.8V` point must read 1.71 to 1.98 V and its `1.1V` point 1.0 to 1.15 V. The `ON` and `W72` lights must both be lit.

**Loading**

5. Unplug `PC`. Fit the key board, or the test plug in its place. Plug in `SERIAL USB`.
6. Hold BOOT, plug in `PC`, let go of BOOT.
7. Run `load-test.bat` in the `selftest` folder. It asks whether the main chip has legs. Answer, then type `ERASE`. It loads the test and then asks you to unplug `PC` and plug it in again **without** BOOT.

**The test**

8. Take your hands off until the `APPROVE` light blinks, about 20 seconds.
9. Then do what the screen says. The PC window says the same.

| The screen says | What to do |
| --- | --- |
| `TAKE OUT THE TEST PLUG` | Take it out. It has done its job, and the keys won't be asked for |
| `LIGHTS OK?` | Watch one round: the main light goes green, red, off. Lights 0 to 7 light one by one, then together. The `APPROVE` light blinks. The screen turns all white, then shows `0O 1I 8B` clearly. If all of that is right, **press** `APPROVE` on the main board. If not, **hold** it for 2 seconds |
| `PRESS ALL 20 KEYS` | Press every key on the key board, one at a time. Its own `APPROVE` light must blink too |
| `PRESS APPROVE ON THE KEY BOARD` | Press that one |
| `SWITCH 5 6 7 8 ON AND OFF` | Turn each one the other way and back |
| `SET SWITCH 5 OFF 6 ON 8 OFF` | Do that |
| `OPEN AND CLOSE THE CASE` | Use the case switch, or join `CASE` to `GND` for a second |
| `BOTH USB IN A PC` | Nothing, if `load-test.bat` or `python selftest.py` is running |
| `PRESS RESET` | Press it. The tests run again |
| `UNPLUG BOTH USB FOR 10 SECONDS` | Do that, then plug both in again. This proves the coin cell |
| `ALL PASSED` | Done |

10. The PC window ends with **PASS**, **NOT FINISHED** or **FAIL**, and saves a report under the chip's own number in `selftest/reports/`.

The board remembers what you have already done when it is unplugged. To **start from the beginning**, for example after a repair, hold `APPROVE` while plugging in `PC` and keep it held for 2 seconds.

If a backup chip or the 64 MB flash already holds something else where the test writes, its test fails and nothing is overwritten. On a new board that should never happen. Starting from the beginning, as above, also allows those blocks to be overwritten. The W72's test works only while the W72 is still blank.

## What it can't find

The full list of wires and parts, with the test for each, is in [coverage.md](selftest/coverage.md) for the ball board and [coverage-100-leg.md](selftest/coverage-100-leg.md). The gaps that matter:

- **Speed.** The memory is tested at 50 MHz. The plan is 200 MHz on the ball board and 133 MHz on the 100-leg board. The 64 MB flash is tested at 50 MHz on the ball board and 8 MHz on the other. A board can pass here and still fail at full speed. That needs its own test once the fast settings are proven on a real board.
- **A single missing smoothing capacitor.** The factory's camera has to find that.
- **Weak joints that still conduct.** X-ray shows those under `U1`, `U13` and `U10`.
- **The inside of the SE052F and the W72.** The test proves that they answer and that their wires work. It leaves the SE052F's keys alone.
- **A slowly leaking coin cell.** It is tested for ten seconds only.

## Before a factory uses it

- [x] Write the test, the loader script and this guide
- [x] Run the finished programs on a pretend board of each kind
- [ ] **Run it on the first real board at home.** Until a good board has passed, a failure may be the test's fault. The limits, such as 200 ppm for the crystals, are my choices
- [ ] Break something on purpose, such as unplugging the screen or leaving out the cell, and see that the right light tells
- [ ] Make the test plug
- [ ] Take photos and a short video of a good board

What the two factories offer and charge for loading and testing is in [rev C's plan](../../hsm-board-v5c/factory-test.md#what-the-factories-offer). It was read on 31 December 2026 and should be much the same here.

**Keys stay at home.** The test holds no secrets and sets no permanent lock. Erase every memory before loading the real firmware, because a factory could leave something behind.
