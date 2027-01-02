# PKCS#11 driver for the post-quantum keys

`pico2hsm_pkcs11` lets standard software use the board's ML-DSA signing
keys and ML-KEM keys: those in the main chip, and those in the W72 of the ball version. Written for
running an issuing CA.

| Keys | Driver |
|---|---|
| ML-DSA-87, ML-DSA-65, ML-KEM-1024, ML-KEM-768 | this one |
| RSA, P-384, P-521 | OpenSC's `opensc-pkcs11`, as for any SmartCard-HSM |

A separate driver, not a change to OpenSC: the ML-DSA commands are this
project's own (`docs/SC_HSM_APDU_REFERENCE.md`), and OpenSC has no card driver
with post-quantum keys to build on.

## What stays on the board

- The private key. The driver has no way to ask for it.
- The user PIN check, with its limited attempts.
- The press: a board with an APPROVE button waits for one press for **every**
  signature and every decapsulation, whatever software asks. A missed press gives
  `CKR_FUNCTION_REJECTED`. `mldsa-ca.py touch --key N off` turns this off for
  one key, with the SO-PIN and a press. An automatic CA needs that, and then
  whoever controls the computer while it is logged in can sign.

On a "Large" box with its keys the PIN stays there too: the driver reports a
token with its own way to log in (`CKF_PROTECTED_AUTHENTICATION_PATH`), a login
without a PIN waits until it is typed on the box, and one with a PIN is refused
(`CKR_PIN_INVALID`) before anything is sent. So leave out `--pin` and
`pin-value`. For a program that logs in with nobody there, such as OpenBao, see
`mldsa-ca.py pins-from pc` in `docs/STM32U5.md`.

While a program is logged in it holds the board alone, so no other program can
use its login. That also means `mldsa-ca.py` and OpenSC can't reach the board
until it logs out or ends.

## Build

    cd pkcs11 && cargo build --release

Needs `libpcsclite-dev` and `pcscd` on Linux. The result is
`target/<your platform>/release/libpico2hsm_pkcs11.so`.

## Use

`$M` is that file's full path. The board must be initialised
(`sc-hsm-tool --initialize`).

Make a key, with OpenSC 0.27 or later:

    pkcs11-tool --module $M --login --keypairgen --key-type ML-DSA-87 --id 02 --label issuing-ca
    pkcs11-tool --module $M --login --keypairgen --key-type ML-KEM-1024 --id 03 --label files

The ID's first byte is the board's key number, the same as `mldsa-ca.py --key`
(there in decimal).

OpenSSL 3.5 or later with
[pkcs11-provider](https://github.com/latchset/pkcs11-provider) 1.3, `$M` as its
`pkcs11-module-path`:

    openssl req -new -key "pkcs11:object=issuing-ca;type=private" -subj "/CN=Lab Issuing CA" -out i.csr
    openssl x509 -req -in leaf.csr -CA i.pem -CAkey "pkcs11:object=issuing-ca;type=private" ...

OpenBao 2.7 with its `kms-pkcs11` plugin 0.3 (a CA server; needs the login all
the time, so the board is its alone):

    # server configuration; the alias is written name=path
    plugin "kms" "pkcs11" { command = "openbao-plugin-kms-pkcs11_linux_amd64_v1"  version = "v0.3.0"
                            sha256sum = "..."  args = ["-alias=hsm=/path/libpico2hsm_pkcs11.so"] }

    bao write sys/external-keys/configs/hsm plugin=pkcs11 lib=hsm slot=0 pin=-
    bao write sys/external-keys/configs/hsm/keys/issuing label=issuing-ca
    bao write -f sys/external-keys/configs/hsm/keys/issuing/grants/pki
    bao secrets enable pki
    bao write -field=csr pki/intermediate/generate/kms external_key_ref=hsm:issuing common_name="Lab Issuing CA"
    # have the root sign it, then:
    bao write pki/intermediate/set-signed certificate=@chain.pem

`pin=-` reads the PIN from standard input. OpenBao then keeps it in its own
encrypted storage.

ML-KEM with the same OpenSSL set-up. The first command needs only the public key
and runs anywhere; the second runs on the board and waits for APPROVE:

    openssl pkey -in "pkcs11:object=files;type=private" -pubout -out files.pub
    openssl pkeyutl -encap -pubin -inkey files.pub -out ciphertext -secret secret
    openssl pkeyutl -decap -inkey "pkcs11:object=files;type=private" -in ciphertext -secret secret

Programs call `C_DecapsulateKey`, which is in the 3.2 function list
(`C_GetInterface`). It gives a session object whose 32-byte `CKA_VALUE` the
program reads: the board keeps the key, the program gets the secret.

## Settings (environment)

| Variable | Effect |
|---|---|
| `PICO2HSM_NEW_KEYS=w72` | new keys are made in the W72: no backup exists, at most four, it must be paired, and DIP switch 7 on, which makes the PIN the W72's own |
| `PICO2HSM_ALLOW_HASH=1` | new keys may sign a hash, for messages over 4,000 bytes; the board can't check what a hash stands for |
| `PICO2HSM_PROMPT=0` / `1` | never / always say "press APPROVE" or "type the user PIN on the box" on standard error (default: only on a terminal) |

## Limits

- ML-DSA is "pure", with an empty context: what certificates use.
- A key made without `PICO2HSM_ALLOW_HASH=1` signs up to 4,000 bytes. That is
  enough for certificates, but a revocation list passes it at roughly 100
  entries. Decide when making the key. W72 keys are ML-DSA-87 and can
  never sign a hash.
- A damaged ML-KEM ciphertext gives another secret and no error, as FIPS 203
  asks. The program notices when what it decrypts makes no sense.
- `pkcs11-tool` 0.27.1 makes ML-KEM keys but has no command to use them.
- Keys show only after login, since the board gives public keys only then.
- No certificates are stored: one with ML-DSA is larger than a file on the
  board can be. Keep them in files or in the CA software.
- No PIN change, set-up or key import: use `mldsa-ca.py` or `sc-hsm-tool`.

## Tests

`cargo test`, and against a whole board without hardware:

- `tests/emulator_bridge.py`: the real firmware image in the RP2350 emulator, or
  with `--stm32u5` board version 5 in QEMU, seen by pcscd as a smart card. Needs
  vsmartcard's `vpcd`. There is no W72 in either.
- `tests/run.sh`: keys, signatures, ML-KEM (also through `kem.py`),
  refusals and a small CA against it.
- `tests/pin_pad.sh`, and `run.sh` with `KEYS=`: PINs typed on the keys of
  "Large", with our tools, OpenSSL and OpenSC, and a look through everything the
  computer sent for those PINs. Needs the bridge with `--stm32u5 --keys` and
  `tests/pinpad_ifd.c` in place of `vpcd`, which has no PIN pad.
