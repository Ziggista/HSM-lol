# Firmware for the DIY HSM

As of 30 December 2026. This is [pico2hsm](https://github.com/mcarey42/pico2hsm) with post-quantum certificate keys (ML-DSA-65), 2-of-3 backup, self-repairing storage, an APPROVE button and a release you can check yourself. It's for board version 3; version 2 has the same pins for everything it uses.

**The release passes its tests on a PC and in an RP2350 emulator. Nothing has run on a real board.**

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
| 2-of-3 split and encrypted backup | Split and backed up on one emulated device, restored and used on another |
| Certificates: root, intermediate, leaf with alternative names, revocation list | Every signature verified with OpenSSL |
| Release you can rebuild | A build in a second folder gave the same bytes |
| Signing for one board | A key that isn't the board's is refused; picotool accepts the result |
| Retiring a leaked signing key | Works in the emulator, in a separate build. Left out of this release, because a test board's one key has no spare |

## What the emulator can't show

The release image itself ran in [rp2350sim](https://github.com/akhenakh/rp2350sim) with a storage secret in its emulated fuses, not a special test build. That still leaves these for a real board: signature checks at start-up, rollback fuses, what USB can read in update mode, real random noise, speed, electrical behaviour, and whether PC software waits for the button. The full list is in `docs/BOOT_DESK_CHECK.md`, with a check of every fuse number against Raspberry Pi's own headers and boot code.

To repeat the emulator tests, apply the patch in [emulator](emulator/) to rp2350sim commit `1587281` and build `./cmd/hsmsim` with Go 1.27. The top of `e2e.py` shows the folders it needs. `results.txt` has the last run.

## Self-repairing storage

The custom board (version 2 or 3) keeps its key store in three memories: the main chip's own flash and two separate long-life chips (ST M95P08). ST rates those for 100 years at 40 °C. The main chip's internal flash is rated for "more than 20 years".

| Event | What the device does |
| --- | --- |
| A block is damaged in one memory | Finds it by checksum and rewrites it from a good copy: at power-up, on request, or when a read fails |
| Damage in two memories at once | Still recovers, if one good copy of each block is left |
| All three copies of a block are damaged | Rebuilds it by comparing the copies bit by bit. If that fails too, it reports the loss and refuses to use the key |
| A memory chip dies | Keeps working, and lights the red LED |
| A memory chip is replaced | Copies everything to the new one |
| Power is cut during a write | Has either the old or the new version, never a mix |

`mldsa-ca.py health --check` checks and repairs every copy, then reports on each memory. It asks for the user PIN. Without `--check` it only reports, and needs no PIN. Run it a few times a year on a board that sits in a drawer: the copies can only repair each other while the board has power.

**These copies are not a backup.** All three are encrypted under a secret inside the main chip. If that chip dies, only the exported key file plus the shares can bring your keys back.

**The PIN counters never leave the main chip.** They have two copies there. A chip that someone rewrites with an older version can't bring back PIN attempts or a deleted key, because the internal copy always wins while it's readable.

**How it was tested.** The full firmware ran in the emulator, with models of both memory chips, through 19 cases: damaged and missing memories, flipped bits in every copy, new blank chips, damage while running, and nine power cuts at different moments. All passed. On a PC, the storage code also survives a power cut at every single write and 1,500 rounds of random damage. This found two bugs in my first version, both fixed. Real chips, real ageing and electrical behaviour are untested.

One oddity: if only the internal checksums are lost, the report counts every block as repaired (255).

## How it works

- **Only the seed is stored,** encrypted like pico2hsm's other keys. The full key is rebuilt for each signature and then wiped.
- **Every signature is checked before it leaves the device,** so a glitch during signing can't leak the key through a bad signature.
- **Backup has two layers.** Each key leaves the device only encrypted under the device's backup key (the DKEK). The device creates the DKEK and hands it out as shares, each one once.
- **An interrupted split leaves nothing behind.** The new DKEK takes effect only after the last share has been handed out.
- **The device sees the whole message it signs,** up to about 4,000 bytes. Longer ones need a key made with `keygen --allow-hash`; the device then signs a hash and can't tell what it stands for.
- **ML-DSA backups are wrapped** with AES-256 key wrap, under a key derived from the DKEK for each backup.

## Limits to know about

- **The PC that collects the shares sees all of them.** Do the split on a clean, offline computer, then move each file to a different place.
- **OpenSC and `pkcs11-tool` can't use these keys.** Use `mldsa-ca.py`. The command numbers are this project's own, because no standard ones exist for this card type yet.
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

Initialise the device as pico2hsm's documentation describes, without DKEK shares. The tool asks for the SO-PIN as 16 hex digits. Then:

```sh
python3 mldsa-ca.py split --threshold 2 --shares 3      # share1.bin to share3.bin
python3 mldsa-ca.py keygen --key 1 --pub root.pub
python3 mldsa-ca.py root --key 1 --cn "Lab Root" --out root.pem
python3 mldsa-ca.py backup --key 1 --out key1.wrapped
python3 mldsa-ca.py verify share1.bin share3.bin --backup key1.wrapped   # offline: do they open it?
```

Press APPROVE when the green light blinks.

On the second board:

```sh
python3 mldsa-ca.py restore share1.bin share3.bin
python3 mldsa-ca.py import --key 1 key1.wrapped
python3 mldsa-ca.py issue --key 1 --ca root.pem --csr leaf.csr --out leaf.pem
openssl verify -CAfile root.pem leaf.pem                 # OpenSSL 3.5 or later
```

Run the tool from `tools/python` in the patched pico2hsm folder, because it uses pico2hsm's own USB code. It needs `pyscard`, and `cryptography` 47 or later.

`status` shows the self-test results and which release the board runs. `boot-keys` shows whose keys it trusts. `--help` lists the rest.

## What's left

1. The bench build on all five version 3 boards.
2. The locked-board tests in `docs/RELEASES_PER_BOARD.md`, on a board you're willing to lose.
3. In the firmware: support for the secure chip, and shares encrypted for each holder.
