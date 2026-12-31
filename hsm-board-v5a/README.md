# HSM board version 5a, "Large"

**Unbuilt, and not ready to order.** The circuit, layout and factory files are complete and pass KiCad's checks. Nobody has built this board, and its firmware has never run on a real chip.

![Top of the board](board-top.png)

**[Block diagrams, logic levels and conflicts](block-diagrams.md)** show how the chips, power and buses connect.

## Price: 8 boxes plus spares

**What the run contains**

| Item | Needed | Ordered | Why |
| --- | --- | --- | --- |
| Main boards, factory parts fitted | 8 | **10** | Two complete spares. JLCPCB won't post loose spare chips, so whole boards are the simple spare |
| W72 daughter boards, bare | 8 | **15** | Bare boards cost cents |
| W72 chips and small parts | 8 | **12** | Four spares for soldering slips and burn-outs |
| Screens | 8 | **10** | One for each main board |
| Keypad boards, bare | 8 | **10** | Two spares |
| Keyboard switches, plug-in sockets, keycaps | 168 of each | **about 180** | 21 for each box, sold in packs |

Checked 31 December 2026. **These are worked-out prices, not binding quotes.** JLCPCB has read the uploaded files and quotes US$31.90, US$16.60 and US$7.00 for the bare main, keypad and W72 boards. The assembly price needs an account and is still an estimate, and nothing has been uploaded to PCBWay.

| US$ | JLCPCB | PCBWay |
| --- | --- | --- |
| 10 main boards, 4 layers, gold finish | 32 | 87 |
| Assembling all 10 | 78 | 188 (estimate) |
| Main chips, 11 | 242 | 170 |
| 64 MB flash, 11 | 91 | 91 |
| SE052F security chips, 11 | 85 | 85 |
| Backup storage chips, 22 | 37 | 37 |
| All other fitted parts, 11 sets | 43 | 43 |
| 15 bare W72 daughter boards, 2 layers | 7 | 22 |
| 10 bare keypad boards, 2 layers | 17 | 46 |
| Shipping to Australia by DHL | 32 (allowance) | 42 |
| GST, 10% | 66 | 81 |
| **From the maker, US$** | **729** | **892** |

| A$ | JLCPCB | PCBWay |
| --- | --- | --- |
| **From the maker** | **1,125** | **1,375** |
| Import declaration charge | none | 50 |
| 12 W72 chips and their small parts from DigiKey, with GST, before shipping | 185 | 185 |
| 10 screens, bought in Australia | 117 | 117 |
| Jacks, sockets, pins, spacers and local postage (allowance) | 70 | 70 |
| 10 coin cell holders and CR2032 cells (allowance) | 30 | 30 |
| Keypad parts for 8 boxes, [listed below](#keypad) | 310 | 310 |
| **Total** | **about 1,840** | **about 2,140** |

Cases aren't included, because none is designed for this board yet.

**If you'd rather not solder the W72:** PCBWay's calculator shows US$88 to assemble 10 of those boards, before parts. JLCPCB had only 3 of the chips.

**Where each figure comes from**

| Figure | Source | How firm |
| --- | --- | --- |
| Bare boards | Each maker's own calculator | Firm |
| PCBWay assembly and shipping | Its [calculator](https://www.pcbway.com/orderonline.aspx): 30 part types, 100 parts, 0.85 kg. The clock and the keypad change make it 31 types and 90 parts, for which I added US$10 without asking the calculator again. A US$30 order discount it showed isn't counted | Subject to its review |
| JLCPCB assembly | Its [published fees](https://jlcpcb.com/help/article/pcb-assembly-price), Economic service: setup 8.18, stencil 1.53, 3,360 joints 5.38, 15 non-basic part types 46.05, X-ray of 20 chips 16.40, placement check 0.45 | Worked out. Its Standard service costs more |
| JLCPCB parts | Its live parts pages. The crystal's price is a guess of 10 cents | Firm, except the two pre-order chips |
| PCBWay parts | Mouser's price for the main chip, JLCPCB's for the rest | **Estimate.** PCBWay prices parts after upload |
| Shipping | JLCPCB showed US$16.00 by DHL for the bare main boards alone and US$22.58 for the keypad boards alone. I allowed for both in one parcel. PCBWay's figure has US$8 added for the keypad boards | Allowance |
| W72 chips | DigiKey, US$7.45 each at 10, read 30 December. Small parts are an allowance of US$20 | Mostly firm |
| Coin cell holders | [DigiKey](https://www.digikey.com/en/products/detail/keystone-electronics/3034/4499289), about US$0.40 each at 10. JLCPCB had only 21, so you fit them | Listed price |
| Screens | [AuscomTech](https://www.auscomtech.com.au/product/1-3-oled-module-1-3-inch-display-module-white-blue-128x64spi-iic-i2c), up to A$11.66 each for 10 to 19. [Kobee](https://kobee.com.au/products/monochrome-1-3-inch-i2c-oled-display-module) has one at A$9.99 | Listed prices |

US$1 is taken as A$1.54.

**GST and customs.** At or under A$1,000 of goods, GST is normally collected by the seller at checkout. I haven't confirmed that either maker does so, and assumed it is paid. **Over A$1,000 of goods**, Border Force wants an [import declaration](https://www.abf.gov.au/importing-exporting-and-manufacturing/importing/cost-of-importing-goods/charges/import-processing-charge), which adds A$50 plus any courier or broker fees. **JLCPCB's goods come to about A$975, so a small price rise could cross the line.** PCBWay's come to about A$1,185, so it is already over.

## Ways to spend less

A$ figures include GST. Checked at JLCPCB on 31 December 2026.

| Change | Saves about | What you give up |
| --- | --- | --- |
| Buy the 11 main chips through JLCPCB's [Global Sourcing](https://jlcpcb.com/help/article/how-to-use-jlcpcb-global-sourcing-parts-service) at about Mouser's price (US$15.45) and not its own pre-order (US$22.01) | A$122 | Nothing in the design. Usually 9 to 20 business days, against 9 days, and no cancelling after payment. JLCPCB's exact price shows only after sign-in |
| Fit the 32 MB flash, W25Q256JVEIQ (C97522, US$3.74, 6,508 in stock), in place of the 64 MB one | A$84 | Half of the main storage. Same footprint, so no board change |
| Lead-free solder finish on the main board in place of gold | A$27 | Flatter pads under the smallest chips. Not worth it |

The 64 MB chip already chosen is the cheapest one that fits. With 10 boards, JLCPCB's page only offered assembling all 10, so skipping the two spares doesn't work as a saving.

## Which maker

**JLCPCB, for this run.** It is about A$300 cheaper, its goods stay just under the A$1,000 customs line, and most parts are in its own warehouse. The catch is waiting: the main chip (about 9 days) and the SE052F (about 14 days) must be pre-ordered and arrive before assembly can be ordered. Pre-orders can't be cancelled once quoted.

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

- **Any standard MX keyboard switch plugs in,** and pulls out again without soldering. The soldered part is the socket, Kailh's CPG151101S11, on the back of the board.
- **An 8-key code has about 4.3 billion combinations,** against 100 million with digits only.
- **Two keys at once read correctly. Three can misread,** so the firmware must ignore more than two. This comes from working through the wiring by script for all 20 keys, 190 pairs and 1,140 sets of three.
- **No extra chip pins.** Three double diodes let 3 of the pins do the work of 6. The firmware has to scan both ways: pull each column low and read the rows, then pull each row low and read the columns. Four more keys would still fit.
- **The main board needs this board.** It has no screen socket, lights or keys of its own.
- You solder 21 sockets, the cable header, the screen socket, two lights and two resistors on each board.

| Parts for 8 boxes | A$ | Source |
| --- | --- | --- |
| 180 switches, in 18 packs of 10 | 54 | [SwitchKeys](https://www.switchkeys.com.au/products/gateron-milky-yellow-switches), Gateron Milky Yellow, A$3 a pack, listed 24 December. Fallback: [PC Case Gear](https://www.pccasegear.com/products/60557/kailh-box-red-switch-set-110-pack-ducky), 110 Kailh Box Red for A$29 |
| 190 plug-in sockets | 40 | [DIYKEY](https://diykey.net/en-au/products/kailh-new-mx-hot-swap-socket), A$0.20 each, 460 left. [Core Electronics](https://core-electronics.com.au/kailh-switch-sockets-for-mx-compatible-mechanical-keys-20-pack.html) has 20 for A$8.95 |
| 180 clear-top keycaps, for paper labels | 81 | [MechStock](https://www.mechstock.com.au/products/1u-relegendable-keycap-for-mx-switches), A$4.50 for 10, 20 packs left |
| 10 ribbon cables, 30 cm | 50 | [Core Electronics](https://core-electronics.com.au/gpio-ribbon-cable-2x10-idc-cable-20-pins-12-long.html), A$5.20 each, less at 10 |
| Cable headers, lights, resistors, screen sockets, spacers | 40 | Allowance |
| Postage from several shops | 40 | Allowance |
| **Total** | **about 310** | about A$39 a box |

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

**Not checked:** the USB pair by simulation, the fit of a real screen, jack, switch socket, coin cell holder or daughter board, whether the time crystal starts reliably, the burn-out protection, part angles in JLCPCB's preview, and anything on real hardware.

## Before ordering

- [ ] The firmware runs on ST's NUCLEO-U5A5ZJ-Q board, which has the same chip family. **Do this before paying.**
- [ ] Main chips and SE052F are secured at the chosen maker.
- [ ] The angles of U1, U7 to U10, D3 to D7, Y1 and Y2 are checked in the maker's preview.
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
