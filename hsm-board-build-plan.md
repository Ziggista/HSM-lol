# DIY HSM board: manufacturing and home assembly

As of 30 December 2026. This is the hardware half of [Building your own post-quantum HSM](diy-pqc-hsm.md). Nothing has been ordered, and no maker has been asked for a quote. US dollars are converted at A$1.54.

## Short answer

**Version 3 is the board to build, but not yet.** It keeps version 2's three copies of the keys, adds a certified security chip (NXP SE052F), and leaves an empty position for a TPM, including a post-quantum one when it goes on sale. The [factory files](hsm-board-v3/README.md) and a [tamper-evident case](hsm-case/README.md) are drawn. Nobody has built either. Version 2 is superseded: don't order it.

| Run | Estimated total | Each |
| --- | --- | --- |
| 5 test boards | A$245 | A$49 |
| **20 boards** | **A$634** | **A$32** |
| **50 boards** | **A$1,423** | **A$28** |

These are before shipping, any GST and cases. The security chip is most of the increase over version 2: about A$13 a board at 50. At these numbers, let the factory fit everything. Your work at home is testing, loading firmware, repairs and cases.

**Don't go straight to 20 or 50.** Do it in this order:

1. Prove everything that can be proven without hardware, and pre-order the security chips.
2. Build 5 of these boards. They're the first hardware the firmware runs on, so test in the [bring-up order](product/product-spec.md#bring-up-order-for-the-five-boards) and leave locking until last.
3. Fix whatever that shows, then order the run.

### How confident am I in a first run?

These are my judgement, not measurements:

| Outcome for the first 5 boards | My estimate |
| --- | --- |
| They power up and appear on USB | About 75% |
| Everything works with no board changes | About 50% |

So a first run of 50 would carry roughly an even chance of a fault repeated on every board. Five boards find most of those faults for A$245. These figures cover the board only. The firmware will be new too, so expect some time working out which one is at fault.

## How the storage works

| Copy | Where | Rated to hold data for |
| --- | --- | --- |
| Working copy | [Flash inside the RP2354A](https://www.winbond.com/resource-files/W25Q16JV%20SPI%20RevJ%2005202026%20Plus.pdf) | More than 20 years |
| Copy A | [ST M95P08](https://www.st.com/resource/en/datasheet/m95p08-i.pdf), 1 MB | 100 years at 40 °C |
| Copy B | A second M95P08 on separate wiring | 100 years at 40 °C |

This is mirroring, like RAID 1 with three disks. Each M95P08 also [corrects two wrong bits and detects three](https://www.st.com/en/memories/m95p08-i.html) by itself. The firmware compares the copies and repairs damaged ones; that part is [being built separately](mldsa-firmware/README.md).

**What it doesn't cover:** the copies are encrypted with a secret held only in the main chip. If that chip dies, all three copies are useless. Your real backup is still the encrypted key file plus the 2-of-3 shares, kept away from the board.

### Storage chips I compared

| Chip | Rated to hold data for | Why or why not |
| --- | --- | --- |
| **ST M95P08, 1 MB** | 100 years at 40 °C | **Chosen.** Big enough for an exact copy of the key store, with strong error correction, for about US$1.20 to US$1.40 |
| [ST M95M02, 256 KB](https://www.st.com/resource/en/datasheet/m95m02-dr.pdf) | 200 years at 55 °C | Best rating, but too small for an exact copy |
| [Infineon CY15B104Q FRAM, 512 KB](https://www.infineon.com/assets/row/public/documents/10/49/infineon-cy15b104q-pzxi-datasheet-en.pdf) | 151 years at 65 °C | Also too small, and its main advantage is unlimited rewriting, which keys don't need |
| [Everspin MR25H40 MRAM, 512 KB](https://www.everspin.com/products/series/mr25h40) | 20 years | No better than ordinary flash here |

## The board

![Top of the board](hsm-board-v3/board-top.png)

| Feature | Detail |
| --- | --- |
| Main chip | RP2354A with 2 MB of internal flash |
| Security chip | NXP SE052F, FIPS 140-3 Level 3 (certificate 5139). It doesn't do post-quantum signing; the main chip does |
| TPM position | Empty. Takes ST's ST33KTPM2X now, or SEALSQ's QVault TPM 185 later |
| Size | 63.8 × 34 mm, 2 layers, all parts on one side |
| USB | Factory-fitted USB-C socket, with surge protection and a resettable fuse |
| Buttons | APPROVE, reset and boot. The firmware doesn't use APPROVE yet |
| Lights | Green and red |
| Mounting | Four M2 screw holes |

It's based on [jenschr/RP2354A](https://github.com/jenschr/RP2354A) v1.1, under the MIT licence. The author's photo shows version 1.0 running; I found no evidence that v1.1 has been built. The [README](hsm-board-v3/README.md) lists every change and the pin map.

### Other designs I checked

| Design | Why not first |
| --- | --- |
| [iPico](https://github.com/MiniProjectDIY/iPico) | Good fallback: USB-A stick, 4 MB flash, printable case, CC0 licence. Uses the RP2350A with separate flash, and its parts list needs work: the named crystal doesn't match the footprint |
| [FramePico2](https://github.com/riscfruit/FramePico2-Expansion-Card) | RP2354A with factory files, but 4 layers and more parts than you need |
| [Utsuwa](https://github.com/GabiBrawl/Utsuwa) | RP2354A USB-A stick; EasyEDA project, no assembly position file |
| [Romu](https://github.com/bitmerse/romu/tree/main/hw) | Tiny RP2354A stick, but the design files aren't published yet |

## Cost

JLCPCB is still the best price I could verify. Its [published fees](https://jlcpcb.com/help/article/pcb-assembly-price) allow up to 50 boards in the cheaper Economic service.

| US$ | 5 | 20 | 50 |
| --- | --- | --- | --- |
| Boards with [gold finish](https://github.com/fabPlane/gb-devcart/blob/main/docs/jlcpcb-pricing.md) | 19 | 25 | 39 |
| Setup, stencil and placement check | 10 | 10 | 10 |
| Loading 11 non-standard parts | 34 | 34 | 34 |
| Soldering and X-ray | 10 | 23 | 57 |
| Security chips, with spares (6, 21, 53) | 48 | 167 | 422 |
| Other parts | 39 | 153 | 362 |
| **Total** | **159 (A$245)** | **412 (A$634)** | **924 (A$1,423)** |

- **Board prices** come from another project's quote for a larger board. I filled in the 20 and 50 prices between its figures.
- **Security chips** are at JLCPCB's estimated pre-order price of US$7.97, read on its page on 30 December 2026. Mouser showed US$4.64 at 25 and US$4.33 at 100, so a 50 run could drop to about A$1,150 if JLCPCB can source them near that price.
- **X-ray:** the table covers the main chip only. If JLCPCB also X-rays the security chip, add about US$8 for 5 boards, US$16 for 20 or US$8 for 50, from its [published rates](https://jlcpcb.com/help/article/pcb-assembly-price).
- **Other parts** are my estimate of about US$7 to US$8 a board. The 20 and 50 columns include 5% extra.
- **Shipping** is extra. One Australian buyer's [2024 figures](https://www.petertanner.dev/posts/JLCPCB-shipping-price-hack/) were A$14 to A$21 for parcels of 0.3 to 0.6 kg by the slow option, or about A$28 by DHL. A 50 run may weigh more.
- **GST** of 10% may be added. A 50 run is now over the A$1,000 import threshold, so allow for a customs declaration and its fees.
- **Spares:** expect to lose a few to faults or locking mistakes. For 20 good boards, order 23. Economic assembly stops at 50, so a 50 run gives you about 45 to hand out.

### PCBWay, for comparison

PCBWay costs more at every size, so it's the fallback. Board and assembly prices are from its public calculator on 30 December 2026. It doesn't price parts until you upload files, so I used the same parts figures as above.

| US$ | 5 | 20 | 50 |
| --- | --- | --- | --- |
| Boards, default finish | 5 | 28 | 38 |
| Assembly labour | 88 | 227 | 269 |
| Security chips, with spares (6, 21, 53) | 48 | 167 | 422 |
| Other parts | 39 | 153 | 362 |
| **Total** | **180 (A$277)** | **575 (A$885)** | **1,091 (A$1,681)** |
| More than JLCPCB | A$32 | A$251 | A$258 |

- **Not included:** gold finish, which JLCPCB's total has, and any X-ray charge.
- **Its advantage is sourcing.** PCBWay says it adds no markup to parts and accepts parts you supply. If it bought the security chips near Mouser's price, a 50 run would be about A$1,410.
- **Shipping** five assembled boards to Australia was quoted from US$8.56 (5 to 10 working days) to US$34.15 by DHL.

### Parts to check on the day

I read the live stock of every part on JLCPCB's public pages on 30 December 2026. **Only the security chip is missing.** Everything else is in stock for 5 or 20 boards. Stock changes daily, so check these again when you order:

| Part | JLCPCB number | In stock | What it means |
| --- | --- | --- | --- |
| **Security chip U6** | [C22461249](https://jlcpcb.com/partdetail/C22461249) | **None; pre-order offered** | See below |
| **Storage chips U3, U4** | [C22396240](https://jlcpcb.com/partdetail/C22396240) | **95, of which 82 can be ordered** | Enough for 5 or 20 boards. A 50 run needs 100 plus spares |
| Buttons | [C221682](https://jlcpcb.com/partdetail/C221682) | 1,833 | Enough. Three per board |
| Crystal Y1 | [C7294549](https://jlcpcb.com/partdetail/C7294549) | 1,914 | Replacement, see below |
| Inductor L1 | [C42411119](https://jlcpcb.com/partdetail/C42411119) | 4,862, of which 1,318 can be ordered | Enough, but it [ran out on 12 December](https://github.com/passcod/crustose/blob/HEAD/docs/parts.md). Don't swap it for a similar part |
| RP2354A | [C41378174](https://jlcpcb.com/partdetail/C41378174) | 10,991 | Enough |
| Green light D1 | [C12624](https://jlcpcb.com/partdetail/C12624) | 252,036 | Replacement, see below |

The other parts each had more than 20,000 in stock.

**Two parts were sold out, so I replaced them in the files:**

- **Crystal.** Raspberry Pi's approved crystal, Abracon ABM8-272-T3 (C20625731), had no stock. The replacement, CF4012M00010001, has the same frequency, load rating (10 pF), size and pin layout. Its listed resistance is 40 Ω, against the original's limit of 50 Ω. I took those figures from JLCPCB's and LCSC's listings, because I couldn't open its datasheet. **If C20625731 is back when you order, use it instead**: change that one number in `bom-jlcpcb.csv`.
- **Green light.** The original (C72043) had no stock. The replacement, KT-0603G, comes from the same maker as the red light and has the same size and polarity.

### Getting the security chip fitted

JLCPCB had no SE052F in stock on 30 December, but its page offers pre-order. In order of preference:

1. **Pre-order it from JLCPCB first.** Order `SE052F2HN2/Z019HJ`, part C22461249, at an estimated US$7.97 each (minimum 2). For 5 boards, order 6: about US$48. When the chips reach your JLCPCB parts library, place the board order. JLCPCB only fits pre-ordered parts to boards; it doesn't post them to you. The page lists the chip for Economic assembly. You'll only see the lead time after signing in. Check the full part number, because other SE05x chips aren't the certified one.
2. **Send your own.** JLCPCB [accepts parts you supply](https://jlcpcb.com/help/article/how-to-consign-parts-to-jlcpcb), with a handling fee of at least US$10 plus Chinese duty and 13% VAT. Ask first: its [terms](https://jlcpcb.com/help/article/consignment-part-terms-conditions) refuse some export-controlled parts, and a security chip might count.
3. **Fit it yourself.** Order the boards without U6 and buy the chips from Mouser or DigiKey. It's 4 mm square with 20 contacts 0.5 mm apart and a hidden centre pad, so use flux and hot air or a hot plate, not just an iron. Do this before the case and before locking.

The board is designed to start without the chip, so a missing one doesn't stop you testing everything else.

### Other stock

**If the inductor is out, wait for stock.** Its contacts are underneath, so fitting it by hand needs hot air or a hot plate.

If JLCPCB runs short of storage chips, order the boards without them and solder them yourself. [Mouser listed over 23,000](https://www.mouser.com/en/c/semiconductors/memory-ics/eeprom?pg=2&supply+voltage+-+max=3.6%20V), and their legs are widely spaced. The larger M95P16 and M95P32 come in the same package.

## What to do at home

You have soldering gear, a good multimeter and steady hands, so there's nothing essential to buy.

| Job | 5 boards | 20 or 50 boards |
| --- | --- | --- |
| Main chip and tiny parts | Factory | Factory |
| USB socket | Factory | Factory. By hand it saves only about US$3 an order plus the part |
| Security chip | Factory, or you if it can't be sourced | Factory |
| Storage chips | Factory | Factory, or you if stock is short |
| Pin headers | You: only the 3-pin debug header, on boards 1 and 2 | Leave off boards you give away |
| Testing, firmware and locking | You | You |
| Cases and seals | You: print one to check the fit | You |

Allow roughly 5 to 10 minutes a board for testing and loading: about 2 to 3 hours for 20, or 4 to 8 hours for 50. That's a guess until you've done the first five.

Useful extras: [flux gel](https://core-electronics.com.au/solder-flux-gel-paste-syringe-10cc.html) (A$17.65), solder braid, and a [Raspberry Pi Debug Probe](https://core-electronics.com.au/raspberry-pi-debug-probe.html) (A$17.30) for firmware work.

**Want to solder a whole board yourself?** Order a stencil and use the spare bare boards. The main chip has 60 contacts 0.4 mm apart and a hidden pad, so it needs [a hot plate](https://core-electronics.com.au/fnirsi-ht-p1a-150w-mini-hot-plate-reflow-station.html) (A$153.95) and [paste](https://core-electronics.com.au/sac305-lead-free-solder-paste-10g-syringe.html) (A$20.35).

## Step by step

### 1. Order

- [ ] The firmware has passed the [checks that need no hardware](product/product-spec.md#prove-first-without-hardware).
- [ ] The security chips are in your JLCPCB parts library, or you've decided to fit them yourself later.
- [ ] For a 20 or 50 run, 5 test boards have passed everything below.
- [ ] Upload `gerbers.zip`. Choose 2 layers, 1.6 mm, green, ENIG.
- [ ] Choose **Economic** assembly, top side. Upload `bom-jlcpcb.csv` and `cpl-jlcpcb.csv`.
- [ ] Check that every part is in stock, including the security chip.
- [ ] In the preview, check each chip, light and socket against `board-top.png`. U2 to U6 should sit with pin 1 at the printed triangle. **L1's dot goes to the end with the small printed circle: look at this one first.**
- [ ] Turn on "Confirm Parts Placement".
- [ ] Ask for the RP2354A in revision **A4**.
- [ ] Send no firmware or keys to the factory.

### 2. Test each board

The [board README](hsm-board-v3/README.md#first-power-up-what-to-measure) lists each reading to expect, and what to look at if it's wrong.

1. Before power, check for shorts between `VIN`, `3.3`, `1.1` and `GND`.
2. Plug into a USB hub or charger you don't mind losing, not your main PC.
3. Measure about 3.3 V on `3.3` and about 1.1 V on `1.1`. Unplug if anything gets hot.
4. Plug into the computer. A drive called `RP2350` should appear. If not, hold `USBDEV1` while plugging in.
5. Run `picotool info -a` and confirm the chip is revision A4. Use [picotool 2.2.0-a4](https://github.com/raspberrypi/picotool/releases) or later.
6. Load the HSM firmware with throwaway keys. Check both storage chips, both lights and all three buttons.
7. Check that the security chip answers. Change its default bus keys before trusting it, because [NXP publishes them](https://www.nxp.com/docs/en/application-note/AN14277.pdf).
8. On one test board, damage a storage copy on purpose and confirm the firmware repairs it.
9. Practise a backup and restore between two boards.

For a run, use one script for steps 5 and 6 and keep a record for each board.

### 3. Lock (permanent)

Locking burns fuses that can't be undone, and [the wrong key stops the board running any code](https://pip-assets.raspberrypi.com/categories/1260-security/documents/RP-009377-WP-1-Understanding%20RP2350_s%20security%20features.pdf). Burn board 3 first, one stage at a time. Boards 1, 2 and 5 stay unlocked.

1. Back up the firmware signing key in two places. Without it you can't update a locked board.
2. Confirm that signed firmware runs.
3. Burn the signing key's fingerprint and mark it valid.
4. Mark unused key slots invalid.
5. Turn off debugging and turn on the glitch detector.
6. Turn on secure boot last.
7. Check that signed firmware runs and unsigned firmware is refused.
8. Only now create real keys.

**Signing keys:** the test boards share one test key. Boards for friends each get their own key, handed to the owner, with your copy deleted. The [product specification](product/product-spec.md) covers this.

### 4. Case

Print the [tamper-evident case](hsm-case/README.md) and close it only after testing and locking. USB and APPROVE stay reachable, and both lights show through the lid. Seal labels go across the join on both sides. It shows opening but doesn't prevent it.

## What I checked, and what I couldn't

- **Checked:** KiCad's design-rule and electrical checks, with no errors, nothing unconnected and the schematic matching the board; the storage chips' ratings and the TPM pinouts in published documents; the security chip's and inductor's pads against their makers' drawings; every part's angle and position against JLCPCB's own part library; the factory files in a second program; live stock on 30 December 2026; the case against a simplified model of the board.
- **Reviewed separately:** another pass over version 1 found the LED fault and asked for the fuse, surge protection and approve button. Its [full review](review/hsm-design-review.md) also covers security.
- **Not checked:** a real board, JLCPCB's own file review, a signed-in price, the replacement crystal's datasheet, a printed case, or how the repair firmware behaves on real hardware.
