# 5. Act as a root CA

[Back to the index](README.md). The certificate steps ran on an emulated board and OpenSSL accepted every signature. In these pages, `mldsa-ca.py` is short for `python3 mldsa-ca.py`.

The root signs very little: intermediates, and its own revocation list. Keep its board offline and locked away the rest of the time.

## Who trusts whom

```mermaid
flowchart TD
    R["Root CA<br/>key 1 on the root board, offline<br/>10 years"]:::secret
    R -->|"signs"| I["Intermediate CA<br/>key 2 on the issuing board<br/>5 years"]
    R -->|"signs"| RL["Root's revocation list<br/>root.crl"]
    I -->|"signs"| L1["Server certificate<br/>90 days"]
    I -->|"signs"| L2["User or device certificate<br/>90 days"]
    I -->|"signs"| IL["Intermediate's revocation list<br/>issuing.crl, 30 days"]
    T(["Your computers trust only root.pem"]):::person -.-> R
    classDef secret fill:#f8d0d0,stroke:#a02020,color:#000
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

The lifetimes are the tool's defaults. Change them with `--days`. It refuses to issue anything that outlives its CA.

**Use two boards** if you can: one for the root, one for the intermediate. One board can hold both keys while you're learning, but then your root is online whenever you issue.

## Make the root

```mermaid
flowchart TD
    A["Use a computer with no network"]:::person --> B["Set up the board, page 3<br/>and split the backup key, page 4"]
    B --> C["Make key 1<br/>keygen"]
    C --> D["Make the root certificate<br/>root, one press"]:::person
    D --> E["Check it with OpenSSL"]
    E --> F["Back up key 1, one press<br/>holders check their shares"]:::person
    F --> G["Restore onto a second board<br/>and sign a test certificate"]:::person
    G --> H{"Test certificate<br/>verifies?"}
    H -->|"no"| I["Stop. Fix the backup<br/>before you use this root"]
    H -->|"yes"| J["Copy root.pem to the computers<br/>that should trust it"]
    J --> K["Lock away the board, the backup file<br/>and the shares, each in its own place"]:::person
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

```sh
mldsa-ca.py keygen --key 1 --pub root.pub
mldsa-ca.py root --key 1 --cn "Lab Root" --days 3650 --out root.pem
openssl verify -CAfile root.pem root.pem          # OpenSSL 3.5 or later
openssl x509 -in root.pem -noout -text            # read what you made
mldsa-ca.py backup --key 1 --out key1.wrapped
```

- **Never make a root with `--in-chip`.** That key would have no backup.
- **Leave out `--allow-hash`.** Without it, the board receives the whole certificate it signs, not only a hash.

## Sign an intermediate

The request and the certificate cross between computers on a USB stick. Both are public, but check the request really came from your issuing CA.

```mermaid
sequenceDiagram
    participant IB as Issuing board
    actor You
    participant RP as Offline computer
    participant RB as Root board
    IB->>You: issuing.csr, the request
    You->>RP: carry it over on a USB stick
    You->>RP: compare the request's hash with the original
    You->>RP: intermediate --key 1, then the user PIN
    RP->>RP: check the request's signature
    RP->>RB: sign this CA certificate
    You->>RB: press APPROVE
    RB-->>RP: signature
    RP->>You: issuing.pem
    You->>IB: carry it back
    You->>RB: unplug it and lock it away
```

```sh
openssl dgst -sha256 issuing.csr                  # same answer on both computers?
mldsa-ca.py intermediate --key 1 --ca root.pem --csr issuing.csr --out issuing.pem \
    --crl-url http://pki.lab/root.crl --issuer-url http://pki.lab/root.cer
openssl verify -CAfile root.pem issuing.pem
```

- **The two addresses are the root's:** where people will find its revocation list and certificate. **They can't be added later.**
- **The intermediate can't make further CAs** unless you raise `--path-len`, which is 0 by default.
- `--purpose server` would limit everything below it to server certificates.

## Publish and revoke

Put out a root revocation list even when it's empty, and a new one before the old one runs out.

```mermaid
flowchart TB
    A{"Why now?"} -->|"list is due"| B["crl with --previous"]
    A -->|"intermediate stolen<br/>or replaced"| C["crl with --previous<br/>and --revoke issuing.pem"]
    B --> D["User PIN,<br/>press APPROVE"]:::person
    C --> D
    D --> E["Convert to DER"] --> F["Upload to the address<br/>in the certificates"]:::person
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

```sh
# the first list, empty, good for 180 days
mldsa-ca.py crl --key 1 --ca root.pem --days 180 --out root-1.crl

# later: keep the old entries and add one
mldsa-ca.py crl --key 1 --ca root.pem --previous root-1.crl --revoke issuing.pem --days 180 --out root-2.crl

# publish as DER, at the addresses you gave
openssl crl -in root-2.crl -outform DER -out root.crl
openssl x509 -in root.pem -outform DER -out root.cer
```

- 180 days is my suggestion, so the root board comes out twice a year. The default is 30.
- The tool never overwrites a file, so number the lists.
- **Always pass `--previous`,** or the older entries disappear.

## If the root key is stolen

No revocation list can fix this, because the thief can sign those too. Remove `root.pem` from every computer that trusts it, make a new root, and reissue everything below it.
