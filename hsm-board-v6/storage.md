# Board family 6: storage and recovery rules

Version 0.1, 1 January 2027. **A design, not built.** The order of steps was checked on a small model. No firmware follows these rules yet, and nothing has run on a real chip. They hold for the 100-leg board and the [ball version](https://github.com/ziggista/hsm-lol/pull/36).

Family 6 has no room for keys or firmware inside the main chip. This page says how three outside memories replace it, so that **any two of them can die and the box still starts with its keys**. It answers the gaps found in the [storage review](../review/storage-redundancy-2027-01-01.md).

How the chips' wear and history are kept is in [Storage tracking](../product/storage-tracking.md).

## Summary

- **Keys and firmware are both kept three times:** on the 64 MB flash and on two 4 MB backup chips.
- **No copy is trusted for where it is.** A key store copy counts if it matches the number and hash in the SE052F. A firmware copy counts if its ML-DSA-87 signature is right and it isn't too old.
- **A change is confirmed only when every working copy has it** and the SE052F has the new number.
- **The main chip and the SE052F still have no spare.** If either dies, only a backup kept outside the box helps.

## What is kept where

| What | 64 MB flash `U7` | Backup A `U3` | Backup B `U4` | Inside the main chip |
| --- | --- | --- | --- | --- |
| Key store, with checksums and the secrets its keys come from | Yes | Yes | Yes | |
| Installed firmware, signed | Yes | Yes | Yes | |
| Log: signature counts, repairs | Yes | Yes | Yes | |
| Pairing with the SE052F, sealed under the main chip's hidden key | Yes | Yes | Yes | Yes, sector 7 |
| Waiting firmware update | Yes | | | |
| W72 keys and anything over 1 MB | Yes | | | |
| Loader | | | | Yes, 48 KB |
| Lowest accepted firmware version | | | | Yes, sector 6 |

**Plan of each 4 MB backup chip.** The 64 MB flash uses the same plan for its first 3 MB, so one piece of code serves all three.

| From | Size | Holds |
| --- | --- | --- |
| 0 | 1 MB | Key store, laid out as family 5a does today |
| 1 MB | 1 MB | Installed firmware. It is 550 KB today, or about 730 KB with threshold signing |
| 2 MB | 1 MB | Log and the sealed pairing |
| 3 MB | 1 MB | Free |

**The backup chips are now ST's M95P32** (4 MB) in place of the M95P08 (1 MB), which the key store filled completely. The pads, pins and commands are the same. A box fitted with the small chip would still keep its keys safe, but couldn't start without the 64 MB flash.

## Changing the key store

1. Write the change as state `n + 1` to the flash, then A, then B. Read each back.
2. Put number and hash into the SE052F's unused slot, then raise its counter. **Now the change counts.**
3. Erase what the change replaced, in all three.
4. Answer "done".

- **Old data is erased only after step 2.** Until then the box may need to go back to state `n`.
- **A memory that fails a write is left out** until the next full check. Its light goes on, and the change goes ahead with the others.
- **With only one good memory left, the box takes no new keys.** It still signs, deletes and makes outside backups. Family 5a goes on making keys there. I chose the stricter rule because one more fault would lose them.
- **With the backup lock on (switch 8),** changes reach only the flash, as on family 5a, and the screen says `Backups behind`. **This is the one case where a confirmed change has a single copy.** Turning the lock off brings A and B up to date.

## At start: the firmware

The loader tries the flash, then A, then B. For each it copies the firmware into working memory and checks that copy's signature and version, as the [architecture](architecture.md#order-of-events) describes. The first good one starts. If none is good, the red light blinks once, as on family 5a.

- **A backup chip needs no trust for this.** Firmware that isn't signed, or is too old, doesn't start from anywhere.
- All three chips answer the same read command with the same address length. On the 100-leg board all three are on plain SPI, so the loader needs two more sets of pins, not a second driver. **On the ball version the flash is on the chip's second fast port,** so its loader needs two drivers: one for that port and one for plain SPI.
- **Either should fit, but that is a guess,** and the ball version's is the tighter one. The loader has about 10 KB left for all its new work. If it doesn't fit, try the flash and A only.

**Installing an update** goes A, B, flash, and only then is the lowest accepted version raised. So at every moment at least one whole copy may start, also if the power goes. Updates are refused while the backup lock is on. Once all copies are new, there is still no way back to the version before.

## At start: the key store

The firmware asks the SE052F for the newest state, then looks at each copy.

| What it finds | What it does |
| --- | --- |
| One or more copies match number and hash | Opens the first that matches. Rewrites the others from it |
| A copy is one ahead and built on the state the SE052F knows | The power went during a change. Finishes that change on all copies |
| A copy has the right number but another hash, and another copy matches | The matching one wins. The other is rewritten and counted as a repair |
| No copy is whole, but each part is good somewhere | Puts the parts together by their checksums, or by majority. **The result must match the hash,** or it isn't used |
| All copies are behind | Refuses, as an old copy. `ACCEPT STORE` can take the newest, with the SO-PIN and a press |
| Nothing readable | Refuses. `FORMAT STORE`, then restore an outside backup |

**`FORMAT STORE` is the last resort.** The box must offer it only after it has looked at all three memories.

Someone who swaps in old chips gains nothing, because the SE052F decides and not a vote among the memories.

## Pairing with the SE052F

This is what lets this main chip talk to this SE052F. Losing it loses every key on the box, and the [SE052F design](se052f-state.md) kept it in one 8 KB sector.

- It gets a second home on all three outside memories, sealed with AES-256-GCM under a key that only this main chip can make.
- If sector 7 is damaged, the box reads a sealed copy and writes the sector again.
- On an open chip the seal hides nothing, as with everything else there. Close the chip first, as the [order for real keys](se052f-state.md#order-for-a-box-with-real-keys) says.

**Sector 6, the lowest accepted version, can't have a copy outside,** because an old one could be put back. Each entry is written twice inside the sector. If the whole sector dies, the box stops, as if the main chip had died.

## Checking while it runs

- **All three memories are read through once a day while the box has power,** a little at a time and only when no command waits. Family 5a checks at start and on request only. This rule would suit it too.
- The firmware copies are checked against their signed hash.
- Debug lights 2 and 3 show backup A and B as today. Light 4, unused so far, shows the 64 MB flash.

## Wiping

The SE052F's store key goes first, which makes every copy unreadable at once, also on a chip that no longer answers. The erasing of all three memories follows. The firmware copies may stay, because they aren't secret.

## What survives

| Failure | Result |
| --- | --- |
| Any one memory dies | Starts, all keys there. The light says which |
| Any two memories die | Starts, all keys there, no new keys |
| All three die | Restore an outside backup |
| Sector 7 damaged | Repaired |
| Sector 6 dead, main chip or SE052F dead | Restore on another box |
| Working memory `U13` dead | Box doesn't start. Keys stay intact and come back if that chip is replaced |
| W72 dead | Its keys are gone for good. They can't be backed up |
| Power cut at any moment | The old or the new state. Whatever was confirmed is there |

This assumes the chips fail one by one. A surge, water or theft takes them all. **Keep a second box and an outside backup for that.**

## What was checked

[`storage-model.py`](storage-model.py) tries two rounds of start and change, with every set of memories answering, a cut at each step, and then any one or two memories dead:

| Check | Result |
| --- | --- |
| Key store, 34,300 cases | No confirmed change lost, and no refusal while a current copy was there |
| The same with the SE052F raised before the copies are written | 5,328 cases go wrong, so the order matters and the model notices |
| Firmware update, 18 cases | A copy that may start was always left |
| The same with the lowest version raised first | 7 cases go wrong |

**Not modelled:** real flash, checksums and repair of parts, the backup lock, the log, timing, and a cut in the middle of raising the SE052F's counter.

## For whoever ports the firmware

1. Carry family 5a's storage tests over, with no trusted inside copy: one and two memories missing, random damage, a cut at every write.
2. Add: starting from A and from B alone, a flash that comes back after missing changes, a fork with the same number, a lost sector 7.
3. Measure the loader with three sources before writing the rest.
4. Drive the two backup chips slowly at first, and try each memory pulled out on a real board.
