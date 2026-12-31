# Board family 6: sealed memory pages for threshold signing

Version 0.1, 31 December 2026. **A design with a prototype. The prototype runs on a PC. Nothing has run on the STM32H7S3, and the signer's code still has to be changed before it can.**

It answers an open point in the [family 6 architecture](architecture.md#the-freeze) (in [PR 27](https://github.com/ziggista/hsm-lol/pull/27) until that is merged). Threshold signing needs more memory than the chip has, and the chip's own encryption of outside memory freezes in the only mode that allows rewriting.

## Summary

**The scheme works. With 64 KB open inside the chip, a real 3-of-5 ML-DSA-87 signer gave exactly the same answers as with ordinary memory.** Every page that was changed, swapped or replaced by an older copy was refused, and the step gave nothing out.

| Question | Answer |
| --- | --- |
| How is a page protected? | AES-256-GCM, 4 KB at a time, under a key made for one session |
| Where does the key come from? | The firmware's random generator. It is never stored, so it isn't tied to the chip's hidden key or the SE052F |
| What stops an old copy? | A 4-byte write number for each page, kept inside the chip |
| Does it need a counter in the SE052F? | **No.** See [below](#counters-in-the-se052f) |
| What does it cost in time? | About 0.6 seconds for a 3-of-5 signature, using the chip's AES unit. The signing itself takes about 13. Both are estimates |
| Is threshold signing ready for family 6? | **No.** Three things are in the way |

**What is in the way**

1. **The chip can't fetch pages by itself.** Its core has no address translation. The PC test relies on the PC's. On the chip, the signer's code must ask for each page, so the library's vector code has to be rewritten around that. This is the largest piece of work left.
2. **The stack is too small for two steps.** Loading a share uses 810 KB of stack and the last step of making a key 548 KB. The chip has 128 KB. Sealed pages don't help with stack. See [stack](#stack).
3. **The memory plan is about 20 KB short.** The architecture's main memory is full to the last KB, and it doesn't count this scheme's page table or the signer's small blocks. See [room inside](#room-inside-the-chip).

**Keep this seal even if ST fixes the freeze.** The architecture says it could then go. I advise against that: ST's block mode is [plain AES with a key for each address][an6088], so an old copy still decrypts as if it were the current one. For program code that is a known risk. For a signer's one-time values it could expose the key share.

## What it protects against

Someone with probes on the memory wires of a running box, who can read and change everything in the outside memory.

| They try to | Result |
| --- | --- |
| Read a page | They see noise |
| Change a page | Refused |
| Put another page in its place | Refused |
| Put back an older version of the same page | Refused |
| Put back pages from an earlier session, or after a restart | Refused. The key is new |
| Change a page while it is being checked | No effect. It is copied inside first, then checked there |

**It doesn't protect against**

- **Seeing which pages are used, and when.** For every step but the last, the order was the same with two different sets of keys, so it gave nothing away in that test. In the last step it differed. From reading the code, that follows which attempts are usable, which the signer sends out anyway. I didn't prove it.
- **Changes to the program in outside memory.** That is the architecture's own open risk, and it matters here too: changed code could read an open page.
- **Measuring the chip's power use.** ST rates the fast AES unit (CRYP) for speed, and only the slow one (SAES) as protected. Each key lives for one session, which limits what can be collected.
- **Debug access on an open chip.** Whoever can read the chip's memory can read the key.

## The scheme

### A page

| Part | Size | Where |
| --- | --- | --- |
| Encrypted data | 4,096 bytes | Outside |
| Check value (tag) | 16 bytes | Outside, after the data |
| Write number of the newest version | 4 bytes | **Inside** |

1,024 pages hold 4 MB. They take 4,112 KB outside, so the architecture's 4 MB area must grow by 16 KB, and 4 KB inside.

### Key

- 32 bytes from the firmware's random generator when a threshold step sequence begins: one for each signature, and one for each making of a key.
- It lives in the core's fast memory or the AES unit, and nowhere else.
- It is wiped at the end, on any refusal, on an abort, on a wipe and on a tamper signal. **From then on all 4 MB outside is noise,** so clearing it isn't needed for secrecy.

**Why not the chip's hidden key or the SE052F?** Nothing here has to survive a restart. A key that can't be made again is the simplest protection against old copies, and it also works on a box whose locks are unset.

### Nonce

AES-GCM breaks if one nonce is ever used twice under a key. The nonce is 12 bytes:

| Bytes | Content |
| --- | --- |
| 0 to 3 | Page number |
| 4 to 7 | Write number |
| 8 to 11 | `SPv1` |

- **One write number runs across all pages** and goes up before each sealing, so no nonce can repeat.
- It never wraps. After 4.3 billion writes the vault refuses to seal. One signature used about 2,300.

### Opening a page

1. Take the page's write number from inside. If it is 0, the page is empty: give zeros and read nothing.
2. Copy data and tag into the chip, reading each byte once.
3. Check the tag and decrypt, there.
4. **If the tag is wrong: wipe the page, the key and all open pages, and end the session.** Nothing opens again until a new session.

Old copies fail in step 3, because they were sealed under an earlier write number. No hash tree is needed, since the write numbers fit inside.

On the chip, compare the tag twice with a random pause, as the loader does with signatures, so that one glitch can't skip the check. The prototype checks once.

### Chip settings

| Setting | Value | Why |
| --- | --- | --- |
| Chip encryption for the sealed area | Off | Already sealed, and this is where it freezes |
| Memory protection | No code may run there, no caching | Old data in the cache could hide a change |
| AES unit | One user at a time | The key store uses it too. One page takes about 0.06 ms |

## How it covers the signer's memory

Everything of 512 bytes or more goes into sealed pages, secret or not. Public values count too: a signer that answers twice with the same one-time value and two different challenges gives away its share, so the challenge must not be changeable either.

For one signer, 3 of 5, ML-DSA-87, 35 attempts:

| What | Size | Secret? | Used in |
| --- | --- | --- | --- |
| One-time values (nonces) | 525 KB | **Yes, the most important** | Commit to sign |
| Their images, before and after masking | 280 KB each | Yes, until revealed | Commit |
| Masking streams, one for each signer | 90 KB each | Until opened | Commit, sign |
| Sum of all signers' values | 90 KB | No | Reveal, sign |
| Public matrix, two copies | 56 KB each | No | All |
| Pieces of the share, and their public images | 90 KB, 80 KB | Pieces: yes | All |
| Messages from the PC | up to about 90 KB | No | All |

The sizes are worked out from the code. The totals below are measured. **Messages from the PC must go straight into pages as they arrive over USB,** since the largest don't fit inside.

Kept inside: the key, the write numbers, blocks under 512 bytes (at most 15 KB together), and the stack.

## Results

One signer's whole part, from making the key to signing, run on a PC with a 64 KB window. Each answer matched the one given with ordinary memory.

| Step, 3 of 5, ML-DSA-87 | Sealed room | Pages sealed | Pages opened |
| --- | --- | --- | --- |
| Make the key, all steps | 573 KB | 417 | 747 |
| Load the share | 507 KB | 199 | 448 |
| Commit | 1,703 KB | 1,505 | 2,689 |
| Reveal | 1,259 KB | 106 | 136 |
| Sign | 1,743 KB | 527 | 1,486 |

| Other sizes | Most sealed room | Pages moved for a signature |
| --- | --- | --- |
| 2 of 3, ML-DSA-87 | 610 KB | 1,912 |
| 3 of 5, ML-DSA-87 | 1,743 KB | 7,096 |
| 3 of 5, ML-DSA-65 | 3,112 KB | 12,490 |

All fit in 4 MB. **ML-DSA-65 needs more room than ML-DSA-87,** because it takes 75 attempts instead of 35.

### Window size

Pages moved for one 3-of-5 ML-DSA-87 signature, from load to sign:

| Window | Pages moved |
| --- | --- |
| 32 KB | 20,419 |
| **64 KB, as planned** | **7,096** |
| 96 KB | 3,940 |
| 128 KB | 2,934 |

The PC test closes the page that came in first, because it can't see which was used last. Code written for the chip can choose better.

### One change to the signer

The library first makes 60 KB of random blocks for each one-time value, then reads them crosswise. That jumps through every page over and over. The [patch](sealed-pages/signer.patch) makes the blocks one at a time and puts them straight where they belong.

| 64 KB window | Before | After |
| --- | --- | --- |
| Pages moved in commit | 30,933 | 4,194 |
| Stack in commit, with less wiping | 130 KB | 48 KB |

The answers are the same to the byte, and the library's 287 own tests for the two changed parts pass. One of them had to be told the new size of the block that it watches. The library's separate checks for steady timing weren't run again.

### Time

**These are estimates. Nothing here was timed on the chip.**

| For one 4 KB page | Time | From |
| --- | --- | --- |
| Encrypt and check, chip's AES unit | 58 µs | [Oryx's measurement][oryx] on this chip family: 70.9 MB/s |
| Move over the memory wires | about 20 µs | 8 lines at 133 MHz, my sum |
| **Together** | **about 78 µs** | |
| Encrypt and check in software | about 1.6 ms | 947,000 instructions on an emulated Cortex-M7, taken at one for each clock step |

| Step, 3 of 5, ML-DSA-87 | The arithmetic | Sealing, AES unit | Sealing, software |
| --- | --- | --- | --- |
| Load | 0.7 s | 0.05 s | 1.0 s |
| Commit | 0.8 s | 0.33 s | 6.6 s |
| Reveal | under 0.1 s | 0.02 s | 0.4 s |
| Sign | 11.1 s | 0.16 s | 3.2 s |

- **The arithmetic decides, not the sealing.** Its times are instruction counts from an emulated Cortex-M33, taken at one instruction for each step at 600 MHz. The real chip could be faster or slower. Program code in outside memory will slow it down.
- Sign stays under the architecture's limit of 30 seconds if the chip needs no more than about 2.7 steps for each instruction.
- Use the AES unit. Software sealing also needs about 35 KB of code, though the whole test program is in that figure.

## Room inside the chip

| Needed | Size | In the architecture's plan? |
| --- | --- | --- |
| Window, 16 pages | 64 KB | Yes, main memory |
| Write numbers | 4 KB | **No** |
| Signer's small blocks | up to 15 KB | **No** |
| Stack for commit | 48 KB | Yes, the 128 KB fast data memory |

**The missing 19 KB:** main memory is planned full (147 + 64 + 53 = 264 KB). The fast data memory is the place to look, because everyday signing and threshold signing never run together. That works only once the stack problem is solved.

## Stack

| Step | Stack | Fits in 128 KB? |
| --- | --- | --- |
| Make the key, first to third step | 194 to 405 KB | **No** |
| Make the key, last step | 548 KB | **No** |
| Load the share | 810 KB | **No** |
| Commit, with the patch | 48 KB | Yes |
| Reveal, sign | 17 KB | Yes |

Measured on an emulated Cortex-M33, built for speed. **The signing steps fit. Loading and making a key don't.** From reading the code, the cause is the library's own ML-DSA-87, which holds whole matrices of 56 KB on the stack while it checks the signers' identity signatures.

**The fix I'd try first:** use the firmware's existing ML-DSA-87 code for those signatures, and put the group's tables in pages instead of on the stack. That is untested.

## Counters in the SE052F

**Sealed pages need none.** Nothing sealed outlives a restart, so there is no old state that a counter would have to catch.

The [SE052F design](https://github.com/ziggista/hsm-lol/pull/28) already covers what threshold signing does keep:

| Kept in flash | An old copy would | Covered by |
| --- | --- | --- |
| The share's seed and the key file | Bring back a deleted share | The key store's state number |
| How often key making was started (limit 16) | Let a cheat ask for more tries at influencing the key | The same, if the count is a key store entry |
| Approval of a message | | Nothing to keep: on the box it is a press of `APPROVE` during the session |

**So that design needs no new object.** The count of key makings should be written, and the state number raised, before the first message goes out. That is one key store change for each key, and none for a signature.

## Another way: calculate again instead of storing

The one-time values all follow from a 64-byte secret. A signer could keep only that inside, and make each value again when it signs.

| | Sealed pages | Make again |
| --- | --- | --- |
| Outside memory for one-time values | 525 KB | None |
| Extra time, 3 of 5 | about 0.02 s | up to 0.8 s, about one more commit |
| What an attacker on the wires gets | Noise | Nothing at all |

**I'd add this later, as a second layer.** It takes the most dangerous values off the wires for under a second. It doesn't replace sealing, because the rest still doesn't fit.

## What was tested

| Test | Result |
| --- | --- |
| Sealing code: every byte position changed, old copies, swapped pages, other sessions, number overflow, 20,000 random steps against plain memory, format compared with OpenSSL | 10 of 10 |
| Real signer, 3 sizes, 4 windows each | Same answers, 12 of 12 |
| Changed, old and swapped pages in 5 steps of the real signer | 15 of 15 refused, no answer given |
| Same pages in the same order with other keys | 8 of 9 steps. Sign differs, see [above](#what-it-protects-against) |
| Library's own tests with the patch | 287 of 287 |
| Sealing code on an emulated Cortex-M7, asking for pages itself | Works, a changed byte is refused |

**Not tested:** the chip, its AES unit, real memory, real speed, glitches and power measurement. The coordinator's part and the other signers ran without sealing, because each box is one signer.

Run it with [`sealed-pages/run.sh`](sealed-pages/README.md). The output is in [results.txt](sealed-pages/results.txt).

## Next steps

| Step | Needs hardware? |
| --- | --- |
| 1. Swap the identity signatures to the firmware's ML-DSA-87, and measure the stack again | No |
| 2. Rewrite the signer's vectors to ask for pages through `Window`, tested against this prototype's answers | No |
| 3. Driver for the chip's AES unit behind the `Cipher` part, compared with the software one | Yes |
| 4. Architecture's test 6: 3 of 5 on a board, each step under 30 s | Yes |

**Do step 1 first.** It is small, and it decides whether loading a share can fit at all. The scheme's own limits still apply: Rime isn't a standard or independently reviewed, and [patents may cover it](https://github.com/ziggista/hsm-lol/tree/claude/project-thread-up144y/threshold-mldsa#licences-and-patents).

## Sources

Read on 31 December 2026, as excerpts found by search.

- [How ST's memory encryption works, AN6088][an6088], Rev 1: block mode is AES in ECB form with a key for each address
- [ST data sheet DS14359](https://www.st.com/resource/en/datasheet/stm32h7s3l8.pdf), Rev 7, section 3.31.1: the two AES units
- [Oryx's speed figures for the STM32H7RS][oryx]
- Threshold signer: branch `claude/project-thread-up144y`, commit `5bbe8b6`

[an6088]: https://www.st.com/resource/en/application_note/an6088-how-to-use-mce-for-encryptiondecryption-on-stm32-mcus-stmicroelectronics.pdf
[oryx]: https://www.oryx-embedded.com/benchmark/st/crypto-stm32h7rs.html
