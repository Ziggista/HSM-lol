# The secure chip (`secure-chip`, part of `rp2354a_raid`)

Board version 3 has an NXP SE052F beside the RP2354A. The firmware uses it for what a chip can do better than flash: comparing PINs, counting attempts, and giving out a secret only for the right PIN.

**Tested on a PC and in the emulator, against a software model of the chip that NXP's own host code also accepts. Not yet run on a real SE052F.**

## What it does

INITIALIZE makes a random storage secret and seals it in the chip twice: behind the user PIN and behind the SO-PIN.

| | Without a chip | With the chip |
| --- | --- | --- |
| Who compares the PIN | The main chip, with a hash from flash | The secure chip |
| Who counts attempts | The counter log in internal flash | The secure chip, and the log as well |
| What a copy of flash and fuses gives an attacker | PIN hashes to guess against, and the keys | No keys, and nothing to test a guess on |
| SC-HSM private keys, device key, DKEK | Encrypted under the fuse secret | Encrypted under the chip's storage secret, then under the fuse secret |
| When the DKEK is in RAM | Always | While a PIN is verified |
| Random numbers | The RP2350's noise source | The same, with 32 bytes from the chip mixed in at each start |

Every PIN sent to the chip is first turned into a 16-byte key with PBKDF2 and a secret from the fuses, and it crosses an encrypted link (SCP03, AES-128).

## Is it working?

`mldsa-ca.py status` says so without a PIN. The command is `80 54 6A 00`, and its answer is 9 bytes: state, chip type, whether the link keys are this board's own, PINs set so far (2 bytes), and the chip's free memory (4 bytes, all `FF` if not known).

| State | Meaning |
| --- | --- |
| 0 | No chip answers and the board was set up without one. Everything works, and PINs and keys rest on the main chip alone |
| 1 | A chip answers, but the board was set up without it. INITIALIZE puts it to use |
| 2 | The chip guards the board |
| 3 | The board was set up with a chip that doesn't answer now. Its keys can't be opened. It never falls back to state 0 |

**Check for state 2 after setting up a board.** A chip that is soldered badly and never answers gives state 0, and INITIALIZE still succeeds. A release built with `require-secure-chip` answers `6400` instead and sets nothing up. **Use that build for boards that go to other people** ([RELEASES_PER_BOARD.md](RELEASES_PER_BOARD.md)).

## What changes for the user

- **No PUK.** INITIALIZE refuses one (`6A80`) and changes nothing. The SO-PIN sets a new user PIN instead.
- **RESET RETRY COUNTER needs a new PIN** (`P1=02`). `P1=00` answers `6985`: the chip can't restart its count for a PIN that nobody has given it.
- **Importing a DKEK share as `sc-hsm-tool` does needs a login first** (`6982`), and that tool doesn't log in. Use `mldsa-ca.py restore`.
- **`6400`** means that the chip gave no usable answer. It says nothing about the PIN. The firmware's own count is not touched; the chip may have counted.
- After a PIN change that ended in `6400`, either PIN can be the valid one. Try both.
- A domain's ID and public key show only while a PIN is verified. The DKEK's check value always shows.

## Link keys: one step that can't be undone

A new chip answers to keys that NXP publishes. The first INITIALIZE on a board **with a storage secret in its fuses** replaces them with the board's own, derived from that secret. From then on the chip works with that main chip only.

Bench builds on blank fuses leave the published keys in place, so a bench board can still be provisioned later. `status` says when the published keys are in use.

The driver checks the chip's answer before it sends its own proof, because the chip locks for good after 60 wrong ones. It never sends a wrong one, and asks a chip that isn't this board's only once per start.

## What it does not do

- **PIV and OpenPGP are not behind the chip.** They have their own PINs and work as before. RSA keys made ahead of time are not either, until GENERATE hands them out.
- **It doesn't sign.** The SE052F has no ML-DSA. While a PIN is verified, keys are used in the RP2354A as before, so someone who controls the running firmware at that moment has them.
- **Someone with the link keys can break the board, not open it.** They could delete the sealed secrets or use up the attempts. They can't read a secret without the PIN. The link keys come from the fuses.
- **The chip's own counter isn't used yet.** It is there for detecting an old copy of the key store.
- **PIN changes are limited over the life of the chip.** Each PIN change, and INITIALIZE for each PIN it sets, leaves a used-up PIN object of a few dozen bytes in the chip, because an object that can be deleted could also be forged. When the chip is full, both answer `6400` for good; the PINs and keys in use go on working. `status` shows the number set so far and the memory left. How many fit is to be measured on a real chip.
- **If the secure chip dies, the board is finished,** even as an empty one: INITIALIZE answers `6400` for good, because a board set up with the chip never goes back to working without it. If the main chip dies, the secure chip can't be used with another. Either way the keys on the board are gone. Backups and shares bring them back, on another board.

## If the power is cut

| During | Afterwards |
| --- | --- |
| A PIN change | The old PIN or the new one is valid, never none |
| INITIALIZE | Run it again with the same SO-PIN. A PIN may answer `6400` until then, and old keys can be gone already |
| A login | The attempt counts |

## Wires

I2C0 at 400 kHz, address 0x48: SDA GPIO 20, SCL GPIO 21. Reset is GPIO 22, which only ever pulls low or lets go. Every wait on the bus ends by itself, so a missing chip or a stuck line can't stop the board from starting.

## First checks with a real chip

The model can be wrong where NXP's documents are unclear. On the first board, with the bench build:

1. The log on GPIO 0 says `secure chip: answers`.
2. `status` says "found, but not in use", then after INITIALIZE "guards the PINs and keys".
3. Wrong PINs count down 2, 1, blocked, also with a power cut between them. A new user PIN set by the SO-PIN works.
4. The same with the plug pulled during a login: no free attempt.
5. Time for a login and a PIN change.
6. `status` before and after 100 PIN changes in a row: what one costs, and so how many fit.
7. A provisioned test board: `status` no longer mentions published keys, also after a restart. A bench build on another board can't talk to that chip.

Points most likely to need a fix in `firmware/src/secure_chip/se05x`: reads sent without a length field, the tag of the attributes answer (42 or 43, both are taken), and how long the chip needs after a reset.
