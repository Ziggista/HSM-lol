# Security chips with ML-DSA and ML-KEM: deep search

Searched 31 December 2026. This follows `pqc-chips-at-distributors.md` (30 December) and goes wider: TPMs, secure elements, smart cards, USB tokens, samples and development kits, and anything due by the end of January 2027.

Everything here comes from vendor pages, distributor pages and press items read on the day. Nothing was bought or tested. Prices and stock move.

The project prefers ML-DSA-87 and ML-KEM-1024, because ASD approves the smaller sizes only until 2030. Sizes are given for each chip.

## Short answer

> **Decision, 31 December 2026:** Ziggista has ruled out the ST TPM (ST33KTPM2X and its family) for "Large". None are to be bought. What this document says about that chip is kept as a record only.

1. **Nothing new goes on general sale by the end of January 2027.** The January dates found are certification steps (SEALSQ), not shop listings.
2. **Only one separate security chip with ML-DSA-87 and ML-KEM-1024 in the chip can be bought singly from a distributor today: the NXP MCX W72**, which board version 4 already uses. That hasn't changed.
3. **The most promising new find is ST's ST33KTPM2X TPM.** It is in stock in Australia at A$6.04 for one, in the same 32-pad package as the TPM position board version 3 had. ST says it can be upgraded by firmware to ML-DSA-44/65/87 and ML-KEM-512/768/1024, and a partner company (EnactTrust) said on 18 December 2026 that it can now deliver that update. The catch is that ST's own data sheets still describe the older firmware, and how one person gets the update is not confirmed.
4. **A finished USB token with every size can be bought today: Feitian ePass2003 PQC, US$99 delivered.** It is a token, not a chip for the board.
5. Everything else is samples by enquiry, a beta programme, or not buyable by a person.

## Table

"In chip" means the private key is made and used inside the chip. Backup means a way to get the same key into a second chip.

| Chip or product | ML-DSA | ML-KEM | Link and package | Buy today, one or a few | NDA or sign-in | Key backup |
|---|---|---|---|---|---|---|
| NXP MCX W72 (MCXW727A/C/D) | 65, 87 shown; 44 defined | 1024 shown | Own microcontroller, 48-pad HVQFN, talks to the host over SPI, I2C or UART with our firmware | Yes. DigiKey US$8.11 to US$8.60, in stock | No | None shown. Keys are blobs tied to that one chip |
| ST ST33KTPM2X (TPM) | 44, 65, 87 after firmware update | 512, 768, 1024 after firmware update | SPI or I2C, UFQFPN32 5 x 5 mm | Chip yes: element14 Australia A$6.04, 2,238 worldwide, minimum 1. The post-quantum firmware: route not confirmed | Firmware comes through EnactTrust or ST sales | The TPM standard lets a key be copied to a second TPM if it was made copyable. Not confirmed for this chip |
| ST ST33KTPMXQ (TPM, new) | Ships with them | Ships with them | Same family | No. Described as upcoming, no listing found | Unknown | As above |
| Feitian ePass2003 PQC (USB-C token) | 44, 65, 87 | 512, 768, 1024 | USB token | Yes. US$99 with shipping, Feitian's own store | No | Not stated |
| Microchip MEC1753B | Yes, sizes not published | Yes, sizes not published | Embedded controller, BGA only | Yes. DigiKey US$9.54 | Data sheet behind sign-in | Unknown |
| Baochip-1x (CrossBar Daric) | 44, 65, 87 | 512, 768, 1024 | Microcontroller. Dabao board US$12 at Crowd Supply; bare chips in reels of 250 | Board yes | No | It is a microcontroller, so keys are whatever our code makes them |
| SEALSQ QVault TPM 185 | Required by its data sheet, sizes per the TPM standard | Same | SPI or I2C, QFN32 | No. Engineering samples by enquiry | Enquiry | As for TPMs |
| SEALSQ QS7001 | "Dilithium 2" listed, which is ML-DSA-44 level | 512, 768, 1024 | Secure microcontroller | No. Kit by contact form | Enquiry | Unknown |
| SEALSQ VaultIC409 | 44, 65, 87 | 512, 768, 1024 | SPI secure element | No. Samples in the second quarter of 2027 | Enquiry | Unknown |
| Infineon OPTIGA TPM SLB 9678 | Per the TPM standard; chip sizes not confirmed | Same | SPI or I2C, same pins as SLB 9672 and 9673 | No. Samples to manufacturers; Infineon says 2027 | Early access through EnactTrust | As for TPMs |
| Nuvoton NPCT8xx (TPM) | Yes, sizes not found | Yes | Same pins as NPCT75x | No. Samples, no shop route found | Enquiry | As for TPMs |
| Microchip TS1800-TFLX | Yes | Yes | Not published | No. "Future product", contact sales | Yes | Unknown |
| Goodix GSE30 | 87 | 1024 | Secure element, announced 7 December 2026 | No. No date given | Enquiry | Unknown |
| ICTK G5N and G5Q (Korea) | Yes, sizes not found | Yes | I2C or SPI, 1.8 to 3.3 V | Direct or through agents; evaluation kit mentioned, no price | Enquiry | Unknown |
| Samsung S3SSE2A | Yes | Yes | Phone secure element | No. Samples to manufacturers | Yes | Unknown |
| NXP JCOP 10.x on NSN4XX2M0 | 44, 65, 87 | 512, 768, 1024 | Phone secure element with NFC | No | Yes | Unknown |
| jNet Javelin OS-PQC cards | 44, 65, 87 | Not stated | Smart card on Infineon SLC27 | Kit of 3 cards for "qualified partners" | Enquiry | Unknown |
| YubiKey post-quantum beta | Yes | Yes | USB key | By application since 3 November 2026 | Application | Unknown |
| Dyber QuantaSE | 44, 65, 87 claimed | 512, 768, 1024 claimed | I2C or SPI, QFN-20 | Claims "shipping", email only | Unknown | Unknown |

## The ones worth a closer look

### ST33KTPM2X: cheap, in stock, fits the old TPM position

- element14 Australia lists ST33KTPM2X32DKJ1 at A$6.04 before GST for one (A$6.64 with), 2,238 in stock worldwide, 3 to 5 working days. The industrial version ST33KTPM2IWLBZB1 is A$7.38 but in a 24-ball package that is hard to solder by hand. ST's own store sells only in lots of 500.
- ST's brochure says the family is "designed to support" ML-KEM-512/768/1024 and ML-DSA-44/65/87 by firmware upgrade. The update itself is signed with LMS, a post-quantum signature.
- EnactTrust wrote on 18 December 2026 that its TPM Updater can upgrade ST33KTPM2X chips already in the field to the new TPM standard (version 1.85) with the post-quantum algorithms.
- wolfTPM, the open-source library, already has the new commands and sizes.

Compromises and unknowns:

- ST's own product page and data sheet still describe the older standard (1.59), and an independent tracking list still marks the chip "not supported". The only source saying the upgrade is available today is EnactTrust, which sells the update service.
- Whether one person with eight boards can get that firmware, and at what price, is not known. It needs an email to EnactTrust or ST.
- A chip bought today does no ML-DSA until it is upgraded.
- Added later on 31 December 2026: EnactTrust's updater is priced by volume for companies (a starting figure of US$10,000 was read from its pricing page in another lookup). Its free GitHub tool shows only an Infineon update in its example. So treat the upgrade as out of reach for now, and buy two or three chips to prove the board, not sixteen.
- TPM signing is slow next to the main chip, and a TPM's ML-DSA key is used through TPM commands, not PKCS#11 directly, so the firmware would need a TPM driver.
- Key backup would be the TPM standard's "duplicate to another TPM" route. The standard covers it for the new key types; whether ST's firmware allows it is unchecked.

### Feitian ePass2003 PQC: the only finished device with every size

US$99 with shipping in Feitian's store, add to cart, no enquiry. All three sizes of both algorithms. Feitian says "FIPS 140-3 level 3 compliant", which is a claim, not a certificate that was found. What PC software it needs and whether keys can be backed up are not stated. It would be a bench reference to test our PKCS#11 and certificate work against, not a part for the board.

### NXP MCX W72: still the only one proven on paper for 87 and 1024

No change from the earlier report. NXP's December software release (26.12, published 21 December 2026) added ML-DSA to two other NXP chip families through a different security block. Run-time post-quantum support for the MCX N "T" chips had been promised for this release; the release notes read don't show it for that family, so treat it as not yet there.

### Baochip-1x: validated algorithms, but not a secure element

Its ML-DSA and ML-KEM got a US algorithm validation certificate (A9051, 28 September 2026), and a Dabao board is US$12. An earlier note for this project records that its hardware key slots are marked "do not use" because of a hardware bug. It is a second microcontroller, so it adds no more protection for a key than the main chip does.

### Dyber QuantaSE: treat with caution

The page says "shipping" and lists a part for ML-KEM-1024 with ML-DSA-87 and a kit of five. The same company's compliance page says documents are "coming soon" and mentions first-silicon testing as pending. No distributor, price, data sheet or independent mention was found. I would not plan a board around it.

## Earlier dead ends, rechecked

| Chip | Then | Now |
|---|---|---|
| SEALSQ QVault TPM 185 | Not at distributors | Same. Data sheet part numbers still "TBD". Engineering samples by enquiry. SEALSQ targets TPM standard certification in May 2027 |
| SEALSQ QS7001 | Not at distributors | Same. Site audits for its certification in January 2027, and a test report for the fully post-quantum version 2 also January 2027. Software kit opened to everyone in December 2026, but the chip still needs an enquiry |
| Infineon SLB 9678 | Due 2027 | Samples exist and were shown signing with ML-DSA over I2C. Still no distributor listing. Mouser Australia returns nothing for it |
| Microchip TS1800 | Unknown | "Future product", contact sales. The related TS500 is in production but only checks ML-DSA signatures, it doesn't make them |

## Due within a month

Nothing found goes on open sale by the end of January 2027. What is dated:

- SEALSQ: certification audits and a test report in January 2027. Neither puts a chip in a shop.
- ST33KTPMXQ: "upcoming", no date.
- Infineon SLB 9678: "2027", no month.

## What this could mean for "Large"

My recommendation was to put the 32-pad TPM position back on "Large" and leave it empty or fit an ST33KTPM2X. With the ST chip ruled out, the position (now a plug-in daughter board) stays empty until a SEALSQ or Infineon chip can be had. It costs about A$6 a board and two or three of the seven free pins (I2C can be shared). The same position is expected to take the SEALSQ QVault TPM 185 and the Infineon SLB 9678 when they reach shops, though the pin match should be checked against each data sheet before layout. That gives a place for an in-chip ML-DSA-87 key without betting on one vendor.

Compromises:

- The post-quantum part depends on firmware that may not be obtainable by a person yet. Until then the position does ordinary TPM work only.
- It is one more chip, against the stated wish to keep parts down on "Large".
- The MCX W72 remains the only path that works today on public information, and its keys can't be backed up.

Before deciding, one email to EnactTrust (and one to ST) would settle whether the firmware can be had for a handful of chips.

## Not checked

- DigiKey and Mouser stock for the ST33KTPM2X (Mouser timed out; DigiKey shows a bot check).
- The pin-for-pin match between ST33KTPM2X, QVault TPM 185 and SLB 9678.
- Feitian's PC software and whether its keys can be exported or backed up.
- Chinese-market parts (Nations Technologies, C*Core, Sansec) beyond finding no small-quantity route.
- Whether any of these chips does threshold or split-key signing. None mentions it.

## Sources

- element14 Australia search "ST33KTPM", read 31 December 2026
- ST brochure "STSAFE for authentication and embedded security"; ST33KTPM2X and ST33KTPM2I data briefs
- EnactTrust blog, "EnactTrust works with STMicroelectronics TPMs to bring post-quantum cryptography to devices in the field", 18 December 2026
- Post-Quantum Cryptography Alliance readiness tracking list for TPMs
- wolfTPM manual, sections on version 1.85
- Feitian store page for ePass2003 PQC
- NXP MCUXpresso SDK 26.12.00 release notes and the `ele_pqc` example page
- SEALSQ data sheets, filings and December 2026 business update
- Infineon, Nuvoton, Microchip, Goodix, ICTK, Samsung, Dyber, jNet, Yubico and Crowd Supply pages
