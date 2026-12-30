# Building your own post-quantum HSM

As of 30 December 2026 (evening). This is desk research and emulation: nothing here has been tested on a real board. US dollars are converted at about [A$1.54](https://www.rba.gov.au/rss/rss-cb-exchange-rates.xml) and euros at A$1.64. It goes with the [YubiKey and HSM guide](yubikeys-and-lab-hsm.md) and the [board build plan](hsm-board-build-plan.md).

## Short answer

**Yes, you can build one, but don't order custom boards yet.** The target is in the [product specification](product/product-spec.md): a USB-C key that signs with ML-DSA after a PIN and a button press, keeps three copies of its keys, and backs up to a 2-of-3 split.

Version 3 of the board adds a certified security chip. Its [factory files](hsm-board-v3/README.md) are finished: the security chip's and inductor's pads match their makers' drawings, and the inductor's direction is confirmed against Raspberry Pi's own drawing. Nobody has built it. The estimates at JLCPCB's prices, before shipping, any GST and cases, are A$245 for 5, A$634 for 20 and A$1,423 for 50.

A [version 4](hsm-board-v4/README.md) is also drawn. It swaps the empty TPM position for an NXP chip that can make and use ML-DSA keys inside itself, and an optional screen and second button are being added. It isn't ready to order, nobody has run that chip, and which version to build first is undecided.

The hard part is firmware. I found no open project that combined ML-DSA certificate keys with encrypted backup, so this project has [its own version of pico2hsm](mldsa-firmware/README.md). **The release passes its tests on a PC and in an emulator, but has never run on a real board.** An [independent review](review/change-review-2026-12-30.md) accepted it for the first five custom boards, which will be its first hardware test. It now includes support for the security chip and encrypted backup shares, tested only against a software model of that chip. It needs its own certificate tool, because OpenSC can't use the ML-DSA keys.

Treat the result as a lab device. No option here protects keys as well as a certified HSM.

## What I'd do

| Step | What | Cost | Status |
| --- | --- | --- | --- |
| 1 | Firmware: ML-DSA-65, 2-of-3 backup, three-copy storage with repair, a button press for each signature, and start-up self-tests | Free | **Done**, tested on a PC and in an emulator |
| 2 | Match the security chip's and inductor's pads to their makers' drawings | Free | **Done** |
| 3 | Confirm which way round the inductor goes | Free | **Done** |
| 4 | Get prices from both JLCPCB and PCBWay, choose board version 3 or 4, pre-order or source the security chips, then order 5 boards | about A$245 plus shipping for version 3, at JLCPCB's prices | When you approve it |
| 5 | Test all 5 with the [bench firmware](mldsa-firmware/README.md) and throwaway keys, in the [bring-up order](product/product-spec.md#bring-up-order-for-the-five-boards) | Your time | Nothing permanent happens in this step |
| 6 | Lock two boards with the shared test key, one at a time. Update them and restore a backup onto them | Your time | **Can't be undone**, and could cost you a board |
| 7 | Build the process that gives each board its own signing keys | Free | Planned |
| 8 | Fix what the tests show, then order 20 or 50 | about A$634 or A$1,423 plus shipping | Only after steps 5 to 7 work |
| 9 | Turn on the security chip in firmware: PIN checks and limit, a storage secret behind the PIN, extra random bytes. Encrypt each backup share for its holder | Free | **Done**, tested only against a software model of the chip. See `docs/SECURE_CHIP.md` on the `firmware` branch |
| 10 | ML-DSA keys that stay inside a chip, on board version 4 | Free | [Written](w72-firmware/README.md), never run on the chip. Such keys can't be backed up |
| Optional | Buy a [Dabao board](https://www.crowdsupply.com/baochip/dabao) to try a more security-focused chip | US$12 plus US$18 shipping, about A$46 | |

**Skipping ready-made test boards adds some risk.** If something fails, the fault could be in the board or the firmware. The board plan puts the odds that the first five need no board changes at about 50%. So the plan starts with simple power and USB tests, and one board is never locked.

## Shopping list

Nothing has been ordered or quoted. Shipping is extra unless stated.

| When | Item | Estimate |
| --- | --- | --- |
| At step 4 | 5 version 3 boards, including the security chip | A$245 at JLCPCB's prices. Version 4 costs more: see its [README](hsm-board-v4/README.md#buying-the-w72) |
| After steps 5 to 7 | The run: 20 boards, or 50 | A$634, or A$1,423 |
| With each board order | Shipping from China | about A$14 to A$28, from one buyer's 2024 figures; 50 may cost more |
| At checkout | GST, if charged | 10%. A run of 50 is over A$1,000, so also allow for customs fees |
| After locking | Printed [tamper-evident case](hsm-case/README.md) and seal labels | Not priced |

You already have soldering equipment and a multimeter, so there are no essential tools to buy.

The [build plan](hsm-board-build-plan.md) has the full parts list, stock warnings, and testing and locking steps.

**The maker is still open, and prices will be taken from both.** On the same parts prices, the [build plan](hsm-board-build-plan.md#pcbway-for-comparison) puts JLCPCB ahead at every size: A$245, A$634 and A$1,423 against PCBWay's A$277, A$885 and A$1,681 for 5, 20 and 50. These are estimates from public calculators. A real PCBWay price needs an account and the board files uploaded.

## Which chip to build around

| Chip | ML-DSA | Protection for keys | Getting a board made | Verdict |
| --- | --- | --- | --- | --- |
| **RP2354A** (Raspberry Pi) | In software; [RS-Key](https://github.com/TheMaxMur/RS-Key) runs all three sizes on this chip family | Secure boot and one-time fuses; not a secure element | Easy: [US$1.24, stocked by JLCPCB](https://jlcpcb.com/partdetail/C41378174) | **Best for your own board** |
| **Baochip-1x** (on the Dabao) | In software; [ML-DSA-65 signs in about 25 ms](https://github.com/ArmstrongSubero/rovari-pq) | Tamper mesh, glitch sensors, mostly open chip design; has known flaws (below) | Harder: tiny chip-scale package, US$13.37 for an early version | **Best to experiment with, as a ready-made board** |
| **STM32U5 + TROPIC01** | In software on the STM32; the TROPIC01 does [P-256 and Ed25519 only](https://www.tropicsquare.com/tropic01) | A real secure element, but the ML-DSA key must leave it to be used | [Open board files](https://github.com/tropicsquare/devboards/tree/main/TROPIC01_USB_Devkit), or [€50 ready-made](https://www.tropicsquare.com/documentation) | Good second design |
| **Tillitis TKey** (FPGA) | [ML-DSA-44 only](https://github.com/tillitis/tkey-pq-device-signer) | Locked FPGA memory | [Open board files](https://github.com/tillitis/tk1-pcba) | Interesting, but no PKCS#11 or X.509 support found |

One chip with ML-DSA inside can be bought now: NXP's **MCX W72**, from about US$7. Its enclave makes and uses ML-DSA-65 and ML-DSA-87 keys, by NXP's documents. Board version 4 adds it beside the RP2354A. No certificate covers those functions, we haven't run it, and its keys can't be backed up, so it suits an issuing CA and not a root. The [chip survey](pqc-chips-at-distributors.md) has the details and the other candidates.

Others exist, but aren't practical for a hobby build yet:

- **SEALSQ QS7001:** [development kits can be ordered](https://www.sealsq.com/investors/news-releases/sealsq-to-provide-qs7001-post-quantum-evaluation-kits-to-partners-as-u.s.-industry-urges-faster-migration), but you must contact sales for the software kit.
- **Microchip TS1800:** [early adopter program only](https://www.microchip.com/en-us/about/news-releases/products/microchip-expands-its-family-of-post-quantum-ready-root-of-trust-controllers).
- **OpenTitan:** ships in Chromebooks. [ML-DSA for secure boot and attestation comes with the second generation](https://opensource.googleblog.com/2026/03/opentitan-shipping-in-production.html).
- **STM32G5:** the [dual-core version](https://blog.st.com/stm32g5-security) will accelerate ML-DSA. I didn't find a price or stock.

## Firmware: what existed before this project

| Project | Runs on | Certificate keys (PIV or PKCS#11) | ML-DSA | Encrypted key backup |
| --- | --- | --- | --- | --- |
| [pico2hsm](https://github.com/mcarey42/pico2hsm) (MIT) | Pico 2 and similar | Yes, works with OpenSC | None listed | Yes, DKEK |
| [RS-Key](https://github.com/TheMaxMur/RS-Key) (AGPL) | RP2350 boards | Yes, but [RSA and elliptic curve only](https://github.com/TheMaxMur/RS-Key/blob/main/docs/guides/piv.md) | For passkeys only | Passkey seed only, not PIV keys |
| [pqready](https://github.com/daiwikmh/pqready) (Apache) | Dabao | No, a USB serial console | Yes, ML-DSA-65; checked on one board | None described |
| [Pico HSM](https://github.com/polhenarejos/pico-hsm) (AGPL) | Pico, ESP32-S3 | Yes | Paid edition only | Yes, DKEK |

None of these is independently audited, as far as I found. RS-Key and pqready say so themselves.

### How the gap was to be filled

This was the plan. The [firmware notes](mldsa-firmware/README.md) say what was built, which differs in one way: it uses its own signing commands, not the PIV interface in point 3.

1. **Start from pico2hsm.** It already has PINs, key storage and DKEK backup, and its MIT licence is easy to work with.
2. **Store only the 32-byte ML-DSA seed.** The full key can be rebuilt from it whenever it's needed. The seed is small enough to wrap or split 2-of-3, as in exercise 4 of the guide.
3. **Use the PIV card interface for signing.** NIST's [working draft](https://pages.nist.gov/piv-standards/sp800-78) lists numbers for ML-DSA-44, 65 and 87, and OpenSC has [post-quantum work in progress](https://github.com/OpenSC/OpenSC/pull/3986). Both could still change.
4. **Use a proven ML-DSA library**, such as [mldsa-native](https://github.com/pq-code-package/mldsa-native). On a similar processor, its low-memory mode signs ML-DSA-65 in [about 13 KB of stack](https://volt-software.nl/posts/mldsa-adventures-m33). The RP2354A has 520 KB of memory.

Until host software catches up, a small command-line tool that asks the board to sign would be enough to run a root CA.

## Getting a board made

You send three things to an assembler such as JLCPCB or PCBWay: board files (Gerbers), a parts list and a placement file. Assembled boards come back.

### The chosen design

It's version 3 of an adapted [jenschr/RP2354A](https://github.com/jenschr/RP2354A), under the MIT licence. It measures 63.8 × 34 mm and passes KiCad's automatic checks. The factory can fit every part, once the security chip is sourced. [Version 4](hsm-board-v4/README.md) is the same board with the changes described under the table.

| Part | What it's for |
| --- | --- |
| RP2354A | Runs the firmware, holds the keys and does the ML-DSA signing. Not certified |
| NXP SE052F security chip | [FIPS 140-3 Level 3](https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5139). Will limit PIN attempts, supply random numbers and hold half the storage key. **It can't do ML-DSA** |
| Empty TPM position | Takes ST's TPM now, or SEALSQ's post-quantum QVault TPM 185 when it goes on sale. That one could keep ML-DSA keys inside a tamper-resistant chip |
| Two ST M95P08 chips | Extra copies of the keys |
| APPROVE button, two lights | Confirm a signature and show status |

A certified chip inside doesn't make the whole device certified. The firmware asks for a button press before each signature and uses the security chip for PINs and a storage secret. That part has only been tested against a software model of the chip.

**Version 4** replaces the empty TPM position with an NXP MCX W72, which keeps ML-DSA keys inside its enclave, and is 4 mm deeper. An optional small screen and a second button are being added to it, mainly so the board can show a [Bitcoin transaction](bitcoin-multisig/README.md) before signing it. Everything version 3 does works without those parts.

### Three copies of the keys

| Copy | Where | Rated to hold data for |
| --- | --- | --- |
| Working copy | Inside the RP2354A | More than 20 years |
| Copies A and B | Two ST M95P08 chips on separate wiring | 100 years at 40 °C |

This works like RAID 1. The storage chips also correct small errors themselves. The firmware compares the copies and repairs damaged ones. This works in the emulator, but hasn't been tried on the real chips.

**These copies are not a backup.** All three are locked to the main chip, so if it dies, they are useless. Keep the encrypted key file and the 2-of-3 shares away from the board, each on at least two kinds of media.

The storage chips can be read and rewritten by someone holding the board. The [design review](review/hsm-design-review.md) therefore says the internal copy must stay in charge, or an attacker could bring back old PIN attempts or deleted keys.

### Estimated cost

| Run | Total | Each |
| --- | --- | --- |
| 5 | US$159 (A$245) | A$49 |
| 20 | US$412 (A$634) | A$32 |
| 50 | US$924 (A$1,423) | A$28 |

These use JLCPCB's [published fees](https://jlcpcb.com/help/article/pcb-assembly-price) and estimated part prices, not a quote. Expect to lose a few boards, so order 23 to get 20 good ones. The security chip is most of the increase from version 2.

### Before you order

- [x] The firmware fits in 2 MB, with room for 24 keys and their certificates.
- [x] The release passes its tests in the emulator, including storage repair, the button and backup.
- [x] The pads for the security chip (U6) and inductor (L1) match their makers' drawings.
- [x] The inductor's direction is confirmed: its dot goes on the 1.1 V side, as the [board files](hsm-board-v3/README.md) have it.
- [ ] You've chosen version 3 or version 4. Version 4 has its own [list of checks](hsm-board-v4/README.md#before-ordering).
- [ ] You've seen prices from both makers, chosen one and approved the order.
- [ ] For a 20 or 50 run, 5 boards have passed every test, including locking and restoring.
- [x] Who holds the firmware signing keys is decided: one shared test key for now, then separate keys for each board, handed to its owner. **Boards locked with the test key can't be given away.**
- [ ] The storage chips (U3, U4) are in stock. A run of 50 needs 100 plus spares.
- [ ] The security chip is sourced. JLCPCB has none in stock but offers pre-order, at about US$48 for 6. The [build plan](hsm-board-build-plan.md) has three ways to get it fitted.
- [ ] The inductor (L1) is in stock. It's the part most likely to run out.
- [ ] The chip is revision **A4**. Earlier ones have [known secure boot flaws](https://www.raspberrypi.com/news/rp2350-a4-rp2354-and-a-new-hacking-challenge).
- [ ] The design uses parts the assembler stocks, on one side of the board.
- [ ] You've ordered at least two assembled boards, so you can practise restoring a backup.
- [ ] **The factory gets no firmware secrets or keys.** Have blank boards delivered, then load firmware and create keys yourself.

### Rules and fees

- **USB ID:** an open-source project can apply for a free one through [pid.codes](https://www.cloudspress.com/usb-pids-for-all-how-pid-codes-gives-open-source-hardware-a-usb-identity). A commercial vendor ID costs US$6,000, and you don't need it for a lab.
- **Selling them:** ACMA's compliance and labelling rules apply to anyone who [supplies products to the Australian market](https://www.acma.gov.au/know-what-you-must-do). Check these if you ever plan to sell or import them for sale.
- **Tax:** orders of A$1,000 or less attract [no duty or GST at the border](https://www.ato.gov.au/businesses-and-organisations/gst-excise-and-indirect-taxes/gst/in-detail/rules-for-specific-transactions/international-transactions/australian-business-importing-goods-and-services), but the seller may add GST at checkout.

## What about a custom chip?

It's possible, but I'd skip it. A custom chip adds cost and risk without making the keys safer.

| Route | Price | What you get |
| --- | --- | --- |
| [Tiny Tapeout](https://www.itechguides.com/design-your-own-chip-with-tiny-tapeout-a-practical-guide-to-real-silicon) | €385 with a dev kit | One small tile on a shared chip; good for learning, but I'd expect it to be far too small for ML-DSA |
| [wafer.space](https://wafer.space/price) | from US$3,000 | 1,000 bare chips |
| [ChipFoundry](https://chipfoundry.io/faqs) | US$14,950 | 100 packaged chips and an evaluation board |

To try post-quantum hardware design cheaply, run the open [ML-DSA core from KU Leuven](https://github.com/KULeuven-COSIC/ML-DSA-OSH) in simulation or on an FPGA board.

## How safe would it be?

| Threat | RP2354A board, locked down | Dabao |
| --- | --- | --- |
| Malware on your PC copying the key | Protected, if the firmware is sound | Protected, if the firmware is sound |
| Malware using the key while it's plugged in | Each signature needs a button press, but version 3 has no screen to show what you're signing. Version 4's optional screen is planned for Bitcoin signing only | Only a touch button helps |
| Someone steals it and reads the memory | Mostly protected once fuses are set | Weak in developer mode |
| A well-equipped lab | Not protected | Not proven |

**RP2350 family**

- A laser attack [read the fuses of an A4 chip](https://www.waystek.com.tw/en/articles/fault-injection-attacks.html). Raspberry Pi put the equipment at about US$250,000.
- A November 2026 paper reports [extracting a key](https://arxiv.org/html/2611.25479v1) from Raspberry Pi's hardened AES code by side-channel analysis.
- Locking the chip burns fuses permanently, and a mistake can [brick the board](https://github.com/TheMaxMur/RS-Key). The plan names one board to risk first.

**Baochip-1x**

- Its hardware key slots are marked ["Do not use"](https://baochip.github.io/baochip-1x/rram.html) because of a hardware bug. Firmware has to use the ordinary data slots.
- Its maker said the first boards would mostly carry the [older A0 chip](https://www.crowdsupply.com/baochip/dabao), which has weaker protection for memory settings than A1.
- An [AI-generated review](https://github.com/szatmary/baochip-1x-security-review) lists 117 possible flaws. Its author says no human has checked any of them.
- pqready's author found that the board's random number setup gave [at most 64 bits of randomness](https://github.com/daiwikmh/pqready/blob/HEAD/firmware/README.md), and patched it in their copy. Check that the fix is in any firmware you use before making keys.
- Running your own firmware normally puts the chip in [developer mode](https://github.com/betrusted-io/xous-core/blob/dev/README-baochip.md), which permanently erases its built-in secrets.

**TROPIC01**

- It has [two published advisories](https://github.com/tropicsquare/tropic01/blob/main/doc/pages/security-advisories.md) from 2026: a laser attack on its firmware check, and a possible electromagnetic attack on elliptic curve keys.

I found no side-channel testing of ML-DSA on the RP2350 or Baochip-1x.

## DIY or buy?

| Your goal | Best choice |
| --- | --- |
| Learn how an HSM works inside | DIY |
| Practise backup and split keys soon | SmartCard-HSM pair, or pico2hsm |
| Post-quantum CA today | SoftHSM |
| Post-quantum keys in hardware with least effort | Feitian token, once its drivers are confirmed, or the YubiKey beta |
| Post-quantum keys in hardware **with** split backup | DIY, once the firmware works on real boards |

The last row is the real argument for building one. I found nothing low-cost on sale that does it.

## Related work in this project

| Work | Status |
| --- | --- |
| [Bitcoin multisig signing with PSBT](bitcoin-multisig/README.md) | Step 1 of 5 done, on a PC only. A separate firmware build, for separate boards. No real coins |
| [Threshold ML-DSA](threshold-mldsa/README.md) | Experimental PC prototype for throwaway keys. It needs more memory than the board's chip has, so it is not a feature of the board |
| [Product documents](product/product-spec.md) | Specification, security policy, provisioning, recovery and a note for recipients |
