# From a blank board to a working CA

Two flows for board version 6 ("family 6, ball version"), from a new, empty board to a certificate authority, with the chip that does each step. As of 2 January 2027.

**No board has been built.** The steps ran on [emulated boards](#what-was-tried). Use test keys only: nobody has locked a real chip yet.

- [Which chip does what](#which-chip-does-what)
- [Blank board to offline root CA](#blank-board-to-offline-root-ca)
- [Blank board to intermediate CA in OpenBao](#blank-board-to-intermediate-ca-in-openbao)
- [What if: an ST TPM in place of the W72](#what-if-an-st-tpm-in-place-of-the-w72), with [what it must support](#what-the-chip-must-support) and [the cost](#the-cost)
- [Other chips, and whether they can be bought](#other-chips-and-whether-they-can-be-bought)

## Which chip does what

| Chip | Part | Its job in these flows | Sees a private key? |
| --- | --- | --- | --- |
| **U1, main chip** | STM32H7S3L8H6H | Runs everything. **Makes every CA key and every ML-DSA-87 signature,** and checks its own firmware at each start | **Yes,** while it works with it |
| **U6, secure chip** | NXP SE052F | Checks the PINs, counts wrong tries, and holds one half of what unlocks the key store. It can't do ML-DSA | No |
| **U7, flash** | W25Q512, 64 MB | Firmware, and the encrypted key store | Encrypted only |
| **U3 and U4, backups** | M95P32, 4 MB each | A copy of both. Switch 8 locks them | Encrypted only |
| **U13, working memory** | APS256XX, 32 MB | Holds the running program. U1 checks each piece before using it | No |
| **U10, W72** | NXP MCX W72 | **Nothing yet.** It is meant to sign for an issuing CA later. Our firmware doesn't talk to it | No |
| U8 | CH340C | The `SERIAL USB` port, which loads the first firmware | No |
| U12 | TCA9555 | Lights and some switches | No |
| U2 and U14 | TLV62569, TLV702 | 3.3 V and 1.8 V | No |

## Blank board to offline root CA

![Blank version 6 board to offline root CA, chip by chip](16-blank-to-root.drawio.svg)

```sh
load-test.bat                                               # 1. the factory test
python3 stm32h7/image.py new-key owner                      # 2. once. Keep owner.seed safe
python3 tools/python/first_load.py loader-h7 hsm.bin        #    your own build of both
mldsa-ca.py set-up                                          # 3.
mldsa-ca.py status                                          #    must say "guards the PINs and keys"
mldsa-ca.py split --threshold 2 --holder alice.pub --holder bob.pub --holder carol.pub
mldsa-ca.py keygen --key 1 --pub root.pub                   # 4.
mldsa-ca.py root   --key 1 --cn "Lab Root" --out root.pem
mldsa-ca.py backup --key 1 --out key1.wrapped               # 5.
mldsa-ca.py crl    --key 1 --ca root.pem --days 180 --out root-1.crl
```

- **Details:** [factory test](../hsm-board-v6/ball/factory-test.md), [building and loading](https://github.com/ziggista/hsm-lol/blob/firmware/docs/STM32H7.md#setting-up-a-new-board), [shares and restoring](README.md#9-backup-and-restore), [the root's files](README.md#4-offline-root-ca).
- **Build the loader with your own key.** The one in the repository accepts a test key that isn't secret.

## Blank board to intermediate CA in OpenBao

You need a root first, from the flow above. Parts 1 to 3 are the same.

![Blank version 6 board to intermediate CA in OpenBao, chip by chip](17-blank-to-openbao.drawio.svg)

The commands are in [drawing 6](README.md#6-attach-the-intermediate-to-openbao) for OpenBao and [drawing 5](README.md#5-certify-the-intermediate) for the root.

- **The server knows the PIN.** That is the price of running without a person. Anyone who controls the server can use the key while the box is plugged in. They can't copy it out.
- **To let the box unlock OpenBao's own storage too,** also make an ML-KEM-1024 key called `unseal`. U1 does that as well. It needs [our patched plugin](../openbao/README.md).

## What if: an ST TPM in place of the W72

**A comparison, not a plan.** It looks at ST's ST33KTPM2X, a TPM 2.0 security chip, with the firmware update that adds post-quantum algorithms. Version 6 has no place for it, so it needs a changed board.

![What changes with an ST33KTPM2X in place of the W72](18-with-st-tpm.drawio.svg)

**Taking the W72 off changes no step in either flow,** because it does nothing yet. What the TPM would change is where a CA key lives:

| | Today: key in U1 | W72, as planned | ST33KTPM2X with the update |
| --- | --- | --- | --- |
| Key is made and used in | The main chip, a general processor | The W72's security block | A dedicated security chip |
| ML-DSA | 87 | Our W72 firmware does 65. 87 is possible | 44, 65 and 87, [says ST][brochure] |
| ML-KEM | 1024 | 1024 | 512, 768 and 1024, [says ST][brochure] |
| Works as sold | Yes | Yes | **No.** [ST's data brief][brief] lists only classical algorithms |
| Who writes its firmware | We do | We do | ST. We would write a driver |
| 2 of 3 backup shares | **Yes** | No | No. The TPM standard can copy a key to a second TPM if it was made that way. Not checked for this chip |
| Suits | Root and issuing CA | Issuing CA only | Issuing CA. A root only if copying works |
| M-of-N signing, such as 3 of 5 | Yes | No | No |
| Certificates | None | None for our use | [FIPS 140-3, physical security level 3][fips], for the classical firmware. Not known for the update |

**What stays the same:** the PIN on the keys, the SE052F, the screen, `APPROVE`, and everything OpenBao and certificate users see. U1 would still decide *when* to sign, because a TPM can't see the button. So a broken U1 could ask for a signature, but could not steal the key.

**What is more work:** a new board layout, a TPM driver with an encrypted link, loading ST's update, and a wipe that also clears the TPM. [wolfTPM][wolf] already has the new commands, so the driver needn't start from nothing.

**A later idea, not worked out:** a TPM can also check PINs and hold secrets, so it might replace the SE052F too.

### What the chip must support

Australia's ASD and the US's NIST already settle the algorithms. Where they differ, we follow the stricter one.

| For | We need | Why | ST33KTPM2X |
| --- | --- | --- | --- |
| CA signatures | **ML-DSA-87** | [ASD][ism] approves 65 only until 2030, and never 44. [NIST][nist] approves all three | After the update, [says ST][brochure]. **To confirm** |
| Protecting keys | **ML-KEM-1024** | ASD approves 768 only until 2030, and never 512. NIST approves all three | After the update, says ST. **To confirm** |
| Hashes | **SHA-384 or SHA-512** | ASD stops approving SHA-256 after 2030. NIST has no end date | [Yes, as sold][brief] |
| Encryption, such as the link to U1 | **AES-256,** never in ECB mode | ASD stops approving AES-128 and AES-192 after 2030 | Yes, as sold |
| Older certificates, only while something still needs them | **P-384, or RSA of 3072 bits or more** | ASD approves neither after 2030. NIST deprecates both after 2028 and plans to disallow them after 2032 | Yes, as sold |
| Not for new keys | P-256 and Ed25519 | NIST deprecates them now and disallows them after 2027 | It has P-256. We wouldn't use it |

**A FIPS 140-3 certificate for the update isn't a must:** ASD prefers one for ML-DSA and ML-KEM, but doesn't require it.

### Open questions about the update

ST says the chip can be upgraded. EnactTrust [announced on 18 December 2026][enact] that it can deliver the update for this chip. Neither ASD nor NIST can answer these:

1. Does the update for this chip include ML-DSA-87 and ML-KEM-1024? The TPM standard lets a chip stop at the smaller sizes.
2. What does it cost for 10 to 20 chips, and can a hobby project get it?
3. Can it be loaded over SPI or I2C by our own main chip, without Linux?
4. Can a key be copied to a second TPM after the update?
5. How long does an ML-DSA-87 signature take?

### The cost

Shop prices read on 2 January 2027, before GST, with US$1 taken as A$1.54.

| A box | W72 | ST33KTPM2X | Saved |
| --- | --- | --- | --- |
| Chip, buying 6 for 5 boxes | A$14.99 | A$7.25 | **A$7.74** |
| Chip, each, buying 10 or more | A$10.83 | A$5.11 | **A$5.72** |
| The firmware update | None needed | **Not known** | |

- **The swap pays only if the update costs less than about A$6 to A$8 a box.** We don't know its cost yet.
- **Leaving the W72 off and fitting nothing saves the most now:** about A$15 of the roughly A$174 a box, and no working feature is lost. The place on the board can stay.
- **Not counted:** the new layout and our time. Fitting costs should be much the same, because both chips have hidden pads.
- **So money isn't the reason to swap.** The reason would be a CA key that never enters a general processor.

Prices: W72 (MCXW727AMFTBT) at [DigiKey][dk], US$8.11 for one and US$7.03 for 10. TPM (ST33KTPM2X32DKJ1) at [element14 Australia][e14], A$6.04 for one and A$5.11 for 10, with 2,138 in stock.

## Other chips, and whether they can be bought

### To keep post-quantum keys in a security chip

"Meets our need" means ML-DSA-87 and ML-KEM-1024, [as above](#what-the-chip-must-support).

| Chip | Meets our need? | Can one person buy a few? | Read on |
| --- | --- | --- | --- |
| **NXP MCX W72** (on the board) | **Yes, the chip does.** Our firmware for it only does ML-DSA-65 so far | **Yes.** DigiKey, 1,290 in stock | 2 January |
| ST ST33KTPM2X | After the update, says ST. To confirm | **Chip yes, update not known** | 2 January |
| ST ST33KTPMXQ | Post-quantum built in. Sizes not confirmed | No listing found | 31 December |
| SEALSQ QVault TPM 185 | ML-DSA-87 yes. ML-KEM size not confirmed | No. Samples on request | 31 December |
| SEALSQ QS7001 | **No.** SEALSQ only lists the ML-DSA-44 level | No. Kit on request | 31 December |
| SEALSQ VaultIC409 | Yes, 87 and 1024 | No. Samples planned for April to June 2027 | 31 December |
| Infineon SLB 9678 | Post-quantum built in. Sizes not confirmed | No. Infineon says 2027. Nothing at Mouser | 2 January |
| Microchip MEC1753B | Sizes not published | **Yes.** DigiKey, US$9.54, 260 in stock. Its data sheet needs a sign-in, and it's made for laptops | 2 January |

The TPMs are expected to share ST's 32-pad package, so one place on a board might take any of them. Their pins need checking against each data sheet first.

### To keep the whole program inside the main chip

Version 6's program runs from U13, outside the main chip, where someone with probes could read it. These have enough memory inside. They are [research for a version 7](../hsm-board-v7/README.md), with no board drawn.

| Chip | Memory / flash inside | In stock | Price for 10 |
| --- | --- | --- | --- |
| **ST STM32H5F5ZJT6**, the front runner | 1.5 / 4 MB | **None.** Mouser expects 267 in March | US$12.25 |
| ST STM32U5A9ZJT6Q | 2.5 / 4 MB | **Yes.** 3,031 at Mouser. Slower, 160 MHz | US$17.49 |
| Ambiq Apollo510 | 3.75 / 4 MB | **Yes.** 3,848 at Mouser. Needs a dearer board and all new drivers | US$14.76 |
| Renesas RA8M2, 224 balls | 2 / 1 MB | 165 at Mouser, but an early version without secure start-up | US$19.37 |

Read on 2 January 2027. **None of these four does ML-DSA in hardware,** so they solve the memory problem and not the key problem.

## What was tried

| Part | Tried on | Result |
| --- | --- | --- |
| Loading a blank board | A model of the whole board, with the real loader and firmware (`stm32h7/tests/test_first_load.py`, on the `firmware` branch) | 5 of 5 passed |
| Set-up, shares, root, backup, revocation list, intermediate, PIN from the PC | Two emulated version 6 boards with the real firmware and `mldsa-ca.py` ([script](play/from_blank.py)) | All worked. No PIN was on the USB link until the PC was allowed to send it |
| OpenBao | An emulated older board ([guide](../openbao/README.md)) | Passed on 31 December. Not repeated on version 6 |
| A real board, USB, the SE052F itself, a person pressing `APPROVE` | Nothing | **Not tried** |
| Anything with an ST TPM | Nothing | **Not tried.** From documents only |

[brochure]: https://www.st.com/resource/en/brochure/stsafe-brochure.pdf
[ism]: https://www.cyber.gov.au/business-government/asds-cyber-security-frameworks/ism/cyber-security-guidelines/guidelines-for-cryptography
[nist]: https://csrc.nist.gov/projects/crypto-transitions
[brief]: https://www.st.com/resource/en/data_brief/st33ktpm2x.pdf
[fips]: https://csrc.nist.gov/projects/cryptographic-module-validation-program/certificate/5570
[wolf]: https://www.wolfssl.com/documentation/manuals/wolftpm/post-quantum.html
[enact]: https://enacttrust.com/blog/st33ktpm-pqc-field-updates
[dk]: https://www.digikey.com/en/products/result?keywords=MCXW727AMFTBT
[e14]: https://au.element14.com/search?st=ST33KTPM2X32DKJ1
