# Review: board version 5 on the STM32N6

30 December 2026. Ziggista chose ST's STM32N6 for board version 5 and asked whether that is the best way to solve the project's open issues, what else it would need, and whether another chip fits better. This is a desk review from ST's documents and distributor pages. Nothing here was run on a chip. I changed no design.

**Decision, 30 December 2026: Ziggista chose the STM32U5G7 for board version 5 in place of the STM32N6.** Its stock and price are still to be confirmed.

## Verdict

**The STM32N6 fixes the memory problem with room to spare, and it is the fastest option. It is not the best fit for this product.** It has no built-in storage of any kind, it only comes in ball-grid packages that can't be soldered at home, and it costs about twice as much. The chip that fits the project's goals better is ST's **STM32U5G7** (or its smaller sibling, the STM32U5A5): enough memory for threshold signing, keys kept inside the chip, a package with legs, and the same type of processor core the firmware already runs on.

The N6 is the right choice only if signing speed for 3-of-5 threshold signing matters more than the points above.

Whichever chip is chosen, a new main chip solves one of the five open issues outright and helps with one more. The other three are untouched (see the next table).

## Does it solve the open issues?

| Issue | STM32N6 | STM32U5G7 / U5A5 |
| --- | --- | --- |
| Threshold ML-DSA needs more memory than the RP2354A's 520 KB | **Solved.** 4.2 MB. Every size in the [prototype's table](../threshold-mldsa/README.md) fits, including 3 of 5 at 2,703 KiB | **Solved for 2 of 3.** 3 of 5 fits only in its smaller mode (1,244 KiB). U5G7 has 3.0 MB, U5A5 2.5 MB |
| Threshold signing is slow | **Much better.** 800 MHz. At best about 3 s for 2 of 3 and 14 s for 3 of 5 | **No better than today.** 160 MHz. About 13 s and 72 s (26 s in the smaller mode) |
| ML-DSA keys are exposed inside a general-purpose chip while signing | **Not solved.** ML-DSA still runs as ordinary software. No ST chip does ML-DSA in protected hardware; ST's library is "[software only](https://community.st.com/stm32-mcus-security-36/x-cube-pqc-is-software-only-today-any-plans-for-pqc-hardware-acceleration-in-stm32-168673)" | **Not solved,** same reason. Keys at rest are better protected than on the N6, because they stay inside the chip |
| Keys made in the W72 can't be backed up | Not affected. That is a property of the W72 | Not affected |
| Nothing has run on real hardware, and three board versions are in progress | **Made worse.** A fourth board, and the hardest one to build | Made worse, but less: a simpler board and a smaller firmware move |
| Paper assessment (FIPS 140-3 style) | **Helps a little.** The chip's built-in start-up check uses P-256, an approved curve (the RP2354A uses secp256k1, which isn't). The chip and its start-up code hold [PSA Certified Level 3](https://products.psacertified.org/products/stm32n65x-armbased-32-bit-mcu) (April 2025) | **Helps a little.** Same family of claims. The start-up check is our own code, so it can use any approved method |

The times are lower bounds, taken from the instruction counts measured on the emulator and one instruction per clock tick. Real chips are slower.

## What the N6 costs you

These are the findings that matter. Sources are linked.

1. **It has no storage inside it at all.** No program flash and no data flash, only 1.5 KB of fuses that can be written once ([datasheet](https://st.com/resource/en/datasheet/stm32n647x0.pdf)). Firmware and the key store both live on a separate memory chip that anyone holding the board can read, copy and write back.
   - Encryption covers secrecy: the chip has a hidden per-chip key that can wrap what is stored outside ([ST security page](https://wiki.st.com/stm32mcu/wiki/Security:Security_features_on_STM32N6_MCUs)).
   - **Nothing in the chip can stop an old copy being put back.** The earlier [design review](hsm-design-review.md) made the main chip's own flash the authority that the outside copies must match, and kept a PIN attempt counter there. On the N6 that has nowhere to live.
   - So the SE052F secure chip stops being optional. Its counters become the only defence against rolling storage back. The requirement "the board must work with neither secure chip fitted" can't carry over.
2. **Every package is a ball grid.** Six packages, 142 to 264 balls, pitch 0.4 to 0.8 mm ([datasheet](https://st.com/resource/en/datasheet/stm32n647x0.pdf)). The joints are under the chip.
   - No soldering iron can fit or repair it, and a multimeter can't check it. This conflicts with the goals of home assembly and repair.
   - The board needs at least four layers. Versions 3 and 4 are two.
   - Only the 0.8 mm packages are sensible for a cheap factory run: the 178-ball (12 × 12 mm) or 264-ball (14 × 14 mm).
3. **Price and stock.** [STM32N657I0H3Q](https://www.digikey.com/en/products/detail/stmicroelectronics/STM32N657I0H3Q/25935640) (178 balls): US$26.29 for one, US$18.86 at 50, 765 in stock at DigiKey today. The [264-ball part](https://www.digikey.com/en/products/detail/stmicroelectronics/STM32N657X0H3Q/25675974) has none until March 2027. Factory lead time is 30 weeks. The RP2354A is a few dollars. JLCPCB lists the 178-ball part as [C42463290](https://jlcpcb.com/partdetail/STMicroelectronics-STM32N657I0H3Q/C42463290) for Economic and Standard assembly; I couldn't read its stock or price.
4. **Power is harder.** Several supply pins at different voltages, and ST's own two guides disagree on some of them; ST staff point to guide AN5967 and the Nucleo board's drawing ([ST forum](https://community.st.com/t5/stm32-mcus-products/stm32n6-minimal-hardware-design/td-p/794094)).
5. **The firmware move is the largest of the options.** A different processor core (Cortex-M55), a two-stage start-up (the chip's built-in code loads at most [511 KB](https://community.st.com/t5/stm32-mcus/stm32n6-fsbl-explained/ta-p/764307), so a small loader has to fetch the rest), new USB, new storage, new secure boot and a new provisioning procedure with fuses. I confirmed a Rust register library for the chip ([stm32n6](https://docs.rs/crate/stm32n6/latest)). I did not confirm that the Rust USB and driver framework the firmware would want supports it.
6. **Only some N6 parts have the security blocks.** The N655 and N657 have them. The N645 and N647 don't.
7. **ST's storage encryption hides data but doesn't detect changes or old copies** ([ST note AN6088](https://st.com/resource/en/application_note/an6088-how-to-use-mce-for-encryptiondecryption-on-stm32-mcus-stmicroelectronics.pdf)), and ST's driver for it had a fault that used an all-zero key until late 2025 ([advisory SA0054](https://www.st.com.cn/resource/en/security_advisory/sa0054-stm32cube-software-mce-driver-encryption-with-zero-value-key-in-stm32n6-stmicroelectronics.pdf)). The key store must keep its own authenticated encryption.

## What the N6 gives you

- 4.2 MB of memory and about five times the clock speed.
- A start-up check built into the chip, using P-256, with room for eight signing keys, key cancelling and version rollback protection by fuses ([ST security page](https://wiki.st.com/stm32mcu/wiki/Security:Security_features_on_STM32N6_MCUs), [ST guide UM3451](https://www.st.com/resource/en/user_manual/um3451-stm32n6xx-security-guidance-for-sesip-level-3-certification-stmicroelectronics.pdf)). Eight keys suit the "working key plus spare per board" decision.
- A hidden per-chip key, protected AES and public-key hardware, and eight tamper pins that can wipe a battery-kept key when a case switch opens.
- PSA Certified Level 3 for the chip and its start-up code. This is not a FIPS certificate and it doesn't cover our firmware. ST's guide also expects the builder to add protections against glitching in software and to switch the tamper inputs on.
- High-speed USB built in.

## If you stay with the N6, version 5 also needs

| Need | Why |
| --- | --- |
| The SE052F fitted on every board, with its counters used for the key store's version as well as the PIN | The only rollback protection left |
| A boot memory chip, and a decision on whether the key store shares it or keeps the two M95P08 chips | The N6 can't start without one |
| A four-layer board and the 178-ball 0.8 mm package | Factory limits and cost |
| Factory assembly with X-ray inspection for every board | The joints can't be seen or measured |
| A redesigned storage scheme, reviewed before any code | "Internal flash is the authority" no longer exists |
| A new provisioning procedure and fuse map | Fuses, key table, lock states and the return-to-maker password are all different |
| A case switch wired to a tamper pin, and a coin cell if the tamper wipe is wanted | It is the main physical gain over the RP2354A |
| The firmware proven on ST's ready-made board (NUCLEO-N657X0-Q) before the board is drawn | A custom ball-grid board is a poor place to find firmware faults |
| Prices from both JLCPCB and PCBWay once there is a parts list | Not possible yet |

## The better fit: STM32U5G7 or STM32U5A5

| | RP2354A (today) | STM32N657 | STM32U5G7 | STM32U5A5 |
| --- | --- | --- | --- | --- |
| Memory | 520 KB | 4.2 MB | [3.0 MB](https://www.st.com/resource/en/datasheet/stm32u5g9nj.pdf) | [2.5 MB](https://www.st.com/resource/en/datasheet/stm32u5a5zj.pdf) |
| Storage inside the chip | 2 MB | **None** | 4 MB | 4 MB |
| Speed | 150 MHz | 800 MHz | 160 MHz | 160 MHz |
| Package | 60 pads, no balls | Ball grid only | 100 legs | [64 legs](https://www.st.com/en/microcontrollers-microprocessors/stm32u5a5rj.html) |
| Solder and repair at home | Hot air | No | Yes, with an iron | Yes, with an iron |
| Board layers | 2 | 4 or more | 2 to 4 | 2 to 4 |
| Processor core | Cortex-M33 | Cortex-M55 | Cortex-M33 | Cortex-M33 |
| Hidden per-chip key, protected AES | Fuses, read by laser in public work | Yes | Yes | Yes |
| Price, one / fifty | a few US$ | US$26.29 / 18.86 | not read | [US$19.13 / 13.55](https://www.digikey.com/en/products/detail/stmicroelectronics/STM32U5A5RJT6Q/21348913) |
| Stock | good | 765 at DigiKey | **not confirmed** | **none at DigiKey on a page copy from October** |

Why it fits better:

- **Keys and counters stay inside the chip,** so the existing storage design carries over and the secure chip stays a second layer, not the only one.
- **It has legs.** A 20 or 50 run can be inspected and repaired with the tools Ziggista has.
- **The firmware move is smaller.** Same core type as today, so the emulator tests and memory measurements still apply.
- **It solves the stated problem.** 2 of 3 fits comfortably. 3 of 5 fits in its smaller mode on either part.

Where it is weaker: no faster than today, 3 of 5 in full mode doesn't fit, and **I could not confirm stock.** DigiKey shows a 52-week factory lead time for both, and the one stock figure I could read was zero. Stock has to be checked on live pages, at DigiKey, Mouser and JLCPCB, before this recommendation is acted on.

## Things neither chip fixes

- **Threshold ML-DSA itself isn't ready to trust.** The method isn't peer reviewed, no standard exists, and pending patents may cover it. NIST's full proposals are due in March 2027. A board built for it now may be built for a method that changes.
- **Nothing has run on hardware.** Version 3 is ready to order and is still the fastest route to finding out whether the firmware works. I'd order it before drawing version 5 on any chip.
- **A protected chip that signs ML-DSA and can be backed up doesn't exist to buy yet.** The SEALSQ TPM position on version 3 is still the route to that.

## Recommendation

1. Order the five version 3 boards as already planned.
2. Buy one ready-made ST board for the chip chosen and move the firmware onto it first. Draw version 5 only after it signs there.
3. For version 5, use the STM32U5G7 (or U5A5) if stock allows. Keep the N6 only if 3-of-5 signing time matters enough to accept the costs above.

## What I checked and what I didn't

- **Read today:** ST's N6 and U5 datasheets, ST's N6 security page, guides UM3451 and AN6088, advisory SA0054, the PSA certificate page, DigiKey pages for four parts, JLCPCB's part page, ST forum threads.
- **Not confirmed:** JLCPCB's stock and price for the N6, live stock for the U5 parts, the U5G7's price, Rust driver support for the N6, a SESIP certificate for the N6 (ST's datasheet claims it; I found only the PSA certificate), JLCPCB's limits for ball-grid parts in Economic assembly, and published attacks on either ST chip.
- **Some pages were stored copies** from October to December 2026, including the DigiKey pages for the 264-ball N6 and the U5A5.
