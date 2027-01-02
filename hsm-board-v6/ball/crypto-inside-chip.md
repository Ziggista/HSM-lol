# Ball board: can the crypto run where probes can't reach?

**Built on 2027-01-01.** The [firmware's guide](https://github.com/Ziggista/HSM-lol/blob/firmware/docs/STM32H7.md#the-program-runs-inside-the-chip) says how it works. It runs on the emulated chip and on the model of the board, never on a real chip. The rest of this page is the paper check from before, with [what came out differently](#what-came-out-differently). The opposite choice, running straight from the outside memory, has [its own paper study](program-outside-option.md).

**Question:** can the crypto code be loaded before the outside working memory is set up, and then run protected?

**Short answer:** yes for a chosen core, no for everything. The way is not to encrypt it in the outside memory, but to keep it out of that memory: the loader copies it into memory inside the chip (ITCM) and it runs there. Inside the chip it needs no encryption. The post-quantum core fits today with no chip setting changed. All crypto does not fit, and the whole program never will.

## What came out differently

| On paper | Built |
| --- | --- |
| Only the crypto and the decisions inside (options A to C) | **The whole program,** cut after the linker into about 300 pieces of up to 4 KB. Carving out one algorithm wasn't easier than cutting everything |
| ITCM at 192 KB, and further if the numbers allow | 192 KB is the chip's most. Pieces make its size matter less: about 110 KB is a core that stays, 75 KB is where pieces take turns, and 8 KB holds checked constants |
| Trusted core, other code without rights | Not built. It was meant against changed code outside, and that can't run any more. It would still help against mistakes in our own code |
| Nothing about constants | They are closed to the processor too, and served from checked copies |
| The program uses all 456 KB of main memory | The chip comes with 72 KB of it taken by error correction. That setting has to be changed as well, which nobody had noticed |
| RSA is the main risk | It was the linker's output: the compiler's "outlining" makes functions that can't be cut apart. It is off, which costs about 15 KB |

Pieces fetched on the emulated chip: about 110 at a start, 160 for the first set-up, 60 for an ML-DSA-87 signature (130 KB).

## Why not encrypt it in the outside memory

| Mode of ST's memory encryption (MCE) | State | Source |
| --- | --- | --- |
| Block, fast block | Freezes the chip on outside RAM. Two users report it, ST has not confirmed a cause or a fix | [ST forum thread][thread] |
| Stream | Reported to work. ST: "not adequate for encrypting a RAM region", and no protection "against bit-flip attacks" | [ST MCE training][mce], [AN6088][an6088], [AN6062][an6062] |

Our code is written once per start and then only read, which is the one case stream mode is meant for. It still gains nothing: the firmware is public, so what is on the wires XOR the known program gives the keystream, and then any change can be made to look right. (Inferred from how counter mode works, not tried.) Hiding public code is worth nothing; stopping changes is what matters, and stream mode doesn't.

## What the program needs, measured

Closed-chip build (`all-modules,serial-cli`) of branch `firmware` at `a7bac82`, sizes from the linked file:

| Part | Size | Where now |
| --- | --- | --- |
| Code | 629 KB | Outside working memory |
| Fixed data | 202 KB | Outside working memory |
| Variables | 285 KB of 296 KB | Inside (AXI memory) |
| Stack reserve | 160 KB | Inside (AXI memory) |
| **All of it** | **1,276 KB** | |
| Memory inside the chip | 620 KB | [DS14359][ds] |

So the whole program can't move inside: it is twice too big.

Free inside today:

| Memory | Free | Note |
| --- | --- | --- |
| ITCM, made for code | 64 KB | Unused. The firmware closes address zero, where it sits |
| DTCM | 64 KB | Unused |
| AHB memory | 32 KB | Unused |
| AXI memory | 11 KB | Slack after variables |

Crypto code by part, from symbol names. The build merges libraries, so these are lower bounds:

| Part | Code |
| --- | --- |
| ML-DSA and ML-KEM core | 37 KB |
| SHA-2, SHA-3 glue, AES | 32 KB |
| Elliptic curves | 31 KB |
| RSA and big numbers | 81 KB |
| M-of-N signing | 101 KB (184 KB with its share of merged code, per the guide) |

## Options

| | Option | Fits | Cost |
| --- | --- | --- | --- |
| A | **Post-quantum core in the 64 KB ITCM** | ML-DSA-87, ML-KEM-1024, their hashing, key unwrapping: about 40 to 60 KB | Loader change, link map, memory protection. No chip setting |
| B | Grow ITCM to 128 or 192 KB by option byte | 128 KB: adds curves and hashes. 192 KB: adds RSA, tight | Takes 64 or 128 KB from AXI memory. 64 KB of variables can move to DTCM. 192 KB also needs about 21 KB trimmed from stack or heap. An option byte change on every chip |
| C | Checked overlays: one algorithm at a time copied inside and hash-checked | Everything, M-of-N too, in turn | The most work. Code must be built to load at one fixed place. Slower at each switch |
| D | Stream encryption on the code window | Everything | Small, but stops no change (above) |
| E | Leave as is | | Accepted today |

The ITCM sizes and option bytes are from [RM0477][rm] and [ST's RAM training][ram].

**Recommended: A now, B if A proves itself, C only if M-of-N must be inside.** A is also what the specification's row M6 asks for ("code that decides about PINs, approvals and keys runs inside the chip"), which isn't built.

## What has to come with it

Moving code inside is not enough alone. Changed code outside could still read the keys, which are variables inside the chip that all code can reach today. So:

1. **The inside core runs privileged, the rest unprivileged**, and memory protection closes the key memory and the SE052F link to the rest. The Cortex-M7 has no TrustZone, only this split.
2. **The loader checks the core where it will run.** Today it checks the copy in the outside memory, and someone on the wires could swap it after the check. A copy inside can't be swapped.
3. **PIN checks and the APPROVE press are decided inside**, or changed code outside just asks the core to sign.

"Before the outside RAM is set up" is possible but not needed: the loader reads the flash itself and needs no working memory for the core. Order doesn't add safety; where the code sits does.

## What stays open even then

- Changed code outside can still misuse an unlocked box for as long as its owner approves. It can't take keys away.
- What the screen shows is drawn by code outside, unless that moves in too.
- The wires show which code and fixed data the chip fetches. Code that looks up tables by a secret value would leak. Ours is meant to be constant-time; not checked here.
- Variables outside the core, such as the APDU buffers, stay readable by outside code. They hold no keys.

## Work breakdown

Asked for on 2027-01-01: build it, test it on V100, aim for a 192 KB code memory and more if the measurements allow. All of it runs on the emulated board and the model of the whole board first; no real chip exists yet.

| | Piece of work | Result | Needs |
| --- | --- | --- | --- |
| 1 | **Measure and map.** Peak stack and heap use for each kind of operation on the emulated board. Then a memory map with ITCM at 192 KB (option byte `ITCM_AXI_SHARE`), variables moved to DTCM and AHB memory, and whatever the measurements free beyond that. The model learns ITCM, DTCM and the option byte | Numbers, the map, and the answer to "how far past 192 KB" | Nothing |
| 2 | **Privilege split.** The core runs privileged, everything else unprivileged. Memory protection closes the key memory and the SE052F link to the rest. One gate for calls into the core | Changed code outside can't read keys; a test proves it | 1 |
| 3 | **Core inside.** The loader copies the core from flash into ITCM and checks it there, before the working memory is set up. Core: ML-DSA, ML-KEM, hashing, key handling, PIN and APPROVE decisions (specification row M6) | Start-up with the core inside, on the model | 1, 2 |
| 4 | **Carve one piece.** RSA built as a piece of its own for the work area's address, calling only the core. Hashes of pieces in the signed image (`image.py`) | Shows whether the merged build can be carved at all. The main risk, so start early | 1 |
| 5 | **Switcher.** Copies a piece inside, hashes it, runs it only if it matches. Then the other pieces: curves, M-of-N (in two parts if it must) | Every crypto operation runs inside; a changed outside copy is refused | 2, 3, 4 |
| 6 | **Tests and papers.** Tamper tests on the model, the whole test set in parallel on V100, guide and specification brought up to date, compromises listed | Ready for a real board | 3, 5 |

1 comes first. 2 and 4 can run side by side after it.

## Proven and inferred

| Claim | Standing |
| --- | --- |
| Program and memory sizes | Measured on a build, not on a chip |
| Chip memory sizes, ITCM growth by option byte | Read in ST's documents |
| Block mode freezes | Read: two users' reports, ST unconfirmed |
| Stream mode unsuited to RAM, no tamper protection | Read in ST's documents |
| Stream mode gains nothing for public code | Inferred |
| The loader can fill ITCM and start code there | Inferred. ITCM is ordinary memory for the processor; our code has never used it |
| 40 to 60 KB for the post-quantum core | Inferred from symbols. A real split may pull in more |
| Privilege split works with our async runtime and USB stack | Inferred, unproven, the main risk |
| Core runs faster inside than from 50 MHz outside memory | Inferred |
| Anything on a real chip | Nothing |

[thread]: https://community.st.com/stm32-mcus-products-25/stm32h7s-h7rs-xspi-deadlock-during-noekeon-block-encrypted-psram-access-164163
[mce]: https://www.st.com/content/ccc/resource/training/technical/product_training/group1/e1/22/45/c1/53/9e/45/b3/stm32h7rs-security-memory-cipher-engine-mce/files/stm32h7rs-security-memory-cipher-engine-mce.pdf/jcr:content/translations/en.stm32h7rs-security-memory-cipher-engine-mce.pdf
[an6088]: https://www.st.com/resource/en/application_note/an6088-how-to-use-mce-for-encryptiondecryption-on-stm32-mcus-stmicroelectronics.pdf
[an6062]: https://www.st.com/resource/en/application_note/an6062-introduction-to-stm32h7rx7sx-system-architecture-and-performance-stmicroelectronics.pdf
[ds]: https://www.st.com/resource/en/datasheet/stm32h7s3v8.pdf
[rm]: https://www.st.com/resource/en/reference_manual/rm0477-stm32h7rx7sx-armbased-32bit-mcus-stmicroelectronics.pdf
[ram]: https://www.st.com/content/ccc/resource/training/technical/product_training/group1/38/be/04/63/df/48/4e/fa/stm32h7rs-system-ram-configuration-ramcfg/files/stm32h7rs-system-ram-configuration-ramcfg.pdf/jcr%3Acontent/translations/en.stm32h7rs-system-ram-configuration-ramcfg.pdf
