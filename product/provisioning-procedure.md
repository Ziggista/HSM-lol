# Provisioning procedure (draft)

Version 0.2, 30 December 2026 (evening). **Untested: nobody has run this on our board.** It is a checklist over the firmware's own guides on the `firmware` branch, which hold the exact commands: `docs/PROVISIONING.md` (from upstream, verified there on a different RP2350 board), `docs/RELEASES_PER_BOARD.md` (signing a release for one board, and the tests a locked board must pass) and `docs/SECURE_CHIP.md`. Where this checklist and those guides differ, the guides win. It covers board version 3 only; version 4's W72 has its own irreversible set-up steps in the [W72 firmware README](../w72-firmware/README.md), which have no script yet. Run it end to end on two version 3 boards before trusting it, in the order given in the product spec's bring-up table. Fuse steps are permanent.

## Before the day

- [ ] Know which stage you are in (decided 30 December 2026, see the [product specification](product-spec.md)):
  - **Stage 1, test:** one shared test key pair that you keep. In step 4, use the test keys and don't generate new ones. Skip the handover in step 17. Mark the board and its record sheet "TEST KEY". **A board locked this way can never change keys and must not be given to anyone.** Lock only as many as testing needs.
  - **Stage 2, pipeline:** two key pairs made for each board, handed to its owner, your copies deleted. This is the procedure as written below, and the only one for boards that leave your hands.
- [ ] An offline computer with the build tools, `picotool` (one build with USB, one with signing), Python and `pyscard`.
- [ ] The release's unsigned firmware and production flash layout for the 2 MB chip, with checksums, from the [firmware package](../mldsa-firmware/README.md) or rebuilt with `tools/release.sh`. They are signed per board in step 4. The package also has the bench build for step 3. **For a board that goes to someone else, build with the `require-secure-chip` feature,** as `docs/RELEASES_PER_BOARD.md` describes: INITIALIZE then refuses (`6400`) when the secure chip doesn't answer, so a badly soldered chip can't be missed. The default release leaves it off so a test board with a faulty chip can still be tried. **Use the normal release, not a rollback build:** a board that has once run a rollback build refuses every image without a rollback version.
- [ ] A printed record sheet per board (end of this document).
- [ ] Two USB sticks or printed sheets per board for its signing keys.

## Per board

| Step | Do | Check | Permanent? |
| --- | --- | --- | --- |
| 1 | Inspect the board. Check for shorts and the 3.3 V and 1.1 V rails | As in the build plan | No |
| 2 | Hold boot, plug in, release straight away. Run `picotool info -a` | Chip is revision **A4**. Reject anything else | No |
| 3 | Load the bench firmware. Read its log on GPIO0 (115200 baud). Test both storage chips, both lights, the APPROVE button, and that the secure element answers | All pass. The log says `secure chip: answers` once that support is in the release | No |
| 4 | Generate this board's two signing keys on the offline computer. Record both fingerprints. Sign the firmware and flash layout with the working key | Fingerprints on the sheet; signed image's checksum on the sheet | No |
| 5 | Stage 0: preflight | Fuses blank, keys present | No |
| 6 | Stage 1: burn the two key fingerprints | Read back matches | **Yes** |
| 7 | Stage 2: burn the storage secret | Firmware boots and locks the page | **Yes** |
| 8 | Format the store | Store opens | No |
| 9 | Stage 3 and 4: key slots, then lock the secret's page | Read back; boot mode can't read the secret | **Yes** |
| 10 | Stage 5: install signed layout and firmware, then turn on secure boot | Unsigned image refused, signed image runs | **Yes. Point of no return** |
| 11 | Stage 6 and 7: trim boot options, enable the glitch detector | Ten clean restarts | **Yes** |
| 12 | INITIALIZE with a temporary SO-PIN and user PIN. Stage 8: production mode. With secure chip support, this first INITIALIZE on a provisioned board replaces NXP's published link keys with the board's own, for good | Flag set after restart. `mldsa-ca.py status` says the secure chip guards the board (state 2) and no longer mentions published keys. Note the PIN count and free memory it prints. **State 0 here means the chip isn't answering: stop, it is probably badly soldered** | **Yes**, including the link keys |
| 13 | Functional test: generate an ML-DSA key, sign, verify on the PC, delete the key | Signature verifies; APPROVE was required | No |
| 14 | Disable debug (upstream's "stage 9") | Debug probe refused | **Yes** |
| 15 | INITIALIZE again so the board leaves with no keys and no PINs set | Status shows uninitialised | No |
| 16 | Confirm the update command works: it restarts the board into update mode after the SO-PIN and a press. Then fit and seal the case. Record both seal label numbers and photograph them. After this the boot button can't be reached | Numbers and photo filed | No |
| 17 | Hand over: both signing keys on two media, plus the signed image. Have the recipient confirm they can read both keys, then securely delete your copies and wipe the working folder | Recipient's confirmation noted on the sheet | Your copy is gone |

The recipient sets their own PINs and makes their own keys and backup. You never see them.

## If a step fails

- A stage stops with an error: nothing after the failed check was written. Read the message and re-run.
- Stage 2 reports a mismatch: stop. Keep the board as a development board.
- Anything odd after step 10: don't continue. Compare with upstream's recovery table.

## Record sheet

```
Board number:            
Chip ID:                 
Chip revision:           A4
Board version:           3
Secure element fitted:   yes / no
Secure chip state:       0 / 1 / 2  (2 = guards the board)
Rollback build ever run: yes / no
Firmware commit:         
Firmware image SHA-256:  
Key stage:               TEST KEY / own keys
Signing key 0 fingerprint:
Signing key 1 fingerprint:
Stages completed:        
Debug disabled:          yes / no
Seal label numbers:      
Case seal photo:         
Date, by whom:           
Given to:                
Keys handed over, my copies deleted:  yes / no
```

Never record PINs, the storage secret, or private keys on this sheet.
