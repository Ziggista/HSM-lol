# 4. Back up and restore

[Back to the index](README.md). Ran on two emulated boards. In these pages, `mldsa-ca.py` is short for `python3 mldsa-ca.py`.

## How a backup fits together

You need **the backup file and any two shares**. Neither is any use alone.

```mermaid
flowchart TB
    subgraph HSM["Board 1"]
        K["CA key"]:::secret
        D["Backup key<br/>made inside the board"]:::secret
    end
    K -->|"encrypted with<br/>the backup key"| W["key1.wrapped<br/>keep several copies anywhere"]
    D -->|"split 2-of-3"| A["share-alice.sealed"]
    D --> B["share-bob.sealed"]
    D --> C["share-carol.sealed"]
    A --> HA(["Alice, with alice.key<br/>and its passphrase"]):::person
    B --> HB(["Bob, with bob.key<br/>and its passphrase"]):::person
    C --> HC(["Carol, with carol.key<br/>and its passphrase"]):::person
    classDef secret fill:#f8d0d0,stroke:#a02020,color:#000
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

On your own? Be all three holders, but keep the three sets in three different places.

## Split the backup key

Once per board, straight after setting the PINs.

```mermaid
sequenceDiagram
    actor H as Each holder
    actor You
    participant PC as Your computer
    participant B as Board 1
    H->>H: holder-key: makes NAME.key and NAME.pub
    H->>You: sends NAME.pub
    H->>You: reads out the fingerprint, by phone or in person
    You->>PC: split, with the three .pub files
    PC->>You: did each holder read out the same?
    You->>PC: yes, then the SO-PIN
    PC->>B: start a 2-of-3 split
    You->>B: press APPROVE
    B->>B: make the backup key
    loop for each holder
        B-->>PC: one share, encrypted for that holder
    end
    You->>H: sends share-NAME.sealed
```

```sh
# each holder, on their own computer
mldsa-ca.py holder-key --name alice

# you
mldsa-ca.py split --threshold 2 --holder alice.pub --holder bob.pub --holder carol.pub
```

**Always compare fingerprints by voice.** The board can't tell whose key it's given. A tampered computer could swap in its own and collect the shares.

## Back up a key

After you make each CA key. One press.

```mermaid
flowchart TB
    A["backup --key 1"] --> P["User PIN,<br/>press APPROVE"]:::person --> F["key1.wrapped"]
    F --> C["Each holder runs check<br/>on their share and this file"]:::person --> R["Practise a restore<br/>before you rely on it"]:::person
    classDef person fill:#cfe2fa,stroke:#2050a0,color:#000
```

```sh
mldsa-ca.py backup --key 1 --out key1.wrapped
mldsa-ca.py check --key alice.key --share share-alice.sealed --backup key1.wrapped   # each holder
```

- **Classical keys** (RSA, P-256, P-384) use OpenSC's own commands: `sc-hsm-tool --wrap-key key.bin --key-reference N`, and `--unwrap-key` to restore. `pkcs15-tool -D` shows N. The split is the same one.
- **Keys made in the W72 can't be backed up.**

## Restore onto another board

The new board must have its PINs set and no backup key yet.

```mermaid
sequenceDiagram
    actor Two as Two holders
    actor You
    participant PC as Your computer
    participant N as New board
    You->>PC: restore --board-key board.pub, then the SO-PIN
    PC->>N: make a one-time key
    N-->>PC: board.pub and its fingerprint
    Note over PC: leave this command running
    You->>Two: send board.pub, read out the fingerprint
    Two->>Two: reseal: encrypt their share for that board
    Two->>You: send alice.for-board and bob.for-board
    You->>PC: type the two file names
    PC->>N: both shares
    N->>N: rebuild the backup key
    N-->>PC: restored
    You->>PC: import --key 1 key1.wrapped, then the user PIN
    PC->>N: the CA key, still encrypted
    You->>PC: issue a test certificate and verify it
```

```sh
mldsa-ca.py restore --board-key board.pub         # on the new board; leave it waiting

# each of two holders
mldsa-ca.py reseal --key alice.key --share share-alice.sealed --to board.pub --out alice.for-board

mldsa-ca.py import --key 1 key1.wrapped           # once restore has finished
mldsa-ca.py issue --key 1 --ca root.pem --csr test.csr --out test.pem
openssl verify -CAfile root.pem test.pem          # OpenSSL 3.5 or later
```

## Something is lost or broken

```mermaid
flowchart LR
    Q{"What happened?"}
    Q -->|"Board dead or lost"| A["Restore onto another board"]
    Q -->|"Board stolen"| B{"Could the thief<br/>know the PIN?"}
    B -->|"no"| A
    B -->|"yes, or not sure"| C["Treat its keys as stolen:<br/>revoke, and make new ones"]
    Q -->|"One share lost"| D["Two still work.<br/>Move to a new split now"]
    Q -->|"Two shares lost"| E["The backup is gone,<br/>but the board still works.<br/>Make new keys under a new split<br/>while it does"]
    Q -->|"SE052F dead"| A
    Q -->|"W72 dead"| F["That key is gone.<br/>Get a new intermediate<br/>from the root, page 6"]
```

**Known gap:** the firmware can't change the split on a board that has one, and can't re-encrypt old keys for a new split. Until it can, a new split means new keys. The [recovery runbook](../product/recovery-runbook.md) covers more cases.
