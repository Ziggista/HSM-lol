# How the ball board runs

**In short:** two programs run on the main chip, one after the other. A small **loader** in the chip's own flash checks the big **firmware**. The firmware then runs from 192 KB of memory inside the chip, which holds about a fifth of it at a time. The rest waits outside, and every piece is hash-checked as it comes in. One endless loop does all the work, and interrupts only move bytes.

This describes the merged code (`firmware` branch, commit [`d5ef188`](https://github.com/Ziggista/HSM-lol/commit/d5ef188)). A later fix is [noted where it matters](#a-fault-found-while-tracing-now-fixed-the-stack-was-too-small). **No board has been built, so none of it has run on a real chip.** The counts come from that build and from running it on [an emulated board](#what-was-measured-and-what-was-not).

- [Pictures](#pictures)
- [Data paths](#data-paths)
- [Where the program sits in memory](#where-the-program-sits-in-memory)
- [From power-on to ready](#from-power-on-to-ready)
- [How code runs in pieces](#how-code-runs-in-pieces)
- [Breakdown of code execution](#breakdown-of-code-execution), with [a fault found on the way, now fixed](#a-fault-found-while-tracing-now-fixed-the-stack-was-too-small)
- [One signature, step by step](#one-signature-step-by-step)
- [What was measured, and what was not](#what-was-measured-and-what-was-not)

## Pictures

![The board with its screen, from the front left](renders/with-screen.jpg)

| | |
| --- | --- |
| ![From above, without the screen](renders/top.jpg)<br>From above, without the screen | ![From an angle, without the screen](renders/angle.jpg)<br>Without the screen, `SERIAL USB` in front |
| ![Main chip, working memory and flash](renders/close-main-chip.jpg)<br>Main chip, 32 MB working memory, 64 MB flash and `PC` socket | ![The W72 corner](renders/close-w72.jpg)<br>The W72 second chip, and the socket for the key cable |

[The back](renders/back-rendered.jpg) has no parts on it. The pictures are drawn from the design files. KiCad has no usable 3D model of the main chip, the working memory and the two power coils, so those are plain blocks of the right size. The lettering on the chips is a guess at the style.

## Data paths

![Every path on the board, coloured by what it carries](renders/paths.png)

The same thing as a drawing. Here the colour says **what somebody with probes on the board could read**:

![What travels between the main chip and everything around it](drawings/data-paths.drawio.svg)

- **The only secret in the clear on a wire is your PIN**, on the keypad's wires while you type. The box refuses a PIN that comes over USB, unless it is set to accept them.
- **Private keys never leave the main chip in the clear.** They sit encrypted on the flash and both backup chips.
- **The program can be read but not changed unnoticed.** It holds no keys.
- **Some facts about the store are readable**: how worn each memory is, and how many keys of which kind there are.
- **The W72 does nothing yet.** It is wired up, but this firmware never talks to it.

## Where the program sits in memory

![Memory map, inside and outside the chip](drawings/memory-map.drawio.svg)

Code runs in only two places: the loader in the 64 KB flash, and the firmware in the 192 KB code memory. The processor's own memory rules forbid running anything else, so bytes that an attacker sends can't become code.

Inside memory is tight. About 7 KB of room for variables is left, and 140 KB of the 1 MB program image.

## From power-on to ready

![Power-on, step by step, with what happens when a check fails](drawings/power-on.drawio.svg)

If the loader refuses, the red light tells why:

| Blinks | Meaning |
| --- | --- |
| 1 | No good program on the flash or on either backup chip |
| 2 | Only programs older than the newest one this box has run |
| 3 | The chip's own flash could not be written |
| 4 | The chip's locks are only half set |
| 5 | The loader's own test of its signature code failed |
| 6 | The 32 MB working memory failed its test |
| 7 | The loader itself is damaged |
| 8 | The chip is not set to 192 KB of code memory |

## How code runs in pieces

The firmware has about 640 KB of code and 185 KB of constants. The chip's code memory holds 192 KB. So after the build, `inside.py` cuts the finished program:

| Part | Size | Where it is when it runs |
| --- | --- | --- |
| **Core** | 110.75 KB | Always in the chip. The piece fetcher, interrupts and the busiest small functions |
| **297 pieces** | 592 KB together, 2 KB on average, 16 KB the largest | They take turns in 73.25 KB |
| **166 pages of constants** | 1 KB each | 8 at a time in the chip |

The signature covers the core, and the core holds a SHA-256 hash of every piece and page. That way one signature vouches for the whole program.

![A call from one piece to another](drawings/call-a-piece.drawio.svg)

Somebody could change the working memory while the box runs. It doesn't help, because the hash is taken of the copy inside, and only that copy runs.

## Breakdown of code execution

### Who runs when

There is no operating system. Higher rows interrupt lower ones:

| Runs | What it does | Woken by |
| --- | --- | --- |
| Fault handler | Fetches constants from outside. Anything else unexpected stops the program, and the watchdog restarts it | A read of a closed address |
| USB and clock interrupts | Move USB bytes, keep time | USB, timer |
| Serial interrupt | Takes one typed byte | Every 87 µs at full speed |
| Background tasks | The USB conversation, serial output, feeding the watchdog. Tell the PC every 1.5 s that a long job still runs | The interrupts above |
| **The loop** | **Everything else: commands, all cryptography, storage, screen** | A command, a key or the clock |

So only one command runs at a time, and all work with keys happens in one place. If a command shows no sign of life for 30 seconds, the background tasks restart the chip.

### What the loop does

Each time round, in this order:

1. Look at the switches and keys, redraw the screen. Once a day, check the stored copies, one sector each time round.
2. Take a command typed on the serial port.
3. Take a command from the PC, run it and answer.
4. With nothing else to do, prepare RSA keys for later, 20 ms at a time.
5. Sleep until something happens.

### What the code is for

| Share of the code | For |
| --- | --- |
| 16% | Splitting a key between several boxes (M-of-N signing) |
| 15% | Commands from the PC, and the rules about who may do what |
| 12% | RSA and big numbers |
| 11% | Serial commands, certificates |
| 9% | The key store and its three copies |
| 7% | Hashes, AES, random numbers, self-tests |
| 6% | ML-DSA and ML-KEM |
| 5% | Elliptic curves |
| 4% | Board drivers, and the piece fetcher |
| 3% | USB |
| 2% | The SE052F |
| 2% | Screen and keypad |
| 9% | The rest: start-up, the loop, general helpers |

Sorted by function name, so a few percent may sit in the wrong row.

### What each job brings in

Counted on the emulated board, from the serial port:

| Job | Pieces fetched and checked | Reads of constants outside |
| --- | --- | --- |
| Power-on to `HSM ready` | 295 (1 MB) | 15,656 |
| Set the clock, with APPROVE | 121 | 638 |
| First set-up, two PINs typed twice | 4,572 | 4,929 |
| Log in with the user PIN | 776 | 1,226 |
| Make an ML-DSA-87 key ¹ | 214 | 1,110 |
| Make and sign a root certificate, store and print it ¹ | 440 | 15,271 |

¹ With start-up kept apart, which is the main part of the fix below.

- **Set-up and log-in look bad but aren't.** Nearly all of those fetches happen while the box waits for your fingers. Two pieces share one place and swap each time it looks at the keys.
- **A signature brings in hundreds of pieces, not thousands**, because the signing code is laid out so that its parts don't push each other out.

### A fault found while tracing, now fixed: the stack was too small

**On `d5ef188`, making an ML-DSA-87 key from the serial port stopped the box.** It needed about 200 bytes more stack than the 128 KB there is. A real board would have stopped there and restarted, without making the key.

| Stack used when it stopped | |
| --- | --- |
| Left over from start-up | **50 KB** |
| The loop and the command rules | 24 KB |
| Making the key and checking it works | 19 KB |
| Saving it on three memories | 15 KB |
| Telling the SE052F, encrypted | 21 KB |

The first row was the cause. The compiler had folded the start-up code into the main function, so its working space was never given back. The tests missed it because the emulator they used for this key had 160 KB of stack.

[PR 66](https://github.com/Ziggista/HSM-lol/pull/66) fixed it on the `firmware` branch. Start-up is now a function of its own, USB needs far less, and the tests run with the real 128 KB:

| Most stack used now, of 131,072 bytes | Bytes |
| --- | --- |
| Start-up | about 100,100 |
| M-of-N signing, the deepest command | about 104,600 |
| USB's interrupt, on top of either | about 4,700, was 25,000 |

The USB figure is worked out from the built program, because no emulator here has USB.

## One signature, step by step

![One ML-DSA-87 signature, from the PC's request to the answer](drawings/one-signature.drawio.svg)

Step 9 matters: a signature made while the chip was disturbed can give away the key. So the box checks each one before it lets it out.

## What was measured, and what was not

- **Sizes and counts are real.** They come from building the merged code and cutting it into pieces.
- **The jobs ran on an emulated board**: the finished loader and firmware, signed with a test key and unchanged except where the table says so, in the repository's own model (`stm32h7/tests/whole.py`). The model has no USB, so the signature was asked for over the serial port.
- **The signature is real.** OpenSSL accepted the certificate that the emulated board printed.
- **No times are given, because the model doesn't know them.** How long a fetch or a signature takes needs a real board.
- **Board speeds are what the code sets**, 400 MHz for the processor and 50 MHz for both fast memories. The parts can go faster. The firmware stays slower so that no setting depends on a tuning that ST says can fail.

More: [STM32H7.md](https://github.com/Ziggista/HSM-lol/blob/firmware/docs/STM32H7.md) for building and loading, [crypto-inside-chip.md](crypto-inside-chip.md) for why it is done this way, and [the user workflows](../../workflows/README.md).

The drawings open and edit in [draw.io](https://app.diagrams.net). The scripts behind the pictures are in [scripts/render/](scripts/render/).
