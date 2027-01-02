# HSM board family 6: architecture

Version 0.1, 31 December 2026. **A design on paper, for review. Nothing is ported, ordered or tested on this chip.** The board has since been [drawn](README.md), which corrected a few figures here.

Family 6 is ["Large" rev C](../hsm-board-v5c/README.md) with a new main chip, ST's STM32H7S3V8T6, and 8 MB of outside working memory. It keeps every feature in the ["Large" specification](../product/large-spec.md). Family 5a carries on unchanged beside it.

## Summary

**The board can be built, and Ziggista chose on 31 December 2026 to draw it now,** without testing on ST's board first. My advice was to test first, because one planned part of the design doesn't work today: the chip's own encryption of outside memory freezes the chip in the mode we need.

| Question | Answer |
| --- | --- |
| Does it have enough pins? | **Yes.** 67 usable, 13 of them only for the outside memory. The board uses 49 of the other 54, so 5 stay free |
| Does the loader fit? | **Yes, tightly.** Today's is 38,374 bytes, not the 60 KB in the older notes. It gets 48 KB, so about 10 KB is left for the new steps |
| Does the signing code fit in the fast memory? | **Yes, at today's size settings.** All cryptography together is about 160 KB, and the fast code memory holds 192 KB |
| Can the outside memory be encrypted? | **Program code: yes. Threshold-signing data: not by the chip, today.** See [the freeze](#the-freeze) |
| Does ST's start-up check in ROM help us? | **Not on this board.** It only knows ECDSA P-256, and expects the flash on the port that the memory chip uses. Our own ML-DSA-87 loader stays |
| Price for 5 boxes, with GST | **About A$161 a box at JLCPCB, A$195 at PCBWay.** That is slightly more than family 5a |

**What family 6 gains:** a faster chip (600 MHz against 160) and room for full 3-of-5 threshold signing.

**What it loses:** the program no longer fits inside the chip, so someone with probes on a running board gets a way in that family 5a doesn't have.

### Changes from the brief

| Brief | This design | Why |
| --- | --- | --- |
| APS6404L memory, 8 legs, 4 data lines | **S27KL0642DPBHI023**, 24 balls, 8 data lines and a strobe | About 5 times faster for program code by my sum, at about the same price. The strobe also avoids two faults in ST's errata |
| The chip encrypts all of the outside memory | It encrypts the program only. Our software seals the threshold data | The freeze |
| ST's ROM check replaces trust in our loader | Our loader stays the first check | See [start-up](#start-up) |
| The chip can only check ECC signatures | Probably the full public-key unit. The features table and section 3.34 say so, but the front page says checking only. Test it early on a real chip | [Data sheet][ds] |
| Linear 3.3 V regulator | Switching 3.3 V regulator | Heat. See [power](#power) |
| 16 MHz crystal | 24 MHz crystal, low-capacitance type (9 pF) | The chip can't be sure to start a common 20 pF one. ST's own USB code assumed 24 MHz, and [other values failed for one user][usbclk] until it was patched |

## Block plan

```mermaid
flowchart LR
  PC[USB-C, PC] -->|480 Mbit/s| MCU
  SER[USB-C, serial] --> CH[CH340C] -->|USART1| MCU
  MCU["STM32H7S3V8T6<br/>600 MHz, 620 KB memory<br/>64 KB flash"]
  MCU <-->|"only fast port, 8 lines"| RAM["S27KL0642, 8 MB<br/>program and threshold data"]
  MCU <-->|SPI1| FL["W25Q512JV, 64 MB<br/>firmware, keys, encrypted"]
  MCU <-->|SPI2| BA[Backup A, M95P32, 4 MB]
  MCU <-->|SPI3| BB[Backup B, M95P32, 4 MB]
  MCU <-->|SPI5| W72["MCXW727A<br/>signing chip"]
  MCU <-->|I2C2| SE["SE052F<br/>PINs, counters, secrets"]
  MCU <-->|I2C1| SCR[SH1106 screen]
  SCR --- EXP["TCA9555<br/>8 debug lights"]
  KEYS[Key board, 20 keys and OK] --> DIP[8-way DIP switch] --> MCU
  APP[APPROVE button and lights] <--> MCU
  BAT[CR2032] --> MCU
```

| Carried over unchanged | Changed |
| --- | --- |
| W72, SE052F, 64 MB flash chip, CH340C, both USB-C ports, screen, key board, DIP switch jobs, wipe switch with 10 second hold, APPROVE lights, debug lights, clock and coin cell | Main chip, memory chip, 3.3 V supply, main crystal, backup chips (4 MB in place of 1 MB, same pads) |
| PKCS#11, PIV, OpenPGP, ML-DSA-87 and ML-KEM-1024 as defaults, old curves off, PIN typed on the box, two-letter serial commands (still to be written, as on family 5a) | Loader, storage layout, start-up, chip drivers |

## The freeze

**The outside memory has to be encrypted, and the chip's mode for that hangs.** The chip has two ways to encrypt what it writes there, and neither covers everything:

| Mode | Works? | Safe for |
| --- | --- | --- |
| Block | **No.** Two independent teams report the chip locking up until reset. One can repeat it 12 times out of 12, on the first access, with both ciphers including AES | Hiding any data, if ST fixes it. It can't notice an old copy put back |
| Stream | Yes, in the same tests | **Only data written once.** Writing twice to one place leaks both versions. ST says to lock the area against writing after filling it |

- The [forum thread][freeze] started in March 2026. ST staff replied and asked for a sample project. A sample was described on 5 October. When read on 31 December, the last post was a user asking for news on 3 December.
- **There is no fix, but the design avoids it.** What was checked, and rules for the firmware: [the freeze](memory-encryption-freeze.md), tracked in [issue 34](https://github.com/ziggista/hsm-lol/issues/34).
- It isn't in ST's [errata][errata] that I could read (revision 10).
- The earlier chip comparison said this affected only the second cipher and that AES would avoid it. **That was wrong.**

**So the design splits the memory by use:**

| What | How it is protected |
| --- | --- |
| Program code | Stream mode. The loader writes it once at each start with a new random key, then locks the area against writing |
| Threshold-signing data | **Sealed by our software** in small pages, with AES-256-GCM and a new number each time. A page is opened only inside the chip |
| Keys and everyday signing data | Never leave the chip |

The [software seal](sealed-pages.md) has been tried on a PC, and works there. I estimate it adds about 0.6 seconds to a 3-of-5 signature. **Keep it even if ST fixes block mode,** because that mode can't tell an old copy of a page from the current one, and for a signer's one-time values that could expose the key share.

**Threshold signing stays off until three more things are solved:** the signer's code has to ask for each page itself, loading and making keys need far more [stack](sealed-pages.md#stack) than the chip has, and the [memory map](#memory-map) is about 20 KB short. The rest of the board doesn't need any of it.

**Remaining weakness:** stream mode hides the program but doesn't stop someone changing it. ST says so itself. Our firmware is public, so an attacker with probes on the memory wires of a running board could put in [code of their choosing](memory-encryption-freeze.md#what-stream-mode-is-worth) after the check. Family 5a has no such wires. For this reason, code that decides about PINs, approvals and keys goes inside the chip, as far as it fits. A sealed case helps, but doesn't remove the risk. Hiding the wires in inner layers would help too, but [the drawn board](README.md) has them on the outer layers.

## Memory map

The chip has 620 KB in several blocks, and an option setting decides how much is tied directly to the core.

| Block | Size | Holds |
| --- | --- | --- |
| ITCM, fast code | 192 KB | All cryptography: about 160 KB |
| DTCM, fast data | 128 KB | Stack and keys in use |
| Main memory (SRAM 2, 3 and 4) | 264 KB | Firmware's fixed data 147 KB, window for sealed pages 64 KB, code for PINs, approvals and keys 53 KB |
| Small blocks (AHB) | 32 KB | USB and SPI buffers |
| Battery-backed | 4 KB | Nothing secret. Wipe and clock state |
| **Outside memory** | 8 MB | Rest of the program, about 330 KB, or 510 KB with threshold signing. Sealed threshold pages, up to 4 MB |

**Rules**

1. No key, PIN or everyday signing value is ever placed in outside memory. The link step must fail if one is.
2. The program area is read-only. The sealed area can never run code. Both are set by the memory protection unit.
3. The sealed area is closed except while a threshold signature is running, and is erased afterwards.

**Measured for this document,** on the family 5a firmware (`firmware` branch, `67eb249`, `large` build, every module):

| Part | Bytes |
| --- | --- |
| Whole program | 550,188 |
| Fixed data | 150,768 |
| RSA and big numbers, with RSA key making | 66,364 |
| Elliptic curves | 30,054 |
| ML-DSA and ML-KEM | 26,758 |
| AES, CMAC, HMAC | 15,912 |
| SHA-2 | 11,306 |
| SHA-3 core | 9,936 |
| **All cryptography** | **160,330** |
| Threshold signer, from an [earlier measurement](../product/large-spec.md#program-space) | about 182,000 |

- These were built for family 5a's processor and sorted by function name, so expect a few KB either way.
- The Rust parts were built for smallest size. **A build tuned for speed will be larger and hasn't been measured.** If it is too big, RSA key making moves out first.
- The ML-DSA and ML-KEM code, built for the new processor type, came to 38,692 bytes with everything in, including parts the firmware drops.
- **The stack isn't proven for everyday work.** The older RP2350 firmware's notes give 60 to 89 KB at worst, so 128 KB should do.
- **128 KB of stack is too small for threshold keys.** On an emulated chip, loading a key share took 810 KB and making a key up to 548 KB. The signing steps took 48 KB or less, with a small change to the signer.
- **Main memory is about 20 KB short for threshold signing.** It is planned full, without the sealed pages' write numbers (4 KB) and the signer's small blocks (up to 15 KB). The fast data memory could hold them once the stack problem is solved.

**How slow is the outside memory?** My sums for fetching one 32-byte block, not measurements:

| Memory | Time | Processor steps lost at 600 MHz |
| --- | --- | --- |
| APS6404L, 4 lines, 84 MHz | about 0.93 µs | about 560 |
| **APS6408L, 8 lines, 133 MHz.** The S27KL0642 should be close | about 0.2 µs | about 120 |

The chip keeps recently used code in a 32 KB cache, so this cost comes only when code isn't there. Signing itself runs from ITCM and shouldn't notice. Threshold signing will.

### The memory chip

Changed on 2 January 2027 from the APS6408L to the **S27KL0642DPBHI023**, so that JLCPCB can supply it from stock. From the data sheets, not tested:

| | What it means |
| --- | --- |
| Size, supply, balls | 8 MB, 2.7 to 3.6 V, and all 18 balls we wire have the same job. `B1` is a second clock that stays unused, and may be left open in the chip's default mode |
| Speed | The chip allows 166 MHz and the main chip 185 to 190 MHz. The plan stays at 133 MHz |
| Firmware | Set the main chip's memory port (XSPI) to HyperBus. The APS6408L's commands don't work |
| Limit on long transfers | The memory must be released at least every 4 µs to refresh itself, so set the port's refresh limit |

**If JLCPCB runs out:** S27KL0642DPBHI020 is the same chip in a tray, and S27KL0642GABHI020 and GABHI023 are the 200 MHz version. The APS6408L-3OBM-BA and -3OBMX-BA also fit the board, but need their own firmware settings.

## Start-up

### Why our own loader stays

| | ST's check in ROM (STiRoT) | **Our loader (chosen)** |
| --- | --- | --- |
| Signature | ECDSA P-256 and SHA-256 only | ML-DSA-87 and SHA-384, as today |
| Fits our algorithm rules | No. P-256 is one of the curves you turned off, and it isn't post-quantum | Yes |
| Where the firmware must be | ST's flow reads it from flash on the fast port, which here belongs to the memory chip | Any flash |
| What it checks | An image that fits inside the chip. Ours doesn't, so a second loader would be needed anyway | The whole firmware |
| Can't be replaced | Always, it is in ROM | Once the chip is closed: every start goes through ST's ROM to our loader, whose flash is write-protected |

[ST's guide][an6045] gives the first four facts. **So family 6 is as strong as family 5a here, not stronger.** Using ST's check as well would need a second flash or a chip with two fast ports, as on the [ball version](ball/README.md).

### Order of events

1. ST's ROM starts our loader at `0x08000000`. On a closed chip there is no other way in.
2. The loader checks the chip's settings, tests its own ML-DSA-87 and SHA-384 code, and starts the random number source.
3. It starts the 64 MB flash and both backup chips. If a signed update is waiting, it checks and installs it on all three. If the flash or its firmware is bad, it uses a [backup chip's copy](storage.md#at-start-the-firmware).
4. It starts the outside memory, tests it, then turns on stream encryption with a new random key and copies the firmware in: fast code to ITCM, protected code to main memory, the rest outside.
5. It writes out and empties the data cache, and locks the program area against writing.
6. **It checks the copies, not the flash,** so a swap during copying is caught: ML-DSA-87 signature, hash and lowest accepted version, twice, with a random pause.
7. It raises the lowest accepted version, hides itself, and starts the firmware.

Copying 550 KB over plain SPI at 50 MHz takes about 90 ms.

### The 64 KB inside the chip

| Sectors, 8 KB each | Holds | Protection |
| --- | --- | --- |
| 0 to 5 (48 KB) | Loader | Write-protected, hidden after start |
| 6 | Lowest accepted version, only ever added to | Hidden after start |
| 7 | Pairing with the SE052F, wipe marker | Firmware can write it. Sealed copies of the pairing are [outside](storage.md#pairing-with-the-se052f) |

| Loader budget | Bytes |
| --- | --- |
| Built today for family 5a | 38,374 |
| Room in 48 KB | 49,152 |
| **Left for reading the 64 MB flash, starting the outside memory, encryption, copying** | **10,778** |

I expect the new steps to take 4 to 8 KB, which is a guess. Some family 5a steps drop out. If it doesn't fit, the built-in self-test answers shrink first.

### Everything else moves outside

Family 5a keeps its key store, PIN counters and waiting update in 4 MB inside the chip. Here they move outside, encrypted, except for the PIN counters. **The key store and the firmware are kept three times,** on the 64 MB flash and both backup chips: see the [storage and recovery rules](storage.md). **Encryption doesn't stop someone putting back an old copy.** An old PIN counter would give fresh guesses. So:

- **PIN counters, PIV and OpenPGP ones too, move into the SE052F.** Today only the main HSM PINs are counted there.
- The SE052F also holds a counter that goes up with each key-store change. An old copy is then refused.
- **The SE052F becomes required.** Without it the box refuses set-up.

This is the largest security change in the firmware, and needs its own design before any port.

## Locks: no permanent fuses

Your rule stands: nothing one-time gets burned. ST's names for the chip's states:

| State | Use it? | Can it be undone? |
| --- | --- | --- |
| Open | Bench work with throwaway keys. The chip's hidden key is all zeros here, so stored keys aren't secret | |
| Provisioning | On the way to Closed | Yes |
| **Closed, with an unlock password** | **Boxes with real keys** | **Yes.** Unlocking erases the chip's flash and changes its hidden key |
| Locked | **Never** | No |

**Two traps:**

- **A Closed chip whose unlock password was set wrongly or not at all is permanently locked.** Try the whole cycle on one spare chip first.
- **Never turn on the high-speed low-voltage option (HSLV).** The chip's supplies are at 3.3 V here, and above 2.7 V it can destroy the chip.

The 1 KB one-time area stays blank. The tools should refuse to write it, set Locked, or set HSLV.

## Pins

Counted from the [LQFP100 pin list][pins], and checked by script: no pin is used twice.

| Group | Pins | Signals |
| --- | --- | --- |
| Outside memory (fixed) | 13, of which 11 used | `PP0` to `PP7`, `PO0` select, `PO2` strobe, `PO4` clock |
| 64 MB flash, SPI1 | 4 | `PA4` to `PA7` |
| Backup A, SPI2 | 4 | `PB12` to `PB15` |
| Backup B, SPI3 | 4 | `PA15`, `PC10`, `PC11`, `PC12` |
| W72, SPI5 | 6 | `PM11` to `PM14`, `PA8` ready, `PA11` reset |
| SE052F, I2C2 | 3 | `PB10`, `PB11`, `PB2` reset |
| Screen and expander, I2C1 | 2 | `PB6`, `PB7` |
| Serial, USART1 | 2 | `PA9`, `PA10` |
| PC USB, 480 Mbit/s | 2 | `PM5`, `PM6` |
| Keys | 8 | `PC0`, `PC1`, `PA0` columns, `PA1` to `PA3` and `PB0` rows, `PB1` APPROVE |
| Case switch, status light | 2 | `PC13`, `PB5` |
| APPROVE lights and switch reading | 5 | `PA12` lights, `PB4` switch 7, `PB8` W72 power, `PB9` backup lock, `PM8` W72 loader |
| Crystals | 4 | `PH0`, `PH1`, `PC14`, `PC15` |
| Debug | 3 | `PA13`, `PA14`, `PB3` |
| **Used, without the outside memory** | **49 of 54** | |
| Free | 5 | `PM0` to `PM3`, `PM9` |

- **The APPROVE lights now hang on the main chip,** not on the expander. A bad screen module can no longer switch them on.
- The expander stays for the 8 debug lights only.
- The flash uses one data line each way, not four. That is enough, because it is read mainly at start-up.

**First loading works differently.** ST's ROM loader uses USB pins `PM11` and `PM12`, not the 480 Mbit/s pair, so **holding BOOT with the PC port plugged in will do nothing.** Load through the serial USB-C port instead, or with a debug probe. Either way ST's loader reaches only the 64 KB inside the chip. A small helper program that fills the 64 MB flash has to be written.

## Power

| Load on 3.3 V | mA | Source |
| --- | --- | --- |
| Main chip, 600 MHz, units off / on, 25 °C | 125 / 175 typical, 180 at most | [Data sheet][ds], table 36 |
| Main chip, everything on, chip at 85 °C | 280 at most | Same |
| Main chip, everything on, chip at 105 °C | about 360 at most | Same data sheet |
| Outside memory and its wires | about 40 | Allowance |
| Flash and backup chips, writing | about 40 | Allowance |
| Screen, lights, SE052F, serial chip | about 70 | Allowance |
| **Total without the W72** | **about 330 typical, 510 at worst** | |
| W72 starting | up to 620 for a moment | Its data sheet's limit, unmeasured |

- **Family 5a's AP2112K regulator is too small.** It is rated 600 mA, and at 400 mA it would turn about 0.7 W into heat in a tiny package.
- **Use a 2 A switching regulator,** such as TI's TLV62569DBVR (JLCPCB C141836), with its own coil. It draws about 0.4 A from USB at worst, without the W72.
- **Start the W72 before raising the main chip to 600 MHz,** so the two peaks don't meet. Together they could pass USB's 500 mA and the board's fuse.
- The main chip makes its own core voltage with a linear regulator, because this package has no switching one. The old chip's coil goes. It needs three 2.2 µF capacitors on `VCAP`, and `DVDD` joined to `VCAP` for USB.
- `VDDXSPI1`, `VDD33USB` and `VDD50USB` all go to 3.3 V.
- The main chip gives off about 0.6 W, up to 1.2 W when the chip itself is at 105 °C. That makes it 20 to 41 °C warmer than the air in the case. Its limit is 105 °C at full speed, so the case needs air, or the firmware a lower speed when hot.

## Board

- One side, 4 layers, 90 x 58 mm, of which 8 mm is for the key cable. The larger chip needs more room than family 5a's 85 x 48 mm. Staying inside 100 x 100 mm keeps the lowest board price.
- The memory chip sits right beside pins 29 to 49, with short wires. **They run on the outer layers,** because the inner two are whole ground and 3.3 V planes. That leaves them easier to probe.
- It has balls underneath at 1.0 mm spacing. The factory fits it. By hand it needs hot air.
- **Key board: shared with 5c.** It joins with a [small flat cable](order.md#the-cable).
- The W72's surroundings are copied from rev C. NXP's own guide and board files stay out of this public repository.

## Price

Estimated on 31 December 2026 from the drawn board, using the factories' calculators and shop pages. A$, GST and spares included, without case or keycaps. [The board's README](README.md#price) has every line and its source.

| | JLCPCB, total | JLCPCB, a box | PCBWay, total | PCBWay, a box |
| --- | --- | --- | --- | --- |
| **5 boxes** | **803** | **161** | **974** | **195** |
| Family 5a, 5 boxes | 775 | 155 | 953 | 191 |
| **10 boxes** | **1,345** | **135** | **1,672** | **167** |

- **Allow 10 to 15 percent either way.** No files were uploaded, so neither factory has quoted this.
- PCBWay's family 5a figure has about A$5.50 a box added for the switches and lights. It still uses an older, lower fitting price, so the real gap to family 6 is probably smaller.
- **The memory has changed since this price** to the S27KL0642DPBHI023, US$5.49 at JLCPCB in place of US$4.99 at Mouser.
- An earlier version of this page said A$152 and A$182 a box for 5, before anything was drawn.

**One-off: ST's test board is about A$266 with GST, before postage** (STM32H7S78-DK, US$157.31, 361 at Mouser). Family 6 doesn't save money, so this comes on top.

## Tests

**With the board drawn first, these run on our own first boards.** A failure in test 1, with its fallback, then costs a board run, and a failure in tests 3, 4 or 7 costs firmware work. Buying ST's board while ours is being drawn would still give the answers before anything is ordered.

**If a test board is bought, use ST's STM32H7S78-DK.** It has the same family of chip and a memory chip already fitted. The cheaper NUCLEO-H7S3L8 (US$53.01, about A$90) has no memory chip, so it can only do tests 3, 4 and 7.

The DK's chip has two fast ports and a faster, 16-line memory. **So its speeds will flatter ours.** Test 2 has to be slowed to 8 lines at 133 MHz.

| # | Test | Pass | If it fails |
| --- | --- | --- | --- |
| 1 | Program runs from stream-encrypted memory for 24 hours while signing | No freeze, no wrong result | Repeat with the chip's encryption off, which [loses little](memory-encryption-freeze.md#what-stream-mode-is-worth). **If that fails too, stop** |
| 2 | ML-DSA-87 signing speed with code inside, and with all code outside | Normal split at least 2 times faster than family 5a's 160 MHz chip would be | Move more code inside |
| 3 | Fast code, built for speed | Fits 192 KB | Build RSA for size, or move key making out |
| 4 | Deepest stack in all commands | Under 112 KB | Give DTCM 192 KB |
| 5 | Block mode, with ST's newest software | No freeze in 24 hours | Nothing changes. The software seal stays either way |
| 6 | Threshold 3 of 5 with sealed pages | Right answers, each step under 30 s | Offer 2 of 3 only |
| 7 | New loader | Under 48 KB, starts in under 2 s | Shrink it |
| 8 | Closed and back to Open with the password, on a spare chip | Works twice | Stay in Open, test keys only |

**Test 1, with its fallback, decides whether family 6 works at all.** Test 6 decides only threshold signing, and test 5 no longer decides anything. Do test 8 last, because a mistake can lock the board's chip for good.

## Risks

| Risk | Size | Answer |
| --- | --- | --- |
| Threshold signing doesn't fit the chip | High today: stack, and about 20 KB of memory | Cut the stack first, on a PC. The board works without it |
| Block encryption freezes the chip | **Certain in that mode** | [Never switch it on](memory-encryption-freeze.md). Split by use, software seal, tests 1 and 6 |
| Program changed over the memory wires | Needs probes and a running board | Critical code inside, wires inside the board, sealed case |
| Old copies of the flash put back | High without a fix | Counters in the SE052F |
| Firmware port is large | Certain | New loader, storage, clocks, USB and memory code. The Rust chip library already covers this chip family |
| Loader outgrows 48 KB | Medium | About 10 KB spare, tested early |
| A wrong unlock password locks a chip | Low, but final | Tools refuse to close without a tested password |
| Never run on hardware | Certain | Family 5a's firmware hasn't either. **Prove 5a first,** because most code is shared |

## Work that can follow

| Thread | Can start |
| --- | --- |
| Draw the board and get real quotes | **Now.** Ordering still needs Ziggista's go-ahead |
| Run tests 1 to 8 | On our first boards, or sooner on ST's board if one is bought |
| Design the storage and counters in the SE052F | Now. Family 5a gains from it too |
| Software-sealed pages for threshold signing, on a PC first | **Done,** see [sealed pages](sealed-pages.md). Next: cut the stack of loading and making threshold keys |
| Port the loader and chip drivers | Now, but it can't be proven until a board exists |

## Sources

Read on 31 December 2026, mostly as excerpts found by search. **Check pins and supply figures against the full data sheet before drawing.**

- [STM32H7S3 data sheet][ds], DS14359 Rev 7
- [Reference manual, RM0477](https://www.st.com/resource/en/reference_manual/rm0477-stm32h7rx7sx-armbased-32bit-mcus-stmicroelectronics.pdf), Rev 10: states, start-up, ROM loader pins
- [Errata, ES0596][errata], Rev 10
- [Hardware guide, AN5935](https://www.st.com/resource/en/application_note/an5935-getting-started-with-stm32h7rx7sx-mcus-hardware-development-stmicroelectronics.pdf), Rev 3: supplies
- [ST's ROM check, AN6045][an6045], Rev 4
- [Memory encryption, AN6088](https://www.st.com/resource/en/application_note/an6088-how-to-use-mce-for-encryptiondecryption-on-stm32-mcus-stmicroelectronics.pdf), Rev 1: stream mode's limits
- [Architecture, AN6062](https://www.st.com/resource/en/application_note/an6062-introduction-to-stm32h7rx7sx-system-architecture-and-performance-stmicroelectronics.pdf): one outside memory on this package
- [Memory block sizes](https://www.st.com/content/ccc/resource/training/technical/product_training/group1/38/be/04/63/df/48/4e/fa/stm32h7rs-system-ram-configuration-ramcfg/files/stm32h7rs-system-ram-configuration-ramcfg.pdf/jcr%3Acontent/translations/en.stm32h7rs-system-ram-configuration-ramcfg.pdf), ST training
- [S27KL0642](https://www.infineon.com/assets/row/public/documents/10/49/infineon-s27kl0642-s27ks0642-3.0-v-1.8-v-64-mb-8-mb-hyperram-self-refresh-dram-datasheet-en.pdf) data sheet, read as excerpts
- [APS6404L](https://www.pjrc.com/store/APS6404L_3SQR.pdf) and [APS6408L-3OBM](https://www.apmemory.com/tw/downloadFiles/0324112221b2583847) data sheets
- [HSLV warning](https://github.com/embassy-rs/embassy/blob/main/embassy-stm32/src/rcc/h.rs), in the Rust chip library

[ds]: https://www.st.com/resource/en/datasheet/stm32h7s3v8.pdf
[errata]: https://www.st.com/resource/en/errata_sheet/es0596-stm32h7rxx7sxx-device-errata-stmicroelectronics.pdf
[an6045]: https://www.st.com/resource/en/application_note/an6045-getting-started-with-stirot-st-immutable-root-of-trust-for-stm32h7s-mcus-stmicroelectronics.pdf
[freeze]: https://community.st.com/stm32-mcus-products-25/stm32h7s-h7rs-xspi-deadlock-during-noekeon-block-encrypted-psram-access-164163
[pins]: https://gaw.ru/mcu/stm32/stm32h7s3v8tx
[usbclk]: https://community.st.com/stm32-mcus-embedded-software-32/stm32h7rs-usb-hs-failure-device-descriptor-request-failed-140944
