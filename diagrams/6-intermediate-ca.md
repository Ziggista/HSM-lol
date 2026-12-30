# 6. Act as an intermediate (issuing) CA

[Back to the index](README.md). Ran on an emulated board, and on a simulated W72. In these pages, `mldsa-ca.py` is short for `python3 mldsa-ca.py`.

The intermediate does the daily work. If it's lost or stolen, the root replaces it and nobody has to change what they trust.

## Decide before you make the key

None of these can be changed afterwards, except the press.

```mermaid
flowchart TD
    A{"Who must accept<br/>your certificates?"}
    A -->|"browsers, older systems"| B["RSA or P-384 key,<br/>under a classical root.<br/>Use OpenSC, page 7"]
    A -->|"OpenSSL 3.5 and later"| C["ML-DSA-65"]
    C --> D{"Must the key survive<br/>a dead board?"}
    D -->|"yes"| E["Make it in the main chip.<br/>Back it up, page 4"]
    D -->|"no, the root<br/>can replace it"| F["Version 4 only:<br/>make it in the W72, --in-chip"]
    E --> G{"More than about 100<br/>revoked certificates?"}
    G -->|"yes"| H["Add --allow-hash.<br/>The board then can't tell<br/>what it signs"]
    G -->|"no"| I["Leave it out"]
    F --> J["At most 4 keys, no backup,<br/>never --allow-hash"]
```

## Get certified by the root

```mermaid
sequenceDiagram
    actor You
    participant IB as Issuing board
    participant PC as Issuing computer
    participant R as Root, page 5
    You->>PC: keygen --key 2, then the user PIN
    PC->>IB: make key 2
    IB-->>PC: issuing.pub
    You->>PC: backup --key 2
    You->>IB: press APPROVE
    You->>PC: csr --key 2
    You->>IB: press APPROVE
    PC->>R: issuing.csr, on a USB stick
    R-->>PC: issuing.pem
    PC->>PC: verify it against root.pem
```

```sh
mldsa-ca.py keygen --key 2 --pub issuing.pub
mldsa-ca.py backup --key 2 --out key2.wrapped     # needs the split on this board first
mldsa-ca.py csr --key 2 --cn "Lab Issuing CA" --out issuing.csr
# the root signs it: page 5
openssl verify -CAfile root.pem issuing.pem
```

## Issue a certificate

```mermaid
sequenceDiagram
    actor Owner as Server owner
    actor You
    participant PC as Issuing computer
    participant IB as Issuing board
    Owner->>Owner: make a key and a request
    Owner->>You: web.csr (the key stays with them)
    You->>You: check the names in it,<br/>and that they own them
    You->>PC: issue --key 2, then the user PIN
    PC->>PC: check the request's signature,<br/>dates and allowed purposes
    PC->>IB: sign this certificate
    You->>IB: press APPROVE
    IB-->>PC: signature
    PC->>You: web.pem
    You->>Owner: web.pem and issuing.pem
```

```sh
# the owner
openssl req -new -newkey ML-DSA-65 -nodes -keyout web.key -out web.csr \
    -subj "/CN=web.lab" -addext "subjectAltName=DNS:web.lab"

# you
openssl req -in web.csr -noout -text              # read the names first
mldsa-ca.py issue --key 2 --ca issuing.pem --csr web.csr --out web.pem --purpose server \
    --crl-url http://pki.lab/issuing.crl --issuer-url http://pki.lab/issuing.cer
openssl verify -CAfile root.pem -untrusted issuing.pem web.pem
```

- **Purposes:** `server`, `client`, `code`, `email`, `timestamp`, `ocsp`. Repeat `--purpose` for more than one, except `timestamp`, which must be alone.
- **The board can't show you the names.** Your check of the request is the only one.
- **The tool copies only the names** from the request. Everything else is set by you.
- The owner installs `web.pem` **and** `issuing.pem` on the server. Visitors need only `root.pem`.

## Revoke a certificate and publish the list

```mermaid
flowchart TB
    A["Key stolen, or<br/>server retired"] --> B["crl with --previous<br/>and --revoke web.pem"]
    A2["Every 30 days,<br/>even with nothing new"] --> B2["crl with --previous"]
    B --> P["User PIN,<br/>press APPROVE"]:::person
    B2 --> P
    P --> D["Convert to DER"] --> U["Upload to the address<br/>in the certificates"]:::person
    U --> V["Test that the revoked<br/>certificate is refused"]
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

```sh
mldsa-ca.py crl --key 2 --ca issuing.pem --out issuing-1.crl                    # the first, empty
mldsa-ca.py crl --key 2 --ca issuing.pem --previous issuing-1.crl --revoke web.pem --out issuing-2.crl
openssl crl -in issuing-2.crl -outform DER -out issuing.crl                     # publish this
openssl x509 -in issuing.pem -outform DER -out issuing.cer                      # and this, once
openssl verify -crl_check -CAfile root.pem -untrusted issuing.pem -CRLfile issuing-2.crl web.pem
```

The last command should fail with "certificate revoked". Always pass `--previous`, or the older entries disappear.

## Renew or replace the intermediate

```mermaid
flowchart TD
    A{"What happened?"}
    A -->|"certificate<br/>running out"| B["Root signs the same issuing.csr again.<br/>Same key, new dates"]
    B --> C["Give servers the new issuing.pem.<br/>Certificates already issued still work"]
    A -->|"board dead,<br/>key has a backup"| D["Restore onto another board, page 4"]
    A -->|"board dead,<br/>key was in the W72"| E["Make a new key and request"]
    A -->|"key stolen"| F["Root revokes the old<br/>issuing.pem, page 5"]
    F --> E
    E --> G["Root signs it, under a new name<br/>such as Lab Issuing CA 2"]
    G --> H["Reissue every certificate.<br/>After a theft, do it at once"]
```

Renew before less time is left than your certificates' own lifetime. The tool refuses to issue a certificate that outlives its CA.

If the board is dead and its key had no backup, the old certificates keep working, but nobody can sign a new revocation list for them. Reissue them before the last list runs out.

## Run it unattended

A server that issues by itself can't press a button. You can turn the press off for one key:

```mermaid
flowchart LR
    A["touch --key 2 off"] --> B["SO-PIN,<br/>press APPROVE"]:::person --> C["Key 2 signs<br/>without a press"]
    C --> D["Whoever controls the computer<br/>while it's logged in<br/>can issue anything"]:::perm
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
    classDef perm fill:#ffd9a8,stroke:#b05a00,color:#000
```

Never do this to a root key. `touch --key 2 on` puts the press back. For a CA server, continue with [page 7](7-pkcs11.md).
