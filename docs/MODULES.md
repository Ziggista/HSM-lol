# Modules: choosing what the firmware can do

The firmware is a fixed core plus modules. Leave out what you don't need, and a board holds more CA keys and runs less code.

| Module | What it adds | Program size |
| --- | --- | --- |
| `mldsa` | ML-DSA and ML-KEM keys and split backups. Always in (ML-KEM alone is 1.4 KB): the firmware checks itself with it, and the secure chip's code uses it | |
| `rsa` | RSA keys, 2048 to 4096 bits | about 120 KB |
| `piv` | PIV smart card | about 16 KB |
| `openpgp` | OpenPGP card with P-384, P-521 and RSA | about 16 KB |
| `curve25519` | Ed25519 and X25519 for OpenPGP. Needs `openpgp` and `deprecated`. **Switched off** | about 17 KB |
| `threshold` | M-of-N signing with ML-DSA-87, such as 3 of 5: [what it is](../threshold/README.md). **Only on the ball board** (STM32H7S3), which has no ready-made images yet. Throwaway keys only | |
| `w72` | Issuing CA keys in the W72, the second signing chip, under a PIN of their own: [what it is](../w72/README.md). **Only on the ball board.** No real W72 has run it: throwaway keys only | |
| `approved` | Also refuses RSA decryption and key shares in clear. Release images only. Excludes `deprecated` | |
| `deprecated` | P-256, secp256k1, SHA-1, 3DES and SmartCard-HSM backups. **Switched off** | |

No ready-made image has a module that is switched off (`off` in `firmware/modules.toml`), because NIST lists its algorithms as deprecated: [what that changes](APPROVED_MODE.md#switched-off). To have them anyway, name them: `tools/modules.py build OUT --only rsa+deprecated`.

CA keys with certificates that fit on board versions 3 and 5:

| Both cards | PIV only | OpenPGP only | Neither |
| --- | --- | --- | --- |
| 24 | 32 | 45 | 53 |

The cards take that room because their keys and files share the key store, and the firmware sets their worst case aside. RSA makes no difference to it.

## Get an image

**Ready made.** The picker (`picker/index.html`) offers every allowed combination of what is switched on, built and tested ahead of time. To run it yourself, build the images and serve the folder:

```sh
tools/modules.py build picker/images           # settings: tools/modules.py --help
tools/modules.py test picker/images/tests.json
python3 -m http.server -d picker               # http://localhost:8000
```

`picker/images/` is not in git. Any static web server can host the folder. A link such as `#v3-bench-rsa-piv` opens the page on that choice.

**Your own build:**

```sh
tools/modules.py list
tools/modules.py show v3 rsa piv               # the Cargo features, and the room for keys
```

Two kinds of image:

| Kind | For | Storage key |
| --- | --- | --- |
| `bench` | A new, open board | Public. Throwaway keys only |
| `release` | A locked board, after its owner has signed the image | Secret, from that board |

## Change modules on a board in use

Ask the board first what it has, and what the new image would leave out of reach:

```sh
tools/python/mldsa-ca.py modules --want rsa+piv
```

- Nothing is erased. Keys of a missing module stay stored and work again once it is back.
- Going to an image with room for fewer keys, every stored key still works. Only new keys are refused, above the new limit.
- Records that a left-out card stored still take up space, so the board may be full before the limit above. Reset the card (PIV or OpenPGP) before leaving it out if you no longer need it.
- INITIALIZE doesn't clear PIV or OpenPGP.

The question is the command `80 54 6B 00` and needs no PIN. The answer is a version byte (1), then two bytes for each module: its code, and flags (1 = built in, 2 = something of it is stored).

## Add a module

1. Put the code behind a Cargo feature in `firmware/Cargo.toml`, and pass the feature on in `stm32u5/app/Cargo.toml` and `stm32u5/emu/Cargo.toml`.
2. If it is a card application: implement `Applet` (`firmware/src/protocol/applets.rs`) and add it to `Applets` there. The dispatcher needs no change. If it stores objects, count its worst case in `non_sc_hsm_objects` (`layout/src/geometry.rs`).
3. Add it to `firmware/modules.toml` and `firmware/src/modules.rs` with a new code, and to `MODULES` in `tools/python/mldsa-ca.py`. Never reuse a code. Say in `has_data` how to tell that something of it is stored.
4. Add a test for it to `stm32u5/tests/test_modules.py`: that it works when built in, and is refused when not.
5. Run `tools/modules.py check`, then `test` and `build`. The picker shows it without a change.

A module for a single board whose images aren't ready made gets `only = "feature of that board"`. `check` then looks at `stm32h7/app` and `stm32h7/emu`, and the picker leaves it out.

Every optional module multiplies the number of images, so leave out combinations that make no sense with `needs` and `clashes`. `off = "reason"` keeps a module out of every ready-made image.

## What is not a module yet

- **Loading from the browser.** The picker downloads a file. Writing to the board over WebUSB needs a real board to test with.
- **Version 4's signing chip.** Its firmware is on another branch.

## How it is tested

`tools/modules.py test` takes every combination, and one with the switched-off modules, and runs the unit tests with each board's settings, then the whole firmware on an emulated Cortex-M33 (the version 5 program with stand-ins for pins and flash controller). `test_modules.py` uses each module that is in and checks that each one that isn't is refused.

Version 3's ready-made images were also started one by one in an RP2350 simulator: each reports its modules, answers or refuses each card, makes a key, signs, and signs again after a restart (`tests/emulator/start.py`). Version 5's ready-made images have no such simulator, so only the shared program was tested, not its hardware start-up.

No image has run on a real board.
