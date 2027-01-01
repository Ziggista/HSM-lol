# Ball board: running the program straight from outside memory

**A paper study, 1 January 2027. Nothing was changed or tried.**

**The idea:** let the chip run its program directly from the outside working memory, and accept that someone could change it with probes, because that takes physical access and would be noticed.

**Short answer:** it works, and it is simpler. Keep it for the bench, not for real keys. The weak point is "would be noticed": that is true of a box in your sight, but today nothing tells you that a box was opened while you were away.

## What really differs

The program is in the outside memory either way. The loader checks its signature either way. Keys, PINs and variables stay inside the chip either way. Only the last step differs:

| | Today ([PR 60][pr60]) | The idea |
| --- | --- | --- |
| How code runs | Each piece of about 4 KB is copied inside, its hash is checked, and the copy runs | The chip runs it where it is, checked once at start |
| Probes that **read** | See the program. It is public anyway | The same |
| Probes that **change** | The box restarts | **The changed code runs, with full rights** |

Changed code could sign without a press of `APPROVE`, or send out keys once the owner has typed the PIN. So the danger isn't a thief with a locked box. It is a box that was altered, put back, and used again.

## What it gains

| Gain | Size |
| --- | --- |
| Memory inside the chip | About 170 KB free, against about 7 KB today. Only about 100 KB if the main memory's error correction is switched back on, which takes 72 KB |
| Simpler firmware | No cutting into pieces, no list of what works together that goes stale and makes the box slow, no size limit for one function. About 15 KB less code |
| Easier debugging | Code stays at one address, so breakpoints and crash reports are plain |
| Chip settings | The 192 KB code memory setting isn't needed |
| Speed | Probably little. An ML-DSA-87 signature fetches about 130 KB of pieces. I estimate 10 ms for checking them. Constants add some. Nothing was measured on a chip |

## What it gives up

- **Protection against changed code**, as above.
- **A check on the memory itself.** The memory wires have never been built. Today a wrongly read piece is fetched again, and the box restarts if it stays wrong. Without the check, it would run.
- **Room to claim more later.** FIPS 140-3 Level 1 asks for no proof of tampering, so the present claim would survive. Level 2 asks for [an opaque case that shows tampering][te5], and this idea would lean on that case entirely.

## Would probing be noticed?

| Situation | Noticed? | Why |
| --- | --- | --- |
| Box running in front of you | **Yes** | The case has to come off, and wires or a small board have to be attached |
| Case opened on a closed chip, switch intact | **The box restarts, but doesn't say why** | The case switch raises an alarm. The loader and the firmware both clear it at start and ignore that it was there |
| Attacker cuts or holds the case switch | **No** | The firmware's guide already lists a cut switch wire as not covered |
| Chip still open, as on the bench | **No** | The case switch is only watched on a closed chip |
| Altered box put back in its case | **Only if you open it and compare** | No seals or opaque case are specified yet |
| Box that comes from someone else | **No** | You don't know how it looked before |

How hard is it?

- Researchers built a device that changes computer memory traffic on the fly [for under US$50][bram]. It plugs into a socket. Our memory is soldered on, so here it takes hot air or very fine soldering. That is harder, and it leaves marks for someone who looks.
- Our wires are 0.14 mm wide, on the outer layers, and run at 50 MHz, which is slow enough for cheap tools. (My judgement, not tried.)
- A memory stand-in could show the right program while the loader checks it, and another one afterwards. So checking twice at start doesn't help. (Inferred.)
- Seals help less than they seem to. In one study [all 244 kinds of seal were beaten][seals], in 1.4 minutes on average by a practised person. They need to be numbered, photographed and really looked at.

## When it would be worth it

| Case | Use it? |
| --- | --- |
| First boards on the bench, with throwaway keys | **Yes.** Simplest way to find faults in the board, and to measure what the checking costs |
| The pieces turn out too slow or faulty on a real chip | Yes, as a fallback while that is fixed |
| No memory left for a new feature | Last resort. First leave M-of-N signing out of builds that don't need it, or move data that isn't secret outside |
| A box that never leaves your sight, for lab keys | Acceptable |
| Real CA keys, a box left alone, or boxes for friends | **No** |

## If it were ever built

1. Make it a separate bench build that says so on the screen, and that a closed chip refuses.
2. Keep two fixes that came with PR 60: the 72 KB that a new chip holds back for error correction, and RSA code that ran from forbidden memory.
3. For anything beyond the bench: an opaque case with numbered seals, photos of the inside, and a look at both before each use.

Most of it exists: it is how the firmware worked [before PR 60][before].

## Recommendation

Keep today's design. It is built, and it doesn't depend on anyone noticing.

One thing is worth doing in either design: **show `CASE WAS OPENED` at the next start, until the officer confirms it.** The chip already raises the alarm; the firmware only has to stop throwing it away. It wouldn't catch a cut switch wire.

## What this rests on

| Claim | Standing |
| --- | --- |
| How both designs work, and that the alarm is cleared unseen | Read in the code: `firmware` at `d581920`, and `039f0da` before it |
| Room inside the chip | Added up from the [paper check](crypto-inside-chip.md) and the firmware's guide |
| Pieces per signature | Counted on the emulated chip |
| 10 ms | Estimate: 20 to 40 processor steps a byte at 400 MHz |
| Attack costs, seals | Read, for other devices than ours |
| How hard our board is to probe | Judgement |
| Anything on a real chip | Nothing |

[pr60]: https://github.com/Ziggista/HSM-lol/pull/60
[before]: https://github.com/Ziggista/HSM-lol/blob/039f0da/docs/STM32H7.md
[te5]: https://pages.nist.gov/ACMVPDocs/te-tables/te-table5.html
[bram]: https://batteringram.eu/
[seals]: https://www.cl.cam.ac.uk/archive/rja14/preprints/Johnston/newpapers/American%20Scientist%20%282006%29.pdf
