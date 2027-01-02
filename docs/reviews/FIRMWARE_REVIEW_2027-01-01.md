# Firmware review, 2027-01-01

Reviewed commit: `a7bac82` on `firmware`. All line numbers refer to it. Nothing has run on a real chip, and every finding below comes from reading the code, not from hardware.

The branch moved to `be79d53` (pull requests 53, 55 and 56) during the review. That tip was **not built or tested**. What was compared against it is noted at the end.

No firmware code was changed.

## Summary

- The ball board builds and all its tests pass.
- `tools/modules.py test` fails on every module combination, because of a fault in the test tool (cause proven below).
- The three things to fix before any board is closed or trusted: the pairing with the secure element (S1), the closing recipe (B2) and the MPU set-up at start (B1).

## Build and tests

Run on a 48-thread machine that also ran several virtual machines.

| What | Result |
| --- | --- |
| Ball board: build of loader, firmware, both emulator builds | OK |
| Ball board: `test_outside.py`, `test_whole.py`, `test_threshold.py` | 53 passed |
| Loader size | 41,000 of 49,152 bytes |
| Firmware size (`hsm-h7`) | 845,784 bytes of 1 MB |
| Format, unit, integration, Python tests and release builds for the RP2350 boards and STM32U5 | All passed (62 checks) |
| `tools/modules.py test`, unit tests | Passed in every combination |
| `tools/modules.py test`, emulated STM32U5 | **Failed in every combination**, two causes |

Not run: `pkcs11/tests/run.sh`, `test_sign_release.py`, `test_verify.py`, `tests/hw`, clippy, cargo-audit.

### Cause 1, proven: the terminal tests run against a build without the terminal

`tools/modules.py` builds the emulator with `--no-default-features` plus the module features. That drops `serial-cli`, a default feature of `stm32u5/emu`. The six tests in `stm32u5/tests/test_cli.py` then wait 60 s for a terminal that isn't there.

- With features `rsa,applet-piv`: 6 failed.
- With features `rsa,applet-piv,serial-cli`: 6 passed.

Fix: `test_cli.py` should skip when the build has no serial command line, or `modules.py` should add `serial-cli` to the emulator. `stm32u5/app` has no `serial-cli` feature, so this affects the tests, not a released STM32U5 image. `tools/modules.py` is unchanged on `be79d53`.

### Cause 2, load; mechanism not traced

The keypad tests in `test_keypad.py` also failed in the full run, with 14 jobs at once and a load of about 120. Typed PIN characters went missing ("Too short"). Run alone for `rsa+piv`, every keypad test passed. So load sets it off, but **why characters are lost has not been traced**. It could be the test harness or the firmware's key scanning, and it is worth finding out which.

## Findings

"Checked" means I read the code path again myself after a worker reported it. "Worker" means one reviewer traced it and I did not re-check it.

### High

**S1. A secure element with factory keys is handed the board's link keys.** Checked.
`firmware/src/storage/vouched.rs:135`, `secure_chip/se05x/mod.rs:429` and `:525`.
At every start, a chip that answers to the published keys and holds no state gets `make_ours()`. Nothing in the main chip records that pairing already happened. Someone with access to a set-up board could fit a blank SE052F, or an emulator of one, and power up once. The board sends its ENC, MAC and DEK keys protected only by the published factory keys. The attacker can then talk to the genuine chip, read the store key and root, and write an old root. Old memory images would be accepted: PIV and OpenPGP PIN tries return and deleted keys come back.
Fix: keep a one-time "paired" mark in internal flash, and after it never use the factory keys or call `make_ours`.

**B2. The closing recipe leaves out `OEM_PROVD` and `DBG_AUTH`.** Checked against ST's RM0477.
`stm32h7/hw/src/locks.rs`, `docs/STM32H7.md` (option byte table).
RM0477 defines `NVSTATE` = closed with `OEM_PROVD` other than `0xB4`, or with `DBG_AUTH` not set, as the *Provisioning* state. That state starts ST's bootloader, not the loader. Following the table gives a board that never starts. `DBG_AUTH` = `0x51` or `0x8A` also allows authenticated reopening of debug, which the check does not see.
Fix: require and document `OEM_PROVD` = `0xB4` and the intended `DBG_AUTH` (`0xB4` for no debug).

**B1. The loader doesn't clear the memory protection that ST's start code leaves on.** Premise checked, effect not certain.
`stm32h7/hw/src/mpu.rs:45`.
RM0477 says that on a closed chip the MPU is enabled when user firmware starts, and that the firmware should update or disable it. The loader writes only regions 0 to 2, and the firmware 3 to 5. Higher regions win, so a leftover region could block the external memory window or code run from SRAM, and the board would reset for ever. It could only appear after closing, which can't be undone. Which regions ST sets is not known.
Fix: disable the MPU and clear all eight regions first thing in the loader.

### Medium

**S2. A wipe can say `ALL KEYS WIPED` with the secure element untouched.** Checked.
`firmware/src/port/run.rs:385`, `port/zeroise.rs:275`.
If the SE052F has not answered since the start, `secure_chip_used` is false, so the report counts as complete. The store key and PIN secrets survive, and memory images copied earlier open again once the chip answers.
Fix: on the ball board, always require the secure chip.

**S3. Recovery tries only one older copy of the key store.** Checked.
`firmware/src/storage/vouched.rs:397`.
Only the highest root below the vouched number is loaded. If that one cannot load, an older usable one (for example on locked backups) is never tried. The standing becomes `Foreign`, and `Foreign` allows FORMAT without the SO-PIN (`vouched_store.rs`, `format_store`).
Fix: try candidates from newest to oldest until one loads.

**P1. Changing the user PIN to another length can spend a try.** Code checked; the host behaviour is not.
`protocol/sc_hsm/commands/change_pin.rs:61`.
With P1=00 the data `old||new` is split in the middle. A 6-digit old PIN and an 8-digit new one compare 7 bytes, answer "wrong PIN" and spend a try. Whether OpenSC sends this form was not checked.
Fix: keep the PIN length and split on it.

**P2. A new SO-PIN longer than 8 bytes blocks re-initialising.** Checked.
`change_pin.rs` accepts 6 to 16 bytes; `initialize.rs` accepts exactly 8.
Fix: require exactly 8 bytes for a new SO-PIN.

### Low to medium

**B3. The updater trusts the staging flash after checking it once.** Checked, and rated lower than the worker did.
`u5boot/src/outside.rs:168`.
`good()` verifies the waiting image, then `put()` reads it again for each memory and compares against that same reading. A single random read error spoils one copy only, which the others cover. A staging area that turns bad, or an altered flash, after the check can spoil all three.
Fix: verify the signature of slot A before writing B and the flash.

**S4. Repairing the only good copy may destroy it on a power cut.** Worker, plausible only.
`storage/vouched.rs`, `recheck` and `sync`: places the current root still needs are marked free before the new data is written.
Fix: keep them marked used until the new root is written.

### Low (worker, not re-checked)

| Id | Where | Problem | Fix |
| --- | --- | --- | --- |
| S5 | `port/run_outside.rs:121`, `port/run.rs:331` | Backup lock switched on during start-up can leave the chips without write protection | Start the front's lock state from what the medium was opened with |
| S6 | `storage/vouched.rs:1033` | A failed `protect(true)` reports success | Show it in health and on the screen |
| S7 | `storage/vouched.rs:537` | Free places are always searched from 0 after a restart, so wear is uneven | Start elsewhere each time |
| B4 | `stm32h7/loader/src/main.rs:135` | The last check before the jump compares only the magic, the same in every image | Compare the header or hash again |
| B5 | `stm32h7/hw/src/flash.rs:103` | Internal flash writes aren't read back, though the contract says so | Read back |
| B6 | `stm32h7/app/src/board.rs:351`, `hw/src/xspi.rs:293` | PSRAM refresh limit may be exceeded while the clocks are set up (plausible) | Use a refresh count safe at the slowest clock |
| B7 | `hw/src/xspi.rs:126` | XSPI manager rewritten while code runs from port 1 (plausible, probably harmless) | Skip it in the firmware |
| B8 | `hw/src/xspi.rs:53` | A timeout doesn't abort the transfer | Set `CR.ABORT` |
| B9 | `stm32h7/app/src/board.rs:341` | Wiped secrets may stay in SRAM: the data cache isn't cleaned before reset | Clean it first |
| P3 | `cli/mod.rs:490` | A serial command refused for lack of login still logs the USB host out | Refuse before taking over |
| P4 | `cli/paper.rs` | A paper share stays on screen with no time limit | Add one |
| P5 | `commands/bip_slip.rs` | With the press switched off for a master key, a child private key is exported without a press (deprecated curves only) | Always require the press |
| P6 | `apdu/dispatcher.rs` | Selecting another applet leaves the secure-element secret in RAM | Lock the vault |
| P7 | `pico2hsm-core/src/apdu.rs:222` | Response buffers holding secrets aren't wiped | Zeroise on drop |
| P8 | `cli/keys.rs` | Only 64 keys are listed, so a larger build could overwrite a key (not reachable on the ball board) | Look the slot up directly |

The protocol worker found no parser panic or out-of-bounds read reachable from USB or serial, and no private-key use without the PIN. It only skimmed the member and domain handlers, and did not check the threshold cryptography.

## Structure

- **Boot and chip port.** `hw` is small register code, the loader is about 170 lines of glue, and its decisions sit in `u5boot`, where PC tests reach them. The image is verified in the RAM it runs from. The closed-chip path rests on assumptions that the project's own model can't test (B1, B2).
- **Storage.** A copy-on-write medium over three untrusted memories, vouched for by the SE052F. Every read is hash-checked, and PIN tries are saved before the compare. The weak points are trust in which chip is the SE052F, recovery, and "best effort" paths around wipe and lock.
- **Protocols.** Each handler checks its own authorisation. In `extras.rs`, commands needing no login, the SO and the user share one long `match`, so a new one is easy to place wrongly. A table of command, required login and press would help. Session reset is written out three times with different field lists.
- **Largest files:** `main.rs` (3301 lines), `extras.rs` (3227, about 1840 before tests), `sc_hsm/mod.rs` (2678), `store_v2.rs` (2324), `retry_counter.rs` (2075).

## Size

Rust and Python lines, including comments and blanks, split by file name, so in-file test modules count as code.

| Part | Code | Tests |
| --- | --- | --- |
| `firmware/src/protocol` | 23,173 | 3,420 |
| `firmware/src/storage` | 12,306 | 2,854 |
| `tools` | 9,786 | 3,994 |
| `firmware/src` crypto and security | 16,115 | 551 |
| `firmware`, the rest | about 29,600 | about 9,200 |
| `stm32h7` and `stm32u5` | 6,631 | 3,914 |
| Other (threshold, PC module, layout, core, u5boot, pqc) | about 13,000 | about 2,000 |
| `tests` | 0 | 12,540 |
| Vendored | 17,573 | 2,880 |

Outside tests and vendored code this is about 110,000 lines.

## Compared with `be79d53`

- `tools/modules.py`, `stm32h7/hw/src/locks.rs` and `mpu.rs` are unchanged, and the guide still doesn't mention `OEM_PROVD` or `DBG_AUTH`.
- S1 (`make_ours`) and S2 (the wipe job's condition) read the same. S3 was not re-read, and `vouched.rs` has changed.
- `change_pin.rs` and `initialize.rs` changed how PINs are sealed, not how they are split or how long they may be, so P1 and P2 stand.
- Pull request 53 added a tool for a new board's first firmware, and the loader now checks its own checksum.

## How this was done

Three Sonnet reviewers (boot chain; storage and secure element; protocols and PINs) and one session that ran the tests and re-checked the findings marked so. The documented compromises in `docs/STM32H7.md` are not repeated here.
