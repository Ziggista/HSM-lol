# PKCS#11 driver for the ML-DSA-65 keys

`pico2hsm_pkcs11` lets standard software use the board's ML-DSA-65 signing
keys: those in the main chip, and those in board version 4's W72. Written for
running an issuing CA.

| Keys | Driver |
|---|---|
| ML-DSA-65 | this one |
| RSA, P-256, P-384 | OpenSC's `opensc-pkcs11`, as for any SmartCard-HSM |

A separate driver, not a change to OpenSC: the ML-DSA commands are this
project's own (`docs/SC_HSM_APDU_REFERENCE.md`), and OpenSC has no card driver
with post-quantum keys to build on.

## What stays on the board

- The private key. The driver has no way to ask for it.
- The user PIN check, with its limited attempts.
- The press: a board with an APPROVE button waits for one press for **every**
  signature, whatever software asks. A missed press gives
  `CKR_FUNCTION_REJECTED`. `mldsa-ca.py touch --key N off` turns this off for
  one key, with the SO-PIN and a press. An automatic CA needs that, and then
  whoever controls the computer while it is logged in can sign.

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

    pkcs11-tool --module $M --login --keypairgen --key-type ML-DSA-65 --id 02 --label issuing-ca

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

## Settings (environment)

| Variable | Effect |
|---|---|
| `PICO2HSM_NEW_KEYS=w72` | new keys are made in the W72: no backup exists, at most four, and it must be paired |
| `PICO2HSM_ALLOW_HASH=1` | new keys may sign a hash, for messages over 4,000 bytes; the board can't check what a hash stands for |
| `PICO2HSM_PROMPT=0` / `1` | never / always say "press APPROVE" on standard error (default: only on a terminal) |

## Limits

- ML-DSA-65 only, "pure", with an empty context: what certificates use.
- A key made without `PICO2HSM_ALLOW_HASH=1` signs up to 4,000 bytes. That is
  enough for certificates, but a revocation list passes it at roughly 100
  entries. Decide when making the key. W72 keys can never sign a hash.
- Keys show only after login, since the board gives public keys only then.
- No certificates are stored: one with ML-DSA is larger than a file on the
  board can be. Keep them in files or in the CA software.
- No PIN change, set-up or key import: use `sc-hsm-tool` and `mldsa-ca.py`.

## Tests

`cargo test`, and against a whole board without hardware:

- `virtual_board` in `firmware/src/sim_tests.rs`: the firmware's code on the
  PC, with a simulated W72, seen by pcscd as a smart card. Needs vsmartcard's
  `vpcd`.
- `tests/emulator_bridge.py`: the same for the real firmware image in the
  emulator (no W72 there).
- `tests/run.sh`: keys, signatures, refusals and a small CA against either.
