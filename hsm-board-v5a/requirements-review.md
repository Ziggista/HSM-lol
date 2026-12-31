# Version 5a "Large": requirements review

31 December 2026. A desk review, before any board or firmware work. Nothing here has been built or run.

## Verdict

**Your list works, with four changes that make it safer.** Together they turn version 5 from a USB stick into a small box that can run a CA with no computer attached.

1. **Keep the STM32U5A5 as the main chip.** It has the most memory of the chips I could find in stock that also have legs and keep their storage inside. A newer ST chip has a stronger start-up check, but none are due until March.
2. **Type the PIN on keys built into the box, not on the USB keyboard.** Use the keyboard for names and commands.
3. **Use high-speed USB for PKCS#11, and leave Ethernet out.**
4. **Let the serial port carry only public things:** certificates, requests and logs. Never PINs, keys or backup shares.

The largest piece of new work is firmware. Today a PC program builds the certificates and the board signs what it is given. For the box to work alone, it has to read a request, show it and build the certificate itself.

## Your requirements, one by one

| You asked for | Verdict | What I'd do |
| --- | --- | --- |
| Largest chip in stock | Yes | STM32U5A5: 2.5 MB of memory, 4 MB of storage inside. [Details](#main-chip) |
| Storage on the package is fine | Agreed, if it means inside the chip's own package | A separate flash chip on the board is different: it can be read, copied or swapped back. That still rules out the STM32N6 |
| High-speed interface for PKCS#11 | Already there | USB at 480 Mbit/s. [Why not Ethernet](#pkcs11-speed) |
| USB-C keyboard | Yes, needs one extra chip | A second USB-C socket for a plain wired keyboard. [Details](#keyboard) |
| Basic screen | Yes | A 2.4 to 2.8 inch colour screen on the box. No HDMI: this chip has none, and an outside monitor is one more thing to trust |
| Simple two-character commands | Yes | [Draft list](#commands) |
| RJ45 serial, Cisco pinout, low profile | Yes | A sunk jack, wired like a Cisco console port. [Details](#serial) |
| Or USB-C to serial | Do both | A USB-to-serial chip costs about US$2 and gets its own line to the main chip |
| Sub CA export and import by serial and print | Yes, with limits | [Details](#sub-ca-on-paper) |
| 4 for you, 4 for someone else | Yes | Order 10 bare boards and have 8 assembled. Bring up one or two before locking any |

## Main chip

Stock and prices are from Mouser's live pages on 31 December 2026, for one chip.

| | **STM32U5A5** (64 legs) | STM32H5F5 (144 legs) | STM32U5G9 | Renesas RA8P1 | STM32N6 |
| --- | --- | --- | --- | --- | --- |
| Memory | 2.5 MB | 1.5 MB | 3.0 MB | 2 MB | 4.2 MB |
| Storage | 4 MB inside | 4 MB inside | 4 MB inside | 1 MB inside. Some versions add 4 or 8 MB in the same package | **None** |
| Speed | 160 MHz | 250 MHz | 160 MHz | 1 GHz | 800 MHz |
| USB ports | 1 | 2 | 1 | 2 | not compared |
| Checks firmware at start-up | Our own locked loader | **Built into the chip** | Our own loader | Built into the chip | Built into the chip |
| Can be soldered at home | Yes | Yes | No, the version in stock is a bare chip with tiny solder balls | No, ball grid | No, ball grid |
| Stock | **1,247** | None. 267 due 8 March 2027 | 1,193 | 190, without the extra storage | Not rechecked. None on 30 December |
| Price, US$ | 19.52 | 14.11 | 22.83 | 27.22 | 22.83 on 30 December |

**Recommended: STM32U5A5.** It is in stock, our firmware is already ported to it, and version 5's circuit can be reused.

**The more secure alternative: STM32H5F5.** Its start-up check is fixed in the chip by ST and supports [signed firmware](https://www.st.com/resource/en/application_note/an6007-getting-started-with-stirot-st-immutable-root-of-trust-for-stm32h5-mcus-stmicroelectronics.pdf). On the U5A5 that job falls to our own loader, which has never run on a real chip. The H5F5 also has a [second USB port](https://www.st.com/en/microcontrollers-microprocessors/stm32h5f5zj.html) for the keyboard, and costs less. Against it:

- None can be bought until March at the earliest.
- It has 1 MB less memory. 3-of-5 threshold signing would fit with only about 100 KB to spare.
- The firmware has to be moved again.
- Its security certificate is a target. I found one for its [smaller sibling](https://products.psacertified.org/products/stm32h57x), not for this chip.

ST's ready-made H5F5 board was in stock (15, US$116.75), so firmware could start before March.

**The RA8P1 with storage in its package** matches your wording best, and is much faster. I couldn't find that version in stock, it needs ball-grid assembly, and nothing we have runs on it.

## PKCS#11 speed

The connection isn't what limits signing. A hash going in and a signature coming out is a few kilobytes at most, which takes about a millisecond or less at 480 Mbit/s. The chip's own signing time is far longer. A faster chip would help, and a faster cable wouldn't.

Ethernet would make the box reachable by everything on the network, and the U5A5 doesn't have it. If you want signing over the network, let a small server hold the USB cable and share PKCS#11 from there.

The current firmware works only at 480 Mbit/s, so an old 12 Mbit/s hub or port won't do.

## Keyboard

**The U5A5 has one USB port, and the PC uses it.** The keyboard needs a USB host chip: Analog Devices' [MAX3421E](https://www.analog.com/en/products/max3421e.html). It handles keyboards, is still in production, and runs no firmware of its own that could be tampered with. JLCPCB had 11 at US$6.72, which is just enough.

A USB keyboard is the weakest part of the list for security. A tapped cable or a fake keyboard can record a PIN or type commands. So:

- **PIN on built-in keys.** A 12-key pad on the box costs about US$2 in parts. It makes the box larger.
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
| Board | Version 5's circuit, plus the keyboard chip, second and third USB-C sockets, both serial paths, keypad and larger screen. About 100 × 80 mm, 4 layers |
| Pins | The additions need about 16 of the 18 spare pins. That is a count, not a checked pin map |
| Firmware | Screen, keypad, keyboard, commands, serial, and building certificates on the box |
| Room for it | About 195 KB is free in the current firmware slot. Threshold signing would use about 170 KB of that. **Both probably won't fit,** unless RSA is left out (saves about 121 KB) or the slots are made larger |
| Case | New |

"Everything" today means PKCS#11 HSM, PIV card and OpenPGP card. **FIDO2 security-key login isn't in our firmware.** Say so if you want it.

## Cost for 8

Estimates in Australian dollars, before shipping, GST and cases. The board isn't designed, so I assumed 100 × 80 mm, 4 layers, gold finish and about 90 parts of 40 kinds.

| US$ | JLCPCB | PCBWay |
| --- | --- | --- |
| 10 bare boards | 32 | 87 |
| Assembling 8 | 75 | 159 |
| Main chips, with spares | 198 (9 at 22.01) | 155 (10 at Mouser's 15.45) |
| SE052F security chips (9) | 69 | 69 |
| Keyboard chips (9) | 60 | 60 |
| Other parts, sockets, keypad (estimate) | 131 | 131 |
| Screens (9, estimate) | 90 | 90 |
| **Total, US$** | **655** | **751** |
| **Total, A$** | **about 1,010** | **about 1,155** |
| **Each, A$** | **about 125** | **about 145** |

- Board prices and PCBWay's assembly price are from both makers' own calculators today. JLCPCB's assembly is worked out from its [published fees](https://jlcpcb.com/help/article/pcb-assembly-price) for its Economic service. If the board needs its Standard service, add about US$75.
- PCBWay's parts prices are my estimate. It quotes parts only after files are uploaded.
- US$1 is taken as A$1.54, as in version 5.

## Suggested order of work

1. Run the existing firmware on ST's NUCLEO-U5A5ZJ-Q board. **Nothing in this project has run on real hardware yet.**
2. Add a ready-made screen, keyboard chip and serial adapter to that board, and write the commands there.
3. Draw the 5a board once those work.
4. Order 10 boards, assemble 8, and prove one or two before locking any.

## Not checked

- DigiKey's stock, because its site blocks automatic checks. Mouser started refusing them too, so the MAX3421E figure is JLCPCB's only.
- Which exact pins the additions would use.
- How much room the certificate code needs.
- Whether the Rust drivers support the STM32H5F5.
- The low-profile jack's price and a seller for 8 pieces.
