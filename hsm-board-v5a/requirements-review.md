# Version 5a "Large": requirements review

31 December 2026. A desk review, before any board or firmware work. Nothing here has been built or run.

**Updated the same day** for two decisions: the main chip must have 8 MB or more of storage inside its package, and the PIN is typed on a built-in 12-key pad.

## Verdict

**Your list works, with four changes that make it safer.** Together they turn version 5 from a USB stick into a small box that can run a CA with no computer attached.

1. **Use the Infineon XMC7200D as the main chip.** It has 8 MB of storage on the chip itself, and it has legs. It has no USB, so a second chip handles the PC cable. It also has less memory than the STM32U5A5. **Proposed, not agreed yet.**
2. **Type the PIN on keys built into the box, not on the USB keyboard.** Use the keyboard for names and commands. **Agreed.**
3. **Use high-speed USB for PKCS#11, and leave Ethernet out.**
4. **Let the serial port carry only public things:** certificates, requests and logs. Never PINs, keys or backup shares.

The largest piece of new work is firmware. Today a PC program builds the certificates and the board signs what it is given. For the box to work alone, it has to read a request, show it and build the certificate itself.

## Your requirements, one by one

| You asked for | Verdict | What I'd do |
| --- | --- | --- |
| Largest chip in stock, 8 MB or more | Yes | Infineon XMC7200D: 8 MB of storage inside, 1 MB of memory. [Details](#main-chip) |
| Storage on the package is fine | Agreed, if it means inside the chip's own package | A separate flash chip on the board is different: it can be read, copied or swapped back. That still rules out the STM32N6 |
| High-speed interface for PKCS#11 | Yes, needs one extra chip | USB at 480 Mbit/s. [Why not Ethernet](#pkcs11-speed) |
| USB-C keyboard | Yes, needs one extra chip | A second USB-C socket for a plain wired keyboard. [Details](#keyboard) |
| Basic screen | Yes | A 2.4 to 2.8 inch colour screen on the box. No HDMI: an outside monitor is one more thing to trust |
| Simple two-character commands | Yes | [Draft list](#commands) |
| RJ45 serial, Cisco pinout, low profile | Yes | A sunk jack, wired like a Cisco console port. [Details](#serial) |
| Or USB-C to serial | Do both | A USB-to-serial chip costs about US$2 and gets its own line to the main chip |
| Sub CA export and import by serial and print | Yes, with limits | [Details](#sub-ca-on-paper) |
| 4 for you, 4 for someone else | Yes | Order 10 bare boards and have 8 assembled. Bring up one or two before locking any |

## Main chip

| | **Infineon XMC7200D** | Renesas RA8P1 with 8 MB | GigaDevice GD32H789 | NXP S32K388 | STM32U5A5, for comparison |
| --- | --- | --- | --- | --- | --- |
| Storage in the package | **8 MB, on the chip itself** | 1 MB on the chip, 8 MB beside it | 9.5 MB | 8 MB, on the chip itself | 4 MB |
| Memory | 1 MB | 2 MB | 1.1 MB | 1.1 MB | 2.5 MB |
| Speed | 350 MHz, two cores | 1 GHz | 750 MHz | 320 MHz | 160 MHz |
| USB | **None** | 2 ports, one high-speed | 2 ports, one high-speed | None | 1, high-speed |
| Checks firmware at start-up | Built into the chip | Built into the chip | Secure mode in the chip | Separate security engine | Our own loader |
| Can be soldered at home | Yes, 176 legs at 0.5 mm, but the metal pad underneath needs hot air | No, ball grid | Yes | No, ball grid | Yes |
| Can you buy 9? | **Yes** | No. Listed as preview, minimum order 952 | No. Mass production planned for [April 2027](https://www.cnx-software.com/2026/11/17/750-mhz-gigadevice-gd32h7-cortex-m7-mcu-family-gets-up-to-9-5mb-flash-ethercat-for-industrial-applications) | Yes, 332 at DigiKey | Yes |
| Price for one, US$ | 26.06 | Not listed | Not announced | 53.15 | 19.52 |

**Recommended: XMC7200D**, part number XMC7200D-F176K8384AA. It is the only one with 8 MB, legs and stock.

- **Stock:** [DigiKey](https://www.digikey.com/en/products/detail/infineon-technologies/XMC7200D-F176K8384AA/16999555) had 15 and [RS UK](https://uk.rs-online.com/web/c?searchTerm=2601111) had it at £15.31, with 57 more shipping from 21 December. Both figures come from stored copies of the pages, 17 and 19 December. JLCPCB's live page has only 2.
- **Start-up check:** the chip's fixed start-up code [refuses firmware with a bad signature](https://www.infineon.com/assets/row/public/documents/30/42/infineon-an234802-secure-system-configuration-in-xmc7000-and-xmc5000-mcus-applicationnotes-en.pdf), and the key's fingerprint is burned in for good. That is stronger than the U5A5, where our own loader does the job.
- **Debug access** can be switched off for good.

**What you give up compared with the STM32U5A5:**

- **Memory drops from 2.5 MB to 1 MB.** 2-of-3 threshold signing needs about 960 KB with the rest of today's firmware, out of 1,022 KB usable. The screen and commands need some too, so it may only just fit. **3-of-5 would not fit.**
- **No TrustZone.** Keys would be kept on the chip's small third core, behind its memory protection. I found no hidden per-chip storage key like the U5A5's, so the SE052F security chip matters more.
- **The firmware has to be moved again**, a bigger job than the last move. Infineon publishes Rust register files for the [car version of this chip](https://crates.io/crates/cyt4bf), but there is no ready-made driver set for it in Embassy, which our firmware uses.

**If you can wait, the RA8P1 with 8 MB is the better chip.** It has high-speed USB built in and enough memory for the smaller 3-of-5 mode. It isn't on sale in small numbers, and I found no date.

### The second chip, for USB

The PC cable goes to a small USB chip, which passes messages to the main chip. **It never sees a key or the PIN**, because the PIN pad is wired to the main chip. An attack over USB would reach this chip first, not the keys.

I've priced the STM32U5A5 for this job. It has high-speed USB, 1,247 were in stock at Mouser, and our USB code is already written for it. It is more chip than the job needs, but reusing working code is worth more than saving a few dollars on 8 boards.

A fixed-function chip, the FT232H (4,627 at JLCPCB, US$9.03), would be simpler and has no firmware to attack. The catch is that a PC wouldn't see a smart card, so PIV and OpenPGP would stop working with normal software.

## PKCS#11 speed

The connection isn't what limits signing. A hash going in and a signature coming out is a few kilobytes at most, which takes about a millisecond or less at 480 Mbit/s. The chip's own signing time is far longer. A faster chip would help, and a faster cable wouldn't.

The XMC7200D does have Ethernet, but using it would make the box reachable by everything on the network. If you want signing over the network, let a small server hold the USB cable and share PKCS#11 from there.

The current firmware works only at 480 Mbit/s, so an old 12 Mbit/s hub or port won't do.

## Keyboard

**The main chip has no USB.** The keyboard port shouldn't share the PC's USB chip, or the PC side could fake key presses. So the keyboard needs a USB host chip: Analog Devices' [MAX3421E](https://www.analog.com/en/products/max3421e.html). It handles keyboards, is still in production, and runs no firmware of its own that could be tampered with. JLCPCB had 11 at US$6.72, which is just enough.

A USB keyboard is the weakest part of the list for security. A tapped cable or a fake keyboard can record a PIN or type commands. So:

- **PIN on built-in keys (agreed).** A 12-key pad on the box costs about US$2 in parts. It makes the box larger.
- **Every signature, export and wipe needs a press of APPROVE,** after the screen shows what will happen. A fake keyboard can't press it.
- The keyboard port accepts plain wired keyboards only: no hubs, memory sticks or wireless dongles.
- Its 5 V supply is switched and current-limited.

Most keyboards have a USB-A plug and need a small adapter.

## Serial

The jack copies [Cisco's console pinout](https://www.cisco.com/c/en/us/support/docs/routers/7000-series-routers/12223-14.html), so the usual blue cable works:

| Pin | Signal at the box |
| --- | --- |
| 3 | Transmit |
| 6 | Receive |
| 4, 5 | Ground |
| 2, 7 | DTR and DSR, joined together |
| 1, 8 | CTS and RTS, joined together. Cisco's console doesn't use them |

- **Low profile:** I read "Lenovo low profile" as the slim jack used in thin laptops. A [sunk jack](https://www.link-pp.com/products/4383.html) stands 8.5 mm above the board and sits in a cut-out. JLCPCB lists some but had none in stock, so plan to buy these separately and solder them by hand.
- **Signal levels:** real RS-232, through a MAX3232 (US$1.11, 23,507 in stock at JLCPCB).
- **Label it CONSOLE** and add surge protection. Someone will plug it into a network switch.
- **USB-C to serial:** a CP2102N (US$1.78, 66,622 in stock at JLCPCB).
- **What the serial port may do:** show status, take in requests and certificates, and send out certificates and logs. Approving anything still happens on the box.

## Sub CA on paper

**Printing out is easy.** The box sends a certificate or request as text to a serial receipt printer, with its SHA-256 fingerprint. A printer may need an adapter, because the Cisco pinout is made for a PC at the other end. Thermal paper fades, so use it to carry a certificate and not to archive one.

**Reading paper back in needs a scanner.** The simple way is a barcode scanner that acts as a USB keyboard, in the same socket. Size is the limit:

| Certificate | Fits in one QR code? |
| --- | --- |
| P-256 or P-384 | Yes |
| ML-DSA-65 | No. Over 5 KB, so at least 2 codes, or 3 as ordinary text |

For ML-DSA, serial is the better route both ways.

**Paper can be swapped.** After an import the box shows the name and fingerprint, and you compare them before pressing APPROVE.

**Private keys and backup shares never go to serial or the printer.** A printer keeps copies, and a serial line can be recorded. Shares appear only on the box's own screen.

## Commands

A draft. Letters or digits, two characters, then Enter. The box asks for anything else it needs.

| Command | Does | Needs |
| --- | --- | --- |
| `HE` | Help | |
| `ST` | Status and self-check | |
| `LI` / `LO` | Log in / log out | PIN |
| `LK` | List keys | |
| `GK` | Make a key | PIN, APPROVE |
| `MR` | Make a certificate request | PIN, APPROVE |
| `SR` | Sign a sub CA's request | PIN, APPROVE |
| `IC` / `XC` | Import / export a certificate | APPROVE to import |
| `PC` | Print a certificate | |
| `LG` | Show the log | |
| `BK` / `RS` | Back up / restore with shares | PIN, APPROVE, screen only |
| `WZ` | Wipe | PIN, APPROVE twice, type the box's name |

Over serial, only `HE`, `ST`, `LK`, `LG`, `XC` and sending in a request or certificate would work.

## What has to be built

| Part | New work |
| --- | --- |
| Board | A new circuit around the XMC7200D. It reuses version 5's USB and SE052F parts and adds the keyboard chip, second and third USB-C sockets, both serial paths, keypad and larger screen. About 100 × 80 mm, 4 layers |
| Pins | Plenty on a 176-leg chip. The pin map still has to be drawn up and checked |
| Firmware | Move it to the XMC7200D, write the USB chip's relay, then screen, keypad, keyboard, commands, serial, and building certificates on the box |
| Room for it | Storage is no longer tight, so RSA can stay. **Memory is now the limit**, as above |
| Case | New |

"Everything" today means PKCS#11 HSM, PIV card and OpenPGP card. **FIDO2 security-key login isn't in our firmware.** Say so if you want it.

## Cost for 8

Estimates in Australian dollars, before shipping, GST and cases. The board isn't designed, so I assumed 100 × 80 mm, 4 layers, gold finish and about 90 parts of 40 kinds, plus about US$2 a board for the parts around the second chip.

| US$ | JLCPCB | PCBWay |
| --- | --- | --- |
| 10 bare boards | 32 | 87 |
| Assembling 8 | 75 | 159 |
| Main chips (9 at DigiKey's 26.06) | 235 | 235 |
| USB chips, with spares | 198 (9 at 22.01) | 155 (10 at Mouser's 15.45) |
| Parts around the USB chip (estimate) | 18 | 18 |
| SE052F security chips (9) | 69 | 69 |
| Keyboard chips (9) | 60 | 60 |
| Other parts, sockets, keypad (estimate) | 131 | 131 |
| Screens (9, estimate) | 90 | 90 |
| **Total, US$** | **908** | **1,004** |
| **Total, A$** | **about 1,400** | **about 1,545** |
| **Each, A$** | **about 175** | **about 195** |

- Board prices and PCBWay's assembly price are from both makers' own calculators today. JLCPCB's assembly is worked out from its [published fees](https://jlcpcb.com/help/article/pcb-assembly-price) for its Economic service. If the board needs its Standard service, add about US$75.
- PCBWay's parts prices are my estimate. It quotes parts only after files are uploaded.
- JLCPCB has only 2 main chips, so the rest would have to be bought elsewhere and sent to it. That postage isn't included.
- US$1 is taken as A$1.54, as in version 5.

## Suggested order of work

**To get the end-to-end quote:**

1. Agree on the main chip.
2. Draw the circuit, check the pin map and make the parts list.
3. Lay out the board and make the factory files.
4. Get prices for those files from both JLCPCB and PCBWay: boards, parts, assembly, shipping to Australia and GST.

**Before paying for that order:** get the main chip's start-up and signing code running on Infineon's KIT_XMC72_EVK board (US$254.86, none in stock at DigiKey when I looked, 1 due 29 December). **Nothing in this project has run on real hardware yet.** Then order 10 boards, assemble 8, and prove one or two before locking any.

## Not checked

- DigiKey's stock, because its site blocks automatic checks. Mouser started refusing them too, so the MAX3421E figure is JLCPCB's only.
- Live stock of the XMC7200D anywhere except JLCPCB. RS Australia also refused the check.
- Whether the XMC7200D's encryption hardware resists power-measurement attacks. I found no claim that it does.
- How much room the certificate code needs.
- The low-profile jack's price and a seller for 8 pieces.
