# OpenBao with post-quantum HSM keys

A patch for [OpenBao](https://openbao.org) 2.7.4, a certificate authority and secrets server, so that it can do these with keys in the HSM:

| Job | Key in the HSM | Needs |
| --- | --- | --- |
| Run a CA: issue, revoke, revocation lists | ML-DSA-87 | OpenBao as released, with its plugin 0.4.0 |
| Unlock OpenBao's own storage at start-up | ML-KEM-1024 | **the patched plugin** |
| Encrypt data for other programs (`transit`) | ML-KEM-1024 | **the patched plugin** |
| Answer "is this certificate revoked?" online (OCSP) | ML-DSA-87 | **the patched server** |

The patched server also makes ML-DSA-87 the default where OpenBao used ML-DSA-44.

**Tested** with a software test token, and with this project's own driver and the version 5 firmware in an emulator (branch `claude/project-thread-15ng4l`, commit 8f8c34c, 2026-12-31). **Not on a real board.** The emulator presses APPROVE by itself, so waiting for a press is untested.

If you don't need OCSP, use OpenBao's own release with the patched plugin. You then keep its web page and signed downloads.

## Build

Needs Linux, git, gcc and Go 1.27. It takes a few minutes.

```sh
./build.sh          # makes bin/bao and bin/openbao-plugin-kms-pkcs11, and prints their checksums
```

## Set up

Make two keys in the HSM: ML-DSA-87 for the CA, ML-KEM-1024 for the storage. Keep them separate, because they need different settings (see "Before you rely on it").

`bao.hcl`:

```hcl
plugin_directory = "/opt/openbao/plugins"
plugin "kms" "pkcs11" {
  command   = "openbao-plugin-kms-pkcs11"
  version   = "v0.4.0"
  sha256sum = "…"                                    # printed by build.sh
  args      = ["-alias=hsm=/path/to/driver.so"]
}
seal "pkcs11" {
  lib       = "hsm"
  slot      = "0"
  key_label = "unseal"
  mechanism = "ML_KEM"
}
storage "raft" {
  path    = "/var/lib/openbao"
  node_id = "one"
}
listener "tcp" {
  address       = "0.0.0.0:8200"
  tls_cert_file = "/etc/openbao/tls.pem"
  tls_key_file  = "/etc/openbao/tls.key"
  tls_key_exchange_preferences = ["SecP384r1MLKEM1024"]    # clients without it can't connect
}
api_addr     = "https://bao.lab:8200"
cluster_addr = "https://bao.lab:8201"
```

Give the PIN in the environment as `BAO_HSM_PIN`, not in this file. Then:

```sh
bao operator init                    # once. Keep the recovery keys; after this it unlocks by itself

bao write sys/external-keys/configs/hsm plugin=pkcs11 lib=hsm slot=0 pin=-        # reads the PIN from standard input
bao write sys/external-keys/configs/hsm/keys/issuing label=issuing
bao write -f sys/external-keys/configs/hsm/keys/issuing/grants/pki
bao secrets enable pki
bao write -field=csr pki/intermediate/generate/kms external_key_ref=hsm:issuing common_name="Lab Issuing CA"
# have the root sign it, then:
bao write pki/intermediate/set-signed certificate=@chain.pem
```

## Compromises

- **The unlock secret leaves the HSM.** ML-KEM only agrees on a 32-byte secret. OpenBao reads it and does the AES-256 decryption in its own memory. The private key stays in the HSM. OpenBao's RSA unlock exposes the storage key in memory in the same way.
- **Not every step is post-quantum.** `SecP384r1MLKEM1024` protects connections, but the server's own TLS certificate can stay elliptic-curve until your clients accept ML-DSA.
- **Clients lag behind.** Go's OCSP code, and so OpenBao's own check of client certificates, can't read ML-DSA replies. OpenSSL 3.5 and later can.
- **Certificates are bigger.** A certificate for a P-384 key was about 5,000 bytes when signed with ML-DSA-87, against 3,700 with ML-DSA-65.
- **ML-KEM keys can't get certificates here.** A certificate request has to be signed by its own key, and an ML-KEM key can't sign.
- **It's our own version.** Every OpenBao update means applying the patch again. The build has no web page. OpenBao's project rejects AI-written changes, so don't expect this patch upstream.

## Before you rely on it

- **Back up the ML-KEM key first.** If it is lost, everything in OpenBao is lost. The recovery keys don't replace it.
- **Unlocking without a person needs the APPROVE press off** for the ML-KEM key, and the PIN stored on the server. Then anyone who controls the server can unlock the storage. The CA key can still ask for a press.
- **If you keep the press on for the ML-KEM key**, add `health_check_enabled = false` to `seal`. Otherwise OpenBao tests the key every 10 minutes, and each test waits for a press.
- **One board, one OpenBao.** The board serves one logged-in program. The CA and the unlocking share one plugin process, so one board is enough, but no other program can use it meanwhile.
- **New roles with `key_type=mldsa` now ask for ML-DSA-87.** Set `key_bits=65` to accept smaller keys. Existing roles keep their setting.
- An HSM key signs at most about 4,000 bytes unless it was made with `--allow-hash`. A revocation list passes that at about 100 entries.

## Test

```sh
(cd test-token && cargo build --release)
python3 -m venv /tmp/venv && /tmp/venv/bin/pip install cryptography==51.0.1
BAO=$PWD/bin/bao PLUGIN=$PWD/bin/openbao-plugin-kms-pkcs11 PYTHON=/tmp/venv/bin/python ./test.sh
```

About a minute. It runs a CA on an ML-DSA-87 key, checks the certificates, revocation list and OCSP reply with OpenSSL's code, restarts OpenBao to see it unlock, and swaps the ML-KEM key to see it stay locked. `BITS=65` tries ML-DSA-65. `STOCK=1` tries an unpatched server with the patched plugin. `MODULE=…` tries another PKCS#11 driver, without the key swap.

With the project's driver, on a board set up with an ML-DSA-87 key `issuing` and an ML-KEM-1024 key `unseal`:

```sh
PICO2HSM_PROMPT=0 MODULE=/path/to/libpico2hsm_pkcs11.so PIN=… CA_KEY=issuing UNSEAL_KEY=unseal \
BAO=$PWD/bin/bao PLUGIN=$PWD/bin/openbao-plugin-kms-pkcs11 PYTHON=/tmp/venv/bin/python ./test.sh
```

`test-token/` is a PKCS#11 driver that keeps its keys in a plain file. **It protects nothing. Use it only for this test.**

## What the patches change

- `patches/go-kms-wrapping.patch`: ML-KEM-768 and ML-KEM-1024 in the PKCS#11 plugin. Stored form: a version byte, the ML-KEM ciphertext, then AES-256-GCM output. The AES key and nonce come from the shared secret through HKDF-SHA-384. It calls `C_DecapsulateKey` through the driver's PKCS#11 3.2 interface.
- `patches/openbao.patch`: OCSP replies signed with ML-DSA, and the new default.

OpenBao and the patches are under the Mozilla Public License 2.0. The patch also adds a public domain PKCS#11 header.
