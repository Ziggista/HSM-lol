# HSM board version 7: the front runner

**Research only, 1 and 2 January 2027.** No chip has been chosen. No circuit, board or firmware exists for it, and nothing was ordered.

The goal, from Ziggista: the same box as [family 6](../hsm-board-v6/ball/README.md), but with its memory on the chip. The firmware doesn't have to stay based on pico-hsm.

## The chip

**ST's STM32H5F5ZJT6.** It has 1.5 MB of memory and 4 MB of flash inside, in a package with 144 legs.

- **The whole program and all its data stay inside the chip.** Family 6 uses about 915 KB for its program and 456 KB of memory for data. So the outside memory chip and its 20 fast wires go away, and with them the chance to read the program there.
- **It can be inspected and repaired at home,** because it has legs and not balls.
- **It has a [PSA Level 3 certificate][psa]** of its own (19 May 2026). That is a security test of the chip, not a NIST certificate.
- **The price is US$12.25 each for 10** at Mouser. Family 6's main chip and memory cost US$17.77 together.

**The catch is stock.** Mouser had none on 1 January 2027. It expects 267 on 8 March and 360 on 9 August, and the factory needs 52 weeks. DigiKey had none of the 176-leg version, and JLCPCB had none at all.

## Against family 6

| | Family 6, ball version | Version 7 |
| --- | --- | --- |
| Main chip | STM32H7S3L8H6H, 225 balls | STM32H5F5ZJT6, 144 legs |
| Memory inside | 620 KB | **1,536 KB** |
| Flash inside | 64 KB | **4 MB**, room for two copies of the firmware |
| Outside working memory | 32 MB, readable with probes | **None** |
| How the program runs | In 4 KB pieces, each checked and copied in | Straight from the inside flash |
| Processor | Cortex-M7, run at 400 of its 600 MHz | Cortex-M33, 250 MHz. **Slower** |
| Split between trusted and other code | None | TrustZone in the chip. Our firmware would still have to use it |
| Check at power-on | ST's check needs flash on a fast port; not used | ST's check in ROM covers the inside flash. It is an extra layer under our ML-DSA-87 check |
| USB | 480 Mbit/s | 480 Mbit/s |
| Repair | Hot air and X-ray | Soldering iron |

**What stays:** the W72 for post-quantum signing, the SE052F for PINs and the store key, both 4 MB backup chips with the lock on switch 8, the screen, the key board, `APPROVE`, the two-step wipe, both USB-C ports, the clock and the coin cell.

**What could go too:** the 64 MB flash. With 4 MB inside, the chip and the two backups already make three copies. I would keep its place on the board and decide when drawing.

## Price

| A box, with GST, no case or keycaps | JLCPCB | PCBWay |
| --- | --- | --- |
| 5 boxes, version 7 | about A$169 | about A$198 |
| 5 boxes, family 6 | A$174 | A$203 |
| 10 boxes, version 7 | about A$131 | about A$164 |
| 10 boxes, family 6 | A$142 | A$175 |

These are sums, not quotes: family 6's estimate, with its main chip, memory and their extra parts (US$1.60) swapped for this chip at Mouser's price, and one spare. Allow 15 percent either way. **JLCPCB's own listing is US$25.99 a chip.** If it can't buy from Mouser for us, its 5-box price becomes about A$190.

## The same chip in other packages

All five have the same 1.5 MB, 4 MB, speed and 480 Mbit/s USB. Mouser had none of them in stock on 1 January 2027.

| Order code | Package | Usable pins | Switching regulator | Price for 10 | Due at Mouser |
| --- | --- | --- | --- | --- | --- |
| **STM32H5F5ZJT6** | 144 legs, 20 x 20 mm | 108 | No | US$12.25 | 267 on 8 March, 360 on 9 August |
| **STM32H5F5IJT7Q** | 176 legs, 24 x 24 mm | 132 | Yes | US$13.68 | 400 on 31 March, 400 on 5 July |
| STM32H5F5LJH7Q | 225 balls, 0.8 mm apart, 13 x 13 mm | 176 | Yes | US$15.10 | 960 on 27 September |
| STM32H5F5IJK7Q | 201 balls, 0.65 mm apart, 10 x 10 mm | 139 | Yes | US$10.66, only from 1,008 | Made to order |
| STM32H5F5VJY7QTR | 105 balls, 0.4 mm apart, 4.4 x 4.4 mm | 78 | Yes | US$8.82, only from 5,000 | ST calls it "in design" |

**Take the 144 legs, with the 176 legs as the fallback.** The 176-leg one should run cooler, because of its switching regulator, but it is bigger and comes three weeks later. element14 Australia takes orders for single chips of the first four, at A$17.51 to A$19.57 for 10 before GST, with a 17-week lead time on three of them. ST's data sheet cover also names a 100-leg package, but no shop or ST page I read sells this chip in it.

## With balls allowed

Ziggista said on 1 January 2027 that a ball package is fine. So the search was run again without asking for legs, and with no preference for ST. **It found a strong chip that the first search missed: Ambiq's Apollo510.**

| | STM32H5F5ZJT6 | Ambiq Apollo510, AP510NFA-CBR | Renesas RA8M2, R7KA8M2AFLCAB#UC1 |
| --- | --- | --- | --- |
| Memory / flash inside | 1.5 MB / 4 MB | **3.75 MB / 4 MB** | 2 MB / 1 MB |
| Speed | 250 MHz, Cortex-M33 | 250 MHz, Cortex-M55, a newer core with vector instructions | **1 GHz**, Cortex-M85 |
| USB to the PC | 480 Mbit/s | 480 Mbit/s | 480 Mbit/s |
| Package | 144 legs | 225 balls in 6.6 x 6.6 mm | 224 balls |
| Mouser, 1 January 2027 | 0, 267 due 8 March | **3,848 in stock** | Not stocked, 18 weeks, at least 176 |
| Price for 10 | US$12.25 | US$14.76 | US$13.71 each, for 176 |
| Security | PSA Level 3 certificate, open documents | TrustZone, secure start-up, a key made from the chip itself (PUF), crypto hardware. **No PSA certificate found.** The security guide asks for a name, a company and a licence agreement | TrustZone, secure start-up |
| Rust drivers | Yes | None found | None found |
| Test board | US$116.75 | US$249.69 | Not read |

**I would still draw the STM32H5F5 first.** The Apollo510 is the better chip on memory and stock, but:

1. **Its balls are very close together.** 16 in a row on 6.6 mm means about 0.4 mm (my sum; the drawing wasn't read). JLCPCB's [ball rules][jlcbga] ask for pads of 0.25 mm and gaps of 0.10 mm, which leaves no room for a wire between two balls, and its filled holes need 0.35 mm pads. So it needs a finer board, [priced below](#what-an-apollo510-board-costs).
2. **JLCPCB doesn't list it,** so the chip would have to be bought elsewhere for them.
3. **Every driver would be new,** USB and secure start-up included.
4. **Its stock helps less than it seems.** The firmware port comes first either way, and the STM32H5F5 is due in nine weeks.

**Choose the Apollo510 instead** if leaving ST or having 2.5 times the memory matters more than a cheap board. The first step would be its test board and a board quote.

Two faults to know about: its data sheet says that writing the flash during a burst read corrupts the data read, and Ambiq [warned in November 2026][psn3] of a flaw in its sample update code, which we wouldn't use.

### The Apollo510 in other packages

Sizes are from Ambiq's data sheets, stock from Findchips on 2 January 2027. Ball gaps marked "about" are sums from the package size.

| Order code | Package | Ball gap | Memory / flash | In stock | Price for 10 |
| --- | --- | --- | --- | --- | --- |
| **AP510NFA-CBR** | 225 balls, 6.6 x 6.6 mm | About 0.4 mm | 3.75 / 4 MB | 3,848 | US$14.76 |
| AP510NFA-CCR | 182 balls, wafer-level, 4.9 x 4.7 mm | Not read | 3.75 / 4 MB | 0, reel of 5,000 | US$10.88, for 5,000 |
| AP510BFA-CBR (Apollo510B) | 153 balls, 5.6 x 5.6 mm | About 0.4 mm | 3.75 / 4 MB | 4,997 | US$16.69. **Has a Bluetooth radio** |
| AP510NLA-CBR (Apollo510 Lite) | 169 balls, 5.3 x 5.3 mm | About 0.4 mm | 2 / 2 MB | 0, reel of 5,000 | US$9.98, for 5,000 |
| AP510NLA-CCR (Apollo510 Lite) | 110 balls, wafer-level, 4.0 x 3.9 mm | 0.35 mm | 2 / 2 MB | 0, reel of 5,000 | US$9.22, for 5,000 |

**None has legs or wider gaps,** and no ready-made module with the chip was found. So another package doesn't make the board cheaper. The 225-ball one stays the pick: it has the most pins and no radio.

### What an Apollo510 board costs

Bare boards of 90 x 50 mm, read live on both quote pages on 2 January 2027. All are 1.6 mm thick with gold finish and filled holes, in US$. Nothing was uploaded or ordered.

| Board | JLCPCB, 5 | JLCPCB, 10 | PCBWay, 5 | PCBWay, 10 |
| --- | --- | --- | --- | --- |
| Today's kind, 4 layers (family 6) | 25.10 | 31.60 | 62.04 | 87.47 |
| **6 layers, 0.15 mm holes in the ball pads** | **103.56** | **120.59** | 501.27 | 516.04 |
| 6 layers with laser-drilled holes (HDI) | 178.58 or more | 185.16 or more | 700.64 | 733.87 |

JLCPCB adds fees for buried holes and extra pressing to the HDI price by hand, so that is a floor. Its HDI rows use 0.2 mm through holes. PCBWay's use 0.15 mm.

| A box, with GST, no case or keycaps | JLCPCB | PCBWay |
| --- | --- | --- |
| 5 boxes, STM32H5F5 | about A$169 | about A$198 |
| **5 boxes, Apollo510, 6 layers** | **about A$203** | about A$355 |
| 5 boxes, Apollo510, HDI | A$229 or more | about A$422 |
| 10 boxes, STM32H5F5 | about A$131 | about A$164 |
| **10 boxes, Apollo510, 6 layers** | **about A$153** | about A$244 |
| 10 boxes, Apollo510, HDI | A$164 or more | about A$281 |

These are sums: the STM32H5F5's box price, with the board and chip swapped, and a guess of US$10 to US$15 a run for the Apollo's extra supply parts. Any surcharge for placing such fine balls isn't in them. Allow 15 percent either way.

**Not settled: whether 6 layers without laser holes are enough.** JLCPCB's quote page offers 0.15 mm holes with 0.25 mm pads, which just fits 0.4 mm balls. No wire passes between two such pads, so only the outer rows get out easily. The box needs far fewer than the chip's 183 signals, so it may work, but that needs the ball map and JLCPCB's word. Its help page asks for larger pads around filled holes than its quote page does.

### Other chips

**Alif's Ensemble E7** has even more: 13.5 MB of memory and 5.5 MB of flash, with a separate security core and 194 balls 0.5 mm apart. Mouser listed no Alif chips, and a parts search showed the E7 out of stock.

**The STM32H5F5's own ball version gains nothing here:** it is dearer and comes in September.

## Why ST again?

**Nothing on the board forces it.** The W72 and the SE052F are NXP's and work with any main chip. What leads there is the certificate, the open documents, the ordinary board and the Rust drivers. The last is a saving in work, not a need.

## What can be bought today

Read on [Findchips][fc], which collects shop stock, on 2 January 2027 (Brisbane). DigiKey's figure for the Apollo510 is from its own page, which may be a stored copy. Mouser refused automated visits that day, so its figures come through Findchips.

| Chip | Memory / flash inside | Speed | Package | In stock | Price for 10 |
| --- | --- | --- | --- | --- | --- |
| **STM32U5A9ZJT6Q** | 2.5 MB / 4 MB | 160 MHz | 144 legs | 3,031 at Mouser, 32 at TME | US$17.49 (Mouser), US$12.20 (TME) |
| Ambiq Apollo510, AP510NFA-CBR | 3.75 MB / 4 MB | 250 MHz | 225 balls | 3,848 at Mouser, 3,636 at DigiKey | US$14.76 |
| STM32U5A5RJT6Q (family 5a's chip) | 2.5 MB / 4 MB | 160 MHz | 64 legs | 1,245 at Mouser | US$15.10 |
| STM32U5A5AJH6Q | 2.5 MB / 4 MB | 160 MHz | 169 balls | 1,956 at RS, 1,227 at Mouser | A$22.55 (RS), US$16.69 (Mouser) |
| STM32U5G9BJY6QTR | 3 MB / 4 MB | 160 MHz | 208 balls, wafer-level | 1,193 at Mouser, 960 at RS | US$18.23 (Mouser) |
| Renesas RA8M2, R7KA8M2JFLCAB#UC0 | 2 MB / 1 MB | 1 GHz | 224 balls | 165 at Mouser | US$19.37. Chip version A, so no secure start-up |
| **STM32H5F5IJT7Q** | 1.5 MB / 4 MB | 250 MHz | 176 legs | **20 at RS**, listed with a minimum of 40 | A$15.22 each for 40 |

- **No other shop on Findchips shows a real STM32H5F5 count.** TME, ST's own store and Mouser show 0. One broker claims a round 1,000 of four versions, on request. That is unproven, and brokers are where fake chips come from.
- **Flip Electronics lists 11,264 of the newer RA8M2** (`R7KA8M2JFLCAB#UC1`, chip version B) on request, without a price or minimum.
- **If the boards can't wait, the STM32U5A9ZJT6Q is the pick.** It is the bigger sister of family 5a's chip, so that firmware is the closest match. The cost is speed: 160 MHz against 250.

## The chips compared

Prices are for 10 from Mouser, and stock was read there, on 1 January 2027 unless a row says otherwise.

| Chip | Memory / flash inside | Speed | Package | Price | Stock | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| **STM32H5F5ZJT6** | 1.5 MB / 4 MB | 250 MHz | 144 legs | US$12.25 | 0, 267 due 8 March | **Front runner** |
| **Ambiq Apollo510, AP510NFA-CBR** | 3.75 MB / 4 MB | 250 MHz | 225 balls | US$14.76 | **3,848** | **Second, and the best that isn't ST's.** See [above](#with-balls-allowed) |
| Renesas RA8M2, R7KA8M2AFECHC#UA1 | 2 MB / 1 MB | 600 MHz | 176 legs and a pad | US$15.63 | 0, 22 due 19 March | **Third, if speed matters most.** Our program nearly fills its 1 MB, and I found no ready Rust drivers |
| STM32U5G7VJT6Q | 3 MB / 4 MB | 160 MHz | 100 legs | US$17.54 | 0, 1,080 due 18 March | Most memory with legs, but slower and dearer |
| STM32U5A5RJT6Q | 2.5 MB / 4 MB | 160 MHz | 64 legs | US$15.45 | 1,247 on 31 December | **Buyable now.** This is family 5a, already drawn |
| STM32N657I0H3Q | 4.2 MB / none | 800 MHz | 178 balls | US$20.30 | 0 at Mouser, 1,008 due 12 July. DigiKey 773 on 22 December | Balls, and its program starts from an outside chip |
| Infineon PSOC Edge E84 | 5 to 6 MB / 512 KB | 400 MHz | 220 balls | Not read | Not read | The program doesn't fit its inside flash |
| NXP i.MX RT700 | 7.5 MB / none | 325 MHz | 256 to 361 balls | Not read | Not read | Wafer-level packages; the plain ball version is still being developed |
| STM32V8 | 1.5 MB / 4 MB | 800 MHz | 68 legs or more | Not out | ST says about Q1 2027 | **Worth another look before ordering.** Much faster, same memory |

**A trap with the RA8M2:** the ball version that is in stock (`R7KA8M2JFLCAB#UC0`) is chip version A. Renesas says [not to use its secure start-up][fsbl] on that version. The number has to end in 1.

## Compromises

1. **It is slower.** M-of-N signing was worked out at 7 seconds or more on family 6. By clock speed alone that becomes 11 seconds or more here, and likely longer, because the processor also does less per tick. Ordinary post-quantum signing in the W72 doesn't depend on it.
2. **The W72 doesn't replace post-quantum code in the main chip.** Its keys can't be backed up, as far as NXP's documents show, and it can't do M-of-N. The link between it and the main chip isn't built yet. So the main chip keeps its own ML-DSA-87 for keys that need a backup, for M-of-N, and for checking firmware.
3. **Memory is smaller than family 6's 32 MB, and can't grow.** Today's firmware uses less than a third of it.
4. **One NIST paper is missing.** Family 6's chip has its own certificate for random numbers (E255). I found one for a smaller relative ([E283][e283], STM32H523/533) but none naming this chip. ST only says it meets the standard.
5. **Key safety at rest still depends on closing the chip,** and a lab with the right tools may get past any chip of this class.
6. **It is a new layout and a firmware port.** See below.

## Firmware

- **The chip layer is new, and the rest carries over.** The crypto, key store, backup, PIN and command code is our own Rust and doesn't depend on the chip.
- **The Rust library we use (Embassy) supports this chip** on its [main branch][embassy], with the 480 Mbit/s USB port. I read its chip list and change notes, and ran nothing.
- **Family 5a's port is the better starting point.** It has the same kind of processor and also runs from flash inside. The code that cuts the program into pieces can go.
- **Leaving pico-hsm** means choosing which smart card commands PC software still gets. I would keep that outer interface, so that PKCS#11 tools work, and replace what is behind it over time.

## Next steps

1. **Try it on ST's test board first:** [STM32H5F5J-DK][dk], US$116.75, 15 in stock at Mouser. It has the same chip in a ball package, so the firmware can start before March.
2. **Put 6 to 11 chips on back order** if you want boards in March. Nothing is reserved now.
3. Draw the board once signing and USB work on the test board.
4. Before drawing, look at the STM32V8 again.

## Checked and not checked

**Read on 1 January 2027:** Mouser and JLCPCB live in a browser. ST's [data sheet][ds], [product page][page] and [errata][es], the PSA certificate, and Renesas', NXP's and Infineon's pages, mostly as stored copies.

**Not checked:** that every signal of the box fits this package's pins, heat (this version has no switching regulator), whether the board stays 90 x 50 mm, current use, and any real quote. Nothing was run. ST's errata list two USB faults with workarounds and one power fault that is fixed in chip revision Z.

[jlcbga]: https://jlcpcb.com/help/article/bga-design-guidelines---pcb-layout-recommendations-for-bga-packages
[psn3]: https://contentportal.ambiq.com/documents/20123/5519281/Ambiq-Security-Advisory-A-SOCAPG-PSNGA03EN-AP-AP2-AP3-AP4-AP5-Family.pdf
[fc]: https://www.findchips.com/search/STM32H5F5
[psa]: https://products.psacertified.org/products/stm32h5fxxx
[ds]: https://www.st.com/resource/en/datasheet/stm32h5f5vj.pdf
[page]: https://www.st.com/en/microcontrollers-microprocessors/stm32h5f5zj.html
[es]: https://www.st.com/resource/en/errata_sheet/es0639-stm32h5exxx5fxxx-device-errata-stmicroelectronics.pdf
[e283]: https://csrc.nist.gov/CSRC/media/projects/cryptographic-module-validation-program/documents/entropy/E283_PublicUse.pdf
[embassy]: https://github.com/embassy-rs/embassy/blob/main/embassy-stm32/CHANGELOG.md
[dk]: https://www.st.com/resource/en/data_brief/stm32h5f5j-dk.pdf
[fsbl]: https://www.renesas.cn/zh/document/tcu/notes-running-fsbl?r=25575951
