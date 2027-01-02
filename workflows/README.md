# User workflows

What you do, what each part of the box does, and where each certificate goes. As of 1 January 2027.

**No box has been built.** The steps follow the "Large" firmware (board family 5a), which has run only on a PC and in an emulator. The new target is the family 6 ball-grid board. It keeps the same keys, screen, switches and APPROVE button, and its firmware has run only in an emulator, so check these pages again before using a real one.

| Drawing | Use it for |
| --- | --- |
| [1. The big picture](#1-the-big-picture) | Who holds what, and where files go |
| [2. Unlock](#2-unlock-the-box) | The PIN, the SE052F, and why there is no TPM |
| [3. Sign](#3-after-unlocking-sign) | What happens after unlocking |
| [4. Offline root CA](#4-offline-root-ca) | Make the root, and publish it |
| [5. Certify an intermediate](#5-certify-the-intermediate) | The USB stick trip |
| [6. Attach to OpenBao](#6-attach-the-intermediate-to-openbao) | Connect the issuing box, once. [Vault differences](#vault-instead-of-openbao) |
| [7. Every day with OpenBao](#7-every-day-with-openbao) | Start, issue, revoke |
| [8. First set-up](#8-first-set-up) | Choose the PINs |
| [9. Backup and restore](#9-backup-and-restore) | 2 of 3 shares |
| [10. Wipe](#10-wipe) | Erase every key |
| [11. ML-KEM](#11-what-ml-kem-is-for) | What an ML-KEM key is for |
| [12. Sub CA ceremony](#12-sub-ca-ceremony) | Who does what, with a witness. [Play it](#play-the-ceremony) |
| [13. Split issuing](#13-split-issuing) | One small CA for each job |
| [14. M-of-N issuing](#14-m-of-n-issuing) | Three of five people approve each certificate. **Ball board only, throwaway keys** |
| [From a blank board](from-blank-board.md) | Its own page: a new version 6 board to a root CA, and to an intermediate in OpenBao, chip by chip. Also what an ST TPM would change |
| [Protect a split secret](protect-a-split-secret.md) | Its own page: lock an old secret, such as a Bitcoin key, so that 2 of 3 or 3 of 5 people can open it |

**Colours:** blue is something a person does, red is where a secret is used, green is the secure chip or a step that checks you in, orange erases keys or lowers protection, yellow is a file.

**To change a drawing,** open its `.drawio.svg` file in [draw.io](https://app.diagrams.net) and save. The same file is the picture on this page.

**What was tried:** the `mldsa-ca.py` steps for keys, certificates, shares, wiping and ML-KEM ran in [the ceremony rehearsal](#play-the-ceremony). The OpenBao commands come from its [tested guide](../openbao/README.md), except the three in drawing 7, which weren't run exactly as written.

In the commands, `mldsa-ca.py` is short for `python3 mldsa-ca.py`, from `tools/python` on the [`firmware`](https://github.com/ziggista/hsm-lol/tree/firmware/tools/python) branch. The older [process guides](../diagrams/README.md) cover board versions 3 to 5, where the PIN is typed on the PC.

## 1. The big picture

![Who holds what, and where each certificate goes](1-big-picture.drawio.svg)

| File | Made by | Goes to | How |
| --- | --- | --- | --- |
| `root.pem` | Root box | The trust store of every computer that should trust you | USB stick, once |
| `issuing.csr` | Issuing box | The offline computer | USB stick |
| `issuing.pem` | Root box | OpenBao, and every server beside its own certificate | USB stick |
| `root.crl`, `root.cer` | Root box | A plain `http://` web server | USB stick, twice a year |
| `web.pem` | Issuing box | The server that asked | OpenBao's answer |
| Issuing CA's revocation list | Issuing box | OpenBao serves it at `/v1/pki/crl` | By itself |
| `key1.wrapped`, `key2.wrapped` | Each box | Several safe places | Encrypted, no use without two shares |

## 2. Unlock the box

![Unlock a box: what you do, and what each part does](2-unlock.drawio.svg)

**There is no TPM in the box.** The SE052F does the job you may be thinking of: it holds a secret and gives it out only for the right PIN.

| Part | At unlock | Not its job |
| --- | --- | --- |
| You | Type the PIN on the box | |
| Computer | Asks for a login, hears yes or no | It never sees the PIN |
| Main chip | Checks its own firmware, reads the keys, turns the PIN into a 16-byte key | It can't open stored keys by itself |
| SE052F | Compares, counts tries, hands over the storage secret | It doesn't sign |
| W72 | Nothing. The firmware can't talk to it yet | |

- **Unlocking isn't approving.** A login lets one program ask. Each signature, backup or split still needs a press.
- **On the first boxes the chips' permanent locks stay open.** Someone holding such a box could load other firmware. Use test keys until that changes.
- If the screen says `CHIP NO ANSWER`, the PIN wasn't wrong. Unplug and try once more.

## 3. After unlocking: sign

![After unlocking: one signature, one press](3-sign.drawio.svg)

`mldsa-ca.py` logs in again for each command, so expect one PIN and one press each time. OpenBao logs in once and stays logged in.

## 4. Offline root CA

![Offline root CA: make the root, and where its files go](4-offline-root.drawio.svg)

```sh
mldsa-ca.py keygen --key 1 --pub root.pub
mldsa-ca.py root   --key 1 --cn "Lab Root" --out root.pem
mldsa-ca.py backup --key 1 --out key1.wrapped
mldsa-ca.py crl    --key 1 --ca root.pem --days 180 --out root-1.crl
openssl crl  -in root-1.crl -outform DER -out root.crl      # publish these two
openssl x509 -in root.pem   -outform DER -out root.cer
```

- For later lists add `--previous root-1.crl`, or the older entries disappear.
- **Trust stores:** only software that knows ML-DSA can use this root. OpenSSL 3.5 and later does. Many browsers and older systems don't yet, and need a separate RSA or P-384 root.

## 5. Certify the intermediate

![The root certifies the issuing CA: the USB stick trip](5-certify-intermediate.drawio.svg)

```sh
openssl dgst -sha256 issuing.csr                            # on both computers
mldsa-ca.py intermediate --key 1 --ca root.pem --csr issuing.csr --out issuing.pem \
    --crl-url http://pki.lab/root.crl --issuer-url http://pki.lab/root.cer
openssl verify -CAfile root.pem issuing.pem                 # OpenSSL 3.5 or later
cat issuing.pem root.pem > chain.pem
```

The two addresses can't be added later.

## 6. Attach the intermediate to OpenBao

![Attach the issuing box to OpenBao: once](6-attach-openbao.drawio.svg)

```sh
mldsa-ca.py pins-from pc                                    # then unplug the box once
pkcs11-tool --module $M --login --keypairgen --key-type ML-DSA-87 --id 02 --label issuing
mldsa-ca.py backup --key 2 --out key2.wrapped
mldsa-ca.py touch --key 2 off                               # only if it must run unattended

bao write sys/external-keys/configs/hsm plugin=pkcs11 lib=hsm slot=0 pin=-
bao write sys/external-keys/configs/hsm/keys/issuing label=issuing
bao write -f sys/external-keys/configs/hsm/keys/issuing/grants/pki
bao secrets enable pki
bao write -field=csr pki/intermediate/generate/kms external_key_ref=hsm:issuing \
    common_name="Lab Issuing CA" > issuing.csr
# drawing 5, then:
bao write pki/intermediate/set-signed certificate=@chain.pem
```

`$M` is the full path of our driver, `libpico2hsm_pkcs11.so`. The `bao.hcl` file is in the [OpenBao guide](../openbao/README.md).

**What you give up when nobody is there**

- **The PIN is on the server.** Anyone who controls it can read the PIN.
- **With the press off,** they can also issue any certificate while the box is plugged in. They still can't copy the key.
- **OpenBao has the box to itself.** Stop it before you use `mldsa-ca.py`.

### Vault instead of OpenBao

The flow is the same. These parts differ, from HashiCorp's documentation. **We haven't tried any of it.**

| | OpenBao | HashiCorp Vault |
| --- | --- | --- |
| Edition | Free | [Enterprise with HSM support](https://developer.hashicorp.com/vault/api-docs/system/managed-keys) for PKCS#11 keys |
| Where the key is named | `sys/external-keys` | `sys/managed-keys/pkcs11` |
| CA key in the box | ML-DSA-87 with our driver | RSA or P-384 with OpenSC's driver. The documented list for PKCS#11 keys has no ML-DSA |
| Unseal with the box | ML-KEM-1024, with our patched plugin | [AES or RSA](https://developer.hashicorp.com/vault/docs/configuration/seal/pkcs11). ML-KEM isn't listed |

Vault's own ML-DSA certificates, new in version 2.2, use a key that Vault keeps itself. **For a post-quantum CA key in this box, use OpenBao.**

## 7. Every day with OpenBao

![Every day with OpenBao: two unlocks, then issue and revoke](7-openbao-daily.drawio.svg)

**There are two locks.** OpenBao's seal protects its storage, where the box's PIN is kept. The PIN then unlocks the box. If the box also does the unsealing, OpenBao needs the PIN before it can read its storage, so you give it as `BAO_HSM_PIN` at start-up.

```sh
bao write pki/roles/web allowed_domains=lab allow_subdomains=true key_type=ec key_bits=384 max_ttl=2160h
bao write -format=json pki/issue/web common_name=web.lab
bao write pki/revoke serial_number=...
```

With the press left on, each certificate **and each revocation list** waits for someone to press APPROVE within 30 seconds.

## 8. First set-up

![First set-up: choose the PINs on the box](8-set-up.drawio.svg)

Don't use `sc-hsm-tool --initialize`. It sends the PINs over USB, and the box refuses them.

## 9. Backup and restore

![Back up with 2 of 3 shares, and restore onto a new box](9-backup-restore.drawio.svg)

```sh
mldsa-ca.py holder-key --name alice                         # each holder
mldsa-ca.py split --threshold 2 --holder alice.pub --holder bob.pub --holder carol.pub
mldsa-ca.py backup --key 1 --out key1.wrapped
mldsa-ca.py restore --board-key board.pub                   # on the new box
mldsa-ca.py reseal --key alice.key --share share-alice.sealed --to board.pub --out alice.for-board
mldsa-ca.py import --key 1 key1.wrapped
```

Something lost or broken? See [what to do](../diagrams/4-back-up-and-restore.md#something-is-lost-or-broken).

## 10. Wipe

![Wipe every key: a switch and a 10 second hold, no PC](10-wipe.drawio.svg)

**The W72 isn't wiped.** The last screen says so if that chip has power. Backup files and shares also survive, so destroy those too if the keys must be gone for good.

## 11. What ML-KEM is for

![What an ML-KEM-1024 key in the box is for](11-ml-kem.drawio.svg)

| Use | Ready today? |
| --- | --- |
| Receive files only you can open | The box gives back the secret. **Encrypting the file with it is up to another program.** We have no tool for that yet |
| Unseal OpenBao | Worked with an emulated box, with [our patched plugin](../openbao/README.md) |
| Encrypt data for apps through OpenBao | The same |
| Protect backup shares | Built in, always on |

```sh
mldsa-ca.py keygen --key 4 --algorithm ml-kem-1024 --pub files.pub
openssl pkeyutl -encap -pubin -inkey files.pub -out files.ct -secret secret.bin   # the sender, OpenSSL 3.5
mldsa-ca.py decapsulate --key 4 --ciphertext files.ct --out secret.bin            # you: PIN and press
mldsa-ca.py issue --key 2 --ca issuing.pem --public-key files.pub --cn "Lab Files" --out files.pem
```

- The last line gives the key a certificate, so senders know it is yours. If the CA is limited to a purpose, add that `--purpose`.
- **The secret leaves the box,** because the program needs it for AES. The ML-KEM key doesn't.
- **Back up an unseal key before you use it.** If it is lost, so is everything in OpenBao.

## 12. Sub CA ceremony

![Sub CA ceremony: who does what, in order](12-sub-ca-ceremony.drawio.svg)

A ceremony is a fixed script with witnesses, so that later you can show how the key was made and that nobody kept a copy.

| Role | Has | Never has |
| --- | --- | --- |
| Officer | SO-PIN | User PIN |
| Operator | User PIN | SO-PIN |
| Three holders | One share each, with its passphrase | A second share |
| Witness | The log | Any PIN or share |

### Play the ceremony

[`play/ceremony.py`](play/ceremony.py) runs the whole ceremony on four emulated boxes: root, servers CA, people CA and a spare. It uses the real firmware and the real `mldsa-ca.py`. **It passed on 1 January 2027, in about a minute.** [The log it wrote](play/example-log.md)

```sh
git worktree add ../fw origin/firmware && cd ../fw/stm32u5
cargo build --release -p emu
python3 ../tools/sign-firmware.py target/thumbv8m.main-none-eabihf/release/emu
cd - && python3 workflows/play/ceremony.py ../fw            # add --walk to rehearse with people
```

It needs `qemu-system-arm`, `arm-none-eabi-gcc`, Rust and Python's `cryptography` 47 or later. With `--walk` it stops before each step and says whose turn it is. `--log FILE` writes the witness's log.

**It checks that these work:** both sub CAs, a certificate from each, 2-of-3 restore onto the spare, wiping the spare, revoking one sub CA, and an ML-KEM secret.

**And that these are refused:** a request changed on the way, a personal certificate from the servers CA, a CA below a sub CA, the wrong box for a CA, and a restore with one share.

**It can't show:** USB, the SE052F (so not step 3's `status` check), or a person pressing APPROVE. It doesn't include OpenBao, which has [its own test](../openbao/README.md#test).

## 13. Split issuing

![Split issuing: one root, one small CA for each job](13-split-issuing.drawio.svg)

```sh
mldsa-ca.py intermediate --key 1 --ca root.pem --csr servers.csr --purpose server --out servers.pem ...
mldsa-ca.py intermediate --key 1 --ca root.pem --csr people.csr  --purpose client --out people.pem ...
```

- **Who enforces the limit?** `mldsa-ca.py` refuses a wrong purpose, and programs that check certificates should reject one. **The box itself doesn't look.** Other software with the PIN and a press could still get it signed.
- **Each CA has its own box, PINs, shares and revocation list.** One box can hold several CA keys, but then one theft loses them all.
- **Needing several people for each signature** is M-of-N, [drawing 14](#14-m-of-n-issuing).

## 14. M-of-N issuing

**For the family 6 ball board only, and for throwaway keys only.** It is on the `firmware` branch and has run on five emulated boards, never on a real one. The [guide](https://github.com/ziggista/hsm-lol/blob/firmware/threshold/README.md) has every command.

![M-of-N issuing: three of five holders approve each certificate](14-m-of-n-issuing.drawio.svg)

```sh
mofn-ca.py make --need 3 --name "Lab root" --out root.mofn                 # all 5 boxes plugged in
mofn-ca.py root root.mofn --cn "Lab Root" --out root.pem                   # any 3 boxes
mofn-ca.py issue root.mofn --ca root.pem --csr leaf.csr --out leaf.pem     # any 3 boxes
mofn-ca.py replace root.mofn                                               # the new box and any 3 old ones
```

- **Compare the code before you press.** A hacked computer can show a false name for what you sign. To be sure, save the request with `--save-signed FILE`, then run `mofn-ca.py code FILE` on a second computer and compare that code with the screens.
- **Not the same as backup shares.** In [drawing 9](#9-backup-and-restore), 2 of 3 people can restore a key, and the restored box then signs alone. Here 3 of 5 are needed for every signature, and the key is never whole.
- **Replace a lost or broken box soon.** Any 3 old boxes can give a new one its part, and the key and certificates stay. With fewer than 3 left, the key is gone. A key that needs all its boxes, such as 5 of 5, can't replace any.
- **Check the new box's own screen when replacing.** If its code differs from the other three, stop: the wrong box would get a real part of the key.
- **A stolen box still works,** even after it's replaced. Make a new key and CA.
- **Replacing goes beyond the published method,** and [nobody has proved it safe](https://github.com/ziggista/hsm-lol/blob/firmware/threshold/README.md#how-a-box-is-replaced) in this combination.
- **Start with a new key.** An existing CA key can't be split, and the number of boxes can't change later.
- **Other sizes work too:** 2 to 5 boxes, with at least 2 signing.
- **Not ready for real keys.** The method isn't peer reviewed, and pending patents may cover it.
