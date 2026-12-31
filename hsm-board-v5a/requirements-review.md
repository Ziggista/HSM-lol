# Version 5a "Large": requirements review

31 December 2026. A desk review, before any board or firmware work. Nothing here has been built or run.

**Updated the same day** after Ziggista asked for more storage (8 MB, then about 16 MB), a novel design, a boot chip or extra flash, a TPM-style check of that flash, and long-term storage that repairs itself. The PIN is typed on a built-in 12-key pad.

## Verdict

**Your list works, with four changes that make it safer.** Together they turn version 5 from a USB stick into a small box that can run a CA with no computer attached.

1. **Split the box into two chips: a vault and a front desk.** The vault keeps the keys. The front desk handles USB, the keyboard, serial and a 64 MB flash chip, and never sees a secret. **Proposed, not agreed yet.** [Details](#the-design)
2. **Type the PIN on keys built into the box, not on the USB keyboard.** Use the keyboard for names and commands. **Agreed.**
3. **Use high-speed USB for PKCS#11, and leave Ethernet out.**
4. **Let the serial port carry only public things:** certificates, requests and logs. Never PINs, keys or backup shares.

The largest piece of new work is firmware. Today a PC program builds the certificates and the board signs what it is given. For the box to work alone, it has to read a request, show it and build the certificate itself.

## Your requirements, one by one

| You asked for | Verdict | What I'd do |
| --- | --- | --- |
| Largest chip in stock, 8 MB or more | Yes, by splitting the job | A 64 MB flash chip and 32 MB of memory on the front desk, on top of the vault's own 4 MB. [Details](#the-design) |
| Storage on the package is fine | Yes, and extra flash on the board is now fine too | Keys stay inside the vault chip. The extra flash holds only things that are locked or signed by the vault |
| High-speed interface for PKCS#11 | Yes, built into the front desk chip | USB at 480 Mbit/s. [Why not Ethernet](#pkcs11-speed) |
| USB-C keyboard | Yes, built into the front desk chip | A second USB-C socket for a plain wired keyboard. [Details](#keyboard) |
| Basic screen | Yes | A 2.4 to 2.8 inch colour screen on the box. No HDMI: an outside monitor is one more thing to trust |
| Simple two-character commands | Yes | [Draft list](#commands) |
| RJ45 serial, Cisco pinout, low profile | Yes | A sunk jack, wired like a Cisco console port. [Details](#serial) |
| Or USB-C to serial | Do both | The PC's USB-C cable also shows up as a serial port. That is done in software, with no extra chip or socket |
| Sub CA export and import by serial and print | Yes, with limits | [Details](#sub-ca-on-paper) |
| 4 for you, 4 for someone else | Yes | Order 10 bare boards and have 8 assembled. Bring up one or two before locking any |

## The design

```mermaid
flowchart LR
  PC[PC, USB-C] --- F
  KB[Keyboard, USB-C] --- F
  SER[RJ45 serial, printer] --- F
  F[Front desk<br/>ESP32-P4] --- V[Vault<br/>STM32U5A5]
  F --- X[(64 MB flash)]
  V -. checks at power-on .-> X
  V --- PIN[PIN pad and APPROVE]
  V --- SCR[Screen]
  V --- SE[SE052F]
```

| | Vault | Front desk |
| --- | --- | --- |
| Chip | STM32U5A5 | Espressif ESP32-P4 |
| Storage | 4 MB, on the chip itself | 64 MB flash chip on the board, about 15 MB of it usable after protection |
| Memory | 2.5 MB | 32 MB in the same package |
| Does | Holds keys, signs, checks the PIN, draws the screen | USB to the PC, keyboard, serial, printing, certificates, logs |
| Sees keys or the PIN | Yes | **Never** |
| Has Wi-Fi or Bluetooth | No | No |

**Why this is better than one big chip:**

- **Storage stops being a limit.** The big flash chip never holds an unlocked key.
- **The exposed parts are kept away from the keys.** USB, keyboard and certificate handling are where bugs are most likely. Someone who breaks in there still has to get past the vault.
- **The screen and APPROVE button belong to the vault.** You see what is really being signed, even if the front desk is lying.
- **The working firmware is kept.** The vault runs what we already have. The front desk is new, but it does no secret work.
- **All of threshold signing that fits today still fits:** 2-of-3, and 3-of-5 in its smaller mode.

Hardware wallets use the same idea of [not trusting any single chip](https://github.com/Coldcard/firmware/blob/master/docs/secure-elements.md). I haven't found this exact pair of chips used as an HSM, so treat it as new and unproven.

### Checking the flash, TPM-style

A TPM doesn't read flash itself. Another chip has to measure the flash and report to it, and a hacked chip can report a lie. Here the vault does the check directly:

1. At power-on the vault holds the front desk chip switched off.
2. The vault reads the front desk's firmware from the flash and checks its signature and version.
3. If it is genuine and not an old version, the front desk may start. If not, the screen says so and nothing starts.
4. The front desk chip also checks its own firmware with [start-up code fixed in the chip](https://docs.espressif.com/projects/esp-product-security/en/latest/security-features.html), and its flash contents are encrypted. That covers someone swapping the flash after step 2.

Certificates and logs in the flash are signed by the vault. The vault also remembers the latest version inside itself, so putting an old copy back is noticed.

**A separate boot ROM chip isn't needed.** It could be unsoldered and swapped. The start-up code that matters is inside each chip.

**A real TPM isn't needed either.** The SE052F already gives certified protection for the PIN count and random numbers. A TPM would only add proof of the box's state to a PC.

### Long-term storage that repairs itself

This is Ziggista's idea: one chip with four times the room, with the data split so it can repair itself. It works, and it does better than four plain copies.

- Each piece of data is cut into 4 parts, and 12 repair parts are worked out from them (Reed-Solomon coding, as used in QR codes and RAID 6).
- The 16 parts go to 16 separate areas of the chip. **Any 4 of the 16 rebuild the data.** I tested all 1,820 ways to lose 12 areas in a short program, and every one was recovered. That tests the maths, not the chip.
- Four plain copies use the same space but can be lost if just 4 areas fail.
- Each part has a checksum, so the box knows which parts are bad. The vault signs the whole, so repaired data is proven genuine.
- The box reads everything through on a schedule and rewrites weak parts. Flash slowly fades, and the maker promises [20 years](https://www.winbond.com/resource-files/W25Q512JV%20DTR%20RevD%2006292020%20133.pdf).
- 4 MB is kept for the front desk's running firmware, which has to be stored plainly to start. If it goes bad, the vault can rewrite it from the protected copy.

The chip is a 64 MB Winbond W25Q512JV: 3,885 in stock at JLCPCB, US$8.30. 64 MB is also the most the front desk chip supports.

**What it can't fix is the whole chip dying,** or the box being lost. One chip has one power pin and one controller. Two chips would cover the first case. Backups outside the box are still needed for both, and the CA keys still need their backup shares.

### Parts removed, and parts kept

Ziggista asked to drop parts where software can do the job properly.

| Part | Decision | Why |
| --- | --- | --- |
| USB keyboard chip (MAX3421E) | **Removed** | The front desk chip has a second USB port |
| USB-to-serial chip (CP2102N) and its socket | **Removed** | The PC cable can carry the smart card and a serial port together |
| Boot ROM chip | **Never added** | The start-up code inside each chip does this |
| TPM | **Never added** | The vault checks the flash itself |
| Second and third flash chips | **Never added** | One chip repairs itself in software |
| SE052F security chip | Kept | It counts wrong PINs in certified hardware. Doing that only in our own untested firmware would be a step down |
| RS-232 level chip (MAX3232) | Kept | A real console port needs higher voltages than software can make |
| PIN keys and APPROVE | Kept | Touch pads drawn on the board could replace them, but a real press is harder to trigger by accident |
| Front desk chip | Kept | Putting USB back on the vault would remove a chip, but it would also remove the big flash and put USB next to the keys |

### Weak points

- The vault's start-up check is still our own locked loader. It has never run on a real chip.
- Two chips means two firmwares to write, sign and update.
- The link between the chips can be tapped if the case is opened. Only requests, signatures and other public things cross it.
- A broken front desk can refuse to work. It can't sign anything without APPROVE.
- **PIV and OpenPGP need care.** Normal PC software sends the PIN over USB, which would pass through the front desk. The PIN pad has to replace that.
- The ESP32-P4's Rust drivers are new. High-speed USB works, but [isn't yet tested on real hardware by its makers' automated tests](https://github.com/esp-rs/esp-hal/issues/6786).

### Optional: split the key as well

A second STM32U5A5 would hold half of each ML-DSA key. The two would sign together, and **neither chip would ever hold the whole key**. A third share could sit in your safe. It adds about A$330 for 8 boards at JLCPCB or A$265 at PCBWay.

I'd leave it out of the first run. It works only for ML-DSA, and the signing method we have isn't peer reviewed. Two identical chips could also share the same flaw.

## One big chip instead

| | Storage in the package | Memory | High-speed USB | Can you buy 9? | Why not |
| --- | --- | --- | --- | --- | --- |
| Infineon AURIX TC397 | **16 MB** | 6.9 MB | No USB | Yes, [2,314 at DigiKey, US$88.41](https://www.digikey.com/en/products/detail/infineon-technologies/TC397XX256F300SBDKXUMA2/20841755) | A car chip with its own processor type and compilers. Its security documents need a signed secrecy agreement |
| SiFli SF32LB57 | **16 or 32 MB** | 0.6 MB, plus up to 16 MB in the package | No, 12 Mbit/s | Only reels of 3,000 found | Data sheets are drafts, and it has Bluetooth |
| Microchip PIC32CZ CA90 | 8 MB | 1 MB | **Yes, 2 ports** | Yes, 10 at JLCPCB, US$15.55 | Its security part [needs a signed secrecy agreement](https://www.microchip.com/en-us/products/microcontrollers/32-bit-mcus/pic32-sam/pic32cz-ca). Ball grid. DigiKey lists the version JLCPCB has as discontinued |
| Infineon XMC7200D | 8 MB | 1 MB | No USB | Yes, 15 at DigiKey, US$26.06 | 3-of-5 signing won't fit, and the firmware has to be moved again |
| GigaDevice GD32H789 | 9.5 MB | 1.1 MB | Yes | No. Mass production planned for [April 2027](https://www.cnx-software.com/2026/11/17/750-mhz-gigadevice-gd32h7-cortex-m7-mcu-family-gets-up-to-9-5mb-flash-ethercat-for-industrial-applications) | Not on sale |
| Renesas RA8P1 with 8 MB | 8 MB | 2 MB | Yes | No. Listed as preview, minimum order 952 | Not on sale in small numbers |

**The best single chip is still the XMC7200D**, because its [start-up check](https://www.infineon.com/assets/row/public/documents/30/42/infineon-an234802-secure-system-configuration-in-xmc7000-and-xmc5000-mcus-applicationnotes-en.pdf) is built in and publicly documented. It would cost about A$1,400 (JLCPCB) or A$1,545 (PCBWay) for 8, and it needs a second chip for USB anyway.

## PKCS#11 speed

The connection isn't what limits signing. A hash going in and a signature coming out is a few kilobytes at most, which takes about a millisecond or less at 480 Mbit/s. The chip's own signing time is far longer. A faster chip would help, and a faster cable wouldn't.

The ESP32-P4 can do Ethernet, but using it would make the box reachable by everything on the network. If you want signing over the network, let a small server hold the USB cable and share PKCS#11 from there.

The current firmware works only at 480 Mbit/s, so an old 12 Mbit/s hub or port won't do.

## Keyboard

**The front desk chip has [two USB ports](https://docs.espressif.com/projects/esp-usb/en/latest/esp32p4/usb_host.html):** a fast one for the PC and a slower one for the keyboard. No extra keyboard chip is needed. The front desk could fake key presses if it were hacked, so typing alone never approves anything.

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
- **USB-C to serial:** built into the PC's USB-C port in software. The RJ45 port still works if USB doesn't.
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
| Board | Version 5's vault circuit, plus the front desk chip, 64 MB flash, one more USB-C socket, both serial paths, keypad and larger screen. About 100 × 80 mm, 4 layers |
| Pins | The vault gives up USB and serial and gains the link, screen and keypad. The pin map still has to be drawn up and checked |
| Vault firmware | Link to the front desk, flash check, screen and keypad |
| Front desk firmware | All new: self-repairing storage, USB, keyboard, commands, serial and building certificates |
| Room for it | The vault has about 195 KB free, and threshold signing would use about 170 KB of that. The vault must read a certificate to show it to you, and that may not fit unless RSA is left out (saves about 121 KB) |
| Case | New |

"Everything" today means PKCS#11 HSM, PIV card and OpenPGP card. **FIDO2 security-key login isn't in our firmware.** Say so if you want it.

## Cost for 8

Estimates in Australian dollars, before shipping, GST and cases. The board isn't designed, so I assumed 100 × 80 mm, 4 layers, gold finish and about 90 parts of 40 kinds, plus about US$11 a board for the 64 MB flash and the parts around the front desk chip.

| US$ | JLCPCB | PCBWay |
| --- | --- | --- |
| 10 bare boards | 32 | 87 |
| Assembling 8 | 75 | 159 |
| Vault chips, with spares | 198 (9 at 22.01) | 155 (10 at Mouser's 15.45) |
| Front desk chips (9 at 8.39) | 75 | 75 |
| 64 MB flash (9 at 8.30) and parts around the front desk chip (estimate) | 95 | 95 |
| SE052F security chips (9) | 69 | 69 |
| Other parts, sockets, keypad (estimate) | 109 | 109 |
| Screens (9, estimate) | 90 | 90 |
| **Total, US$** | **743** | **839** |
| **Total, A$** | **about 1,145** | **about 1,290** |
| **Each, A$** | **about 145** | **about 160** |

- Board prices and PCBWay's assembly price are from both makers' own calculators today. JLCPCB's assembly is worked out from its [published fees](https://jlcpcb.com/help/article/pcb-assembly-price) for its Economic service. If the board needs its Standard service, add about US$75.
- PCBWay's parts prices are my estimate. It quotes parts only after files are uploaded.
- At JLCPCB both chips are pre-order: about 9 days for the vault chip and 10 for the front desk chip. The 64 MB flash is in stock.
- The front desk chip has very fine contacts underneath, so the factory has to fit it.
- US$1 is taken as A$1.54, as in version 5.

## Suggested order of work

**To get the end-to-end quote:**

1. Agree on the design.
2. Draw the circuit, check the pin map and make the parts list.
3. Lay out the board and make the factory files.
4. Get prices for those files from both JLCPCB and PCBWay: boards, parts, assembly, shipping to Australia and GST.

**Before paying for that order:** get both firmwares talking on two ready-made boards, ST's NUCLEO-U5A5ZJ-Q and any ESP32-P4 board. **Nothing in this project has run on real hardware yet.** Then order 10 boards, assemble 8, and prove one or two before locking any.

## Not checked

- DigiKey's live stock, because its site blocks automatic checks. DigiKey figures here come from stored copies of its pages.
- The vault reading the flash while the front desk is off. It may need a small switch chip between them.
- Which chip versions JLCPCB would supply. The front desk needs ESP32-P4 revision 3 or later for the Rust drivers.
- How much room the certificate code needs.
- The low-profile jack's price and a seller for 8 pieces.
