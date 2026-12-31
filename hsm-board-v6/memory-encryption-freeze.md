# Board family 6: the memory encryption freeze

31 December 2026. Tracked in [issue 34](https://github.com/ziggista/hsm-lol/issues/34). **From ST's documents and forum. Nothing here has run on a chip.**

## Summary

**We can't fix the freeze, but family 6 can avoid it completely.** It happens only when the chip's memory encryption unit (MCE) runs in block mode or fast block mode. The rule is never to switch either on.

| What is in outside memory | Protection | Uses the mode that freezes? |
| --- | --- | --- |
| Program code, written once at each start | MCE stream mode | No |
| Threshold-signing data, rewritten all the time | [Sealed by our software](sealed-pages.md), MCE off | No |
| Keys, PINs, everyday signing data | Never put there | No |

- **If stream mode fails on our board too, the program can run with the MCE off.** That loses very little, as [explained below](#what-stream-mode-is-worth), and the board needs no redesign.
- **Threshold signing still isn't ready.** The seal removes the freeze as an obstacle, but the signer needs [three other changes](sealed-pages.md#summary) first.

## Is there a fix from ST?

**None that I found.**

| Looked at | Result |
| --- | --- |
| [Forum thread 164163][thread], all 14 replies | No fix. Last word from ST staff: 9 April. A complete test project was posted on 5 October. Last post: 3 December, a user asking for news |
| [List of chip faults, ES0596][errata], revision 10, May 2026 | Not listed. Its only entry for the MCE is about another memory port |
| [ST's driver release notes][hal], up to 1.2.1 of October 2025 | No change for this. The freeze was reproduced on this version |

**It isn't proven to be a fault in the chip.** ST staff think a transfer on the internal bus never finishes, and said they can't yet conclude that it is a hardware fault. One of the users suspects the way the MCE holds back a write while it decrypts two reads, which the [reference manual][rm] describes. That is a guess.

### Settings that users tried

| Setting | Result |
| --- | --- |
| Fast block mode in place of block mode | Looked fixed in March. **Both teams later saw it freeze too** |
| AES in place of Noekeon | Freezes |
| Master key in place of a context key | Freezes |
| Memory marked shareable, so in effect uncached | Survives simple access, freezes under real work. 6 to 10 times slower |
| Caches off | Freezes |
| Slower processor and slower memory | Freezes |
| ST's workarounds for other known freezes | No help |
| **MCE stream mode** | **Works,** in one team's tests |
| **MCE off** | **Works,** for both teams |

Both teams used ST's STM32H7S78-DK board with a 16-line memory chip. Ours has 8 lines, so [test 1](architecture.md#tests) is still needed.

## Does the software seal solve it?

**Yes for the freeze, because the sealed area doesn't use the MCE at all.** It is also safer than a working block mode would be:

| Attack on the memory wires | Block mode, if it worked | Software seal |
| --- | --- | --- |
| Read the data | Stopped | Stopped |
| Change the data | Turns into noise, but isn't noticed | Refused |
| Put back an old copy | **Works** | Refused |

So the seal stays even if ST fixes block mode. Its cost is an estimated 0.6 seconds for a 3-of-5 signature.

## What stream mode is worth

**Stream mode is safe for the program in one sense only: it doesn't freeze, and nothing leaks if each place is written once.** It isn't protection against changes.

- Stream mode combines the data with a fixed pattern. Someone who knows the program can work out that pattern from what is on the wires.
- **Our firmware is public, so an attacker does know it.** With probes and equipment to drive the wires on a running box, they could put in code of their own choosing, not only flip single bits.
- The random key at each start doesn't stop this. It only makes the attacker read the memory before writing to it.

**So running with the MCE off is a fair fallback.** The program holds no secrets, and changes aren't stopped in either case. What does protect the box is the rule that code for PINs, approvals and keys runs inside the chip.

**A stronger answer, not designed yet:** keep the outside program in signed or sealed pieces, and copy each into the chip and check it before it runs. That would stop changed code, at a cost in speed and inside memory.

## Rules for the firmware

These are for whoever ports the loader. No family 6 firmware exists yet.

1. **Never set an MCE region to block or fast block mode,** not even for a moment. The build should fail if the code tries.
2. Use stream mode through MCE1, with the memory on XSPI1 as in the working test. MCE2 has no stream mode.
3. Cover the program area only. The sealed area has no MCE region.
4. Run any memory test **before** encryption is on. Clearing or testing the area through stream mode and then writing the program there uses the same pattern twice, and gives it away.
5. Make a new random key and nonce at every start, including restarts without a power cut. Never refill the area under the same key.
6. **Check that the chip has marked the key as valid.** If it hasn't, the MCE [silently passes data through unencrypted][rm].
7. After copying, in this order: write the data cache out and empty it, lock the area and the MCE settings against writing, **then** check the signature. Otherwise the check may read the cache and not the memory.
8. Leave the program area non-shareable. Shareable makes it 6 to 10 times slower.
9. Run the independent watchdog, so that a freeze restarts the box. I expect this to work, since the users' boards recovered after a reset, but nobody has reported trying it.

For the seal's AES unit: ST's own driver can write past the end of an output buffer whose size isn't a multiple of 4 bytes ([SA0076][sa0076], this chip's software 1.3.0 and earlier). Sealed pages are 4,096 bytes and tags 16, so they are safe. Other users of the unit must keep to that too.

## Still open

| Step | Needs hardware? |
| --- | --- |
| Program runs from stream mode for 24 hours ([test 1](architecture.md#tests)). If it fails, repeat with the MCE off | Yes |
| [Three changes](sealed-pages.md#summary) for the threshold signer | No, until the final timing test |
| Look again for news from ST before the loader is ported | No |

## Sources

Read on 31 December 2026. The forum thread was read in full, the others as excerpts.

- [ST forum thread 164163][thread]
- [ES0596][errata], revision 10
- [RM0477][rm], chapter 39
- [AN6088][an6088], revision 1: "this stream mode is only applicable to code"
- [Driver release notes][hal]
- [SA0076][sa0076], revision 1, June 2026

[thread]: https://community.st.com/stm32-mcus-products-25/stm32h7s-h7rs-xspi-deadlock-during-noekeon-block-encrypted-psram-access-164163
[errata]: https://www.st.com/resource/en/errata_sheet/es0596-stm32h7rxx7sxx-device-errata-stmicroelectronics.pdf
[rm]: https://www.st.com/resource/en/reference_manual/rm0477-stm32h7rx7sx-armbased-32bit-mcus-stmicroelectronics.pdf
[an6088]: https://www.st.com/resource/en/application_note/an6088-how-to-use-mce-for-encryptiondecryption-on-stm32-mcus-stmicroelectronics.pdf
[hal]: https://github.com/STMicroelectronics/stm32h7rsxx-hal-driver/blob/main/Release_Notes.html
[sa0076]: https://www.st.com/resource/en/security_advisory/sa0076-stm32cube-software-hal-cryp-driver-potential-issues-stmicroelectronics.pdf
