# HSM board version 5a, "Large"

**Unbuilt, and not ready to order.** The circuit, layout and factory files are complete and pass KiCad's checks. Nobody has built this board, and its firmware has never run on a real chip.

![Top of the board](board-top.png)

**[Block diagrams, logic levels and conflicts](block-diagrams.md)** show how the chips, power and buses connect.

## Price

**5 boxes cost about A$995. 8 boxes with 2 spare main boards cost about A$1,565.** Both use JLCPCB, include GST and leave out cases, because none is designed yet.

| | 5 boxes | 8 boxes, 10 main boards |
| --- | --- | --- |
| **Whole build** | **A$995** | **A$1,565** |
| **For each box, spares included** | **A$199** | **A$196** |
| For each box, not counting the spares | A$182 | A$161 |
| Spares in the price | 2 W72 chips, 10 bare W72 boards, 5 sets of key parts | 2 complete main boards, 2 keypad boards, 2 screens, 4 W72 chips, 7 bare W72 boards |

**5 is a good limit for this design.** Nobody has built it yet, so a mistake costs less, and a box costs about the same as in the larger run.

**Where the money goes**

| US$, read at JLCPCB on 31 December 2026 | 5 boxes | 8 boxes, 10 main boards |
| --- | --- | --- |
| Bare main boards, gold finish | 25.30 | 31.90 |
| Fitting the parts, with fees | 53.77 | 56.66 |
| Main chips from Avnet, through JLCPCB's Global Sourcing | 94.02 (minimum of 7) | 132.38 (10) |
| SE052F security chips, JLCPCB's own pre-order | 39.92 | 68.30 |
| All other fitted parts | 75.08 | 147.35 |
| Bare keypad boards | 10.90 (5) | 16.60 (10) |
| 15 bare W72 daughter boards | 7.00 | 7.00 |
| Shipping by DHL, one parcel (allowance) | 30 | 42 |
| GST, 10% | 34 | 50 |
| **From JLCPCB** | **370** | **552** |

| A$ | 5 boxes | 8 boxes, 10 main boards |
| --- | --- | --- |
| **From JLCPCB** | **570** | **850** |
| W72 chips and their small parts from DigiKey, with GST, before shipping | 117 (7) | 185 (12) |
| Screens, bought in Australia | 58 (5) | 117 (10) |
| Jacks, sockets, pins, spacers and local postage (allowance) | 45 | 70 |
| Coin cell holders and CR2032 cells (allowance) | 18 | 30 |
| Keypad parts, [listed below](#keypad) | 186 | 310 |
| **Total, rounded** | **995** | **1,565** |

**How firm this is**

- The JLCPCB figures come from its own quote pages with these files uploaded and an account signed in. Nothing was ordered, put in the cart or paid for.
- JLCPCB can't price the main chip and the SE052F inside the assembly quote until they are bought. I priced the board with a similar 64-leg chip in the main chip's place, took that chip's cost out and added the two real chips. The SE052F's fitting fee is my own sum from JLCPCB's rates.
- JLCPCB marked the time crystal (Y2) as difficult to fit and may ask for a fee after its review.
- Shipping is an allowance, because JLCPCB shows the real price only at checkout.
- With the 5-board run, the two extra main chips stay in JLCPCB's warehouse for a later order.
- The W72 chips are DigiKey's price, US$8.11 each for 7 and US$7.45 for 12. Screens are from [AuscomTech](https://www.auscomtech.com.au/product/1-3-oled-module-1-3-inch-display-module-white-blue-128x64spi-iic-i2c).
- US$1 is taken as A$1.54. Both runs stay under the A$1,000 of goods where Border Force wants an [import declaration](https://www.abf.gov.au/importing-exporting-and-manufacturing/importing/cost-of-importing-goods/charges/import-processing-charge).

**Other ways to spend less:** a 32 MB flash chip (W25Q256JVEIQ, C97522) fits the same spot and saves about A$38 on 5 boxes, but halves the storage. A plain solder finish saves about A$27 but makes the smallest chips harder to solder, so it isn't worth it.

## Which maker

**JLCPCB.** An earlier estimate for 10 boards put PCBWay about A$300 higher, before the cheaper main chips were found. I haven't priced 5 boards there.

**The order of steps matters.** The main chips (8 to 15 business days, through Global Sourcing) and the SE052F (about 14 days) must be bought first and arrive before JLCPCB accepts the assembly order. Neither can be cancelled once paid.

**Before uploading to PCBWay, ask it about export rules.** Its order page makes you certify that the design and related items aren't subject to the US export rules (EAR). The main chip is listed under those rules as 5A992.c, a common class for chips with encryption. I don't know how PCBWay treats that. Its [order page](https://www.pcbway.com/orderonline.aspx) also says that uploading files covered by those rules breaks its terms of use, so nothing has been uploaded there. An assembly quote needs an account and [takes 1 to 2 days](https://www.pcbway.com/helpcenter/checkingorders/How_long_it_will_take_for_order_review.html).

Both makers were closing for 1 January.

## The board

85 × 67 mm, four layers, all parts on top. That is 43% less area than the first 100 × 100 mm version, because the keys, screen and lights are now only on the [keypad board](#keypad). The two boards don't need to match in size.

The USB-C socket is on one short side and the console jack is on the other. Fit the main board's screws before the daughter boards, because two of them sit underneath.

The factory fits 90 parts of 31 kinds. **You solder five parts by hand:** the console jack, the two daughter board sockets, the keypad cable header and the coin cell holder. Keep solder off the holder's big round gold pad.

| Part | Job |
| --- | --- |
| STM32U5A5RJT6Q (U1) | The one main chip. USB-C at 480 Mbit/s for PKCS#11 |
| W25Q512JVEIQ, 64 MB (U7) | Main storage, encrypted and self-repairing in firmware |
| Two M95P08 (U3, U4) | Backup copies A and B. Copy C is inside the main chip |
| SE052F (U6) | The most important CA key, half of the storage key, PIN counting |
| MAX3232 (U8) and RJ45 (J3) | Console port with Cisco's pinout |
| Cable header (J7) and three BAV99 (D5 to D7) | The [keypad board](#keypad) plugs in here |
| Coin cell (BT1) and crystal (Y2) | Keeps the time and watches the case switch while unplugged |
| Two daughter board sockets (J5, J6) | Plug-in post-quantum security chips. [Details](#daughter-boards) |

**The move to ML-DSA-87 doesn't change the parts on this board.** It fits the main chip in builds and on an emulated chip ([PR 8](https://github.com/Ziggista/HSM-lol/pull/8)), not yet on a real one. The SE052F can't hold ML-DSA keys, so those stay in the main chip and encrypted storage. [More](requirements-review.md#where-each-key-lives)

### Keypad

![Front and back of the keypad board](daughter-boards/keypad/board-both.png)

**A 100 × 114 mm front panel** with 0 to F, UP, DOWN, ENTER, BACK and a separate APPROVE key. It also carries the screen socket and the two lights, and joins the main board with a 20-way ribbon cable inside the case.

- **The keys sit like a number pad,** 19.05 mm apart like any keyboard, with one-unit keycaps:

| | | | | |
| --- | --- | --- | --- | --- |
| 7 | 8 | 9 | F | BACK |
| 4 | 5 | 6 | E | UP |
| 1 | 2 | 3 | D | DOWN |
| 0 | A | B | C | ENTER |

- **Any standard MX keyboard switch plugs in,** and pulls out again without soldering. Buy the 5-pin kind: the two extra plastic pins hold it straight, and there is no metal plate to do that. The soldered part is the socket, Kailh's CPG151101S11, on the back of the board.
- **An 8-key code has about 4.3 billion combinations,** against 100 million with digits only.
- **Two keys at once read correctly. Three can misread,** so the firmware must ignore more than two. This comes from working through the wiring by script for all 20 keys, 190 pairs and 1,140 sets of three.
- **No extra chip pins.** Three double diodes let 3 of the pins do the work of 6. The firmware has to scan both ways: pull each column low and read the rows, then pull each row low and read the columns. Four more keys would still fit.
- **The main board needs this board.** It has no screen socket, lights or keys of its own.
- You solder 21 sockets, the cable header, the screen socket, two lights and two resistors on each board.

| Parts for 5 boxes | A$ | Source |
| --- | --- | --- |
| 110 switches, in 11 packs of 10 | 33 | [SwitchKeys](https://www.switchkeys.com.au/products/gateron-milky-yellow-switches), Gateron Milky Yellow, 5-pin, A$3 a pack, available on 31 December. PC Case Gear's 110 Kailh Box Red cost A$29, but the original Box Red has 3 pins |
| 110 plug-in sockets | 22 | [DIYKEY](https://diykey.net/en-au/products/kailh-new-mx-hot-swap-socket), A$0.20 each |
| 110 clear-top keycaps, for paper labels | 50 | [MechStock](https://www.mechstock.com.au/products/1u-relegendable-keycap-for-mx-switches), A$4.50 for 10 |
| 5 ribbon cables, 30 cm | 26 | [Core Electronics](https://core-electronics.com.au/gpio-ribbon-cable-2x10-idc-cable-20-pins-12-long.html), A$5.20 each |
| Cable headers, lights, resistors, screen sockets, spacers | 20 | Allowance |
| Postage from several shops | 35 | Allowance |
| **Total** | **186** | about A$37 a box. For 8 boxes, about A$310 |

JLCPCB had no stock of the socket on 31 December, so it can't fit them for you.

### Screen

Buy the **1.3 inch, 128 × 64, 4-pin I2C** kind with an SH1106 driver, one per box.

**Check the pin order printed on the module.** Some are sold with ground first and some with power first. The board is set for `GND VCC SCL SDA`. For `VCC GND SCL SDA`, cut the left bridge and join the right one on **both** JP1 and JP2 on the keypad board before plugging it in. The wrong setting feeds the module power backwards.

The firmware should use a font with a slashed zero, so 0 and O can't be confused.

**Assumed, not yet confirmed by Ziggista:** with no screen plugged in, the box refuses CA signing and backups, and everyday signing carries on.

### Daughter boards

**Two identical sockets**, so a post-quantum security chip can be added, swapped or replaced without touching the main board. Everything works with both sockets empty.

| Board | For | This order |
| --- | --- | --- |
| [`nxp-w72`](daughter-boards/nxp-w72/) | NXP MCX W72, the one such chip on open sale. ML-DSA-65 and 87, ML-KEM-1024 | **15 bare boards, 12 chips** |
| [`tpm-32pad`](daughter-boards/tpm-32pad/) | 32-pad 5 × 5 mm TPMs: Infineon's SLB 9672 and SEALSQ's QVault TPM 185 and QS7001. Infineon's SLB 9678 is said to match | Files ready. Make them when a chip can be bought |
| [`blank`](daughter-boards/blank/) | Any other chip: every signal on a labelled hole, an 8-leg chip position and loose holes | Files ready, same as above |

Each is 40 × 25 mm, two layers, held by the socket and one M2.5 screw on an 11 mm spacer. **Match the screw hole when plugging in.** Turned round, the board doesn't line up with it.

**If one burns out, the main board should survive:**

- Each socket has its own power switch (TPS2553), limited to about 0.27 A.
- 220 Ω in every SPI and interrupt line limits what a dead chip can feed back.
- Both sockets are off until the firmware turns them on, and turning them off is how the chips are reset.
- These protections are worked out, not tested. If both sockets shorted at once, the 3.3 V supply could still sag.

| Socket pin | Signal | Socket pin | Signal |
| --- | --- | --- | --- |
| 1 | Chip select | 7 | Interrupt, low is on, shared by both |
| 2 | Data to the chip (MOSI) | 8 | Reset, pulled up |
| 3 | Data from the chip (MISO) | 9 | I2C clock |
| 4 | SPI clock | 10 | I2C data |
| 5, 11 | Ground | 6, 12 | 3.3 V |

This is the Pmod SPI pin order. **I2C is off by default.** It shares the screen's wires, and an unpowered or dead chip could blank the screen. Join JP3 and JP4 only if a chip needs it.

**The W72 board, compared with version 4's circuit:**

- Its "ready" line must become low-active and open-drain, a small firmware change, because both sockets share one line.
- Its boot loader is chosen by a solder jumper, not by the main chip. First loading uses a debug probe on the `DIO` and `CLK` holes.
- It must let go of the shared data line when it isn't selected, or two boards would clash. NXP's default setting doesn't. [Two W72s in one box](two-w72-chips.md)
- A key made inside a W72 can't be backed up. If that chip burns out, the key is gone.
- The chip has a hidden centre pad, so you need hot air or a hot plate.

### Pin map

Every pin was checked by script against [ST's pin data](https://github.com/STMicroelectronics/STM32_open_pin_data/blob/master/mcu/STM32U5A5RJTxQ.xml).

| Use | Pins |
| --- | --- |
| 64 MB flash | PB1, PB0, PA7, PA6 data 0 to 3; PA3 clock; PA2 select |
| Backup copy A | PB10 clock, PC2 in, PC3 out, PC0 select |
| Backup copy B | PC10 clock, PC11 in, PC12 out, PD2 select |
| SE052F | PB13 SCL, PB14 SDA, PC6 reset. **Never drive PC6 high** |
| Screen | PB6 SCL, PB7 SDA |
| Console | PA9 transmit, PA10 receive |
| Keypad | Rows PA8, PC7, PC8, PB15; columns PA0, PA1, PB8, each split in two by a BAV99 |
| Daughter boards | PA5 clock, PB4 in, PB5 out, PA4 select 1, PB2 select 2, PB3 interrupt, PC9 power on |
| Time crystal | PC14, PC15 |
| Coin cell | VBAT |
| APPROVE | PC1, to ground |
| Lights | PA15 for both. Low is green, high is red, floating is off |
| Case switch | PC13 |
| USB, crystal | PA11 and PA12, PH0 and PH1 |
| Debug, loader button | PA13, PA14; PH3 |
| Free | None |

Firmware must switch off the USB-C dead-battery function (`UCPD_DBDIS`) before it uses PB14 or PB15. **While PC9 is low, hold PA4, PB2, PA5 and PB5 low too**, or they feed power into a socket that is off.

### Console jack

| Pin | Signal at the box |
| --- | --- |
| 3 / 6 | Transmit / receive, real RS-232 levels |
| 4, 5 | Ground |
| 2 and 7, 1 and 8 | Joined in pairs |

The jack is Amphenol's 54602-908LF, 12.7 mm tall, not the sunk "Lenovo" kind, which I couldn't find in stock. DigiKey marks it "last time buy", so it suits this run but not a long-lived product. JLCPCB can't post loose pre-ordered parts, so buy the jacks and sockets from a parts shop.

## Checks

| Check | Result |
| --- | --- |
| Circuit rules, all five boards | No errors |
| Layout rules, all five boards | No errors, nothing unconnected, circuits and boards match. The main board has a few warnings about printed text |
| Factory files read back with a second program | 85 × 67 mm, 100 × 114 mm and 40 × 25 mm, all layers present. On the main board the thinnest track is 0.15 mm and the smallest hole 0.3 mm |
| Connections | Socket and daughter board connections compared by hand, pin by pin. The keypad cable is compared by script, `scripts/keypad_check.py` |

**Not checked:** the USB pair by simulation, the fit of a real screen, jack, switch socket, coin cell holder or daughter board, whether the time crystal starts reliably, the burn-out protection, the SE052F's angle in JLCPCB's preview, and anything on real hardware. Every other part was checked there on 31 December. That turned up nine parts facing the wrong way, now corrected in `cpl-jlcpcb.csv`. The main chip was checked with another 64-leg chip in its place.

## Before ordering

- [ ] The firmware runs on ST's NUCLEO-U5A5ZJ-Q board, which has the same chip family. **Do this before paying.**
- [ ] Main chips and SE052F are secured at the chosen maker.
- [ ] The angles of U1 and U6 are checked in the maker's preview once the real chips are in stock there.
- [ ] Order 10 main boards, all assembled. Prove one or two before locking any.

## Files

| File | Use |
| --- | --- |
| `gerbers.zip` | Board files. Layer order: `F_Cu`, `In1_Cu`, `In2_Cu`, `B_Cu` |
| `bom-jlcpcb.csv`, `cpl-jlcpcb.csv` | JLCPCB parts list and positions |
| `bom-pcbway.csv` | PCBWay parts list. Use the same positions file |
| `schematic.pdf`, `board-top.png` | For reading |
| `daughter-boards/` | The keypad board and the three daughter boards: factory files, parts lists, circuits and KiCad projects |
| [`block-diagrams.md`](block-diagrams.md), `diagrams/` | Power, buses, clock, logic levels and conflicts |
| `kicad/` | Editable KiCad 9 project for the main board |
| `scripts/` | `design5a.py` lists what differs from version 5. `build.sh` has the steps. `daughter.py` and `daughter.sh` do the same for the keypad and daughter boards |
| [`requirements-review.md`](requirements-review.md) | Why the design is the way it is |

The board descends from [RP2354A](https://github.com/jenschr/RP2354A) by Jens Chr Brynildsen, under the MIT licence in `LICENSE`. The switch socket footprint is from [kiswitch](https://github.com/kiswitch/kiswitch), also under the MIT licence.
