# Board family 6: PIN counts and version counters in the SE052F

Version 0.1, 31 December 2026. **A design with a prototype. The prototype passes on a PC, against a software model of the SE052F. Nothing has run on a real chip, and no firmware build uses it.**

It answers the open point in the [family 6 architecture](architecture.md#everything-else-moves-outside) (in [PR 27](https://github.com/ziggista/hsm-lol/pull/27) until that is merged): family 6 keeps its key store in flash outside the main chip, where someone can copy it and put the old copy back later.

## Summary

**It works on paper and in the model, and needs no new parts.** The SE052F keeps four things:

| What | Why it can't stay in outside flash |
| --- | --- |
| **All six PINs and their tries,** PIV and OpenPGP included | An old copy would give fresh guesses |
| **The number of the newest key store state,** with a hash of it | An old copy would bring back deleted keys and old settings |
| **A store key,** which is part of every key the flash is encrypted with | A wipe has to kill every copy made before it |
| **The newest firmware version this box has run,** as a second check | See the next line |

**One change from the brief: the main firmware version check stays in the main chip.** The loader does it before anything else runs, from flash inside the chip, which can't be swapped. For the loader to ask the SE052F it would need 17,476 bytes of extra code, and it has 10,778 left. So the firmware itself makes a second check in the SE052F, before it opens any key.

**What you should know first**

1. **On an open box (locks unset, as planned for the first build) this doesn't stop someone who has the box in hand.** They can read the link keys and write to the SE052F. PIN limits still hold. See [what it doesn't stop](#what-it-doesnt-stop).
2. **No SE052F, no box.** If it dies, the box is finished and keys come back only from a backup, on another box.
3. **About 870 PIN changes fit** in the life of the chip, all PINs together.
4. **Close the main chip first, pair it with the SE052F second.** The other way round loses the SE052F.

## What moves and what stays

| State | Family 5a | Family 6 |
| --- | --- | --- |
| HSM user PIN and security officer's PIN | SE052F, and a second count in flash | **SE052F only** |
| PIV PIN and PUK, OpenPGP user and admin PIN | Main chip's flash | **SE052F** |
| Newest state of the key store | Main chip's flash | **SE052F:** number, hash |
| Secrets that the store's keys come from | Main chip's flash | Outside flash, encrypted under the **store key in the SE052F** |
| Where PINs may come from (keys only, or the PC too) | Log in the main chip | An entry in the key store, so an old copy can't turn PINs over USB back on |
| Lowest accepted firmware version | Main chip, hidden after start | The same, **and a second check in the SE052F** |
| Pairing with the SE052F | Main chip | Main chip, sector 7, with [sealed copies outside](storage.md#pairing-with-the-se052f) |
| OpenPGP's count of signatures, clock of the RSA key stock, repair counts | Main chip's log | Log in outside flash, with a keyed check. **An old copy can turn these back.** They protect nothing, and counting each signature in the SE052F would wear it |

**There is only one count of tries.** The second count in flash goes, because it would sit in the outside flash and could only disagree. The number of tries on the screen is read from the SE052F.

## Objects in the SE052F

Numbers continue the [family 5a driver's](https://github.com/ziggista/hsm-lol/blob/firmware/firmware/src/secure_chip/se05x/mod.rs) range.

| Object | Number | Type | Holds | Who may |
| --- | --- | --- | --- | --- |
| State counter | `50480000` | Counter, 4 bytes | Number of the newest state | Read, raise |
| State slot, even | `50480001` | File, 68 bytes | State number (4), hash (32), store key (32) | Read, write |
| State slot, odd | `50480002` | File, 68 bytes | The same, for odd numbers | Read, write |
| Firmware version | `50480003` | Counter, 4 bytes | Newest version that has run | Read, raise |
| PIN, six kinds | `5048gnnn` | UserID, 16 bytes | A key made from the PIN, and the limit of tries | Read the count only |
| PIN's secret, six kinds | `5048gnnn` + `8000` | File, 32 bytes | A secret given out only for the right PIN | Read after that PIN, delete |

- `g` is 1 and 2 for the HSM as today, 3 and 4 for the PIV PIN and PUK, 5 and 6 for OpenPGP. `nnn` goes up with each PIN change.
- **A counter in this chip can't go down,** whoever asks. Nothing here may delete one.
- "Who may" means over the encrypted link, which needs this box's link keys. [NXP makes that link mandatory][an14277] on the SE052F.
- **Set-up takes 1,968 bytes of 100 kB,** by NXP's sizes.

## How it works

### A change to the key store

Any change takes this path: a new key, a deletion, a new setting, a reset.

1. The change goes into the journal in flash, as state `n + 1`. It carries a hash over everything before it.
2. The main chip writes number, hash and store key into the SE052F slot that is **not** in use.
3. It raises the counter to `n + 1`. **At this moment the new state counts.**
4. It reads the counter back, and only then answers "done".

The next change waits until this one is finished.

### Each start

The loader checks the firmware as today. Then the firmware:

1. Connects to the SE052F and compares its own version with the one stored there. Older: it stops. Newer: it raises the counter.
2. Reads counter and slot, and compares them with the flash:

| Flash compared with the chip | Meaning | What happens |
| --- | --- | --- |
| Same number, same hash | In order | Start |
| One ahead, and built on the state the chip knows | Power went during a change | Steps 2 to 4 are done again |
| Behind | An old copy | **Refused.** The screen says how many changes are missing |
| Same number, other hash | A different history | **Refused** |
| Further ahead | Not made with this chip | **Refused** |

3. Overwrites an old store key, if a power cut left one in the unused slot.

**Why a hash as well as a number:** someone could pull the plug between steps 1 and 3, keep that flash, put the older one back and let the box make another change. Both flashes then carry the same number. The prototype includes this attack, and with the number alone it succeeds.

### PINs

- **Login** stays as on family 5a: the SE052F counts the try, compares, and gives out the secret for the right PIN. PIV and OpenPGP now go the same way.
- **PIV PUK:** the PIN and the PUK guard the same secret. The right PUK brings it out, and it goes behind the new PIN. OpenPGP's admin PIN does the same for the user PIN.
- **OpenPGP "reset the count only" goes away** (`P1 = 00`), as it did for the HSM's PIN. The chip can't restart a count without being given a PIN. A reset sets a new PIN.
- **For PIV and OpenPGP the secret only proves that the PIN was right.** Their private keys aren't encrypted under it yet, because PIV must use some keys, and accept new ones, without the PIN. They are still encrypted under the store key.

### Wipe and new store

- **Wipe:** the PIN secrets are deleted and both slots overwritten. Every copy of the flash is then unreadable, also one made earlier. This takes a moment, so it should come first, before the slow erase of the flash. The counters stay where they are.
- **A new store** starts one above the counter, with a new store key.
- **Resetting PIV or OpenPGP alone** gives that applet a new secret and the box a new store key.

## When `APPROVE` is needed

| Action | Security officer's PIN | Press |
| --- | --- | --- |
| Raising a counter, or finishing a change at start | | No. It has to work unattended, and can only make the box stricter |
| A change to the key store | As today | As today |
| Reading an old or damaged store, without writing (`OPEN DEGRADED`) | Yes | **Yes, new** |
| Accepting an old store as the newest (`ACCEPT STORE`) | Yes | **Yes, new.** The screen says how many changes are lost |
| Starting an empty store (`FORMAT STORE`) | Yes, if one is set | **Yes, new** |
| Resetting the PIV or OpenPGP applet | | **Yes, new.** Each reset uses 224 bytes of the chip for good, so a hacked PC could fill it with about 440 of them |
| Letting go of the SE052F, to use it with another main chip | Yes | **Yes, and the wipe switch.** Only after a wipe |

## When something goes wrong

**"The flash" here means all three outside memories together.** The [storage and recovery rules](storage.md) say how one good copy repairs the others. What follows applies only when none of the three has the newest state.

| What happened | What the box does | Way back |
| --- | --- | --- |
| Power cut during a change | Has the old state or the new one, never a mix. If "done" was shown, the change is there | None needed |
| Power cut during a login | The try counts | None needed |
| SE052F silent at start | Opens nothing. Screen: `CHIP NO ANSWER`. Costs no try | Unplug, try again. If it stays silent the chip is dead: restore a backup on another box |
| SE052F silent during a change | Answers an error, takes no further change, tries again | As above. After the error, look at the key list before repeating |
| Old copy in the flash | Refuses | Put the right flash back, or `ACCEPT STORE`: SO-PIN, press, and the missing changes are gone |
| All three memories dead or empty | Refuses to act as a new box | `FORMAT STORE`, then restore the outside backup |
| Slot doesn't fit the counter | Refuses | Should not happen. `FORMAT STORE`, then restore |
| Another SE052F in its place | Refuses | Restore on a box that is set up afresh |
| **Main chip dies** | | The SE052F is lost too. Only a working main chip can let go of it |
| **Chip full of old PINs** | PINs and keys in use go on working, and so do changes to the store. New PINs are refused | A new SE052F and set-up from scratch |

`ACCEPT STORE` is no way in for a thief. It needs the security officer's PIN as the SE052F knows it, not as an old copy does.

## Limits

| Limit | Figure | From |
| --- | --- | --- |
| Counter range, 4 bytes | 4,294,967,295. Then no further change, for good | [AN12543][an12543]. Far beyond the wear limit |
| Writes to the chip | **At least 20 million,** typically 120 million, over the whole chip | [Data sheet, table 17][ds] |
| Writes for one store change | 2 | Prototype |
| Writes for one login | 2, or 1 for a wrong PIN | Prototype |
| Writes for one start, or one signature while logged in | 0 | Prototype, design |
| **So, together** | **10 million changes and logins, or about 1,100 a day for 25 years** | My sum. It takes each write command as one cycle, which NXP doesn't state |
| PIN changes, all PINs together | **About 870.** 112 bytes stay behind each time | Prototype, with NXP's sizes. NXP calls them indicative |
| Commands | 1 million in 34 days, then the chip needs a reset, which the driver does | Family 5a findings |
| Commands for one login, one change, one start | 6, 8, 15. A login takes 14 on a chip full of old PINs | Prototype |
| Time that adds | Not measured. I expect about a tenth of a second for a change | Guess |

**OpenPGP and PIV sign after a fresh PIN each time, if set that way.** Then each signature costs a login. Automated signing belongs on the HSM side, with one login for many signatures.

## What it doesn't stop

- **An open main chip.** Its hidden key is all zeros until it is closed, so link keys stored in it aren't secret, and the box leaves NXP's published ones in the SE052F. Whoever holds the box can then read the store key and write the slots, and so build a flash that passes. **They still get no extra PIN tries:** the SE052F refuses those to anyone.
- **Someone who controls the running firmware** has the link keys. They can wear out or block the chip, but not lower a counter or read a PIN's secret without the PIN.
- **A deleted key in an old copy of the flash.** The box refuses the copy. But the key in it stays readable for someone who also breaks into the main chip, until the store key changes at a wipe or a reset of that applet. HSM keys need the PIN on top.
- **Someone who only wants to break the box.** They can cut a wire to the SE052F.

## Order for a box with real keys

1. Load the firmware, and test the board.
2. **Close the main chip,** with a tested unlock password. This changes its hidden key.
3. Set up the box. It takes over the SE052F's link keys here.
4. Restore or make keys.

**Before unlocking a closed box, wipe it and let go of the SE052F.** Unlocking erases the main chip and with it the link keys. After that nobody can talk to the SE052F.

## What was tested

[`se052f-state/run.sh`](se052f-state/run.sh) copies the firmware branch at `ee88c77`, adds the prototype and runs it against that driver's model of the SE052F. The branch itself isn't changed.

**All 600 of the library's tests pass, 13 of them new:**

| Test | Result |
| --- | --- |
| Power cut before and after every command of a change, from both slots, and again during the repair | Always the old state or the new one. No confirmed change lost |
| 20 old copies of the flash put back | All refused, with the right number of missing changes |
| The same number with a different history | Refused |
| Flash two changes ahead of the chip | Refused |
| Old store key after a change of key, with a cut at every step | Gone from the chip after the next start |
| Wipe | No store key left, counter unchanged |
| Lowering the counter, or going past its end | Refused |
| Six PINs, with the flash put back between tries | Each blocks after its own limit |
| PUK sets a new PIN on a blocked one | Works |
| Older firmware | Refused |
| Moving a wiped SE052F to another main chip | Works, and refused before the wipe |

I also broke the prototype on purpose in three ways: counter before slot, number without hash, old key left in place. Tests failed each time, as they should.

**Not tested:** the real key store on top of this (the test uses a small stand-in for the journal), the PIV and OpenPGP commands, the screens, and anything with time.

**Size:** the driver with the version check is 17,476 bytes, built for family 6's processor at smallest size. The loader has none of this code today, apart from SHA-2, which is counted in.

### On the first real chip

The model follows NXP's documents. These points aren't settled by them:

1. **A power cut in the middle of raising the counter gives the old number or the new one.** NXP's staff say only that an object is certain once the chip has answered. If the counter could land on something else, the box would refuse its own store, and need `ACCEPT STORE`. Cut the power at random a few thousand times.
2. How much memory a PIN change really takes. `status` shows it.
3. Whether a UserID may be deleted from a login with its own PIN. **If so, an ordinary PIN change leaves nothing behind** and the limit of 870 only counts resets.
4. How long a change and a login take.

## Work that follows

| Step | Can start |
| --- | --- |
| Key store on this scheme: hashes in the journal, store key, keyed check on the log | Now, on a PC |
| PIV and OpenPGP PINs through the SE052F | Now. Family 5a could use it too |
| `APPROVE` for the commands marked new above | Now |
| The four checks on a real chip | When a board or an SE052F test board exists |

**Nothing blocks the family 6 board drawing.** The SE052F and its three wires stay as they are.

## Sources

Read on 31 December 2026. NXP's documents were read as excerpts, except the data sheet.

- [SE052 data sheet][ds], Rev 1.6
- [AN12543, SE05x commands][an12543], Rev 4.2, from a copy on another site: counters, access rules, sizes in section 10. Rev 4.5 is newer and needs an NXP account
- [AN14277, SE052 configurations][an14277]: the mandatory link
- [AN12514, user guidelines](https://community.nxp.com/pwmxy87654/attachments/pwmxy87654/secure-authentication/1757/1/AN12514.pdf): each PIN check writes to flash
- [NXP forum on power cuts](https://community.nxp.com/t5/Secure-Authentication/Which-security-object-is-best-to-be-used-as-PIN-to-secure-the/td-p/1170962)
- [Family 5a's secure chip guide](https://github.com/ziggista/hsm-lol/blob/firmware/docs/SECURE_CHIP.md) and [storage design](https://github.com/ziggista/hsm-lol/blob/firmware/docs/STORAGE_V2.md)

[ds]: https://www.nxp.com/docs/en/data-sheet/SE052.pdf
[an12543]: http://www.manuallib.com/download/named/11/nxp-se05x-datasheet.pdf
[an14277]: https://www.nxp.com/docs/en/application-note/AN14277.pdf
