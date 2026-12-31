# Version 5a "Large": requirements review

31 December 2026. A desk review. The board has since been drawn: **[README.md](README.md) has the final pin map, checks and prices.** Nothing has been built or run.

**Updated the same day.** Ziggista chose version 5's STM32U5A5 as the only main chip, with a 64 MB flash chip as extra storage and the existing storage design as the backup. This replaces the earlier two-chip proposal, which is kept as an [alternative](#two-chips-instead). The PIN is typed on the box, on a [0 to F keypad](README.md#keypad) with standard keyboard switches.

## Verdict

**It works, and everything fits,** but every pin is now used.

1. **One main chip, the STM32U5A5.** It plugs straight into the PC at 480 Mbit/s for PKCS#11.
2. **Main storage is a 64 MB flash chip that repairs itself. The backup is version 5's three copies.** [Details](#storage)
3. **The SE052F holds your most important CA key, and half of the key that encrypts storage.** [Details](#where-each-key-lives)
4. **High-speed signing uses keys in the main chip,** unlocked for a session. A press of APPROVE for every signature can't be fast. [Details](#pkcs11-speed)
5. **No USB keyboard. You type commands over serial,** from any computer or terminal. The PIN goes on the built-in keys, which is agreed. [Details](#typing-commands)
6. **Secrets never cross the serial port:** no PINs, keys or backup shares.

**The one real reason not to:** USB and the keys now share a chip, so a bug in the USB code is closer to the keys than it was with two chips. For a lab box I think that's a fair trade for one less chip and one firmware instead of two.

The largest piece of new work is firmware. Today a PC program builds the certificates and the board signs what it is given. For the box to work alone, it has to read a request, show it and build the certificate itself.

## Your requirements, one by one

| You asked for | Verdict | What I'd do |
| --- | --- | --- |
| Largest chip in stock, 8 MB or more | Yes, with extra flash | The STM32U5A5 has 4 MB inside. A 64 MB flash chip sits next to it |
| Storage on the package is fine | Yes, and extra flash on the board is fine too | Everything private on the extra flash is encrypted |
| High-speed interface for PKCS#11 | Yes, built into the main chip | USB at 480 Mbit/s. [What limits speed](#pkcs11-speed) |
| USB-C keyboard | Replaced by serial, Ziggista's idea | Type on the computer at the other end of the serial or USB cable. [Details](#typing-commands) |
| Basic screen | Yes | A plug-in 1.3 inch screen, one per box, chosen by Ziggista. No HDMI: an outside monitor is one more thing to trust |
| Simple two-character commands | Yes | [Draft list](#commands) |
| RJ45 serial, Cisco pinout, low profile | Yes | Wired like a Cisco console port, but 12.7 mm tall, not sunk. [Details](#serial) |
| Or USB-C to serial | Do both | The PC's USB-C cable also shows up as a serial port. That is done in software |
| Sub CA export and import by serial and print | Yes, with limits | [Details](#sub-ca-on-paper) |
| 4 for you, 4 for someone else | Yes | Order 10 assembled, so there are two spares. Bring up one or two before locking any |

## The design

```mermaid
flowchart LR
  PC[PC, USB-C] --- M[STM32U5A5]
  SER[RJ45 serial: terminal or printer] --- M
  M --- X[(64 MB flash, main storage)]
  M --- AB[(Two M95P08, backup copies A and B)]
  M --- SE[SE052F]
  M --- PIN[PIN pad and APPROVE]
  M --- SCR[Screen]
```

Copy C of the backup is inside the STM32U5A5.

### Where each key lives

| Key | Lives in | Notes |
| --- | --- | --- |
| Your most important RSA, P-256 or P-384 CA key | **SE052F** | The private key never leaves that chip. APPROVE for every use. It needs its own backup plan, decided before the key is made |
| ML-DSA keys, and any key used for fast signing | STM32U5A5 while in use, encrypted in storage | The SE052F can't do ML-DSA |
| Key that encrypts storage | Made from two halves, one in the SE052F and one from the STM32U5A5's hidden key | As in version 5. A copied flash chip is unreadable without both chips |

**ML-DSA-87 becomes the default,** agreed by Ziggista on 31 December 2026 after a review of [ASD's cryptography guidelines](https://www.cyber.gov.au/business-government/asds-cyber-security-frameworks/ism/cybersecurity-guidelines/guidelines-for-cryptography). By that review, ASD approves RSA, P-256 and P-384 only until 2030. The SE052F can hold only those kinds, so a CA meant to outlive 2030 should use ML-DSA-87 in the main chip. The figures below are for ML-DSA-65. The larger kind is slower and its certificates are bigger, and neither has been measured here yet.

### Storage

| | Main storage | Backup |
| --- | --- | --- |
| Where | One 64 MB Winbond W25Q512JV | Two M95P08 chips and the main chip's own flash, as in version 5 |
| Holds | Everything: encrypted keys, certificates, logs, waiting firmware updates | The encrypted keys and their certificates |
| Usable room | About 15 MB | About 1 MB |
| Survives | 12 of its 16 areas failing | Any one of the three copies failing |

**The backup covers the main flash chip dying.** It doesn't cover the box being lost, so the CA keys still need their backup shares outside it.

**An old copy put back is noticed.** The SE052F counts the version of the key store.

**This also fixes the firmware running out of room.** Version 5 keeps a waiting update inside the main chip, in 824 KB. Moving that to the 64 MB flash could double the room for the program to about 1.6 MB. The start-up loader copies the update in and checks its signature before running it, so the outside flash doesn't have to be trusted. **The loader needs a bigger area for this.** With ML-DSA-87 checks it already fills 59.6 of its 64 KB ([PR 8](https://github.com/Ziggista/HSM-lol/pull/8)).

### Self-repair on the 64 MB chip

This is Ziggista's idea: one chip with four times the room, with the data split so it can repair itself. It does better than four plain copies.

- Each piece of data is cut into 4 parts, and 12 repair parts are worked out from them (Reed-Solomon coding, as used in QR codes and RAID 6).
- The 16 parts go to 16 separate areas of the chip. **Any 4 of the 16 rebuild the data.** I tested all 1,820 ways to lose 12 areas in a short program, and every one was recovered. That tests the maths, not the chip.
- Four plain copies use the same space but can be lost if just 4 areas fail.
- Each part has a checksum, so the box knows which parts are bad. The whole is authenticated, so repaired data is proven genuine.
- The box reads everything through on a schedule and rewrites weak parts. Flash slowly fades, and the maker promises [20 years](https://www.winbond.com/resource-files/W25Q512JV%20DTR%20RevD%2006292020%20133.pdf).

JLCPCB had 3,885 of the chip at US$8.30.

### Pin map

The final map is in the [README](README.md#pin-map).

### Parts removed, and parts kept

| Part | Decision | Why |
| --- | --- | --- |
| Second main chip (ESP32-P4) | **Removed** | One main chip does the job |
| USB-to-serial chip (CP2102N) and its socket | **Removed** | The PC cable can carry the smart card and a serial port together |
| Boot ROM chip | **Never added** | Our loader is locked inside the main chip. A separate chip could be unsoldered and swapped |
| TPM | **Never added** | The SE052F does that job here |
| USB keyboard chip and socket | **Removed** | Commands come in over serial |
| Two M95P08 chips | Kept | They are the backup |
| SE052F, MAX3232, PIN keys, APPROVE | Kept | Certified PIN counting, real console voltages, and a real press |

### Weak points

- USB code runs on the same chip as the keys. TrustZone in the chip could separate them, but the firmware doesn't do that today, and the driver library we use doesn't yet build that way for this chip.
- The start-up check is our own locked loader. It has never run on a real chip.
- No spare pins are left. The two daughter board sockets took the last seven. The 100-leg version of the same chip is the way out if more are needed.
- **PIV and OpenPGP need care.** Normal PC software sends the PIN over USB. The PIN pad has to replace that.

### Two chips instead

The earlier proposal put USB, the keyboard and serial on a second chip (ESP32-P4) that never sees a key. It is safer against USB bugs. It costs about A$145 more for 8 boards and needs a second firmware, all of it new.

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

**The cable isn't the limit. The chip is.** A hash going in and a signature coming out takes about a millisecond or less at 480 Mbit/s.

Published figures for this chip at 160 MHz. **Ours hasn't been measured, and may be slower until it is tuned.**

| Signature | Time each | About how many a second |
| --- | --- | --- |
| P-256 | [17 ms](https://www.st.com/content/ccc/resource/training/technical/product_training/group1/f1/c0/ce/65/32/c2/4d/90/STM32U5-Security-Asymmetric-crypto_ASYMCRIPTO/files/STM32U5-Security-Asymmetric-crypto_ASYMCRIPTO.pdf/_jcr_content/translations/en.STM32U5-Security-Asymmetric-crypto_ASYMCRIPTO.pdf) | 58 |
| P-384 | 45 ms (same source) | 22 |
| RSA-2048 | 73 ms (same source) | 13 |
| ML-DSA-65 | [34 ms with ST's library](https://wiki.st.com/stm32mcu/wiki/Security:STM32U5_Series:_Cryptographic_Library_Performance_V5.x), [49 ms on average in an independent test](https://github.com/sebastien-riou/crypto-benchmark/blob/main/results/stm32u5a5-20261123/README.md) | 20 to 29. The time varies from one signature to the next |

**Keys in the SE052F are slower.** Its predecessor, the SE050, takes [about 28](https://community.nxp.com/pwmxy87654/attachments/pwmxy87654/tech-days/356/1/SE050%20The%20New%20Generation%20of%20NXP%E2%80%99s%20Plug%20%26%20Trust%20Solutions%20to%20Secure%20Your%20IoT%20Services.pdf) to [48 ms](https://www.renesas.com/in/en/document/whp/crypto-acceleration-iot-quantitative-comparison-internal-and-external-solutions) for P-256, and one user measured [over 4 seconds for RSA-2048](https://community.nxp.com/t5/Secure-Authentication/SE050-RSA-Performance/td-p/991351). I found no figures for the SE052F.

**So each key gets one of two settings when it is made:**

| Setting | For | How it signs |
| --- | --- | --- |
| Careful | Root and sub CA keys | The screen shows what is being signed, and every signature needs APPROVE |
| Fast | Everyday PKCS#11 signing | PIN and one APPROVE open a session. It signs at full speed until a time or number limit, or log out |

While a fast session is open, a hacked PC can get things signed with that key. It still can't take the key.

Ethernet is left out. It would make the box reachable by everything on the network. To sign over the network, let a small server hold the USB cable and share PKCS#11 from there.

The current firmware works only at 480 Mbit/s, so an old 12 Mbit/s hub or port won't do.

## Typing commands

**The same two-character commands work in two places:** the RJ45 console port, and the serial port that appears on the PC when the USB-C cable is plugged in. Any terminal program will do.

This is better than a USB keyboard on the box. It removes a chip, a socket and a way in for a fake keyboard, and the main chip has no spare USB port for one anyway.

**What you give up:** the box can't be typed on by itself. You need a laptop or a serial terminal nearby. A laptop kept offline suits CA work well.

**Typing never approves anything.** Someone could tap the cable or type commands on it. So:

- **PIN on the built-in keys (agreed).** The first design was a 12-key pad. It is now a separate [0 to F keypad board](README.md#keypad).
- **Every export, wipe and CA signature needs a press of APPROVE,** after the screen shows what will happen.
- The box answers one port at a time, and logs which port a command came from.

## Serial

The jack copies [Cisco's console pinout](https://www.cisco.com/c/en/us/support/docs/routers/7000-series-routers/12223-14.html), so the usual blue cable works:

| Pin | Signal at the box |
| --- | --- |
| 3 | Transmit |
| 6 | Receive |
| 4, 5 | Ground |
| 2, 7 | DTR and DSR, joined together |
| 1, 8 | CTS and RTS, joined together. Cisco's console doesn't use them |

- **Low profile:** I read "Lenovo low profile" as the slim, sunk jack used in thin laptops. JLCPCB lists some but had none in stock, so the board uses an ordinary 12.7 mm jack.
- **Signal levels:** real RS-232, through a MAX3232 (US$1.11, 23,507 in stock at JLCPCB).
- **Label it CONSOLE** and add surge protection. Someone will plug it into a network switch.
- **USB-C to serial:** built into the PC's USB-C port in software. The RJ45 port still works if USB doesn't.
- **What the serial port may do:** take commands, requests and certificates, and send out status, certificates and logs. The PIN and approval still happen on the box.

## Sub CA on paper

**Printing out is easy.** The box sends a certificate or request as text to a serial receipt printer, with its SHA-256 fingerprint. A printer may need an adapter, because the Cisco pinout is made for a PC at the other end. Thermal paper fades, so use it to carry a certificate and not to archive one.

**Reading paper back in needs a scanner.** The simple way is a barcode scanner on the laptop, which passes the text on over serial. Size is the limit:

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

All of these work over serial. Where the table says PIN or APPROVE, the box waits for its own keys to be pressed.

## What has to be built

| Part | New work |
| --- | --- |
| Board | **Drawn.** 85 × 67 mm, 4 layers, with two sockets for plug-in security chips, and a separate 100 × 114 mm keypad board |
| Firmware | Self-repairing storage, keypad, screen, commands, serial, fast sessions, building certificates, and CA keys in the SE052F |
| Loader | Taking a waiting update from the 64 MB flash, in a loader area larger than today's 64 KB |
| Case | New |

"Everything" today means PKCS#11 HSM, PIV card and OpenPGP card. **FIDO2 security-key login isn't in our firmware.** Say so if you want it.

## Cost for 8

**About A$1,500 through JLCPCB or A$1,740 through PCBWay** for 8 boxes plus spares and the W72 daughter boards, with screens, shipping and GST, but no cases. The [README](README.md#price-8-boxes-plus-spares) has the breakdown.

## Order of work

1. Agree the design. **Done.**
2. Draw the circuit, lay out the board and make the factory files. **Done.**
3. Price them at JLCPCB and PCBWay. **Done, as worked-out prices.** A binding quote needs the files uploaded.
4. Get the firmware running on ST's NUCLEO-U5A5ZJ-Q board, before paying for boards. **Nothing in this project has run on real hardware yet.**
5. Order 10 assembled boards, and prove one or two before locking any.

## Not checked

- DigiKey's live stock, because its site blocks automatic checks. DigiKey figures here come from stored copies of its pages.
- Our own signing speed on a real chip.
- Usable room in the backup copies for keys and certificates together.
- How much room the certificate code needs.
