# Firmware for the DIY HSM

As of 30 December 2026. This is [pico2hsm](https://github.com/mcarey42/pico2hsm) with post-quantum certificate keys (ML-DSA-65), 2-of-3 backup, self-repairing storage, an APPROVE button, a secure chip that guards the PINs and keys, and a release you can check yourself. It's for board version 3.

**The release passes its tests on a PC and in an RP2350 emulator, where a software model stood in for the secure chip. Nothing has run on a real board or a real SE052F.**

## Which files to use

| Folder | For | Burns fuses? |
| --- | --- | --- |
| [bench](bench/) | First power-up of all five boards. **Throwaway keys only:** it encrypts stored keys with a key anyone can look up. It prints what happens at start-up as plain text on GPIO0 (115200 baud) | No |
| [release](release/) | The unsigned release: image, production flash layout, build details, checksums | No. It refuses to store keys until the chip has its own storage secret, which provisioning burns |
| [test-signed](test-signed/) | The release signed with the shared test key. **Test boards only** | No, but it's what you load on a board that is being locked |

Provisioning is permanent. Leave it until the bench build works on every board, then follow `docs/PROVISIONING.md` and `docs/RELEASES_PER_BOARD.md` in the source.

A board with the test key in its fuses stays a test board for good. Boards for friends each get two keys of their own. The same signing command handles both, so nothing needs changing when you switch.

## What works so far

| Part | How it was checked |
| --- | --- |
| ML-DSA-65 keys and signatures | All 175 NIST test cases that apply pass, on a PC and on an emulated Cortex-M33 |
| Random numbers, start-up self-tests, firmware self-check | One flipped bit in the program and the device refuses every command |
| APPROVE button | One press gives one signature. No press, or a button stuck down, is refused after 30 seconds. You can turn it off for a single key |
| Update without opening the case | Needs the SO-PIN and a press. All memory is wiped before the board enters update mode |
| Three-copy storage with repair | See "Self-repairing storage" below |
| Secure chip (NXP SE052F): PIN checks, PIN attempt counts, and a secret that locks the keys | The whole firmware against a model of the chip, with power cuts and the chip missing. NXP's own host code accepts the model too |
| 2-of-3 split, each share encrypted for its holder | Split and backed up on one emulated device, restored and used on another. A share meant for a different board is refused |
| Certificates: root, intermediate, leaf with alternative names, revocation list | Every signature verified with OpenSSL |
| CA keys aren't accepted as AES keys | Tests offer each kind of key to the AES command. pico2hsm used to accept a CA key there; this release refuses it |
| Release you can rebuild | A build in a second folder gave the same bytes |
| Signing for one board | A key that isn't the board's is refused; picotool accepts the result |
| Retiring a leaked signing key | Works in the emulator, in a separate build. Left out of this release, because a test board's one key has no spare |

## What the emulator can't show

The release image itself ran in [rp2350sim](https://github.com/akhenakh/rp2350sim) with a storage secret in its emulated fuses, not a special test build. That still leaves these for a real board: signature checks at start-up, rollback fuses, what USB can read in update mode, real random noise, speed, electrical behaviour, and whether PC software waits for the button. The full list is in `docs/BOOT_DESK_CHECK.md`, with a check of every fuse number against Raspberry Pi's own headers and boot code.

To repeat the emulator tests, apply the patch in [emulator](emulator/) to rp2350sim commit `1587281` and build `./cmd/hsmsim` with Go 1.27. The top of `e2e.py` shows the folders it needs. The secure chip's model is part of the firmware's own tests: build them with `cargo test --lib --no-run` and set `MODEL` to that program. `results.txt` has the last run.

## The secure chip

Setting up a board makes a random secret and seals it in the SE052F behind your PIN and the SO-PIN. The private keys used for certificates are encrypted under it. Someone who copies the board's flash and reads its fuses gets no keys and nothing to test a PIN guess on, because the chip does the checking and counts the attempts.

- **After setting up a board, run `mldsa-ca.py status` and look for "guards the PINs and keys".** If the chip is soldered badly and never answers, the board still works, but with less protection, and `status` is where you see it.
- **Set up with the chip, a board never falls back to working without it.** If the chip stops answering, the board refuses to open its keys and uses up no PIN attempts of its own.
- **On a provisioned board, set-up ties the chip to that main chip for good.** Bench builds don't do this, so a bench board can still be provisioned later.
- **There is no PUK.** The SO-PIN sets a new PIN instead.
- **Each PIN change uses a little of the chip's memory for good.** `status` shows how many PINs were set and how much is left. How many fit isn't known until we measure a real chip.
- **If the secure chip dies, the board can't be used again,** not even empty. Your backup and shares bring the keys back on another board.
- **For boards you give away, build the release with `require-secure-chip`.** It refuses to set up a board whose chip doesn't answer. This release leaves it out, so you can still try a test board with a faulty chip. `docs/RELEASES_PER_BOARD.md` has the details.
- **PIV and OpenPGP keys are not behind the chip.** They work as before.
- **The chip can't do ML-DSA,** so signing still happens in the main chip while your PIN is verified.

`docs/SECURE_CHIP.md` in the source has the details and the first checks to do with a real chip.

## Self-repairing storage

The custom board keeps its key store in three memories: the main chip's own flash and two separate long-life chips (ST M95P08). ST rates those for 100 years at 40 °C. The main chip's internal flash is rated for "more than 20 years".

| Event | What the device does |
| --- | --- |
| A block is damaged in one memory | Finds it by checksum and rewrites it from a good copy: at power-up, on request, or when a read fails |
| Damage in two memories at once | Still recovers, if one good copy of each block is left |
| All three copies of a block are damaged | Rebuilds it by comparing the copies bit by bit. If that fails too, it reports the loss and refuses to use the key |
| A memory chip dies | Keeps working, and lights the red LED |
| A memory chip is replaced | Copies everything to the new one |
| Power is cut during a write | Has either the old or the new version, never a mix |

`mldsa-ca.py health --check` checks and repairs every copy, then reports on each memory. It asks for the user PIN. Without `--check` it only reports, and needs no PIN. Run it a few times a year on a board that sits in a drawer: the copies can only repair each other while the board has power.

**These copies are not a backup.** All three are encrypted under a secret inside the main chip. If that chip or the secure chip dies, only the exported key file plus the shares can bring your keys back.

**The main chip's own PIN counters never leave it.** They have two copies there, and the secure chip keeps its own count. A chip that someone rewrites with an older version can't bring back PIN attempts or a deleted key, because the internal copy always wins while it's readable.

**How it was tested.** The full firmware ran in the emulator, with models of both memory chips, through 19 cases: damaged and missing memories, flipped bits in every copy, new blank chips, damage while running, and nine power cuts at different moments. All passed. These cases ran without the secure chip. On a PC, the storage code also survives a power cut at every single write and 1,500 rounds of random damage. This found two bugs in my first version, both fixed. Real chips, real ageing and electrical behaviour are untested.

One oddity: if only the internal checksums are lost, the report counts every block as repaired (255).

## How it works

- **Only the seed is stored,** encrypted like pico2hsm's other keys. The full key is rebuilt for each signature and then wiped.
- **Every signature is checked before it leaves the device,** so a glitch during signing can't leak the key through a bad signature.
- **Backup has two layers.** Each key leaves the device only encrypted under the device's backup key (the DKEK). The device creates the DKEK and hands it out as shares, each one once.
- **An interrupted split leaves nothing behind.** The new DKEK takes effect only after the last share has been handed out.
- **The device sees the whole message it signs,** up to about 4,000 bytes. Longer ones need a key made with `keygen --allow-hash`; the device then signs a hash and can't tell what it stands for.
- **ML-DSA backups are wrapped** with AES-256 key wrap, under a key derived from the DKEK for each backup.

## Limits to know about

- **Check key fingerprints with each holder by phone or in person.** Shares are encrypted, so the PC in the middle can't read them, but it could swap in its own key if nobody compares.
- **OpenSC's own driver can't use the ML-DSA keys.** `mldsa-ca.py` can. For OpenSSL, `pkcs11-tool` or a CA server such as OpenBao, build this project's driver in `pkcs11/` of the source; `docs/ISSUING_CA.md` explains how to run an issuing CA. It was tested on a simulated board only.
- **Real signing speed is unknown.** The emulator doesn't measure it.
- **Side-channel leakage is untested,** and none of this has been audited. Use it for lab keys only.

- **The approved-only release leaves some things out:** Ed25519 and X25519, secp256k1, SHA-1 signatures and RSA decryption. `docs/APPROVED_MODE.md` lists them, and what is still not approved.
- **24 keys with certificates fit** in the board's 2 MB.

## Load the bench build

You need [picotool](https://github.com/raspberrypi/picotool). Hold BOOT while plugging the board in, then run this from the `bench` folder:

```sh
picotool load flash-layout-bench.uf2
picotool reboot -u
picotool load -x hsm-board-bench-ONLY-THROWAWAY-KEYS.uf2
```

Connect a 3.3 V USB serial adapter to GPIO0 and ground to read the start-up log.

## Build it yourself

You need the Rust and `arm-none-eabi-gcc` versions named in [build-info.txt](release/build-info.txt), and Python with `cryptography` 47 or later. The source is on the `firmware` branch of [HSM-lol](https://github.com/Ziggista/HSM-lol/tree/firmware), or upstream commit `fb5b5dd` plus [pico2hsm-mldsa.patch](pico2hsm-mldsa.patch).

```sh
git checkout <commit from build-info.txt>
rustup target add thumbv8m.main-none-eabihf
tools/release.sh my-build --like <this folder>/release
```

It ends by saying that your build is the same as the release, byte for byte, or it fails.

## First session with a board

Initialise the device as pico2hsm's documentation describes, without DKEK shares and without a PUK. The tool asks for the SO-PIN as 16 hex digits.

Each share holder first makes a key on their own computer and sends you the `.pub` file. The `.key` file stays with them:

```sh
python3 mldsa-ca.py holder-key --name alice             # alice.key and alice.pub
```

Then, on the first board:

```sh
python3 mldsa-ca.py status                              # expect "guards the PINs and keys"
python3 mldsa-ca.py split --threshold 2 --holder alice.pub --holder bob.pub --holder carol.pub
python3 mldsa-ca.py keygen --key 1 --pub root.pub
python3 mldsa-ca.py root --key 1 --cn "Lab Root" --out root.pem
python3 mldsa-ca.py backup --key 1 --out key1.wrapped
```

Press APPROVE when the green light blinks. Send each holder their `share-NAME.sealed` file and a copy of `key1.wrapped`. Each of them checks that the share is good, without a board:

```sh
python3 mldsa-ca.py check --key alice.key --share share-alice.sealed --backup key1.wrapped
```

On the second board, `restore` writes that board's key to `board.pub` and waits. Two holders each encrypt their share for it:

```sh
python3 mldsa-ca.py reseal --key alice.key --share share-alice.sealed --to board.pub --out alice.for-board
```

```sh
python3 mldsa-ca.py restore --board-key board.pub        # asks for the two files
python3 mldsa-ca.py import --key 1 key1.wrapped
python3 mldsa-ca.py issue --key 1 --ca root.pem --csr leaf.csr --out leaf.pem
openssl verify -CAfile root.pem leaf.pem                 # OpenSSL 3.5 or later
```

Run the tool from `tools/python` in the patched pico2hsm folder, because it uses pico2hsm's own USB code. It needs `pyscard`, and `cryptography` 47 or later.

`status` shows the self-test results, which release the board runs and what the secure chip is doing. `boot-keys` shows whose keys it trusts. `--help` lists the rest.

## What's left

1. The bench build on all five version 3 boards, then the first checks with a real chip in `docs/SECURE_CHIP.md`.
2. The locked-board tests in `docs/RELEASES_PER_BOARD.md`, on a board you're willing to lose.
3. A decision before boards go to friends: whether every release blocks going back to an older one. We recommend yes. A board that has run such a build refuses all others for good.
