# Protect a split secret with post-quantum encryption

You have an old secret that matters, such as a Bitcoin private key. This page shows how to lock it with ML-KEM-1024, and split what opens it so that **any 2 of 3** or **any 3 of 5** people can get it back. As of 1 January 2027.

**Don't use this for a real secret yet.** No box has been built, and nothing here has had an outside audit. The steps below worked on emulated boxes with a made-up secret. An emulator doesn't protect anything.

![Lock a secret away with 3 of 5 shares, and open it again](15-split-secret.drawio.svg)

## The idea

1. The box makes an ML-KEM-1024 key. Its public half can lock things. Only the private half, inside the box, can unlock them.
2. Your computer locks the secret with the public half. **The box never sees the secret at this stage.**
3. The box gives you an encrypted backup of its key, and splits the backup's own key between your people.
4. You wipe the box. Now only enough people together, with the files, can open the secret.

**The secret itself is not split.** The box can only split its own backup key, a random number it makes itself. That is enough, because everything else is locked behind it.

## What post-quantum does and doesn't fix

| Part | Could a future quantum computer break it? |
| --- | --- |
| The locked secret: ML-KEM-1024, then AES-256 | Not as far as anyone knows. [NIST puts both in its highest security category](https://nvlpubs.nist.gov/nistpubs/IR/2026/NIST.IR.8547.pdf) |
| Shares on their way to people: P-384 and ML-KEM-1024 together | An attacker has to break both |
| The split itself (Shamir's scheme) | No. Too few shares don't contain the answer, however fast the computer |
| **Bitcoin** | **Yes, and this page can't change that** |

The reason to do this now is that someone can copy an encrypted file today and keep it until they can open it.

**It protects your copy of the key, not your coins.** A strong enough quantum computer could work out a Bitcoin private key from its public key, without going near your files. Some addresses already show their public key: Taproot ones, very old ones, and any you have spent from. The others show it when you spend. Bitcoin's own fixes, such as [BIP 360](https://bip360.org/status.html), are still drafts.

## 2 of 3, or 3 of 5?

| | 2 of 3 | 3 of 5 |
| --- | --- | --- |
| Shares you can lose | 1 | 2 |
| People who must team up to open it without you | 2 | 3 |
| Good for | You and two safe places, or a small family | A group, or a secret that must last for years |

The box takes any split up to 8 shares. **You can't change a split later.** You make a new key under a new split, lock the secret again, and destroy the old files. Old shares still open any old copy.

### Three things that are all called "2 of 3"

| | What happens | Today |
| --- | --- | --- |
| **Backup shares** (this page) | Two people bring the key back, and then it is whole | Works in the emulator |
| **Threshold signing** ([drawing 14](README.md#14-m-of-n-issuing)) | Several people sign together, and the key is never whole | Ball board only, run in emulators only. It makes new ML-DSA keys, so it **can't split a key you already have**, and can't sign for Bitcoin |
| **Bitcoin multisig** | Bitcoin itself asks for two signatures from separate keys | Not part of this project's firmware. [Shelved](../bitcoin-multisig/README.md) |

## Lock it away

You need a box with [its PINs set](README.md#8-first-set-up) and no split yet, and a computer that stays offline. `mldsa-ca.py` is short for `python3 mldsa-ca.py`, as on the [other pages](README.md).

**1. Each person makes a key for their share,** on their own computer:

```sh
mldsa-ca.py holder-key --name alice
```

**2. Split.** Pick one. Check each fingerprint by voice first, because the box can't tell whose key it is given.

```sh
# 2 of 3
mldsa-ca.py split --threshold 2 --holder alice.pub --holder bob.pub --holder carol.pub

# 3 of 5
mldsa-ca.py split --threshold 3 --holder alice.pub --holder bob.pub --holder carol.pub \
    --holder dave.pub --holder erin.pub
```

**3. Make the key, and back it up:**

```sh
mldsa-ca.py keygen --key 4 --algorithm ml-kem-1024 --pub vault.pub
mldsa-ca.py backup --key 4 --out vault.wrapped
mldsa-ca.py check  --key alice.key --share share-alice.sealed --backup vault.wrapped   # each person
```

**4. Lock the secret.** The box has no command for this part, so save this as `lockbox.py`. It needs Python's `cryptography` 47 or later.

```python
"""lockbox.py lock PUB KEM LOCKED | lockbox.py open KEY KEM LOCKED"""
import getpass, os, sys
from cryptography.exceptions import InvalidTag
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.kdf.hkdf import HKDF

def cipher(shared, kem):
    return AESGCM(HKDF(hashes.SHA384(), 32, kem, b"split secret 1").derive(shared))

def read(path):
    with open(path, "rb") as f:
        return f.read()

def write(path, data):
    with open(path, "xb") as f:          # never overwrites
        f.write(data)

what, key, kem_file, locked_file = sys.argv[1:]
if what == "lock":
    secret = getpass.getpass("Secret: ")
    if not secret or secret != getpass.getpass("Again: "):
        sys.exit("empty, or the two differ")
    shared, kem = serialization.load_pem_public_key(read(key)).encapsulate()
    nonce = os.urandom(12)
    write(kem_file, kem)
    write(locked_file, nonce + cipher(shared, kem).encrypt(nonce, secret.encode(), None))
elif what == "open":
    kem, locked = read(kem_file), read(locked_file)
    try:
        print(cipher(read(key), kem).decrypt(locked[:12], locked[12:], None).decode())
    except InvalidTag:
        sys.exit("wrong key, or a damaged file")
```

```sh
python3 lockbox.py lock vault.pub secret.kem secret.locked     # type a made-up secret, twice
```

**5. Practise opening it** on a second box, with the steps below. Do this before you rely on it.

**6. Wipe both boxes** ([how](README.md#10-wipe)). **Don't skip this.** Until then, one person with a box and its PIN can open the secret alone, and the split protects nothing.

### Who keeps what

| Keep | Where | If it leaks |
| --- | --- | --- |
| `vault.wrapped`, `secret.kem`, `secret.locked` | Several safe places, always all three | No use without enough shares |
| `share-alice.sealed`, `alice.key` and its passphrase | Alice only | Counts as one share |

- **Lose every copy of any one of the three files, and the secret is gone.** The shares can't replace them.
- **Want a say in when it is opened?** Don't give the three files to the share holders. If they have them, enough of them can open it without you.

## Open it again

Use a new or wiped box with its PINs set.

```sh
mldsa-ca.py restore --board-key board.pub        # leave it waiting

# each person, until there are enough: 2 of 3, or 3 of 5
mldsa-ca.py reseal --key alice.key --share share-alice.sealed --to board.pub --out alice.for-board

# once restore has finished
mldsa-ca.py import --key 4 vault.wrapped
mldsa-ca.py decapsulate --key 4 --ciphertext secret.kem --out unlock.key
python3 lockbox.py open unlock.key secret.kem secret.locked
```

- **The secret is now whole, on one computer screen.** Whoever controls that computer can copy it. Use an offline one you trust, and wipe the box afterwards.
- **Destroy `unlock.key`.** With the two `secret` files, it opens the secret without any box or people.
- **If the secret was a Bitcoin key,** treat it as used. Move the coins to a new key.

## Could it be built into the firmware?

Yes. **Half of it already is:** the ML-KEM key, its backup, the split and the restore are in every image. What's missing is the work `lockbox.py` does on the computer. None of the following is written.

| Way | What changes | My view |
| --- | --- | --- |
| **A. Leave it as it is** | Nothing. `lockbox.py` could join `mldsa-ca.py` as two commands | Enough for practice |
| **B. An "open and show" module** | The box unlocks the secret itself and shows it on its own screen. The computer never sees it | **The one to build,** on a box with a screen |
| **C. Split your own secret in the box** | The box splits the 32 bytes of your key directly, with no locked file | Simpler to explain, but the secret has to go in, and every share is then a piece of it |
| **D. Ask for enough people every time** | The box stays loaded, and opens only when 2 or 3 people agree | Most work. It needs a new way for the box to know each person |

**How B would work.** You send the box `secret.kem` and `secret.locked`. It asks for the PIN and a press of APPROVE, unlocks them inside, and shows the text. The screen has 4 lines of 16 characters, so a 64-digit key just fits, with no room left for a heading. Seed words would need several pages.

**What it would take:**

- **The maths is already there.** The firmware has ML-KEM, HKDF and AES-256-GCM. The new code is one command, the pages on the screen, and the checks.
- **There is room.** With every module in, the "Large" firmware has [about 284 KB free](../product/large-spec.md#program-space). I haven't measured this module.
- **It fits the picker.** Firmware is already built from [modules](https://github.com/ziggista/hsm-lol/blob/firmware/docs/MODULES.md#add-a-module), so this would be one more you can tick:
  1. Put the code behind its own switch (a Cargo feature) in `firmware`, and pass it on in the two `stm32u5` programs.
  2. Give it a name and a new number in `firmware/modules.toml`, `firmware/src/modules.rs` and `mldsa-ca.py`.
  3. Test that it works when it is in, and is refused when it isn't.
  4. Run `tools/modules.py check`, `test` and `build`. The picker then shows it.

**Rules it should keep:**

- Show the secret only on the box's screen, never send it over USB, and clear the screen after a short time.
- Offer it only for boxes with a screen. Versions 3 and 5 have none as planned, so they stay with way A.
- Leave it out of the normal image, so people who don't need it don't carry it.
- For way C, mark the shares as a different kind, so a box never mistakes one for a backup share. Today's shares also carry a short fingerprint of what was split. That is harmless for a random key, but would help someone guess a password.

**Family 6 comes first.** The box we plan to build has no firmware yet, so this would follow once that runs.

## What was tested

On 1 January 2027, with the real firmware (`ec26c8a`) on emulated "Large" boxes, the real `mldsa-ca.py`, and the `lockbox.py` above, copied from this page. Both 2 of 3 and 3 of 5:

- **Worked:** lock a made-up secret, wipe the box, restore on it with just enough shares, and read the secret back.
- **Refused:** one share too few, a changed `secret.locked`, and a changed `secret.kem`.

**Not tested:** a real box, real people comparing fingerprints, or a second person's computer.
