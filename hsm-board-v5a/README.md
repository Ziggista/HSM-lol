# HSM board version 5a, "Large"

**Unbuilt, and not ready to order.** The circuit, layout and factory files are complete and pass KiCad's checks. Nobody has built this board, and its firmware has never run on a real chip.

![Top of the board](board-top.png)

## Price for 8

Checked 31 December 2026. **These are worked-out prices, not binding quotes.** Both makers confirm a price only after the files are uploaded to an account, which hasn't been done.

| US$ | JLCPCB | PCBWay |
| --- | --- | --- |
| 10 bare boards, 4 layers, gold finish | 32 | 87 |
| Assembling 8 | 70 | 114 |
| Main chips, 9 at JLCPCB or 10 at Mouser's price | 198 | 155 |
| 64 MB flash, 9 | 75 | 75 |
| SE052F security chips, 9 | 69 | 69 |
| Backup storage chips, 18 | 30 | 30 |
| All other fitted parts, 9 sets | 26 | 26 |
| Shipping to Australia by DHL | 25 (allowance) | 34 |
| GST, 10% | 53 | 59 |
| **From the maker, US$** | **578** | **649** |
| **From the maker, A$** | **890** | **1,000** |
| 8 screens, bought in Australia, A$ | 96 | 96 |
| Console jacks, screen sockets and local postage, A$ (allowance) | 35 | 35 |
| **Total, A$** | **about 1,020** | **about 1,130** |
| **Each, A$** | **about 128** | **about 141** |

Cases aren't included, because none is designed for this board yet.

**Where each figure comes from**

| Figure | Source | How firm |
| --- | --- | --- |
| Bare boards | Each maker's own calculator, 100 × 70 mm | Firm |
| PCBWay assembly and shipping | Its [calculator](https://www.pcbway.com/orderonline.aspx): 27 part types, 73 parts, 0.75 kg | Subject to its review |
| JLCPCB assembly | Its [published fees](https://jlcpcb.com/help/article/pcb-assembly-price), Economic service: setup 8.18, stencil 1.53, 2,528 joints 4.04, 14 non-basic part types 42.98, X-ray of 16 chips 13.12, placement check 0.45 | Worked out. Its Standard service would be about US$55 more |
| JLCPCB parts | Its live parts pages. The crystal's price is a guess of 10 cents | Firm, except the two pre-order chips |
| PCBWay parts | Mouser's price for the main chip, JLCPCB's for the rest | **Estimate.** PCBWay prices parts after upload |
| JLCPCB shipping | It showed US$16.00 by DHL for bare boards. Assembled ones weigh more | Allowance |
| Screens | [AuscomTech](https://www.auscomtech.com.au/product/1-3-oled-module-1-3-inch-display-module-white-blue-128x64spi-iic-i2c), up to A$11.98 each for 5 to 9. [Kobee](https://kobee.com.au/products/monochrome-1-3-inch-i2c-oled-display-module) has one at A$9.99 | Listed prices, before postage |

US$1 is taken as A$1.54.

**GST and customs.** At or under A$1,000 of goods, GST is normally collected by the seller at checkout. I haven't confirmed that either maker does so, and assumed it is paid. **Over A$1,000 of goods**, Border Force wants an [import declaration](https://www.abf.gov.au/importing-exporting-and-manufacturing/importing/cost-of-importing-goods/charges/import-processing-charge), which adds A$50 plus any courier or broker fees. JLCPCB's goods come to about A$770. PCBWay's come to about A$855, so a higher parts quote could cross the line.

## Which maker

**JLCPCB, for this run.** It is about A$110 cheaper, and most parts are in its own warehouse. The catch is waiting: the main chip (about 9 days) and the SE052F (about 14 days) must be pre-ordered and arrive before assembly can be ordered. Pre-orders can't be cancelled once quoted.

**Before uploading to PCBWay, ask it about export rules.** Its order page makes you certify that the design and related items aren't subject to the US export rules (EAR). The main chip is listed under those rules as 5A992.c, a common class for chips with encryption. I don't know how PCBWay treats that.

Both makers were closing for 1 January.

## The board

100 × 70 mm, four layers, all parts on top. The factory fits 73 parts of 27 kinds. **You solder two parts by hand:** the console jack and the screen socket.

| Part | Job |
| --- | --- |
| STM32U5A5RJT6Q (U1) | The one main chip. USB-C at 480 Mbit/s for PKCS#11 |
| W25Q512JVEIQ, 64 MB (U7) | Main storage, encrypted and self-repairing in firmware |
| Two M95P08 (U3, U4) | Backup copies A and B. Copy C is inside the main chip |
| SE052F (U6) | The most important CA key, half of the storage key, PIN counting |
| MAX3232 (U8) and RJ45 (J3) | Console port with Cisco's pinout |
| 12 keys and APPROVE | PIN entry and approval |
| Screen socket (J4) | A plug-in 1.3 inch OLED |

**The move to ML-DSA-87 doesn't change the parts on this board as far as I can tell.** Its memory use is still to be measured. The SE052F can't hold ML-DSA keys, so those stay in the main chip and encrypted storage. [More](requirements-review.md#where-each-key-lives)

### Screen

Buy the **1.3 inch, 128 × 64, 4-pin I2C** kind with an SH1106 driver, one per box.

**Check the pin order printed on the module.** Some are sold with ground first and some with power first. The board is set for `GND VCC SCL SDA`. For `VCC GND SCL SDA`, cut the left bridge and join the right one on **both** JP1 and JP2 before plugging it in. The wrong setting feeds the module power backwards.

The firmware should use a font with a slashed zero, so 0 and O can't be confused.

**Assumed, not yet confirmed by Ziggista:** with no screen plugged in, the box refuses CA signing and backups, and everyday signing carries on.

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
| Keypad | Rows PA8, PC7, PC8, PB15; columns PB4, PB5, PB8 |
| APPROVE | PC1, to ground |
| Lights | PC9 green, PA15 red. Low is on |
| Case switch | PC13 |
| USB, crystal | PA11 and PA12, PH0 and PH1 |
| Debug, loader button | PA13, PA14, PB3; PH3 |
| Free | PA0, PA1, PA4, PA5, PB2, PC14, PC15 |

Firmware must switch off the USB-C dead-battery function (`UCPD_DBDIS`) before it uses PB14 or PB15.

### Console jack

| Pin | Signal at the box |
| --- | --- |
| 3 / 6 | Transmit / receive, real RS-232 levels |
| 4, 5 | Ground |
| 2 and 7, 1 and 8 | Joined in pairs |

The jack is Amphenol's 54602-908LF, 12.7 mm tall, not the sunk "Lenovo" kind, which I couldn't find in stock. DigiKey marks it "last time buy", so it suits this run but not a long-lived product. JLCPCB can't post loose pre-ordered parts, so buy the jacks from a parts shop.

## Checks

| Check | Result |
| --- | --- |
| Circuit rules | No errors. 113 warnings, all about library links |
| Layout rules | No errors, nothing unconnected, circuit and board match. 6 warnings about printed text |
| Factory files read back with a second program | 100 × 70 mm, all layers present, thinnest track 0.15 mm, smallest hole 0.3 mm |
| Connections | Read through by hand |

**Not checked:** the USB pair by simulation, the fit of a real screen or jack, part angles in JLCPCB's preview, and anything on real hardware.

## Before ordering

- [ ] The firmware runs on ST's NUCLEO-U5A5ZJ-Q board, which has the same chip family. **Do this before paying.**
- [ ] Main chips and SE052F are secured at the chosen maker.
- [ ] The angles of U1, U7, U8, D3, Y1 and the keys are checked in the maker's preview.
- [ ] Order 10 boards and assemble 8. Prove one or two before locking any.

## Files

| File | Use |
| --- | --- |
| `gerbers.zip` | Board files. Layer order: `F_Cu`, `In1_Cu`, `In2_Cu`, `B_Cu` |
| `bom-jlcpcb.csv`, `cpl-jlcpcb.csv` | JLCPCB parts list and positions |
| `bom-pcbway.csv` | PCBWay parts list. Use the same positions file |
| `schematic.pdf`, `board-top.png` | For reading |
| `kicad/` | Editable KiCad 9 project |
| `scripts/` | `design5a.py` lists what differs from version 5. `build.sh` has the steps |
| [`requirements-review.md`](requirements-review.md) | Why the design is the way it is |

The board descends from [RP2354A](https://github.com/jenschr/RP2354A) by Jens Chr Brynildsen, under the MIT licence in `LICENSE`.
