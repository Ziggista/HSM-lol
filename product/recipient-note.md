# About your HSM (draft note for recipients)

This is a home-built hardware key for learning and lab use. Please read this before you put anything important on it.

## What it is

A USB-C device that holds signing keys, including post-quantum ML-DSA-65 keys, and signs only after you enter a PIN and press its button. It keeps three copies of its key store and can back keys up so that any two of three "shares" restore them.

## What it protects against

- **Malware copying your key.** The key doesn't leave the device unencrypted.
- **Malware signing behind your back.** Each signature needs a button press.
- **Memory wear and bit rot.** Three copies, checked and repaired.
- **A lost or stolen board,** as long as the thief doesn't have your PIN. PIN attempts are limited.

## What it does not protect against

- **A well-equipped laboratory.** The main chip is an ordinary microcontroller, and attacks on its family are published.
- **Signing something you didn't mean to.** The device has no screen. It signs what your computer sends once you press the button.
- **Losing the board without a backup.** Each board's storage is locked to that board. Make the backup on day one.
- **Bugs.** The firmware has not been independently audited and the device has no certification. One part inside (the NXP secure element) is certified; the device as a whole is not.

## Who can open it

- **You,** with your PINs.
- **Whoever holds this board's firmware signing keys.** Two keys, a working one and a spare, were made for this board alone and came with it on [two media]. I deleted my copies on [date]. Anyone with one of those keys and the board in hand could load firmware that reads your keys, so keep them offline and apart from the board and from each other.
- I never saw your PINs or keys. The board left me initialised blank.

## First day

1. Check the case seal against the photo I sent.
2. Set your SO-PIN and user PIN. Write the SO-PIN down and store it away from the board.
3. Make the 2-of-3 split on an offline computer. Put each share somewhere different, on file and on paper.
4. Generate a key, export its wrapped backup, and practise a restore if you have a second board.

## Looking after it

- Plug it in at least once a year and check its status.
- Keep the [recovery runbook](recovery-runbook.md).
- Updates are optional. To install one, check the published firmware's checksum, sign it with your working key, and load it with the update command (SO-PIN and a button press).
- **If you lose the working key,** use the spare. **If you lose both,** the board keeps working but can never be updated, and nobody, including me, can fix that. Make sure your key backup is current and plan to replace the board.

Built by [name], [date]. Board number [n]. Firmware [version], source and checksums at [link].
