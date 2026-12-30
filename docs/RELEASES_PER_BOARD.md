# Releases, and signing them for one board

A release is unsigned. Every board has its own two signing keys, so no signature fits more than one board, and each owner signs the release for theirs. For now all test boards share one test key; see [Test boards](#test-boards).

| Key | Who holds it | What it can do |
|---|---|---|
| Board key 0, the working key | The board's owner | Make that one board run a firmware |
| Board key 1, the spare | The owner, kept elsewhere | The same, when key 0 is lost or leaked |
| Release key (ML-DSA-65) | The project | Show that an image is the published one. It can't make any board run anything |

**If an owner loses both board keys, the board keeps working, but it can never be updated again.** No key can be added or replaced, by anyone. Back up the HSM's own keys and plan to replace the board when an update matters.

## What a release holds

| File | Content |
|---|---|
| `pico2hsm-<board>-unsigned.elf`, `.bin` | The image, as a program file and as the bytes in flash |
| `pt_2m_prod.json` | The production flash layout |
| `build-info.txt` | Source commit, features, compiler versions, release key |
| `SHA256SUMS` | Checksums |

## Check a release by building it

Use the commit and the compiler versions in `build-info.txt`:

```sh
git checkout <commit>
tools/release.sh my-build --like <release folder>
```

It ends with "This source builds the release ... byte for byte", or fails. The folder you build in doesn't matter.

Other compiler versions give other bytes. That is a different build, not a sign of tampering.

## Install or update

On an offline computer, with the release, your key and your `board.json`:

```sh
tools/sign-release.py sign --release <release folder> --board board.json --key key0.pem --out signed
```

It checks the release's checksums and its self-check signature, and refuses a key that isn't your board's. Then, with the board plugged in:

```sh
tools/python/mldsa-ca.py update-mode                # SO-PIN, then press APPROVE
picotool load -x signed/pico2hsm-<name>-key0.uf2
tools/python/mldsa-ca.py status
```

Keys and PINs stay. The flash layout is loaded once, at provisioning. A finished board won't let it be replaced, and an update doesn't need it.

**Older firmware.** The default release carries no rollback version, so any release signed for the board can be put back, older ones included.

A build with the `rollback` feature carries one (`ROLLBACK` in `firmware/src/image_version.rs`). It comes from the release, whoever signs it. With secure boot on, the first start of a higher version burns it into fuses, and the board then refuses anything lower for good. It should go up only when a release closes a security hole, so other releases can still be swapped back. A board has room for 47 steps.

> **There is no way back from the first `rollback` build.** That first start also burns `ROLLBACK_REQUIRED`. From then on the boot ROM refuses every image without a rollback version, and the default release has none. Such a board needs `rollback` builds for the rest of its life. Load one only on a board you have set aside for that test.

To make that build, for the rollback test:

```sh
FEATURES=rp2354a_raid,rsa,mldsa,applet-piv,applet-openpgp,approved-mode,rollback \
  tools/release.sh rollback-test --key <release key>
```

**Boards that go to other people** also need `require-secure-chip` in `FEATURES`. Without it, a board whose secure chip is soldered badly can be set up in a weaker mode that only `mldsa-ca.py status` shows. With it, INITIALIZE answers `6400`. The default release leaves it out, so that a test board with a faulty chip can still be tried.

**Before boards go to friends,** decide whether every release carries a rollback version from the start. Mixing the two kinds on one board doesn't work.

## A key leaked, or might have

1. Sign the current release with the **other** key and install it as above.
2. Run `mldsa-ca.py boot-keys`. It must say that the other key signed the running firmware.
3. Run `mldsa-ca.py retire-boot-key 0` (or `1`). It needs the SO-PIN, the start of the key's fingerprint, and a press of APPROVE.

Step 3 needs a release built with `retire-boot-key` (add it to `FEATURES`). Releases for test boards leave it out, because their one key has no spare.

The board refuses step 3 unless secure boot is on and the firmware it is running was signed with the other key, so a mistake can't leave it unable to start. Retiring is permanent. The remaining key has no spare.

If both leaked, retire the board.

## Keys for a new board

```sh
tools/sign-release.py new-board <name> --out <folder>      # offline
tools/otp-bootkeys.sh <folder>/key0.pem <folder>/key1.pem  # fuse files for provisioning
```

`board.json` holds only fingerprints. Give the owner both keys on two media, have them confirm that both can be read, and delete your copy. A production line can run the same two commands for each board: nothing in a release or in the signing step depends on which key it is.

## Test boards

All test boards share one key. `tools/test-board.json` and `tools/test-boot-key.sha256` name it; its private half is not in git. Everything signed with it has `TEST-ONLY` in its name, and `mldsa-ca.py boot-keys` prints `THE SHARED TEST KEY` for a board that trusts it.

```sh
tools/otp-bootkeys.sh --primary-only <test key>/key0.pem
tools/sign-release.py sign --release <release folder> --board tools/test-board.json --key <test key>/key0.pem --out signed
```

Fuses can't be changed later. **A board that has the test key burned in stays a test board for good**, so never give one away or put real keys on it.

## Your own firmware

Make a release with your own release key, 32 random bytes in a file. The self-check then reports your key's fingerprint, and your board keys work as before:

```sh
head -c 32 /dev/urandom > my-release-key
tools/release.sh my-release --key my-release-key
```

`FEATURES=...` changes what is built in (`docs/BUILD_CONFIGURATIONS.md`).

## Not yet seen on real hardware

The emulator doesn't check boot signatures or burn rollback fuses itself. So these need a real board with secure boot on, one you are willing to lose:

1. An unsigned image, and one signed with another board's key, are refused.
2. In update mode, loading a different flash layout is refused. **If it isn't, stop:** the PIN counters could be opened and rolled back.
3. An image with a lower rollback version is refused after a higher one has run, and so is one with none, such as the default release. The board can't go back to the default release after this test.
4. After `retire-boot-key`, the retired key's image is refused, and the board still starts with the other.
5. After update mode, memory read back over USB is all zero.
