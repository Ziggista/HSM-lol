# HSM board version 5c, "Large" rev C: compact main board and a bare key board

**Unbuilt, and not ready to order.** The circuit, layout and factory files are complete and pass KiCad's checks. Nobody has built this board, and its firmware has never run on a real chip. [Rev A](../hsm-board-v5a/README.md) and [rev B](../hsm-board-v5b/README.md) stay as they are, so it is easy to go back.

![The two boards plugged together](renders/box.jpg)

![Main board with the screen](renders/main-screen.jpg)

The pictures are drawings, not photos, with every part at its real outside size. [Which sizes come from the maker and which are typical](part-sizes.md). More views: [front](renders/main.jpg), [back](renders/back.jpg), [under the screen](renders/main-clear-screen.jpg), [every pin row fitted](renders/headers.jpg), [how the boards stack](renders/box-side.jpg), [keys](renders/keys.jpg), and close-ups of the [main chip](renders/close-main-chip.jpg), [W72](renders/close-w72.jpg), [switches](renders/close-switches.jpg), [lights](renders/close-lights.jpg) and [USB-C](renders/close-usb.jpg).

![What travels on each path, by colour](renders/main-paths.png)

The coloured picture shows every signal path and what it carries. [Full size](renders/main-paths.png).

## What changed from rev B

- **Main board, 85 x 48 mm.** Every chip is on the top, so the factory fits one side only.
- **Key board, 100 x 98 mm, 2 layers.** It holds 21 switches, one light and one row of 12 pins, and nothing else. You solder it.
- **The W72 is soldered straight on the main board.** There is one, fitted by the factory. There is no daughter board, slot or room for a second one.
- **Keycaps and case are yours to 3D print.** Standard MX caps fit too.
- The two lights are now small parts fitted by the factory.
- **Switches, buttons and debug lights** were added on 31 December. See [below](#switches-buttons-and-debug-lights).

The main chip, 64 MB flash, both backup chips, SE052F, clock, coin cell and both USB-C ports are unchanged.

## Price

| 5 boxes, with GST and spares, without case or keycaps | Total A$ | A$ a box |
| --- | --- | --- |
| **JLCPCB, all chips fitted, W72 included** | **775** | **155** |
| PCBWay, the same (estimate, before the switches and lights) | 925 | 185 |
| Rev B at JLCPCB, for comparison, with a W72 board and bought keycaps | 880 | 176 |

**JLCPCB is about A$150 cheaper for 5 boxes,** A$30 a box, before PCBWay's price for the switches and lights. The W72 is about A$18 of each box.

The switches, buttons and lights add about A$5 a box at JLCPCB: about US$8 of parts, US$6.18 in fees for two new kinds of part, and US$1 for soldering, for all 5. The jobs for switches 5 to 8 and the `APPROVE` lights add about another A$0.50 a box, all in parts JLCPCB already keeps loaded or that were on the list. These come from its live part prices, not a new quote.

Putting the keys on the same board would save about A$3 a box more, but the board would be bigger and a mistake would cost the whole box.

| US$ for 5, 31 December 2026 | JLCPCB, real files | PCBWay, calculator |
| --- | --- | --- |
| Main boards, 4 layers, gold finish | 25.10 | 62.04 |
| Key boards, 2 layers, plain solder finish | 2.00 | 5.00 |
| Fitting the parts, with fees | 54.30 | 89.26 |
| Main chips | 94.02 (7, Avnet) | 117 (6, Mouser's price) |
| SE052F security chips | 39.92 (its own pre-order) | 39.92 (assumed the same) |
| W72 chips, 6 at DigiKey's 8.11 | 48.66 | 48.66 |
| Fitting the W72 (estimate) | 3.60 | 3 |
| All other fitted parts | 76.00 | 66.87 (before the switches and lights) |
| **Total, before shipping and GST** | **343** | **432** |

The rest, in A$ and the same for both: shipping 63, screens 58, switches 33, and 40 for pins, sockets, coin cells, spacers and postage. US$1 is taken as A$1.54.

**With only 2 key boards and 2 screens,** the 5 main boards stay at JLCPCB's minimum:

| A$ with GST | Total | Each |
| --- | --- | --- |
| 5 main boards, W72 fitted, with sockets, coin cells and all shipping | 679 | 136 |
| 2 key boards with switches (the 5-board minimum leaves 3 bare spares) | 18 | 9 |
| 2 screens | 22 | 11 |
| **Total** | **719** | |

A full box is A$156 and a main board alone is A$136. A main board without keys uses its own `APPROVE` button.

**How firm this is**

- The files were uploaded to JLCPCB's quote page with an account signed in. It showed US$132.71 for 5 fitted main boards and US$2.00 for 5 key boards. The main chip, SE052F, W72, and the later switches and lights aren't in that figure. JLCPCB can't quote the first two until they are bought, and the W72 was added to the parts list afterwards. I added their prices and a US$3.09 fee each.
- JLCPCB had only 3 W72 chips (C49310187, US$6.92) on 31 December, so they have to be bought in before the order, like the main chip.
- Nothing was ordered or put in the cart at either maker.
- PCBWay's figures are looser. Its public [calculator](https://www.pcbway.com/orderonline.aspx) priced the boards and the fitting from sizes and part counts, with no files uploaded. It prices parts only after an upload, so those three rows are my estimate.
- PCBWay's assembly page also showed a US$30 order discount, which isn't counted. With it, PCBWay would be about A$874, still dearer.
- Shipping, pins, sockets, coin cell parts and postage are allowances.

### Bigger runs

| Boxes | JLCPCB, A$ each | JLCPCB, total | PCBWay, A$ each | PCBWay, total |
| --- | --- | --- | --- | --- |
| 20 | 126 | 2,510 | 161 | 3,210 |
| 25 | 114 | 2,860 | 142 | 3,550 |
| **50** | **103** | 5,140 | 119 | 5,930 |
| 100 | 95 | 9,500 | 103 | 10,255 |
| 200 | 92 | 18,430 | 97 | 19,480 |
| 500 | 86 | 43,180 | 90 | 44,830 |

With GST and the W72, without case or keycaps. Worked out on 31 December 2026 with a few spare chips. Nobody has quoted the full files at these sizes, so allow about 10 to 15 percent either way.

**50 is the best value.** A box costs A$23 less than in a run of 20. Doubling to 100 saves only A$8 more.

**Where prices drop:**

| Quantity | What gets cheaper |
| --- | --- |
| 25 | Main chip 15.45 to 13.82, W72 7.03 to 6.66, SE052F 5.17 to 4.64 (US$) |
| 100 | Main chip to 13.31, W72 to 6.14, SE052F to 4.33, 64 MB flash 8.30 to 7.13, backup chip 1.24 to 1.07 |
| 260 and 300 | W72 to 5.82 at 260, 64 MB flash to 6.42 at 300 |
| 500 | Main chip to 12.47, W72 to 5.60 (from 520), SE052F to 4.02 |

The bare boards have no big step. Their set-up fee is just shared by more boards.

**One box in a run of 100:**

| A$ | JLCPCB | PCBWay |
| --- | --- | --- |
| Main chip | 20.91 | 20.91 |
| 64 MB flash | 11.20 | 11.20 |
| Screen | 11.07 | 11.07 |
| W72 | 9.65 | 9.65 |
| SE052F | 6.80 | 6.80 |
| Key switches | 6.30 | 6.30 |
| Sockets, coin holder and cell, pins, spacers | 6.00 | 6.00 |
| Two backup chips | 3.36 | 3.36 |
| Fitting the parts | 3.00 | 7.43 |
| DIP switch, light chip, CH340C, two USB-C | 2.67 | 2.67 |
| Resistors, capacitors, lights, buttons and other small parts | 1.57 | 1.57 |
| Main board, bare | 1.49 | 2.82 |
| Key board, bare | 1.29 | 2.41 |
| Shipping | 1.80 | 1.80 |
| Customs entry | 1.50 | 1.50 |
| GST on the boards, parts and shipping | 6.37 | 7.06 |
| **Total** | **95** | **103** |

**Where the prices come from:**

- **Read live:** bare boards at both makers, PCBWay's fitting, the main chip ([ST's own shop](https://estore.st.com/en/stm32u5a5rjt6q-cpn.html)), and JLCPCB's prices for the flash, backup chips, light chip and USB-C. JLCPCB's key board price at 25 and 50, and most fees at 25, are worked out between live prices.
- **From stored copies of the page:** the W72 (DigiKey), SE052F (Mouser) and DIP switch (JLCPCB).
- **My sum:** JLCPCB's fitting, from its [published fees](https://jlcpcb.com/help/article/pcb-assembly-price).
- **Allowances:** small parts, shipping, customs, screens, switches and hardware. Screens and switches use small-shop prices, so buying them in bulk should cost less.

**Watch for these at bigger sizes:**

- **Backup chips:** JLCPCB had 183 free, enough for 91 boards.
- **JLCPCB's cheap assembly stops at 50 boards.** Bigger runs use its Standard service, which is in the figures above.
- **CH340C serial chip:** JLCPCB now lists C84681 as unavailable. Its replacement, C7464026, is on pre-order at about US$0.51.
- **W72:** JLCPCB had 3, so they have to be bought in at any size. DigiKey listed 1,290.
- **Chips bought through JLCPCB can cost more than the shop's own price.** It asked about a third more than Mouser for the main chip. That would add about A$10 a box at 100.
- **Your time isn't counted.** The screen, keys, sockets and coin holder are fitted by hand, and each box needs its firmware loaded.

### Cheaper parts

**More cuts you could make,** per box: a 0.96 inch screen saves about A$4, 32 MB of flash saves about A$8, and a lead-free solder finish in place of gold saves about A$4. I'd keep the gold, because the W72 and SE052F have fine pads underneath.

## Switches, buttons and debug lights

| On the board | What it does |
| --- | --- |
| DIP switches 1 to 3 | Connect the key board's columns. All three off turns the 20 keys off |
| DIP switch 4 | Connects the key board's `OK` key |
| DIP switch 5 | **Zeroise arm.** Off in normal use. See below |
| DIP switch 6 | Turns the W72 on. **Leave it off until its supply has been measured** |
| DIP switch 7 | **Spare.** The firmware can read it |
| DIP switch 8 | Lock for both backup chips. See below |
| `APPROVE` button | The same as the `OK` key, and still works with all DIP switches off. It goes straight to the main chip |
| `APPROVE` lights, green by the button and one of your choice by the key | Lit only while an approval is waiting. See below |
| `RESET` button | Restarts the main chip, which also repeats its self-tests |
| Lights 0 to 7, red | Debug lights. The firmware sets them over the screen's two wires, so they stay dark until it runs |
| `ON` and `W72`, green | Show 3.3 V and the W72's supply. They need no firmware |

- The firmware can read switches 6 to 8, so it can refuse to run with the wrong ones set.
- Set the DIP switches before joining the boards, because their lower edge sits just behind the keys.
- **A DIP switch isn't a security control.** Anyone holding the board can flip it. These ones can only stop the box, or arm a wipe that `APPROVE` has to finish. In your case, leave a window for the DIP switch and `APPROVE`, and keep BOOT, RESET, `LOADER` and the debug rows behind the seal.
- **Firmware rule for the lights:** never show anything that comes from a key or PIN, and keep one pattern for the error state. Anything plugged in at the screen socket can also change these lights, so they prove nothing.
- The main chip had no free pins, so the lights hang on a TCA9555 expander at I2C address 0x20.

### APPROVE lights

- One output of the expander feeds both lights. They are dark until firmware turns them on, also while the board starts.
- The [main firmware](https://github.com/Ziggista/HSM-lol/pull/12) lights them exactly while a press would count. They go out when a request is approved, refused or times out. This was tried on a PC and an emulator only.
- The key board's light also goes dark by itself when DIP switch 4 is off, and while the key is held down. The one by the main board's button doesn't, because that button always works.
- **Read the screen, not the light.** A light says that something is waiting, not what it is. A bad screen module could also switch it on. It can't approve anything.

### Zeroise: wiping the keys

It takes a switch and a button, so neither a slip nor a bad program on the PC can start it alone.

1. Turn DIP switch 5 on. This only arms the wipe. The screen says `ZEROISE ARMED` and both `APPROVE` lights come on.
2. Hold `APPROVE` for 10 seconds while the screen counts down. Letting go stops it.
3. The box restarts, wipes and reads everything back.
4. At `ALL KEYS WIPED`, turn switch 5 off.

- **It wipes** the main chip's keys, both backup chips, the SE052F's secrets and, if it isn't blank, the 64 MB flash. **It doesn't wipe the W72.** The last screen says so if that chip has power.
- **Switch 8 must be off first,** or the countdown doesn't start.
- Pulling the plug doesn't cancel a wipe that has begun. It carries on at the next start.
- The switch goes straight to the main chip as a key place of its own, 3B row 4. The key board, the screen's wires and the PC can't imitate it, and it works with the key board switched off.
- It needs USB power. It doesn't wipe a box that is unplugged.

This is in the [main firmware](https://github.com/Ziggista/HSM-lol/pull/12), tested on a PC and an emulator only.

### Backup lock

Turn switch 8 on at any time. The firmware sees it and sets both backup chips' write protection, and the switch then holds it. ST's [data sheet](https://www.st.com/resource/en/datasheet/m95p08-i.pdf) says the pin freezes the chip's protection settings.

**While it is on, new keys exist only on the main chip.** The screen says `Backups behind`. Turn it off and both chips catch up.

### Which firmware to load

Build the main firmware with the feature `large`. **Never load version 5's build on this board.** Its light pins are the 64 MB flash's select and clock here. The [guide](https://github.com/Ziggista/HSM-lol/pull/12) is the "Large" rev C part of `docs/STM32U5.md`.

Two places are left empty on purpose. One is for a 32 MHz crystal next to the W72, in case its security part needs it. The other is the row `3V3 SDA SCL GND EN`, where a later post-quantum chip could be wired in. `CASE SWITCH` is now a 2-pin row.

### Leaving the development parts off

A production board can leave these unfitted. Nothing else on the board depends on them.

| Part | Without it |
| --- | --- |
| DIP switch, `SW4` | Fit 0 ohm links in its place, see below |
| BOOT, `SW1` | The main chip always starts its own firmware. The bare pads are still there, so only the permanent lock really closes this way in |
| RESET, `SW3` | Unplugging restarts the box |
| Lights 0 to 7, `D11` to `D18` and `R101` to `R108` | The firmware can't tell the difference |

Eight empty places for links, `R121` to `R128`, sit under the DIP switch, one for each position. Only the switch or the links can be fitted. The development boards leave all eight empty.

| Link | Stands in for | On a production board |
| --- | --- | --- |
| `R121` to `R124` | Switches 1 to 4 | **Fit.** The key board is always connected |
| `R125` | Switch 5, zeroise arm | **Never fit.** The wipe would always be armed. Wire a panel switch to its two pads instead |
| `R126` | Switch 6 | **Fit,** once the design's W72 supply has been measured |
| `R127` | Switch 7, spare | Leave empty |
| `R128` | Switch 8, backup lock | **Leave empty.** Fitted, it would stop every backup and every wipe |

This makes the hardware ready for a production run. A Level 3 box also needs the permanent locks and a hard case, which haven't been tried.

## Joining the boards

The pin rows match one for one, `LT 1A 1B 2A 2B 3A R1 R2 R3 R4 OK GND`, on both boards. Pick one:

- **Plug together:** a plain 1x12 pin row under the key board, and an 8.5 mm tall 1x12 socket on the main board. The main board sits 11 mm behind the top edge of the keys, held by two M2.5 spacers, and the screen shows above the keys. The whole thing is about 100 x 139 mm.
- **Wires:** 12 jumper wires, or 12 soldered wires, if you want the parts apart in your own case.

Solder a 3 mm light at `LIVE`, beside `APPROVE`, with its flat side down as printed on the back. Red, yellow or green all work. Blue and white would be dim. Its resistor is on the main board.

Solder the pin row on the back of the key board, the side without the switches. The factory lists leave it out.

The key board also has a flat cable connector on top, `J2`. Only the [family 6 board](../hsm-board-v6/order.md#the-cable) has its other end. Leave it unused with this main board.

For your case, [`case/`](case/) has 3D files (STEP) of both boards. The key board's file is older than the cable connector: `LIVE` now sits 6 mm lower, and `J2` isn't in it. Four more M2.5 holes sit between the keys.

## First power-up

Do this on one board before plugging in anything else.

1. **Turn all DIP switches off.** With switch 6 off the W72 gets no power yet.
2. With no USB plugged in, check with a meter that `3V3` and `GND` aren't shorted.
3. Plug the `PC` port into USB. `3V3` should read 3.2 to 3.4 V.
4. Hold BOOT while plugging in to load firmware. ST's own loader answers.
5. Unplug, turn switch 6 on, and plug in again. The green `W72` light comes on. `1.8V` should read 1.71 to 1.98 V and `1.1V` about 1.0 to 1.15 V. **If either is higher, unplug at once.**

Until step 5 is done, the firmware must keep the W72's lines low or floating. Otherwise they feed power into a chip that is off.

## Debugging and loading firmware

Both processors have SWD, the two-wire version of JTAG. It stops, steps, sets breakpoints, reads and writes memory and registers, and loads flash. Full JTAG isn't wired, because the main chip's extra JTAG pins drive the W72 and the lights.

| Chip | Deepest access | Load or read flash |
| --- | --- | --- |
| Main chip, STM32U5A5 | SWD on the row by BOOT: `3V3 DIO CLK RST SWO GND` | SWD, or hold BOOT and use either USB-C port |
| W72 | SWD on `W72 DEBUG`. The inside of its security part stays closed. Its wires to the main chip are on the row `CS CLK MISO MOSI RDY GND` | SWD. Bridging the `LOADER` pads with solder starts NXP's own loader instead, untested |
| Both backup chips | No debug port. A test clip fits over their legs | Through the main chip, with our firmware or a loader written for this board |
| 64 MB flash | No debug port, and no test holes, because extra copper would spoil its fast wires | Through the main chip, with our firmware or a loader written for this board |
| SE052F | None, by design. Its wires are on `3V3 SDA SCL GND EN`. `EN` goes to the expander, not to this chip | Can't be read or loaded |
| CH340C serial chip | None. Its function is fixed | None |

- One 3.3 V probe with loose wires fits both rows, such as the Raspberry Pi Debug Probe. It hasn't been tried with either chip here.
- Log messages can come out over SWD or the `SERIAL USB` port. `SWO` sends a live trace, with a probe that reads it, such as ST's STLINK-V3MINIE. The Raspberry Pi probe doesn't.
- `RDY` is the W72's ready line. Any cheap logic analyser with 8 inputs covers both wire rows.
- This works only while the chips are unlocked. See [the locks](#leaving-the-permanent-locks-off).

The `W72 DEBUG` and main debug pins are on 2.54 mm holes. The main board's lower edge sits behind the keys, so use the `W72 DEBUG` holes before joining the boards, or solder wires to them.

## W72 wiring, checked against NXP's data sheet

Every supply pin was compared with the [data sheet](https://www.nxp.com/docs/en/data-sheet/MCXW72.pdf), Rev. 5, 28 July 2026.

| W72 pins | Connected to | Limit |
| --- | --- | --- |
| 32, 33 (32 MHz crystal) | An empty crystal position | |
| 4, 6, 15, 21, 29, 34 | 3.3 V, through the transistor that switch 6 turns on | 3.63 V, and 3.6 V on pin 34 |
| 16, 41 (core) | Each other and their capacitors. The chip makes this itself | 1.26 V |
| 22 (VDD_SYS) | 4.7 uF and its test point only. The chip makes 1.8 V here | 1.98 V |
| 19, 49 | Ground | |
| 7, 20, 30 | Open. **Firmware must never start the DC-DC converter** | |
| 23 (reset) | Main chip pin 40, with 10 kOhm to 3.3 V. **Pull low or let float, never drive high** | |
| 24 (NMI), 43 (ready), 46 (select) | 10 kOhm to 3.3 V | |
| 10 (loader) | 4.7 kOhm to ground. Bridge `LOADER` to start NXP's loader | |

The same wiring was later compared with NXP's hardware guide, UG10273, and with the circuit of NXP's own FRDM-MCXW72 board. It agrees. The comparison added one part, a 0.1 µF capacitor (`C85`) beside pin 22. See the [circuit check](../w72-circuit-check.md).

The wrong voltage could only come from the 3.3 V supply itself, because the other two are made inside the chip. That is why switch 6 starts off. The switch is rated for only 25 mA, so it works a small transistor (Q1) that carries the W72's current.

**Check the W72's angle in the factory's preview before paying.** JLCPCB publishes no footprint for this chip, so the placement file uses KiCad's angle, which hasn't been checked there. Pin 1 is at the marked corner. Its pads are underneath, so a wrong one needs hot air to fix.

## Leaving the permanent locks off

You chose not to burn the one-time locks, which suits a first build: a mistake can be undone. This is what you give up.

| | Main chip, STM32U5A5 | W72 |
| --- | --- | --- |
| As it arrives | Anyone holding the box can read it and load their own firmware through the debug pins or BOOT | The same, through its debug pins. It [runs an image even if its signature is wrong](https://www.nxp.com.cn/docs/en/reference-manual/MCXW72SRM.pdf) |
| Lock you can undo | **Level 1.** Debug can no longer read the flash. [Going back to level 0 erases it](https://www.st.com/resource/en/application_note/an5347-arm-trustzone-features-for-stm32l5-and-stm32u5-series-stmicroelectronics.pdf) | None. [Its life-cycle steps are one-way](https://docs.mcuxpresso.nxp.com/secure/25.12/06_processor_specific_workflow.html) |
| Permanent lock | Level 2, unless an unlock password was set first | OEM Closed or OEM Locked |

- **Use level 1 on the main chip once a board works.** A thief could still erase it and load fake firmware, but wouldn't get the keys that way. None of our tools sets level 1 yet, so that needs adding and testing on a spare board.
- **At level 0, [ST uses the same hidden key in every chip](https://www.st.com/resource/en/reference_manual/rm0456-stm32u5-series-armbased-32bit-mcus-stmicroelectronics.pdf).** Our release firmware refuses to store keys then, so testing needs a lab build with throwaway keys.
- **Don't trust the W72 alone with a key that matters** while it is unlocked. Locking it later may also lose keys made before.
- **The SE052F isn't affected.** It protects its own keys, whatever the other chips do.

## Pins that differ from rev B

| Use | Main chip pins |
| --- | --- |
| W72 | PA5 clock, PB4 in, PB5 out, PA4 select, PB2 ready, PC9 reset (low is reset) |
| Trace | PB3, `SWO` |
| Free | None |

Everything else matches [rev A's pin map](../hsm-board-v5a/README.md#pin-map). The screen is the normal way up again. The W72's ready line idles high through its resistor, so its firmware must pull it low when ready.

## Parts you fit

| Part | Per box |
| --- | --- |
| 5-pin MX switches, such as Gateron Milky Yellow | 21 |
| 3 mm light, red, yellow or green | 1 |
| 1x12 pin row and 1x12 socket, 2.54 mm | 1 each |
| 1x4 socket, 2.54 mm, 8.5 mm tall, for the screen | 1 |
| 1.3 inch I2C screen, 4 pins | 1 |
| Keystone 3034 holder and CR2032 | 1 each |

**Check the order of the screen's first two pins.** The board expects ground first. For power first, cut the left bridge and join the right one on both sets of pads beside the screen socket.

## Checks

| Check | Result |
| --- | --- |
| KiCad circuit check, both boards | 0 errors |
| KiCad board check, main board, with every switch and light | 0 unconnected, 0 spacing errors, circuit and board match. 16 warnings: 4 printed lines that touch the board's edge, and outlines I removed on purpose from four pin rows and the eight link places under the DIP switch |
| Ground holes under the W72, read back from the factory files | 12 holes of 0.25 mm, all at least 0.17 mm clear of the 20 paste openings. The pattern [copies NXP's own board](../w72-package-drawing.md#ground-holes-under-the-chip), and every hole is within 0.03 mm of NXP's design files |
| KiCad board check, key board | 0 errors, 0 warnings |
| Keys, in a model of both boards joined | With DIP switches 1 to 4 on, all 20 keys read as their own place, and all 190 pairs read correctly. Three at once can misread. Switch 5 has a place of its own that no one, two or three keys can imitate |
| JLCPCB placement preview | Every part it could show sits on its pads the right way round, including the 64 MB flash. The main chip and SE052F can't be shown, so their angles are from rev A. The W72, DIP switch, expander, extra buttons, lights and the two small transistors were added after this preview, so their angles haven't been checked there |

**Not checked:** anything on a real board, how both boards fit your case, and whether the W72's own security part runs without the 32 MHz crystal, which is left off as on version 4.

## Files

- Main board: [circuit](schematic.pdf), [KiCad project](kicad/)
- Key board: [circuit](keys/schematic.pdf), [KiCad project](keys/)
- [Factory test plan](factory-test.md), a draft, and its [self-test firmware and PC program](selftest/), never run on a real board
- [Factory files](fab/): board files for both, and the main board's parts lists and placement
- [3D files for a case](case/)
- [Part sizes](part-sizes.md): where each 3D model's size comes from
- [Scripts](scripts/): `design5c.py` and `keys5c.py` list the parts, nets and positions. `s1.sh`, `s2.sh`, `s3.sh` and `k.sh` run the rest, and `s4.sh` redoes the labels, checks and board files without rerouting. `w72_ground5c.py` places the holes and paste under the W72, and `add_c85.py` added its last capacitor to the routed board. `render/export.sh`, `render/colour.py` and `render/blender_render.py` make the pictures, in Blender. `render/dump.py` and `render/map.py` draw the coloured picture.
