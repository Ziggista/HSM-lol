"""The health records that a family 6 ball board keeps on its three memory
chips: reading them, and what they mean.  `hsm-flash.py` is the command line.

Format: https://github.com/Ziggista/HSM-lol/blob/main/product/storage-tracking.md
(firmware/src/storage/health_log.rs writes it).
Only the standard library, and nothing here can write to a box.

    log = Log.read(copies)             copies: for each chip a function
                                       (offset, length) -> bytes, or None
    advice(log)                        [(level, chip or None, text)]
    plan_image(image, log)             would this image go on, and at what cost

Nobody vouches for these records: whoever opens the box can change them.
They are for looking after the chips, never for deciding what to trust.
"""
import dataclasses
import datetime as dt
import statistics
import struct
import zlib

CHIPS = ("64 MB flash", "backup A", "backup B")
PARTS_OF = ("W25Q512JV", "M95P32", "M95P32")
SECTOR, PAGE = 4096, 256
FIRST, SECTORS = 628, 140
PAGE_SECTORS, MAPS, PARTS = 32, 12, 3
PAGES, MAP_SECTORS = PAGE_SECTORS * 16, PARTS * 3
LOG_BYTES = SECTORS * SECTOR
MAPPED = (1280, 1024, 1024)
PER_PART = (SECTOR - 32) // 8

# From the data sheets: Winbond W25Q512JV rev B, ST DS12964 rev 6.
ENDURANCE = (100_000, 500_000, 500_000)
ERASE_MAX_MS = 400           # of the flash, for a sector
MEDIA_UNIT = (256, 512, 512)  # bytes of one "page written"

EVENTS = ("erase failed", "write failed", "wrong content", "1 bit corrected", "2 bits corrected",
          "3 bits wrong, not correctable")
ERASE_FAILED, WRITE_FAILED, WRONG, ONE_BIT, TWO_BITS, THREE_BITS = range(6)
ANSWERS, STORE_OK, FIRMWARE_OK = 1, 2, 4
LOW_SPARE, UNRELIABLE, READ_ONLY = 1, 4, 8

# When to say something (that page says why).
USED_PLAN, USED_NOW = 80, 100
SPARE_PLAN, SPARE_NOW = 50, 10
SLOWER = 1.5                 # times the first erase times of this chip
YEARS_PLAN = 2

GOOD, NOTE, PLAN, NOW = range(4)
LEVELS = ("good", "note", "plan ahead", "act now")

IMAGE_AT, WAITING_AT, SLOT_SECTORS = 256, 1024, 256

ROLES = {0: ("free", "."), 1: ("key store", "K"), 2: ("its table", "T"), 3: ("root pages", "R"),
         4: ("firmware", "F"), 5: ("waiting update", "U"), 6: ("health pages", "h"), 7: ("health maps", "m"),
         8: ("set aside, takes no writes", "X"), 9: ("unused", "-"), 15: ("unknown, the copy is behind", "?")}


def role_name(role):
    kind, n = role >> 12, role & 0xFFF
    name = ROLES.get(kind, (f"kind {kind}", "?"))[0]
    if kind == 1:
        part = ("binding block" if n < 8 else "PIN counters" if n < 24 else "RSA key stock" if n < 36 else "keys and certificates")
        return f"{name}, sector {n} ({part})"
    return f"{name}, part {n}" if kind in (2, 4) else f"{name}, {n}" if kind == 7 else name


# ─── Reading ─────────────────────────────────────────────────────────────────

@dataclasses.dataclass(frozen=True)
class Chip:
    """Health of one chip; the counts go back to page `since`."""
    state: int
    used: int
    spare: int
    warning: int
    pages: int
    erases: int
    most: int
    mean: int
    worst: int
    bad: int
    events: tuple
    mended: int
    erase_ms: float          # mean since the page before; 0: not measured
    slowest_ms: float
    since: int


@dataclasses.dataclass(frozen=True)
class Page:
    number: int
    utc: int
    starts: int
    minutes: int
    state: int
    missed: int
    map: int
    firmware: int
    locked: bool
    chips: tuple
    notes: tuple             # (chip, event, sector)
    box: int

    @property
    def when(self):
        return f"{dt.datetime.fromtimestamp(self.utc, dt.timezone.utc):%Y-%m-%d %H:%M}" if self.utc else "no clock"


@dataclasses.dataclass(frozen=True)
class Entry:
    cycles: int
    extra: int               # flash: slowest erase in 2 ms; backups: corrected reads
    role: int
    failures: int
    wrong: int


def parse_page(b):
    """A page, or None if this isn't a whole one."""
    if len(b) != PAGE or b[:4] != b"HLOG" or b[36] != 1 or zlib.crc32(b[:-4]) != int.from_bytes(b[-4:], "little"):
        return None
    number, utc, starts, minutes, state, missed, map_, firmware = struct.unpack_from("<8I", b, 4)
    chips = []
    for c in range(3):
        v = struct.unpack_from("<4B4I2H6H3HHI", b, 40 + 48 * c)
        chips.append(Chip(*v[:10], events=v[10:16], mended=v[16], erase_ms=v[17] / 10, slowest_ms=v[18] / 10, since=v[20]))
    notes = []
    for i in range(min(b[37], 16)):
        chip, kind, sector = struct.unpack_from("<2BH", b, 184 + 4 * i)
        if chip < 3 and 1 <= kind <= 6:
            notes.append((chip, kind - 1, sector))
    return Page(number, utc, starts, minutes, state, missed, map_, firmware, bool(b[38]), tuple(chips), tuple(notes),
                int.from_bytes(b[248:252], "little"))


def parse_map(b):
    """(number, utc, chip, part, box, entries) of a sector of a map, or None."""
    if len(b) != SECTOR or b[:4] != b"HMAP" or b[18] != 1 \
            or zlib.crc32(b[:28] + b[32:]) != int.from_bytes(b[28:32], "little"):
        return None
    number, utc = struct.unpack_from("<2I", b, 4)
    return number, utc, b[16], b[17], int.from_bytes(b[20:24], "little"), b[32:]


def _pages(read):
    data = read(0, PAGE_SECTORS * SECTOR)
    return [p for i in range(0, len(data), PAGE) if (p := parse_page(data[i:i + PAGE]))]


def _entries(raw):
    return [Entry(int.from_bytes(raw[i:i + 3], "little"), raw[i + 3], int.from_bytes(raw[i + 4:i + 6], "little"),
                  raw[i + 6], raw[i + 7]) for i in range(0, len(raw), 8)]


class Log:
    """What the copies say together."""

    def __init__(self):
        self.pages = {}              # number -> Page
        self.maps = {}               # number -> [entries of each chip, or None]
        self.map_utc = {}
        self.held = [None] * 3       # newest page on each chip; 0: none; None: not read
        self.strangers = [0] * 3     # pages of another box
        self.disagree = set()        # numbers under which the copies differ

    @classmethod
    def read(cls, copies, with_maps=True):
        self, found, parts = cls(), [], []
        for c, read in enumerate(copies):
            if read is None:
                continue
            found.append((c, _pages(read)))
            self.held[c] = 0
            if with_maps:
                data = read(PAGE_SECTORS * SECTOR, MAPS * MAP_SECTORS * SECTOR)
                parts += [m for i in range(0, len(data), SECTOR) if (m := parse_map(data[i:i + SECTOR]))]
        # The box may write a record while it is asked: so a chip that seems
        # behind is asked again.
        last = [max((p.number for p in pages), default=0) for _, pages in found]
        found = [(c, pages if n == max(last) else _pages(copies[c])) for (c, pages), n in zip(found, last)]
        # A chip from another box brings that box's pages.  Ours is the one
        # that most chips know, and then the one with more pages.
        boxes = {}
        for c, pages in found:
            for p in pages:
                boxes.setdefault(p.box, {}).setdefault(c, []).append(p)
        if not boxes:
            return self
        ours = max(boxes, key=lambda b: (len(boxes[b]), sum(map(len, boxes[b].values())), b))
        for c, pages in found:
            self.strangers[c] = sum(p.box != ours for p in pages)
            for p in pages:
                if p.box != ours:
                    continue
                self.held[c] = max(self.held[c], p.number)
                if self.pages.setdefault(p.number, p) != p:
                    self.disagree.add(p.number)
        self.box = ours
        # A map counts once a page names it; before that it may be half there.
        named = {p.map for p in self.pages.values()}
        for number, utc, chip, part, box, raw in parts:
            if box != ours or number not in named or chip > 2 or part >= PARTS:
                continue
            self.maps.setdefault(number, {})[chip, part] = raw
            self.map_utc[number] = utc
        for number, got in self.maps.items():
            self.maps[number] = [
                _entries(b"".join(got[c, p] for p in range(PARTS)))[:MAPPED[c]]
                if all((c, p) in got for p in range(PARTS)) else None for c in range(3)]
        return self

    @property
    def newest(self):
        return self.pages[max(self.pages)] if self.pages else None

    def history(self, chip=None):
        """Pages in order; for a chip, only those since its counts began."""
        pages = [self.pages[n] for n in sorted(self.pages)]
        if chip is not None and pages:
            pages = [p for p in pages if p.number >= pages[-1].chips[chip].since]
        return pages

    def map(self, number=None):
        """(number, [entries of each chip]) of the newest whole map, or this one."""
        whole = [n for n, m in self.maps.items() if all(m)]
        if number is None:
            number = max(whole, default=None)
        elif number not in whole:
            raise LookupError(f"no map {number}; there are {', '.join(map(str, sorted(whole))) or 'none'}")
        return number, self.maps.get(number)


def dump(path):
    """A copy from a file: a whole chip read out, or just its health records."""
    with open(path, "rb") as f:
        data = f.read()
    if len(data) >= (FIRST + SECTORS) * SECTOR:
        data = data[FIRST * SECTOR:(FIRST + SECTORS) * SECTOR]
    if len(data) != LOG_BYTES:
        raise ValueError(f"{path}: neither a chip read out from its start ({(FIRST + SECTORS) * SECTOR} bytes or more) "
                         f"nor its health records ({LOG_BYTES} bytes)")
    return lambda at, n: data[at:at + n]


# ─── What it means ───────────────────────────────────────────────────────────

def uncounted(log, chip):
    """Erases that power cuts kept out of a chip's counts: an estimate, from
    how many erases a change of the key store takes here.  None: can't tell."""
    new, first = log.newest, log.history(chip)[0]
    # Changes missed before this chip came don't concern it.
    missed = new.missed - (first.missed if new.chips[chip].since > 1 else 0)
    counted = (new.state - first.state) - (new.missed - first.missed)
    if not missed:
        return 0
    if counted <= 0:
        return None
    return round(missed * (new.chips[chip].erases - first.chips[chip].erases) / counted)


def rate(log, chip):
    """Cycles a day of the most worn sector, and over how many days; or None."""
    dated = [p for p in log.history(chip) if p.utc]
    if len(dated) < 2:
        return None
    days = (dated[-1].utc - dated[0].utc) / 86400
    if days < 7:                       # too short to say anything
        return None
    return max(0, dated[-1].chips[chip].most - dated[0].chips[chip].most) / days, days


def years_left(log, chip):
    r = rate(log, chip)
    if not r or not r[0]:
        return None
    return max(0, ENDURANCE[chip] - log.newest.chips[chip].most) / r[0] / 365.25


def erase_trend(log):
    """Mean erase time of the flash, newest over the first ones; or None."""
    times = [p.chips[0].erase_ms for p in log.history(0) if p.chips[0].erase_ms]
    if len(times) < 10:
        return None
    first, last = statistics.median(times[:5]), statistics.median(times[-5:])
    return first, last


def advice(log):
    """[(level, chip or None, text)], the most urgent first."""
    out = []
    say = lambda level, chip, text: out.append((level, chip, text))
    new = log.newest
    if not new:
        say(NOTE, None, "No records yet: the box writes the first a few minutes after its first start with a key store.")
        return out
    for c, k in enumerate(new.chips):
        if not k.state & ANSWERS:
            say(NOW, c, "didn't answer at the last record. Back up your keys (BK), then have the chip looked at or replaced.")
            continue
        held = log.held[c]
        if log.strangers[c]:
            say(PLAN, c, "holds records of another box. If you didn't put this chip in, find out who did.")
        if held is not None and held < new.number:
            if new.locked and c:
                say(NOTE, c, f"its records stop at {held}: the backup lock (switch 8) is on. Turn it off now and then, "
                    "so that the copies catch up.")
            else:
                say(PLAN, c, f"its records stop at {held}, the newest is {new.number}. It took no write, or was away.")
        if k.warning & READ_ONLY or not k.state & STORE_OK and not (c and new.locked):
            say(NOW, c, "its copy of the key store isn't up to date, and it should be. Back up your keys (BK).")
        elif not k.state & STORE_OK:
            say(NOTE, c, "its copy of the key store is behind, because of the backup lock (switch 8).")
        if not k.state & FIRMWARE_OK:
            say(PLAN, c, "its copy of the firmware is wrong and wasn't mended. Keep the other two; install the firmware again.")
        if k.used >= USED_NOW:
            say(NOW, c, f"its most worn sector ({k.worst}) has had {k.most:,} erase cycles, all that the maker promises. "
                "Replace the chip; the box fills the new one by itself.")
        elif k.used >= USED_PLAN:
            say(PLAN, c, f"{k.used}% of its promised life is used. Buy a spare {PARTS_OF[c]} now.")
        if k.spare < SPARE_NOW:
            say(NOW, c, f"only {k.spare}% of its spare places are left. Replace the chip.")
        elif k.spare < SPARE_PLAN:
            say(PLAN, c, f"{k.spare}% of its spare places are left. Buy a spare {PARTS_OF[c]} now.")
        if k.bad:
            say(PLAN, c, f"sectors that failed an erase or a write: {k.bad}. The key store goes around them; "
                "the firmware's place can't move.")
        if k.warning & UNRELIABLE and k.used < USED_NOW:
            say(NOW, c, "the box calls it unreliable: a sector that can't move failed, or bits keep getting lost. Replace the chip.")
        if k.events[THREE_BITS] and not k.warning & UNRELIABLE:
            say(NOTE, c, f"{k.events[THREE_BITS]} times bits were lost that the chip couldn't correct. Once can come from "
                "a power cut; the box mended it from another copy. If the number grows, replace the chip.")
        if k.events[TWO_BITS]:
            say(PLAN, c, f"{k.events[TWO_BITS]} times the chip corrected 2 bits at once, the most it can. Buy a spare {PARTS_OF[c]}.")
        elif k.events[ONE_BIT]:
            say(NOTE, c, f"{k.events[ONE_BIT]} single bits corrected by the chip. No harm; watch whether it grows.")
        if k.events[WRONG]:
            say(NOTE, c, f"{k.events[WRONG]} times a sector didn't hold what it should, {k.mended} places put right. "
                "A cut write does that too; the same sector again and again means wear.")
        if (y := years_left(log, c)) is not None and y < YEARS_PLAN:
            say(PLAN, c, f"at this pace its most worn sector reaches the promised {ENDURANCE[c]:,} cycles in {y:.1f} years.")
        if k.since > 1:
            say(NOTE, c, f"its counts begin at record {k.since}: the chip was new to the box then. Wear from before isn't in them.")
    _, m = log.map()
    for c, entries in enumerate(m or ()):
        again = [s for s, e in enumerate(entries) if e.wrong >= 3]
        if again:
            say(PLAN, c, f"sectors {ranges(again)} went wrong 3 times or more: that is the sector, not chance.")
    t = erase_trend(log)
    if t and t[1] >= SLOWER * t[0]:
        say(PLAN, 0, f"erasing takes {t[1]:.0f} ms now and took {t[0]:.0f} ms at first. On this kind of memory that is "
            "how wear shows before anything fails.")
    if new.chips[0].slowest_ms >= 0.75 * ERASE_MAX_MS:
        say(PLAN, 0, f"its slowest erase took {new.chips[0].slowest_ms:.0f} ms; the maker allows {ERASE_MAX_MS}.")
    if log.disagree:
        say(NOTE, None, f"{len(log.disagree)} records differ from chip to chip under one number: chips were apart for "
            "a while, or somebody changed them.")
    if not new.utc:
        say(NOTE, None, "The box had no time, so nothing here can say when. Set its clock (CK).")
    if new.missed:
        n = uncounted(log, 0)
        say(NOTE, None, f"{new.missed} changes of the key store were lost from the counts by power cuts"
            + (f", about {n} erases on each chip." if n else "."))
    return sorted(out, key=lambda a: -a[0])


def worst(items):
    return max((a[0] for a in items), default=GOOD)


def ranges(numbers, most=8):
    """1-3, 7"""
    runs = []
    for n in sorted(numbers):
        if runs and runs[-1][1] == n - 1:
            runs[-1][1] = n
        else:
            runs.append([n, n])
    text = [f"{a}-{b}" if b > a else f"{a}" for a, b in runs]
    return ", ".join(text[:most]) + (f" and {len(text) - most} more" if len(text) > most else "")


# ─── An image that is to go on ───────────────────────────────────────────────

@dataclasses.dataclass
class Plan:
    level: int
    lines: list              # (level, text)
    sectors: int
    security: int
    release: str


def plan_image(image, log=None, chips=(0, 1, 2), waits=True):
    """What installing this firmware would do to the chips, without doing it.

    `waits`: the box installs it itself, so it first goes to the waiting place
    on the flash.  A first install straight into 1 MB of the flash doesn't.
    The signature isn't checked: the box does that, and image.py can.
    """
    lines = []
    say = lambda level, text: lines.append((level, text))
    sectors = -(-len(image) // SECTOR)
    if len(image) < 256 or image[:8] != b"HSMU5IMG":
        say(NOW, "This isn't a signed firmware image (image.py makes them).")
        return Plan(NOW, lines, sectors, 0, "")
    length, security, release, _, chip = struct.unpack_from("<5I", image, 12)
    release = f"{release >> 16}.{release >> 8 & 255}.{release & 255}"
    if chip != 0x485:
        say(NOW, f"This image is for another chip ({chip:#x}), not the ball board's STM32H7S3 (0x485).")
    if length != len(image):
        say(NOW, f"The image says it has {length:,} bytes and the file has {len(image):,}.")
    if len(image) > SLOT_SECTORS * SECTOR:
        say(NOW, "The image is larger than its 1 MB place.")
        return Plan(NOW, lines, sectors, security, release)
    for c in chips:
        places = [range(IMAGE_AT, IMAGE_AT + sectors)]
        if c == 0 and waits:
            places.insert(0, range(WAITING_AT, WAITING_AT + sectors))
        where = " and ".join(f"{r.start}-{r.stop - 1}" for r in places)
        say(GOOD, f"{CHIPS[c]}: sectors {where} written once, {sum(map(len, places)) * SECTOR // 1024:,} KB.")
        new = log and log.newest
        if not new:
            continue
        k = new.chips[c]
        if not k.state & ANSWERS:
            say(NOW, f"{CHIPS[c]} didn't answer at the last record, and the box installs only onto all three.")
        _, m = log.map()
        if m:
            here = [(s, m[c][s]) for r in places for s in r]
            if failed := [s for s, e in here if e.failures]:
                say(NOW, f"{CHIPS[c]}: sectors {ranges(failed)} failed before, and the firmware's place can't move. "
                    "Replace this chip first.")
            s, e = max(here, key=lambda x: x[1].cycles)
            say(NOW if e.cycles + 1 > ENDURANCE[c] else GOOD,
                f"{CHIPS[c]}: the most worn sector there ({s}) goes from {e.cycles:,} to {e.cycles + 1:,} of "
                f"{ENDURANCE[c]:,} promised cycles.")
        if k.warning & (LOW_SPARE | UNRELIABLE):
            say(PLAN, f"{CHIPS[c]} should be replaced soon. Back up your keys (BK) before the update.")
    if log and log.newest:
        new = log.newest
        if new.locked and waits:
            say(NOW, "The backup lock (switch 8) was on at the last record. The box refuses updates until it is off.")
        if security < new.firmware:
            say(NOW, f"Its security version {security} is older than the box's {new.firmware}: the box refuses it for good.")
        elif security > new.firmware:
            say(NOTE, f"Its security version {security} is newer than {new.firmware}: no way back afterwards.")
    else:
        say(NOTE, "No health records to compare with: nothing is known about wear or bad sectors.")
    return Plan(max((a for a, _ in lines), default=GOOD), lines, sectors, security, release)
