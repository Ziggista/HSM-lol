# A post-quantum PKI lab with YubiKeys and low-cost HSMs

As of 30 December 2026. Prices are for Australia where I could find them. EUR is converted at the ECB rate of 28 December, [1 EUR = 1.6424 AUD](https://husfarm.com/exchange-rates/aud/).

## What to do first

Build the post-quantum CA in software, where the whole workflow works today. Use cheap classical hardware to practise physical backups, and hold most of the YubiKey money until post-quantum models go on sale.

| Step | Item | Cost | What it teaches |
| --- | --- | --- | --- |
| 1 | SoftHSM, OpenSSL 3.5 and pkcs11-provider | Free | ML-DSA root and issuing CA, post-quantum TLS, encrypted key backup, split keys |
| 2 | Apply for the [Yubico PQC beta](https://www.yubico.com/pqc-beta-program/) | Not published | ML-DSA and ML-KEM keys in PIV, if you're accepted |
| 3 | 1 × [Solo 2 Hacker](https://solokeys.com/collections/hacker), if you're happy to build firmware | US$35, plus US$14 shipping outside the US and EU | A real ML-DSA-44 key on a USB device |
| 4 | 2 × SmartCard-HSM 4K card, plus one reader | about A$112, plus the reader (about US$14 at a US shop) | Encrypted export, restore to a second device and split keys in hardware, with classical keys only |
| 5 | 2 × YubiKey 5 NFC or 5C NFC, firmware 5.7 or later | about A$200 | Cloned offline root, attestation, smart card login, with classical keys only |
| Later | 1 × Feitian ePass2003 PQC token | US$99, shipping included | ML-DSA keys in hardware, once Feitian confirms the points below |

Steps 4 and 5 come to about A$312 plus the reader, before shipping, import costs and any tax. The Solo 2 Hacker adds US$49 with shipping.

- **Don't buy more than two YubiKey 5s yet.** They can't do PQC and can't be upgraded. Two is enough to practise a cloned root.
- **Pick the Solo 2 Hacker, not the Secure model, for now.** Only the Hacker accepts firmware you build yourself, and SoloKeys hasn't published signed firmware with ML-DSA (details below).
- **Buy HSMs in pairs.** You can't practise restoring to a replacement device with only one.
- **Leave the YubiHSM 2 out.** It costs US$715 and has no published PQC support.

### Ask Feitian before buying the PQC token

- [ ] Is there a Linux PKCS#11 library that supports ML-DSA and ML-KEM?
- [ ] Can keys be imported, or exported in encrypted form, for backup?
- [ ] Is it sold and shipped to Australia in single units?

## Post-quantum (PQC) options

The cheapest PQC hardware I found is the Solo 2 Hacker at US$35, but you have to build its firmware. No low-cost device I found combines PQC keys with documented key backup and split keys. For now, practise PQC backups in SoftHSM and hardware backups on the SmartCard-HSM.

ML-DSA and SLH-DSA are for signing, so a CA needs one of those. ML-KEM is for key exchange.

| Option | PQC support | Price | Status |
| --- | --- | --- | --- |
| [SoftHSM, built from its main branch](https://github.com/softhsm/SoftHSMv2) | ML-DSA, ML-KEM, SLH-DSA | Free | Works; I built a CA with it (exercises 1 to 3) |
| [Feitian ePass2003 with PQC](https://www.ftsafe.com/store/product/epass2003-pqc-support/) | ML-DSA-44/65/87, ML-KEM-512/768/1024 | US$99, shipping included | In Feitian's shop; the page doesn't mention drivers or key backup |
| [SoloKeys Solo 2](https://github.com/solokeys/solo2) | ML-DSA-44 only, in PIV; also in FIDO2 on the Hacker model | [US$34 to US$46](https://solokeys.com/collections/solo-2-secure) | In the source code; no public signed firmware yet |
| [Tillitis TKey](https://shop.tillitis.se/products/tkey) with the [ML-DSA signer app](https://github.com/tillitis/tkey-pq-device-signer) | ML-DSA-44 only | 880 SEK | Sold out; I found no PKCS#11 or X.509 support |
| [Post-quantum YubiKey](https://www.yubico.com/pqc-beta-program/) | ML-DSA and ML-KEM in PIV | Not published | Beta since 3 November 2026, by application, not for production |
| [Cryptnox smart card](https://cryptnox.com/post-quantum-cryptography-smart-card/) | ML-DSA, ML-KEM | Not published | Demo cards on request |

These don't have it:

- **Retail YubiKey 5:** [no ML-DSA in firmware 5.8](https://deployopen.com/post-quantum/readiness/authentication-tokens-smart-cards-and-passkeys/yubikey/signatures-and-certificates), and firmware can't be upgraded.
- **YubiHSM 2:** [nothing published](https://deployopen.com/post-quantum/readiness/hardware-security-modules/yubihsm/support-status) as of 3 December 2026.
- **SmartCard-HSM and Nitrokey HSM 2:** neither feature list mentions it.
- **NetHSM:** [planned, with no date](https://docs.nitrokey.com/nethsm/faq).
- **Token2:** [planned, not offered yet](https://www.token2.com/blog/105).
- **Pico HSM:** listed only as an optional part of the [paid commercial edition](https://github.com/polhenarejos/pico-hsm).

### SoloKeys Solo 2

The Solo 2 is an open-source USB key that comes in two models. This is from its source code, shop and forum as of 30 December 2026. I haven't tested one.

| | Hacker | Secure |
| --- | --- | --- |
| ML-DSA-44 in PIV | [Yes](https://github.com/solokeys/solo2/blob/main/examples/POST_QUANTUM.md) | Yes |
| ML-DSA-44 in FIDO2 | Yes | No, because it isn't standard yet |
| Firmware you build yourself | Yes | No, SoloKeys-signed only |
| Can you get ML-DSA today? | Yes, by building the current source | Only by asking SoloKeys for test firmware |

- **Release status:** SoloKeys [said in July 2026](https://github.com/solokeys/solo2/discussions/205) that PIV is released to both models. But the newest [public release](https://github.com/solokeys/solo2/releases) is from August 2022, and the `solo2 update` command installs that one. In September, people who wanted the new firmware were told to request it.
- **New keys:** the shop pages don't say which firmware they ship with, and don't mention PIV or PQC.
- **No backup:** the PIV code can't import or export an ML-DSA key, so you can't clone a root onto two of them.
- **No attestation:** the PIV code refuses attestation requests, so you can't prove that a key was made on the device.
- **Rough edges:** testers reported that P-384 key generation hangs and RSA is missing.
- **CA use:** the supplied demo signs a message, and OpenSSL verifies it. I found no PKCS#11 module that would let OpenSSL sign certificates with it, so expect to write some glue code.
- **Protection:** the Hacker model is unlocked by design and runs unsigned firmware. Use it for throwaway lab keys.

### CA software

Two popular CA servers don't fit this lab yet, so the exercises use plain OpenSSL.

- **step-ca:** ML-DSA is [still an open request](https://github.com/smallstep/certificates/issues/2717). A maintainer reported some progress in September 2026.
- **EJBCA Community 9.6:** it issues [composite certificates](https://www.ejbca.org/resources/new-release-announcement-ejbca-community-edition-9-6/), which pair ML-DSA with a classical key. HSM tokens now need the paid edition.

### Backing up post-quantum keys

I tested two methods in software, and both work with split keys.

| Method | What you store | Good for | Weak point |
| --- | --- | --- | --- |
| Wrapped key (exercise 3) | The key encrypted under an AES key, and that AES key split 2-of-3 | Moving a key between HSMs | The key must be created as exportable |
| Seed (exercise 4) | The 32-byte seed that generates the key, split 2-of-3 | An offline root you can print on paper | The seed exists outside the HSM when you make it |

An ML-DSA-65 private key came to about 4 KB when wrapped, but its seed is only 64 hex characters.

## Backup, export and split keys compared

| Device | Can a private key leave? | How you back it up | Split keys |
| --- | --- | --- | --- |
| YubiKey 5 (PIV) | No, never | Create the key off the device, then import it into two or more YubiKeys | None built in. Split the passphrase of an offline backup instead |
| SmartCard-HSM 4K, Nitrokey HSM 2 | Yes, encrypted, if set up for it before the key is made | Wrap the key under a Device Key Encryption Key (DKEK), then unwrap it on another device with the same DKEK | Yes, three ways (below) |
| YubiHSM 2 | Yes, encrypted, if the key was created as `exportable-under-wrap` | Export under a wrap key, then import on a second YubiHSM | M-of-N on the wrap key, done in software |
| Pico HSM | Yes, encrypted, for keys in a key domain | DKEK, as with SmartCard-HSM | DKEK shares and an n-of-m scheme |

Whether a key can be exported is fixed when it is created. Decide on backups before generating anything you care about.

### "Split key" means three different things

1. **All shares required.** A SmartCard-HSM set up with three DKEK shares needs [all three imported](https://github.com/OpenSC/OpenSC/wiki/SmartCardHSM). Losing one means you can't rebuild the DKEK on a new device.
2. **Threshold (M-of-N).** Any 2 of 3 shares will do. On the SmartCard-HSM this protects the *password* of a DKEK share. On the YubiHSM 2 it splits the *wrap key*. Yubico states that the splitting happens [in the software, and the device is unaware of it](https://docs.yubico.com/hardware/yubihsm-2/hsm-2-user-guide/hsm2-backup-restore.html).
3. **Shared control of use.** Several people must authenticate before the key can sign. The SmartCard-HSM [enforces this itself](https://www.smartcard-hsm.com/features.html). For the Nitrokey HSM 2, this mode is [supported only in OpenSCDP](https://docs.nitrokey.com/en/nitrokeys/features/hsm/n-of-m-schemes), not OpenSC.

The first two protect the backup. Only the third stops one person from using the live key.

**Encrypted export still has a weak point.** Someone holding the device, every DKEK share and the share passwords can [recover an RSA key in plain text](https://raymii.org/s/articles/Decrypt_NitroKey_HSM_or_SmartCard-HSM_private_keys.html). That is by design, so store the shares and the wrapped key files apart.

## YubiKeys for PKI

A YubiKey works well as a small offline CA or a user smart card, but it is not a full HSM.

- **Algorithms:** firmware 5.7 and later supports [RSA up to 4096, P-256, P-384 and Ed25519](https://docs.yubico.com/hardware/yubikey/yk-tech-manual/yk5-apps-piv.html).
- **Capacity:** up to [24 PIV certificates](https://docs.yubico.com/hardware/yubikey/yk-tech-manual/yk5-firmware-5.7.html).
- **No export:** a YubiKey [will never return a private key](https://docs.yubico.com/yesdk/users-manual/application-piv/private-keys.html).
- **PIN and touch rules** are fixed when the key is generated or imported.
- **Firmware can't be upgraded.** Avoid old or second-hand stock: versions before 5.7 have a [side-channel flaw in ECDSA](https://www.yubico.com/support/security-advisory-ysa-2024-03/).

### You must choose between backup and attestation

| Approach | Backup possible? | Can prove the key was made in hardware? | Use it for |
| --- | --- | --- | --- |
| Generate on the YubiKey | No | Yes, by attestation certificate | Issuing CA, user login keys |
| Generate offline, import to several | Yes | No | Root CA |

An issuing CA needs no backup, because the root can sign a new one. Vincent Bernat's [three-YubiKey offline PKI](https://vincent.bernat.ch/en/blog/2025-offline-pki-yubikeys) follows this pattern: two hold the root and one holds the intermediate.

## Low-cost HSM options

| Option | Price each | Strengths | Limits |
| --- | --- | --- | --- |
| [SoftHSM2](https://github.com/softhsm/SoftHSMv2/releases) | Free | Same PKCS#11 interface as real HSMs; 2.7.0 is the latest release | No hardware protection |
| [NetHSM test image](https://docs.nitrokey.com/nethsm/container/test-image) | Free | Network HSM with a REST API | Data store unencrypted; Nitrokey says never use it for production data |
| [Pico HSM](https://github.com/polhenarejos/pico-hsm) on a [Pico 2](https://core-electronics.com.au/raspberry-pi-pico-2.html) | A$8.70 | Open firmware, DKEK, n-of-m | Hobby-grade protection (below) |
| [SmartCard-HSM 4K card](https://www.cardomatic.de/en/p/smartcard-hsm-4k-dual-if) | €34 ex VAT, about A$56 | Same key sizes as the USB token | Needs a smart card reader; shipping to Australia not confirmed |
| [SmartCard-HSM 4K USB](https://www.cardomatic.de/en/p/smartcard-hsm-4k-usb-token) | €64 ex VAT, about A$105 | RSA-4096, ECC to 521 bits, AES; full DKEK features | Shipping to Australia not confirmed |
| [Nitrokey HSM 2](https://shop.nitrokey.com/shop/nkhs2-nitrokey-hsm-2-7) | €109, about A$179 | Same backup approach, good documentation | No Ed25519; RSA-4096 signing takes about 4 seconds; page also says "by inquiry only" |
| [YubiHSM 2 v2.4](https://www.yubico.com/au/product/yubihsm-2-series/yubihsm-2/) | US$715 inc GST | Ed25519, audit log, 16 domains, easy M-of-N backup | Price |

Notes:

- **Pico HSM:** researchers have [extracted protected secrets from the RP2350 chip](https://raspberrypi.com/news/security-through-transparency-rp2350-hacking-challenge-results-are-in), and some of those attacks have no fix on the chips tested. Treat it as a teaching tool.
- **Nitrokey capacity:** its shop lists 55 RSA-2048 keys, while its [FAQ](https://docs.nitrokey.com/nitrokeys/hsm/faq) says 20. Either is plenty for a lab.
- **Side-channel flaw:** Nitrokey says its products contain [no Infineon chips](https://www.nitrokey.com/de/news/2024/nitrokeys-bieten-investitionssicherheit-ohne-infineons-sicherheitsl%C3%BCcke), the maker behind the YubiKey flaw. I couldn't confirm the chip in the SmartCard-HSM token.
- **Used enterprise HSMs (nShield, Luna):** I'd skip these. nShield features are [licensed per serial number, and transfers cost extra](https://nshielddocs.entrust.com/lts-docs/licensing/nshield-licensing.html). I didn't find reliable reports on second-hand Luna units.

## Cheaper ways to do it

| Swap | Price | What you give up |
| --- | --- | --- |
| SmartCard-HSM 4K [card](https://www.cardomatic.de/en/p/smartcard-hsm-4k-dual-if) instead of the USB token | €34 ex VAT, about A$56, instead of about A$105 | Needs a reader; restoring means swapping cards, or a second reader |
| Same card from [CardLogix](https://www.cardlogix.com/product/smartcard-hsm-4k-id-1-and-sim-card/) in the US | US$37 to US$39 | Shipping to Australia not confirmed |
| [Token2 PIN+](https://www.token2.com/c/pin-plus-series) instead of a YubiKey | US$22 to US$28 | Less certain PIV support (below) |
| Wait for a YubiKey sale | A$62.30 to A$68.60 in a [November 2025 deal](https://www.ozbargain.com.au/product/yubico-yubikey-5c-nfc), now expired | Time |
| Pico HSM on a Pico 2 instead of a SmartCard-HSM | A$8.70 | Real tamper protection |

- **Token2:** the [product page](https://www.token2.com/products/pin-mini-c-release3-4-fido2-u2f-and-totp-security-key-with-pin-complexity) lists PIV with RSA-2048 to RSA-4096 only. A [third-party library](https://pkg.go.dev/github.com/telesma-app/token2/piv) also covers P-384, key import and attestation, but says the firmware decides what works. Don't assume that YubiKey tools or step-ca's YubiKey mode will work with it.
- **Swissbit iShield HSM:** this is not a cheaper match. It handles [RSA-2048 and ECC to 384 bits](https://www.swissbit.com/en/products/cybersecurity/swissbit-ishield-hsm), and its page describes no backup or split keys.

I found nothing cheaper than the SmartCard-HSM card that combines a secure chip, encrypted key export and split keys.

## Lab design

Run two hierarchies side by side, so that you can compare them.

| Role | Post-quantum, in software | Classical, in hardware |
| --- | --- | --- |
| Root CA | ML-DSA-65 in one SoftHSM token | P-384 on YubiKey A, cloned to YubiKey B |
| Issuing CA | ML-DSA-65 in a second token | P-384 on SmartCard-HSM 1, restored to SmartCard-HSM 2 |
| Server or user | ML-DSA-44 certificate, TLS with X25519MLKEM768 | Key generated in slot 9a of either YubiKey |
| Root backup | Seed or wrapping key split 2-of-3 | Encrypted file, with its passphrase split 2-of-3 |

When post-quantum hardware arrives, move the left column onto it. [step-ca](https://smallstep.com/docs/step-ca/cryptographic-protection/) can run the right column through YubiKey PIV and PKCS#11, using its `step-ca:hsm` container image.

## Exercises

Exercises 1 to 4 are post-quantum and need no hardware.

### 1. Post-quantum root CA in SoftHSM (no hardware)

I ran this on Ubuntu 24.04. It made an ML-DSA-65 root and signed an ML-DSA-44 server certificate, which verified. The root key was marked "never extractable".

You need three builds, because the released SoftHSM 2.7.0 [doesn't include ML-DSA](https://github.com/letsencrypt/boulder/pull/9238):

- OpenSSL 3.5 or later. I used 3.5.0, installed in `/opt/ossl35`.
- SoftHSM from its main branch (commit 76219bb).
- [pkcs11-provider](https://github.com/latchset/pkcs11-provider) from its main branch (commit 749835a).

```bash
# SoftHSM, from its source folder
cmake -B build -DENABLE_MLKEM=ON -DENABLE_MLDSA=ON -DENABLE_SLHDSA=ON \
  -DOPENSSL_ROOT_DIR=/opt/ossl35 -DCMAKE_PREFIX_PATH=/opt/ossl35 \
  -DCMAKE_INSTALL_PREFIX=/opt/sh2pq -DCMAKE_INSTALL_RPATH=/opt/ossl35/lib
cmake --build build -j && sudo cmake --install build

# pkcs11-provider, from its source folder; this creates b/src/pkcs11.so
PKG_CONFIG_PATH=/opt/ossl35/lib/pkgconfig meson setup b && ninja -C b
```

Save this as `ossl.cnf`, with your own path to `pkcs11.so`:

```ini
openssl_conf = init
[init]
providers = prov
[prov]
default = d
pkcs11 = p
[d]
activate = 1
[p]
module = /path/to/pkcs11-provider/b/src/pkcs11.so
pkcs11-module-path = /opt/sh2pq/lib/softhsm/libsofthsm2.so
pkcs11-module-token-pin = 123456
activate = 1
[req]
distinguished_name = dn
x509_extensions = v3
[dn]
[v3]
basicConstraints = critical,CA:TRUE
keyUsage = critical,keyCertSign,cRLSign
```

Then create the CA:

```bash
mkdir -p tokens && echo "directories.tokendir = $PWD/tokens" > softhsm2.conf
export SOFTHSM2_CONF=$PWD/softhsm2.conf OPENSSL_CONF=$PWD/ossl.cnf
export LD_LIBRARY_PATH=/opt/ossl35/lib PATH=/opt/ossl35/bin:/opt/sh2pq/bin:$PATH
ROOT="pkcs11:token=pq-root;object=root;type=private"

softhsm2-util --init-token --free --label pq-root --so-pin 12345678 --pin 123456

# Prints "Error writing key(s)" because the key can't leave the token. The key is still created.
openssl genpkey -propquery "provider=pkcs11" -algorithm ML-DSA-65 \
  -pkeyopt "pkcs11_uri:pkcs11:token=pq-root;object=root;id=%01"

openssl req -new -x509 -key "$ROOT" -days 3650 -subj "/CN=PQ Lab Root" -out root.pem

openssl genpkey -algorithm ML-DSA-44 -out leaf.key
openssl req -new -key leaf.key -subj "/CN=server.lab" -out leaf.csr
openssl x509 -req -in leaf.csr -CA root.pem -CAkey "$ROOT" -CAcreateserial -days 90 -out leaf.pem
openssl verify -CAfile root.pem leaf.pem
```

The certificates are much bigger than usual: the root was about 7.5 KB as a PEM file. That makes this a good way to find software that can't cope.

### 2. Post-quantum chain and TLS (no hardware)

I ran this with OpenSSL 3.5.0. The client verified the chain, and the connection used an ML-DSA-44 signature with X25519MLKEM768 key exchange. The handshake sent the client about 14 KB.

These keys are plain files, to keep the exercise short. Use the exercise 1 setup to keep them in SoftHSM.

```bash
printf 'basicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign,cRLSign\n' > root.ext
printf 'basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign,cRLSign\n' > ca.ext
printf 'basicConstraints=critical,CA:FALSE\nsubjectAltName=DNS:server.lab\nextendedKeyUsage=serverAuth\nkeyUsage=critical,digitalSignature\n' > leaf.ext

openssl req -new -newkey ML-DSA-65 -nodes -keyout root.key -subj "/CN=PQ Root" -out root.csr
openssl x509 -req -in root.csr -signkey root.key -days 3650 -extfile root.ext -out root.pem
openssl req -new -newkey ML-DSA-65 -nodes -keyout iss.key -subj "/CN=PQ Issuing" -out iss.csr
openssl x509 -req -in iss.csr -CA root.pem -CAkey root.key -days 1825 -extfile ca.ext -out iss.pem
openssl req -new -newkey ML-DSA-44 -nodes -keyout leaf.key -subj "/CN=server.lab" -out leaf.csr
openssl x509 -req -in leaf.csr -CA iss.pem -CAkey iss.key -days 90 -extfile leaf.ext -out leaf.pem
openssl verify -CAfile root.pem -untrusted iss.pem leaf.pem

openssl s_server -accept 44330 -cert leaf.pem -key leaf.key -cert_chain iss.pem \
  -groups X25519MLKEM768 -tls1_3 -www &
sleep 1
echo | openssl s_client -connect 127.0.0.1:44330 -servername server.lab \
  -verify_hostname server.lab -CAfile root.pem -groups X25519MLKEM768
kill %1
```

### 3. Back up a post-quantum key with split custody (no hardware)

This is the SmartCard-HSM backup idea applied to an ML-DSA key. I ran it: one share was refused, two shares restored the key to a second token, and its signature verified against the original public key.

The AES wrapping key exists briefly in the script's memory, so this is for practice only. Set `LD_LIBRARY_PATH` and `PATH` as in exercise 1.

```bash
sudo apt install ssss
pip install PyKCS11   # in a virtual environment
mkdir -p tokens && echo "directories.tokendir = $PWD/tokens" > softhsm2.conf
export SOFTHSM2_CONF=$PWD/softhsm2.conf PKCS11_MODULE=/opt/sh2pq/lib/softhsm/libsofthsm2.so
for t in hsm-a hsm-b; do
  softhsm2-util --init-token --free --label $t --so-pin 12345678 --pin 123456
done
python3 pqwrap.py
```

Save this as `pqwrap.py`:

```python
"""Move an ML-DSA key between two PKCS#11 tokens, encrypted under an AES key split 2-of-3."""
import os, subprocess, PyKCS11 as P
from PyKCS11 import PyKCS11Lib, Mechanism
MLDSA_KEYGEN, MLDSA, AES_KWP = 0x1C, 0x1D, 0x210A   # PKCS#11 v3.2 mechanisms
CKK_ML_DSA, CKA_PARAMETER_SET, ML_DSA_65 = 0x4A, 0x61D, tuple((2).to_bytes(8, "little"))
lib = PyKCS11Lib(); lib.load(os.environ["PKCS11_MODULE"])
def login(label):
    slot = next(s for s in lib.getSlotList(tokenPresent=True) if lib.getTokenInfo(s).label.strip() == label)
    s = lib.openSession(slot, P.CKF_SERIAL_SESSION | P.CKF_RW_SESSION); s.login("123456"); return s
def ssss(args, text): return subprocess.run(args, input=text, text=True, capture_output=True)
def put_aes(s, raw):
    return s.createObject([(P.CKA_CLASS, P.CKO_SECRET_KEY), (P.CKA_KEY_TYPE, P.CKK_AES), (P.CKA_TOKEN, False),
        (P.CKA_SENSITIVE, True), (P.CKA_EXTRACTABLE, False), (P.CKA_WRAP, True), (P.CKA_UNWRAP, True), (P.CKA_VALUE, tuple(raw))])
a, b = login("hsm-a"), login("hsm-b")

pub, prv = a.generateKeyPair(
    [(P.CKA_TOKEN, True), (P.CKA_LABEL, "root"), (P.CKA_VERIFY, True), (CKA_PARAMETER_SET, ML_DSA_65)],
    [(P.CKA_TOKEN, True), (P.CKA_LABEL, "root"), (P.CKA_ID, (1,)), (P.CKA_SIGN, True), (P.CKA_PRIVATE, True),
     (P.CKA_SENSITIVE, True), (P.CKA_EXTRACTABLE, True)], Mechanism(MLDSA_KEYGEN))

wrap = os.urandom(32)
shares = ssss(["ssss-split","-t","2","-n","3","-x","-s","256","-q"], wrap.hex()+"\n").stdout.split()
blob = bytes(a.wrapKey(put_aes(a, wrap), prv, Mechanism(AES_KWP)))
open("root.wrapped","wb").write(blob); del wrap

def join(some):
    r = ssss(["ssss-combine","-t",str(len(some)),"-x","-q"], "\n".join(some)+"\n")
    return bytes.fromhex(r.stderr.strip().splitlines()[-1])
tmpl = [(P.CKA_CLASS, P.CKO_PRIVATE_KEY), (P.CKA_KEY_TYPE, CKK_ML_DSA), (P.CKA_TOKEN, True), (P.CKA_LABEL, "root"),
        (P.CKA_ID, (1,)), (P.CKA_SIGN, True), (P.CKA_PRIVATE, True), (P.CKA_SENSITIVE, True), (P.CKA_EXTRACTABLE, False)]
try:
    # A threshold-1 join uses one share as if it were the whole secret
    b.unwrapKey(put_aes(b, bytes.fromhex(shares[0].split("-")[1])), blob, tmpl, Mechanism(AES_KWP)); print("one share: UNEXPECTEDLY worked")
except P.PyKCS11Error as e: print("one share: refused", e)
new = b.unwrapKey(put_aes(b, join([shares[0], shares[2]])), blob, tmpl, Mechanism(AES_KWP))
sig = bytes(b.sign(new, b"hello", Mechanism(MLDSA)))
print("wrapped bytes:", len(blob), "| signature from hsm-b verifies on hsm-a:", a.verify(pub, b"hello", sig, Mechanism(MLDSA)))
print("tampered message verifies:", a.verify(pub, b"hellx", sig, Mechanism(MLDSA)))
```

### 4. Rebuild a post-quantum root from a split seed (no hardware)

I tested this: shares 1 and 3 rebuilt the seed, and the new key had the same public key. Do it on an offline machine, because the seed is the private key in another form.

```bash
openssl rand -hex 32 > seed.hex
openssl genpkey -algorithm ML-DSA-65 -pkeyopt hexseed:$(cat seed.hex) -out root.key
openssl pkey -in root.key -pubout -out before.pub
ssss-split -t 2 -n 3 -x -s 256 -q < seed.hex > shares.txt

# Rebuild from any two shares
sed -n '1p;3p' shares.txt | ssss-combine -t 2 -x -q 2> rebuilt.hex
openssl genpkey -algorithm ML-DSA-65 -pkeyopt hexseed:$(cat rebuilt.hex) -out rebuilt.key
openssl pkey -in rebuilt.key -pubout | cmp - before.pub && echo "same key"
```

### 5. Classical root CA in SoftHSM (no hardware)

I ran this on Ubuntu 24.04 with SoftHSM 2.6.1. The key was created as "never extractable" and the certificate verified.

```bash
sudo apt install softhsm2 opensc libengine-pkcs11-openssl ssss
mkdir -p ~/lab/tokens && cd ~/lab
echo "directories.tokendir = $HOME/lab/tokens" > softhsm2.conf
export SOFTHSM2_CONF=$PWD/softhsm2.conf
M=/usr/lib/softhsm/libsofthsm2.so

softhsm2-util --init-token --free --label lab-root --so-pin 12345678 --pin 123456
pkcs11-tool --module $M --token-label lab-root --login --pin 123456 \
  --keypairgen --key-type EC:secp384r1 --id 01 --label root

PKCS11_MODULE_PATH=$M openssl req -new -x509 -engine pkcs11 -keyform engine \
  -key "pkcs11:token=lab-root;object=root;type=private;pin-value=123456" \
  -sha384 -days 3650 -subj "/CN=Lab Root CA" -out root.pem
openssl verify -CAfile root.pem root.pem
```

### 6. Clone a root onto two YubiKeys

Not tested on hardware; I checked the options against the [ykman reference](https://docs.yubico.com/software/yubikey/tools/ykman/PIV_Commands.html). Do it on an offline machine, since the key exists as a file for a while.

```bash
# Change the default PIN, PUK and management key on each YubiKey first
ykman piv access change-pin
ykman piv access change-puk
ykman piv access change-management-key --generate --protect

openssl ecparam -name secp384r1 -genkey -noout -out root.key
openssl req -new -x509 -key root.key -sha384 -days 7300 -subj "/CN=Lab Root CA" -out root.pem

# Repeat for YubiKey A and YubiKey B
ykman piv keys import --pin-policy ALWAYS --touch-policy ALWAYS 9c root.key
ykman piv certificates import 9c root.pem
```

Then generate a login key on either YubiKey with `ykman piv keys generate -a ECCP384 9a pub.pem`. After that, `ykman piv keys attest 9a attest.pem` should work, while attesting slot 9c should fail because that key was imported.

### 7. Back up and restore a SmartCard-HSM key

Not tested on hardware. The commands follow the [OpenSC guide](https://github.com/OpenSC/OpenSC/wiki/SmartCardHSM). **Initialising erases the device.** Its SO-PIN allows 15 wrong tries and can't be unblocked.

```bash
# One DKEK share, with its password split 2-of-3
sc-hsm-tool --create-dkek-share dkek.pbe --pwd-shares-threshold 2 --pwd-shares-total 3

# On both devices, before creating any key
sc-hsm-tool --initialize --so-pin <16 hex digits> --pin <PIN> --dkek-shares 1
sc-hsm-tool --import-dkek-share dkek.pbe --pwd-shares-total 2

# Device 1: create a key, find its reference, export it
pkcs11-tool --login --keypairgen --key-type EC:secp384r1 --id 10 --label issuing
pkcs15-tool -D
sc-hsm-tool --wrap-key issuing.bin --key-reference 1 --pin <PIN>

# Device 2: restore it
sc-hsm-tool --unwrap-key issuing.bin --key-reference 1 --pin <PIN>
```

### 8. Failure drills

- Lose one of the three shares and restore with the other two. Then try with only one.
- Delete the first token, restore the ML-DSA root to the second and sign a new certificate.
- Wipe SmartCard-HSM 1, restore to SmartCard-HSM 2 and sign with the same issuing CA.
- Connect an older client to the post-quantum TLS server and see how it fails.

## Australian prices and stock

| Item | Seller | Price inc GST | Stock |
| --- | --- | --- | --- |
| YubiKey 5 NFC or 5C NFC, firmware 5.8 | [Ironsights](https://store.ironsights.com.au/products/yubikey-5-nfc) ([full price list](https://store.ironsights.com.au/guides/yubikey-prices-australia)) | A$99.95 | 5 NFC in stock, 5C NFC not checked; orders ship from 4 January |
| YubiKey 5C NFC, firmware 5.8 | [Trustpanda](https://www.trustpanda.com.au/products/yubikey-5c-nfc) | A$103.50 | Preorder, ships 5 January 2027 |
| YubiHSM 2 v2.4 | [Trustpanda](https://www.trustpanda.com.au/products/yubihsm-2) | A$1,169 | Sold out |
| YubiHSM 2 v2.4 | [Yubico AU store](https://www.yubico.com/au/product/yubihsm-2-series/yubihsm-2/) | US$715 | Ships from Singapore; page seen 2 December |

I found no Australian seller for the SmartCard-HSM or Nitrokey HSM 2, though I didn't search specifically for one.

## Check before you pay

- [ ] Ask Cardomatic whether it ships to Australia, and the total cost. It charges [extra for foreign delivery](https://www.cardomatic.de/en/l/shipping), stated before shipment. If it won't ship here, try CardLogix or Nitrokey.
- [ ] Confirm that the YubiKeys ship with firmware 5.7 or later.
- [ ] Choose USB-A (5 NFC) or USB-C (5C NFC) to suit your computers.
