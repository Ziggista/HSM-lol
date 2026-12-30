# 7. Use it through PKCS#11

[Back to the index](README.md). PKCS#11 is the standard way for software to use a key it can't see. Tested against a simulated board, not a real one. Full settings: [the driver's README](https://github.com/ziggista/hsm-lol/blob/firmware/pkcs11/README.md).

## What sits between the program and the key

```mermaid
flowchart TB
    subgraph PC["Computer"]
        A1["OpenSSL 3.5"] --> P1["pkcs11-provider"]
        A2["OpenBao 2.7"] --> P2["kms-pkcs11 plugin"]
        A3["pkcs11-tool"]
        P1 --> CH
        P2 --> CH
        A3 --> CH
        CH{"Which key?"}
        CH -->|"ML-DSA-65"| D1["libpico2hsm_pkcs11.so<br/>this project's driver"]
        CH -->|"RSA, P-256, P-384"| D2["opensc-pkcs11.so<br/>OpenSC, unchanged"]
        D1 --> R["pcscd"]
        D2 --> R
    end
    R <-->|"USB"| B["HSM board<br/>PIN, policy, APPROVE, key"]:::secret
    classDef secret fill:#f8d0d0,stroke:#a02020,color:#000
```

You choose the driver. A program loads one or the other.

## What each call does

```mermaid
sequenceDiagram
    participant App as Program
    participant D as Driver
    participant B as Board
    actor You
    App->>D: C_Initialize, C_OpenSession
    D->>B: select the applet, read the self-test status
    App->>D: C_Login with the user PIN
    D->>B: take the board for this program alone, VERIFY
    App->>D: C_FindObjects, by label or ID
    D->>B: list keys, read public keys
    App->>D: C_SignInit, C_Sign
    D->>B: sign the message with key 2
    B-->>You: green light blinks
    You->>B: press APPROVE
    B-->>D: signature
    D-->>App: signature
    App->>D: C_Logout, or the program ends
    D->>B: end the login, free the board
```

- **Keys show only after login.**
- **One program at a time.** While OpenBao runs, `mldsa-ca.py` can't reach the board.
- **The PKCS#11 ID is the key number.** `--id 02` here is `--key 2` in `mldsa-ca.py`. IDs are in hex, key numbers in decimal.

## Set it up

```mermaid
flowchart TD
    A["Set up the board, page 3"] --> B["Build the driver"]
    B --> C["Make a key, or use one<br/>made with mldsa-ca.py"]
    C --> D["Write the OpenSSL settings file"]
    D --> E["Sign something and verify it"]
```

```sh
sudo apt install pcscd libpcsclite-dev
cd pkcs11 && cargo build --release                # in the firmware source
M=/full/path/to/libpico2hsm_pkcs11.so             # under target/<your platform>/release/

# OpenSC 0.27 or later
pkcs11-tool --module $M --login --keypairgen --key-type ML-DSA-65 --id 02 --label issuing-ca
pkcs11-tool --module $M --login -O                # list the keys
```

Save as `hsm.cnf`, with your own two paths:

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
module = /path/to/pkcs11-provider/pkcs11.so
pkcs11-module-path = /full/path/to/libpico2hsm_pkcs11.so
activate = 1
[req]
distinguished_name = dn
[dn]
```

## Run an intermediate CA with OpenSSL

```mermaid
flowchart LR
    A["Request<br/>req -new, one press"]:::person --> B["Root signs it<br/>page 5"] --> C["Issue<br/>x509 -req, one press each"]:::person
    C --> D["Verify the chain"]
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

```sh
export OPENSSL_CONF=$PWD/hsm.cnf
KEY="pkcs11:object=issuing-ca;type=private"
printf 'basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:web.lab\n' > leaf.ext

openssl req -new -key "$KEY" -subj "/CN=Lab Issuing CA" -out issuing.csr
# the root signs issuing.csr and returns issuing.pem: page 5
openssl x509 -req -in web.csr -CA issuing.pem -CAkey "$KEY" -days 90 -extfile leaf.ext -out web.pem
openssl verify -CAfile root.pem -untrusted issuing.pem web.pem
```

OpenSSL asks for the PIN. Revoking works with `openssl ca -revoke` and `-gencrl`. The driver's [test script](https://github.com/ziggista/hsm-lol/blob/firmware/pkcs11/tests/run.sh) shows a complete run.

**Another way to do the root:** the same steps work with a root key in the board, but `mldsa-ca.py` on [page 5](5-root-ca.md) is simpler and checks more.

## Run a CA server with OpenBao

OpenBao issues, revokes and publishes the lists by itself. It keeps the board logged in all the time.

```mermaid
sequenceDiagram
    actor You
    participant O as OpenBao
    participant B as Issuing board
    participant R as Root, page 5
    You->>B: touch --key 2 off, if it must run unattended
    You->>O: register the driver, slot, PIN and key label
    O->>B: log in, and stay logged in
    You->>O: ask for an intermediate request
    O->>B: sign the request
    O-->>You: issuing.csr
    You->>R: carry it to the root
    R-->>You: issuing.pem
    You->>O: set-signed, with the chain
    loop every request from a server
        O->>B: sign a certificate
        B-->>O: signature
    end
    O->>B: sign revocation lists
```

```sh
# in OpenBao's server settings:
# plugin "kms" "pkcs11" { command = "openbao-plugin-kms-pkcs11_linux_amd64_v1"  version = "v0.3.0"
#                         sha256sum = "..."  args = ["-alias=hsm=/full/path/to/libpico2hsm_pkcs11.so"] }

bao write sys/external-keys/configs/hsm plugin=pkcs11 lib=hsm slot=0 pin=-      # type the PIN
bao write sys/external-keys/configs/hsm/keys/issuing label=issuing-ca
bao write -f sys/external-keys/configs/hsm/keys/issuing/grants/pki
bao secrets enable pki
bao write -field=csr pki/intermediate/generate/kms external_key_ref=hsm:issuing \
    common_name="Lab Issuing CA" > issuing.csr
# the root signs it: page 5. Then join both certificates:
cat issuing.pem root.pem > chain.pem
bao write pki/intermediate/set-signed certificate=@chain.pem
```

OpenBao stores the PIN in its own encrypted storage. If your list may pass about 100 revoked certificates, make the key with `PICO2HSM_ALLOW_HASH=1` set.

## Classical keys, for browsers and older systems

The steps are the same, with OpenSC's driver in place of ours. You also need a classical root above it.

```sh
M=/usr/lib/x86_64-linux-gnu/opensc-pkcs11.so      # the path differs between systems
pkcs11-tool --module $M --login --keypairgen --key-type EC:secp384r1 --id 10 --label issuing-p384
pkcs15-tool -D                                    # shows its key reference, N, for backups
sc-hsm-tool --wrap-key issuing-p384.bin --key-reference N
```

In `hsm.cnf`, set `pkcs11-module-path` to the same OpenSC file.

## When it fails

| What you see | Meaning | Do this |
| --- | --- | --- |
| `CKR_FUNCTION_REJECTED` | Nobody pressed APPROVE within 30 seconds | Try again and press when the green light blinks |
| `CKR_PIN_INCORRECT` | Wrong PIN, and one try is used up | Stop and check. Three wrong tries block it |
| `CKR_PIN_LOCKED` | The user PIN is blocked | [Page 8](8-look-after-it.md#pins) |
| `CKR_DATA_LEN_RANGE` | Over 4,000 bytes, with a key that can't sign a hash | Usually a long revocation list. It needs a key made with `PICO2HSM_ALLOW_HASH=1` |
| `CKR_DEVICE_ERROR` on opening | Often another program has the board | Close it, wait a moment, and retry |
| `CKR_FIPS_SELF_TEST_FAILED` | The board failed a self-test | Unplug it and plug it in again. If it repeats, retire it |
| No keys listed | Not logged in, or the wrong driver for that key type | Add `--login`, and check the driver |
| "plugin failed to start" in OpenBao | Often the alias is written wrongly | Use `-alias=hsm=/path` |
