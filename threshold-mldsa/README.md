# Threshold ML-DSA prototype

Several people hold one ML-DSA key between them, and it takes any 2 of 3 (or 3 of 5) of them to sign. The key is never whole on any computer, not even while it's being made. The result is an ordinary ML-DSA signature, so OpenSSL and other FIPS 204 software check it without knowing it was shared.

**Experimental, for throwaway keys only.** Nobody independent has reviewed the scheme, the library or this tool.

| Question | Answer |
| --- | --- |
| Does it work on a PC? | Yes. 2 of 3 signs in about 45 ms and 3 of 5 in about 180 ms, with all signers on one machine. |
| Does an ordinary verifier accept it? | Yes. Every signature in the tests was checked with OpenSSL. |
| Can it sign for a CA? | Yes, with ML-DSA-65: root, intermediate and leaf certificates and revocation lists. |
| Does it run on the DIY board? | **Not today.** 2 of 3 needs about 825 KiB of memory and the chip has 520 KB. See [The board](#the-board). |
| Is it a standard? | No. NIST is still collecting proposals; full packages are due in March 2027. |
| Can it be given to friends? | The code can. The method may be covered by someone else's pending patents. See [Licences and patents](#licences-and-patents). |

## Use it

It needs Rust 1.99.1, which `rust-toolchain.toml` selects. The certificate tool also needs Python with `cryptography` 47 or later.

```sh
cargo build --release -p tmldsa
PATH="$PWD/target/release:$PATH"
```

This runs a 2-of-3 group in three folders on one computer. In real use each folder is on its holder's own computer.

```sh
# 1. Each holder makes a signer and hands out its .id file, which is public.
for i in 1 2 3; do tmldsa init --dir s$i --id $i.id; done

# 2. Each holder agrees to the same group, with the files in the same order.
for i in 1 2 3; do tmldsa group --dir s$i --threshold 2 --name lab 1.id 2.id 3.id; done

# 3. Each holder starts their signer.
for i in 1 2 3; do tmldsa serve --dir s$i --keygen & done
sleep 1

# 4. One person, the coordinator, makes the key. All signers take part.
tmldsa keygen --dir s1 --out lab.group s1/sock s2/sock s3/sock
```

`keygen` prints the group's name and the key's name, two long hex strings. `KEYNAME` below is the second. The holders compare it over the phone or in person. Then, to sign a file with signers 1 and 3:

```sh
tmldsa approve --dir s1 --signers 1,3 message.txt
tmldsa approve --dir s3 --signers 1,3 message.txt
tmldsa sign --key lab.group --gid KEYNAME --out message.sig message.txt s1/sock s3/sock
tmldsa verify --key lab.group --gid KEYNAME --sig message.sig message.txt
```

- **Approval:** a signer signs only a file its holder approved, with exactly the signers named, and only once. The coordinator can't get anything else signed.
- **Coordinator:** it holds no secret. It can refuse to work, but it can't forge a signature.
- **Signers on other computers:** forward the socket over SSH, for example `ssh -N -L ./s3.sock:/home/them/s3/sock them@host`.
- **Options for `group`:** `--level 87` uses ML-DSA-87. `--small` sends about a quarter to a third as much data, but takes an extra round, more often needs a second try, and has a slightly weaker security claim.

### Certificates

```sh
python3 threshold-ca.py root --cn "Lab Root" --out root.pem \
    --key lab.group --gid KEYNAME --signers 1,3 s1/sock s3/sock
```

The tool writes the exact bytes to be signed to `root.pem.tbs` and waits. Each holder reads that file with `threshold-ca.py show` on their own computer, approves it, and then the coordinator presses Enter. `threshold-ca.py --help` lists the other commands.

### Backup and loss

- Each holder backs up the `seed` file in their folder, somewhere only they can reach, and keeps a copy of the key file (`lab.group`).
- To restore: `tmldsa init --seed BACKUP`, then the same `group` command, then `tmldsa adopt --key lab.group --gid KEYNAME`.
- 2 of 3 survives losing one seed and 3 of 5 survives losing two. Lose more and the key is gone.
- **Never run two copies of one signer, and never bring back a snapshot of a running one.** Repeating a signer's random values can reveal its share.

## Why this scheme

The prototype uses **Rime**, from [Anthropic's crypto-notes](https://github.com/anthropics/crypto-notes) (note 000001). The library in `vendor/` is copied unchanged; the signer, coordinator and certificate programs around it were written for this project.

| Scheme | Signers that may be dishonest | State of it | Why or why not |
| --- | --- | --- | --- |
| **Rime** | All but one of those signing | Open licence, specification, proofs partly checked by computer, tests | **Chosen.** The only one found with code that may be reused and with every size needed |
| [Mithril](https://eprint.iacr.org/2026/013) | All but one of those signing | Peer reviewed (USENIX Security 2026), previewed to NIST | The best reviewed of these. Its code has no licence file and is marked not for production, and its authors disclosed two pending patents |
| [Quorus](https://eprint.iacr.org/2026/3044) | Less than half | Research | Needs an honest majority and many more rounds |
| TALUS | All but one | Redesigned after two published attacks ([1](https://eprint.iacr.org/2026/1386), [2](https://eprint.iacr.org/2026/1668)) | Limits how many signatures a key can make |

What to know about Rime before trusting it:

- Its note says it was written by Claude, the AI that also built this prototype. It hasn't been peer reviewed or submitted to NIST, and comes "as is" with no support.
- It keeps Mithril's structure, so attacks on Mithril matter here too. [One](https://eprint.iacr.org/2026/2566) recovers the key when a fault makes an honest device repeat its random values.
- Its signatures pass every check, but someone who studies them can tell they came from a group.

## Limits

- **Up to 5 signers.** The work grows steeply with the size of the group.
- **An existing key can't be split.** The group has to make its own.
- **Shares can't be refreshed.** Any 2 seeds of a 2-of-3 group give the key, even if they leak years apart. The cure is a new key.
- **A cheat isn't named.** A dishonest signer can make signing fail without being identified. Try a different set of signers.
- **Some sessions fail by chance.** About 1 in 256 does, or 1 in 8 to 12 with `--small`. `sign` tries again if the holders allowed more than one try with `--tries`.

## The board

The board's chip (RP2354A) has 520 KB of memory and 2 MB of flash. One signer's whole part was replayed on an emulated chip of the same kind (Cortex-M33), and every answer matched the PC's byte for byte. So the arithmetic works there. The memory doesn't fit.

| Step, peak memory | 2 of 3 | 2 of 3, `--small` | 2 of 3, 4 attempts | 3 of 5 | 3 of 5, `--small` |
| --- | --- | --- | --- | --- | --- |
| Make the key | 784 KiB | 784 KiB | 784 KiB | 994 KiB | 994 KiB |
| Load the share | 1,044 KiB | 1,044 KiB | 1,044 KiB | 1,141 KiB | 1,141 KiB |
| Sign | 760 KiB | 611 KiB | 577 KiB | 2,703 KiB | 1,244 KiB |
| Instructions to sign | 2.1 billion | 0.9 billion | 0.6 billion | 11.5 billion | 4.2 billion |
| Least time at 150 MHz | 14 s | 6 s | 4 s | 76 s | 28 s |

- **How it was built:** for speed. Built for size, loading a 2-of-3 share drops to 825 KiB, which is still the largest step, and the code takes about 220 KB of flash.
- **"4 attempts"** is a smaller session that the library offers and this tool doesn't. It fails by chance more often.
- **Times are estimates.** They assume one instruction per clock cycle, and a real chip is slower. The emulator says nothing about real speed.
- **Stack wiping:** the library clears 256 to 640 KiB of stack after each step, more than the board has. The replay clears 16 KiB so that the table shows what a step really uses.

**Verdict:** 2 of 3 might fit after a rewrite that computes values when they're needed instead of storing them. That's my judgement and nothing here proves it. The rest of the firmware also needs memory. 3 of 5 signing is too large and slow for this chip. Resistance to timing and power measurement on the chip wasn't looked at.

## Licences and patents

- **Code:** Rime and the crates beside it are under MIT or CC0, at your choice ([MIT](vendor/LICENSE-MIT), [CC0](vendor/LICENSE-CC0)). Keep the notice with any copy.
- **Patents:** Mithril's authors at PQShield have told NIST about two pending patents. Rime has the same structure, so they may apply to it as well. An open licence on the code doesn't cover other people's patents. This isn't legal advice; for boards given to friends, or anything sold, ask someone who can give it.

## What was tested

- **This tool:** 46 of 46 checks passed in one run (`python3 tests/e2e.py`), over 2 of 3, 3 of 5 and 5 of 5, `--small`, and ML-DSA-87. They cover every choice of signers, missing and wrong approvals, too few signers, steps out of order, one changed bit in a message, certificates, and lost and restored signers.
- **Changed bits:** 180 one-bit changes across five groups. Each either stopped the signing or left a valid signature.
- **Library:** all 412 of the upstream tests for the crates used here passed.
- **Board:** six settings with `board/run.sh`, on an emulator only.

Not tested: signers on separate computers, a real board, deliberate attacks beyond those above, and long-term use. The upstream proofs weren't checked again.

## Files

| Path | What it is |
| --- | --- |
| `tmldsa/` | The signer and coordinator program |
| `threshold-ca.py` | Certificates; it uses `../mldsa-firmware/mldsa-ca.py` |
| `tests/e2e.py` | The tests |
| `board/` | The replay on an emulated Cortex-M33 |
| `vendor/` | Unchanged copies of `rime`, `ct`, `gauss`, `kem`, `mldsa` and `harness` from crypto-notes, commit `a9d52cd52f439085d5bcb306a8c318cd258878e9` |

The figures are from 30 December 2026.
