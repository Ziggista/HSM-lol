# Recovery runbook (draft)

Version 0.2, 30 December 2026 (evening). What to do when something goes wrong. Written for board version 3 and the firmware on the `firmware` branch; nothing here has been tried on a real board. **Rehearse the first three on a spare board before any real key exists.**

## What you should have

| Item | Copies | Where |
| --- | --- | --- |
| Wrapped key file for each key | 2 or more | Anywhere; it's useless without two shares |
| Share 1, 2, 3 | 1 each, on two media (file and paper) | Three different places or people |
| Each holder's share key | 1, with the holder | With sealed shares, a share opens only with its holder's key. A holder who loses the key has lost the share |
| Root certificate | Many | Public |
| A second board | 1 | Ready to restore onto |
| This board's two firmware signing keys (working and spare) | Each on two media | Offline, apart from each other and from the board |

## Situations

| Situation | Is the key safe? | Do this |
| --- | --- | --- |
| **Board dead or lost** | Yes, if you have the wrapped file and two shares | On a new board: INITIALIZE, restore the backup key from two shares, import the wrapped file, sign a test and verify it against the root certificate. With sealed shares, the new board shows a key for the holders to seal their shares to; each holder must confirm its fingerprint with you in person or by phone, or a tampered computer could collect the shares. Then re-split (below) |
| **Board stolen** | At risk only if the thief also learns the PIN | Restore onto a new board. If the PIN may be known, treat the keys as compromised: revoke what they signed and make new keys |
| **Forgot the user PIN** | Yes | Set a new one with the SO-PIN. There is no PUK on a board that uses the secure chip |
| **User PIN locked out** | Yes | Same |
| **Forgot the SO-PIN** | Keys still work with the user PIN | You can't reset PINs or re-split. While the user PIN still works, export wrapped copies, then move to a fresh board |
| **Both PINs lost** | Only in your backup | Restore onto a fresh board from the wrapped file and shares |
| **One share lost or its holder unreachable** | Yes, two remain | Don't wait. Restore onto a fresh board with the two remaining shares, make a new split there, import the keys, export new wrapped files, destroy the old shares |
| **Two shares lost** | The backup is gone; the board still works | Move now: make new keys on a board with a fresh split and re-issue certificates, or accept that this key dies with its board |
| **A share may have been copied** | One share alone reveals nothing | Re-split as for a lost share |
| **Red light at start** | Unknown | A self-test failed. Unplug, try another port once. If it repeats, retire the board and restore onto another |
| **Storage warning in status** | Yes | One copy was damaged and repaired, or can't be. Export wrapped copies now. If warnings repeat, replace the board |
| **Secure element not answering** | Only in your backup | `mldsa-ca.py status` shows state 3. A board set up with the chip can't open its keys without it and never falls back. Unplug and try once more, then restore onto another board. The old board can't be set up again, even empty |
| **A PIN command answers `6400`** | Yes | The secure chip gave no usable answer; it says nothing about the PIN. Unplug and retry. After a PIN change that ended this way, either the old or the new PIN is valid: try both |
| **Power cut during INITIALIZE** | Old keys may be gone already | Run INITIALIZE again with the same SO-PIN, then restore from backup |
| **A key made inside the W72 (board version 4) and that chip or board dies** | **No. It has no backup** | Issue a replacement from the root. Never make a root key inside the W72 |
| **Firmware update fails on a locked board** | Yes | The board waits in boot mode. Load the previous signed image. If the board has ever run a rollback build, only images with a rollback version at least as high will start |
| **Working signing key lost** | Yes | Sign future updates with the spare. Nothing can replace the lost key |
| **Both signing keys lost** | Yes | The board keeps working on its current firmware but can never be updated. Nobody else has a copy. Check your key backup is current and plan to replace the board |
| **Firmware signing key leaked** | At risk if the thief also gets the board | Sign new firmware with the second key, then retire the first. The retire command burns a fuse, exists only in a special build, and is untested, so practise it on a spare board first |

## Re-split procedure

1. Fresh or re-initialised board, offline computer.
2. Restore the old backup key from two old shares.
3. Import every wrapped key file. Sign and verify with each.
4. There is no way to change the split on a board that has one. So: export nothing yet, INITIALIZE a second board, make a new split there, and move keys across by wrapping under the new backup key once the firmware supports re-wrapping. **Open item:** until it does, a re-split means new keys.
5. Check the new shares recombine before destroying the old ones.

## Yearly check

- Plug the board in and read the storage status.
- Confirm each share file still passes its check and each paper copy is readable.
- Do one full restore onto the spare board.
