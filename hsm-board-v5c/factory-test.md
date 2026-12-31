# Factory test plan, "Large" rev C

**Draft. The self-test firmware isn't written, and none of this has run on a real board.** The aim is that every function is tested before a box is closed, with a plain PASS or FAIL.

## Short version

1. **The factory checks the soldering** by camera and by X-ray for chips with hidden pads. A flying probe can add checks for shorts, gaps and wrong small parts.
2. **The factory loads our self-test firmware** and runs it. Green light means pass, red means fail, and the serial port says which part failed.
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
| SE052F | Answers, gives its ID and random bytes. **Its keys aren't changed** | Factory, self-test |
| W72 | Answers over its wires, pulls its ready line, signs a test message with a throwaway key | Factory, after its own firmware is loaded |
| W72 supply | `1.8V` is 1.71 to 1.98 V, `1.1V` is 1.0 to 1.15 V | Factory, with a meter |
| Lights | Green, then red | Factory, by eye |
| BOOT button | Used to load the self-test | Factory |
| Key wires | A test plug in the 12-hole row joins the wires in a known pattern | Factory, with a plug you supply |
| Screen socket and power order | A screen shows `0O 1I 8B` and a full white page | Factory with a screen you supply, or you |
| Coin cell and clock | Clock keeps time with USB unplugged | You, after fitting the holder |
| Case switch | Joining `CASE` and `GND` changes the reading | You or factory |
| All 20 keys and APPROVE | Press each one; the screen shows it | You, after soldering the key board |

## What the operator does

About 5 minutes a board, my guess.

1. Measure `3V3` to `GND`. Stop if it is under 100 ohm.
2. Hold BOOT, plug `PC` into the computer, let go. Run `load-test.bat`.
3. Plug in `SERIAL USB`, the test plug and the test screen. Press RESET in the test window, or unplug and plug in again.
4. Measure `3V3`, `1.8V` and `1.1V`.
5. Watch both lights and the screen, and answer the questions in the test window.
6. The window shows **PASS** or **FAIL** with the part's name, and saves a report under the chip's serial number.

## What has to be made first

- [ ] Self-test firmware for the main chip, and a small one for the W72
- [ ] `load-test.bat` and the test window
- [ ] The test plug for the key row, and one spare screen
- [ ] Photos and a short video of a good board being tested. JLCPCB prefers a video
- [ ] `W72 POWER` bridged by the factory after its supply passes on the first board. It arrives open, and the W72 can't be tested that way
- [ ] A way to load the W72. Today that needs a debug probe on `W72 DEBUG`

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
