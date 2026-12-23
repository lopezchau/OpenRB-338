#!/usr/bin/env python3
"""Build the generated ReBirth 1.x songs of the reference corpus: songs/NAME.rbs (task-388).

    build.py             write every song and README.md
    build.py --check     exit 1 when a committed file differs from what the script writes

A 1.x song is a Standard MIDI File (docs/song_load.md section 12): track 0 the version text,
track 1 the song sysex (a packed 16 KB block), tracks 2..5 the controller changes of the two 303s,
the 808 and the effects. Everything here is made up by this script: nothing comes from a real song.
The import (crates/orb-engine/src/load/rb1x.rs, tools/rb1x.py) has no 909 section: it only
switches the 909 off.

One time unit of the MIDI file is a 32nd note (the importer sets tick = 24 x time, 768 ticks a
bar), whatever the header's division says.
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
BAR = 32                               # MIDI time units in a bar
BLOCK_LEN = 0x4000

# 808 parameters p[16..42] = controllers 2..28 (cc 16..42): accent, bass level/tone/decay, snare
# level/tone/snappy, the three toms (level, tuning, selector), rim, clap, cow bell, cymbal
# level/tone/decay, open hat level/decay, closed hat level
P808 = [100, 110, 64, 80, 100, 70, 90, 100, 60, 0, 100, 64, 0, 100, 70, 0, 100, 0, 100, 0,
        90, 80, 64, 90, 90, 70, 90]


class Rng:
    """xorshift32: the same numbers on every Python."""

    def __init__(self, seed):
        self.x = seed

    def __call__(self, n):
        x = self.x
        x ^= (x << 13) & 0xFFFFFFFF
        x ^= x >> 17
        x ^= (x << 5) & 0xFFFFFFFF
        self.x = x
        return x % n


# ------------------------------------------------------------------ the decoded block


class Block:
    def __init__(self, tempo=150000, bars=2, start=0, song_mode=1, loop=1, master=100):
        self.d = d = bytearray(BLOCK_LEN)
        d[0:5] = bytes([0xBC, 3, 1, 0, 0])
        d[5:9] = b"TinY"
        d[9] = master
        d[10:14] = struct.pack(">I", start)
        d[14:18] = struct.pack(">I", bars)
        d[0x12] = song_mode
        d[0x2A:0x2E] = struct.pack(">I", tempo)
        d[0x2E] = loop
        d[0x40] = 3                    # PCF off the channels
        d[0x37] = 3                    # distortion off the channels
        self.delay(0, 3, 0, 60, 64)
        self.dist(0, 64)
        self.pcf(0, 80, 60, 60, 0, 64, 0)
        for j in range(3):
            self.device(j)
        self.tb303(0)
        self.tb303(1)
        self.d[352 + 8192 + 16:352 + 8192 + 43] = bytes(P808)

    def delay(self, on, steps, mode, feedback, pan):
        d = self.d
        d[0x35], d[0x2F], d[0x33], d[0x34] = on, steps | mode << 7, feedback, pan

    def dist(self, on, amount, channel=None):
        self.d[0x38], self.d[0x36] = on, amount
        if channel is not None:
            self.d[0x37] = channel

    def pcf(self, on, freq, res, amount, wave, decay, mode, channel=None):
        d = self.d
        d[0x3F] = on
        d[0x39:0x3F] = bytes([freq, res, amount, wave, decay, mode])
        if channel is not None:
            d[0x40] = channel

    def device(self, j, pattern=0, level=100, pan=64, send=0, muted=0, strip=1):
        """The record of section j (0 303 1, 1 303 2, 2 808): pattern, mixer channel (level, pan,
        delay send, on) and the section's mute; every pattern 16 steps until lengths()."""
        r = 0x100 + 32 * j
        self.d[r + 1:r + 6] = bytes([pattern, level, pan, send, muted])
        self.d[r + 0x17] = strip
        self.d[r + 7:r + 23] = b"\xff" * 16

    def lengths(self, j, lengths):
        """{pattern: length 1..16}."""
        for q, n in lengths.items():
            o = 0x100 + 32 * j + 7 + q // 2
            if q % 2 == 0:
                self.d[o] = (self.d[o] & 0x0F) | (n - 1) << 4
            else:
                self.d[o] = (self.d[o] & 0xF0) | (n - 1)

    def tb303(self, j, tune=64, cutoff=60, res=80, envmod=60, decay=60, accent=80, wave=0):
        o = 352 + 4096 * j + 16
        self.d[o:o + 7] = bytes([tune, cutoff, res, envmod, decay, accent, wave])

    def steps303(self, j, q, steps):
        """16 of (note 0..24, flags: 1 slide, 2 accent, 4 up, 8 down; rest)."""
        for s, (note, flags, rest) in enumerate(steps):
            o = 352 + 4096 * j + 30 + 68 * q + 4 * s
            self.d[o:o + 4] = bytes([note, 0, flags, rest])

    def steps808(self, q, steps):
        """{(column, step): value 0..3}; column 0 accent, 1 bass, ... 11 closed hat. The 64 bytes
        of a pattern hold 256 two-bit values, high bits first, value = step + 16 x column."""
        o = 352 + 8192 + 48 + 64 * q
        for (col, step), v in steps.items():
            k = step + 16 * col
            self.d[o + k // 4] |= v << (6 - 2 * (k % 4))

    def info(self, title, text, web, show):
        """Up to one byte more than a field holds (which the import cuts off)."""
        o = 0x3160
        for off, n, s in ((0, 40, title), (41, 200, text), (242, 100, web)):
            self.d[o + off:o + off + len(s[:n + 1])] = s[:n + 1]
        self.d[o + 343] = show

    def sysex(self):
        """The data after F0: the header, then 7 bytes in 8, the 8th holding the high bits."""
        out = bytearray([0, 0, 0x66, 0, 0x15, 1, 0])
        for i in range(0, BLOCK_LEN, 7):
            g = self.d[i:i + 7]
            hi = 0
            for k, b in enumerate(g):
                out.append(b & 0x7F)
                if b & 0x80:
                    hi |= 0x40 >> k
            out.extend(bytes(7 - len(g)))
            out.append(hi)
        out.append(0xF7)
        return bytes(out)

    def initial(self):
        """The controller changes at time 0 that carry the block's values, per MIDI track 2..5:
        in song mode the tracks' events at the loop start set the values (docs/song_load.md 6)."""
        d = self.d
        tracks = {2: [], 3: [], 4: [], 5: []}
        for j, t in enumerate((2, 3, 4)):
            r = 0x100 + 32 * j
            p = 352 + 4096 * j + 16
            ev = tracks[t]
            ev += [(0, 7, d[r + 2]), (0, 10, d[r + 3]), (0, 12, d[r + 4])]
            ev += [(0, 14, d[r + 1]), (0, 15, int(d[r + 5] == 0))]
            ev += [(0, 16 + i, d[p + i]) for i in range(27 if j == 2 else 7)]
        tracks[5] = [(0, 16, d[0x36]), (0, 17, d[0x37]), (0, 18, d[0x38]),
                     (0, 19, d[0x2F] & 0x7F), (0, 20, d[0x33]), (0, 21, d[0x34]),
                     (0, 22, d[0x35]), (0, 23, d[0x2F] >> 7)]
        tracks[5] += [(0, 24 + i, d[0x39 + i]) for i in range(6)]
        tracks[5] += [(0, 30, d[0x3F]), (0, 31, d[0x40])]
        return tracks


# ------------------------------------------------------------------ the MIDI file


def vlq(v):
    out = [v & 0x7F]
    v >>= 7
    while v:
        out.insert(0, 0x80 | v & 0x7F)
        v >>= 7
    return bytes(out)


def chunk(tag, body):
    return tag + struct.pack(">I", len(body)) + body


def track(events, end=True, tail=b""):
    """events: (time, bytes of the event) in time order; END: the end-of-track meta; TAIL: bytes
    after it, inside the chunk."""
    body = bytearray()
    last = 0
    for t, e in events:
        body += vlq(t - last) + e
        last = t
    if end:
        body += b"\0\xff\x2f\0" + tail
    return chunk(b"MTrk", bytes(body))


def meta(kind, data):
    return bytes([0xFF, kind]) + vlq(len(data)) + data


def midi(block, tracks, version="3.1.0", division=32, initial=True, running=False, raw=None,
         sysex_track=1, no_end=(), after_end=None, carried=(), alien=False):
    """The file: tracks = {2..5: [(time, cc, value)]}, after the block's initial values when
    INITIAL. RUNNING writes the status byte only where it changes. RAW = {track: [(time, bytes)]}
    are other events, merged by time. SYSEX_TRACK holds the song sysex. NO_END are tracks without
    an end-of-track meta; CARRIED tracks start on the running status of the one before (no status
    byte at all with RUNNING); AFTER_END = {track: bytes} follow the end-of-track meta; ALIEN adds
    a chunk that is not MTrk."""
    text = ("File version %s (c)1997 generated, OpenRB-338 test" % version).encode()
    sysex = (0, b"\xf0" + vlq(len(block.sysex())) + block.sysex())
    out = [chunk(b"MThd", struct.pack(">HHH", 1, 6, division)),
           track([(0, meta(2, text)), (0, meta(0x51, bytes([7, 0xA1, 0x20]))),
                  (0, meta(0x58, bytes([4, 2, 24, 8])))]),
           track([sysex] if sysex_track == 1 else [])]
    first = block.initial() if initial else {t: [] for t in range(2, 6)}
    for t in range(2, 6):
        ev = sorted(first[t] + tracks.get(t, []), key=lambda e: e[0])   # stable
        status = 0xB0 + t - 2 - (t in carried)
        rows = [(time, 0, bytes([cc, v])) for time, cc, v in ev]
        rows += [(time, 1, e) for time, e in (raw or {}).get(t, [])]
        rows.sort(key=lambda r: r[0])
        if t == sysex_track:
            rows.insert(0, (0, 1, sysex[1]))
        msgs, last = [], status if t in carried else None
        for time, other, e in rows:
            if other:
                msgs.append((time, e))
                last = None
            else:
                msgs.append((time, e if running and last == status else bytes([status]) + e))
                last = status
        out.append(track(msgs, t not in no_end, (after_end or {}).get(t, b"")))
    out[0] = chunk(b"MThd", struct.pack(">HHH", 1, len(out) - 1, division))
    if alien:
        out.insert(2, chunk(b"XFIH", b"not a track"))
    return b"".join(out)


# ------------------------------------------------------------------ musical material

NOTES = [0, 0, 12, 0, 3, 0, 7, 10, 0, 0, 12, 0, 5, 3, 0, 7]


def line303(seed):
    """A line with every step flag (slide, accent, up, down), rests and notes above 12."""
    r = Rng(seed)
    out = []
    for s in range(16):
        note = NOTES[(s + seed) % 16]
        if s in (5, 13):
            note = 13 + r(12)          # an octave up by the note number
        out.append((note, r(16) if s not in (0, 1) else s * 2, int(s % 7 == 3)))
    return out


def beat808(seed, density=5, values=(1,)):
    r = Rng(seed)
    steps = {(1, s): 1 for s in (0, 4, 8, 12)}
    for col in range(12):
        for s in range(16):
            if r(density) == 0:
                steps[(col, s)] = values[r(len(values))]
    return steps


def band(b, seed):
    """Lines for both 303s and a beat, patterns 0..3."""
    for q in range(4):
        b.steps303(0, q, line303(seed + q))
        b.steps303(1, q, line303(seed + 40 + q))
        b.steps808(q, beat808(seed + 80 + q))


def sweep(rng, cc, times, lo=0, hi=128):
    return [(t, cc, lo + rng(hi - lo)) for t in times]


# ------------------------------------------------------------------ the songs


def s303_pair():
    b = Block(tempo=152000)
    band(b, 11)
    b.steps808(0, {})
    b.device(2, muted=1)
    b.device(0, level=100, pan=40)
    b.device(1, level=90, pan=90)
    b.tb303(0, tune=70, cutoff=55, res=100, envmod=90, decay=40, accent=120, wave=0)
    b.tb303(1, tune=52, cutoff=80, res=60, envmod=50, decay=90, accent=60, wave=1)
    b.lengths(0, {0: 16, 1: 5})
    b.lengths(1, {0: 11, 1: 16})
    return midi(b, {2: [(BAR, 14, 1)], 3: [(BAR, 14, 1)]})


def s808_kit():
    b = Block(tempo=160000)
    b.steps808(0, beat808(3, 4))
    b.steps808(1, {(c, s): 1 for c in range(12) for s in (c, (c + 8) % 16)})
    b.device(0, muted=1)
    b.device(1, muted=1)
    b.device(2, level=110, pan=50)
    p = bytearray(P808)
    p[9], p[12], p[15], p[17], p[19] = 1, 0, 1, 1, 1      # the selectors: conga, claves, maracas
    p[8], p[11], p[14] = 30, 100, 127                     # tom tunings, v/2 + 64
    b.d[352 + 8192 + 16:352 + 8192 + 43] = p
    b.lengths(2, {1: 13})
    return midi(b, {4: [(BAR, 14, 1)]}, version="3.1.0")


def s808_values():
    """Step values 2 and 3, which the import sends as they are."""
    b = Block(tempo=165000)
    b.device(0, muted=1)
    b.device(1, muted=1)
    b.steps808(0, beat808(5, 4, values=(1, 2, 3)))
    b.steps808(1, beat808(6, 3, values=(2, 3)))
    return midi(b, {4: [(BAR, 14, 1)]}, version="3.2.0")


def s_mixer_block():
    """Master, strips, delay, distortion and PCF from the block alone: pattern mode, no events."""
    b = Block(tempo=158000, song_mode=0, loop=0, master=80)
    band(b, 21)
    b.device(0, level=120, pan=20, send=100)
    b.device(1, level=70, pan=110, send=40)
    b.device(2, level=100, pan=64, send=20)
    b.delay(1, 3, 1, 70, 100)
    b.dist(1, 90, channel=1)
    b.pcf(1, 70, 90, 100, 1, 70, 1, channel=2)
    return midi(b, {}, version="3.2.0", initial=False)


def s_routing():
    """Distortion on 303 1, PCF on 303 2, the delay in its other mode; song mode."""
    b = Block(tempo=150000)
    band(b, 31)
    b.device(0, send=80)
    b.device(1, send=30, pan=100)
    b.device(2, send=50, strip=0)      # the 808's mixer strip off
    b.delay(1, 5, 0, 90, 30)
    b.dist(1, 110, channel=0)
    b.pcf(1, 50, 100, 90, 0, 90, 0, channel=1)
    return midi(b, {})


def s_pattern_mute():
    """Pattern mode: the block alone, other patterns than 0, 303 2 muted, start bar ignored."""
    b = Block(tempo=170000, song_mode=0, loop=0)
    band(b, 41)
    b.device(0, pattern=2)
    b.device(1, pattern=1, muted=1)
    b.device(2, pattern=3, pan=90)
    b.lengths(0, {2: 12})
    b.lengths(2, {3: 14})
    b.dist(1, 70, channel=2)
    b.pcf(1, 90, 50, 60, 1, 60, 0, channel=0)
    return midi(b, {}, initial=False)


def s_auto_303():
    """Every controller of the two 303 tracks: levels, pans, sends, patterns, mutes, knobs."""
    b = Block(tempo=145000, bars=3)
    band(b, 51)
    b.device(2, muted=1)
    b.delay(1, 3, 0, 60, 64)
    r = Rng(7)
    t = {}
    for n in (2, 3):
        ev = []
        ev += sweep(r, 7, range(4, 96, 12), 60, 128)
        ev += sweep(r, 10, range(6, 96, 14))
        ev += sweep(r, 12, range(8, 96, 16))
        ev += [(BAR, 14, 1), (2 * BAR, 14, 3), (40, 15, 0), (48, 15, 1)]
        for k, cc in enumerate(range(16, 22)):
            ev += sweep(r, cc, range(2 + k, 96, 7))
        ev += [(24, 22, 1), (72, 22, 0)]                  # the waveform
        t[n] = ev
    return midi(b, t, version="3.2.0")


def s_auto_808():
    """Every controller of the 808 track (the tom tunings through v/2 + 64)."""
    b = Block(tempo=145000)
    b.device(0, muted=1)
    b.device(1, muted=1)
    for q in range(3):
        b.steps808(q, beat808(60 + q, 3))
    r = Rng(9)
    ev = [(16, 7, 70), (48, 7, 120), (20, 10, 10), (44, 10, 120), (12, 12, 90),
          (BAR, 14, 1), (48, 14, 2), (8, 15, 0), (12, 15, 1)]
    selectors = {16 + i for i in (9, 12, 15, 17, 19)}
    for cc in range(16, 43):
        if cc in selectors:
            ev += [(8, cc, 1), (40, cc, 0)]
        else:
            ev += sweep(r, cc, range(cc % 5 + 1, 64, 9))
    b.delay(1, 2, 0, 50, 80)
    return midi(b, {4: ev})


def s_auto_fx():
    """Every controller of the effects track, the two channel selectors (cc 17 distortion, cc 31
    PCF) with every value and values out of range."""
    b = Block(tempo=145000, bars=3)
    band(b, 71)
    b.device(0, send=80)
    b.device(1, send=60)
    b.device(2, send=30)
    r = Rng(13)
    ev = [(t, 17, v) for t, v in zip(range(4, 96, 8), (0, 1, 2, 3, 100, 1, 0, 2, 127, 0, 1, 2))]
    ev += [(t, 31, v) for t, v in zip(range(6, 96, 8), (0, 1, 2, 3, 4, 127, 2, 0, 1, 3, 2, 1))]
    ev += [(1, 18, 1), (1, 22, 1), (1, 30, 1), (60, 18, 0), (64, 18, 1),
           (50, 22, 0), (54, 22, 1), (70, 30, 0), (74, 30, 1)]
    ev += sweep(r, 16, range(3, 96, 11))
    ev += [(t, 19, 1 + r(8)) for t in range(16, 96, 16)]
    ev += sweep(r, 20, range(5, 96, 13), 0, 100)
    ev += sweep(r, 21, range(7, 96, 9))
    ev += [(32, 23, 1), (64, 23, 0)]
    for cc in (24, 25, 26, 28):
        ev += sweep(r, cc, range(cc - 23, 96, 10))
    ev += [(20, 27, 1), (44, 27, 0), (30, 29, 1), (66, 29, 0)]
    return midi(b, {5: ev})


def s_unsorted():
    """Events that reach their track buffer out of tick order: the mixer takes the levels of MIDI
    tracks 2..4 and then the channel selectors of track 5; repeats of one (tick, controller) keep
    the last value; the loop starts at bar 2 (1-based), so the events before it are chased."""
    b = Block(tempo=150000, start=1)
    band(b, 81)
    b.device(0, send=60)
    b.delay(1, 3, 0, 60, 64)
    b.dist(1, 100, channel=0)
    b.pcf(1, 60, 100, 90, 0, 80, 0, channel=1)
    t = {
        2: [(16, 7, 90), (48, 10, 30), (56, 7, 110), (56, 7, 40), (56, 14, 1)],
        3: [(8, 7, 70), (40, 10, 100), (40, 10, 20), (64, 12, 90)],
        4: [(32, 7, 80), (60, 10, 0)],
        5: [(2, 17, 1), (8, 31, 2), (16, 31, 0), (33, 17, 2), (48, 31, 1), (56, 17, 0),
            (56, 17, 2), (32, 16, 20), (32, 16, 127)],
    }
    t[5].sort(key=lambda e: e[0])
    return midi(b, t)


def s_flush():
    """More than 1284 events for one track buffer (303 1) and for the mixer's, sent mid-walk; a
    tick past the DLL's 767231 (dropped) and a time whose 24 x wraps the u32 to tick 8."""
    b = Block(tempo=175000)
    band(b, 91)
    b.dist(1, 80, channel=0)
    r = Rng(17)
    ev = []
    for i in range(1400):
        ev.append((i // 22, 16 + i % 6, r(128)))
    ev += [(32000, 17, 5), (178956971, 18, 127)]   # tick 768000; 24 x = 2^32 + 8
    five = [(i // 6, 17, i % 3) for i in range(360)]     # 4 mixer events each
    return midi(b, {2: ev, 5: five}, version="3.2.0")


def s_extras():
    """What the import ignores or overrides: running status, the CC channel (controller changes
    on channels other than the track's own), a division other than 32 (tick = 24 x time), notes,
    programs, pressure, pitch bend, texts and tempo metas on the controller tracks; the song
    information; a loop from bar 3."""
    b = Block(tempo=148000, start=2, bars=2)
    band(b, 101)
    b.info(b"Generated 1.x song", b"Made by tests/songs/rb1x/build.py\rSecond line",
           b"example.invalid", 0)
    # (20: 303 1's level on channel 8; 21: the distortion's amount on channel 1)
    raw = {2: [(3, b"\x90\x40\x64"), (5, b"\xc0\x07"), (9, b"\xd0\x30"), (11, b"\xe0\x00\x40"),
               (20, b"\xb7\x07\x30")],
           3: [(4, meta(1, b"a text")), (10, meta(0x51, bytes([3, 0, 0]))), (12, b"\x80\x40\0")],
           5: [(6, b"\xa0\x40\x40"), (21, b"\xb0\x10\x50")]}
    t = {2: [(t, 17, 20 + t) for t in range(1, 100, 3)],
         3: [(t, 18, 127 - t) for t in range(2, 100, 5)],
         5: [(t, 16, t) for t in range(3, 100, 7)]}
    return midi(b, t, division=96, running=True, raw=raw)


def s_parse():
    """Parts of the file that only the MIDI reader sees: a chunk that is not MTrk, the song sysex
    in a controller track, a track without an end-of-track meta whose running status the next one
    takes up, events after an end-of-track meta; song information longer than its fields, and
    the show-on-open byte."""
    b = Block(tempo=156000)
    band(b, 111)
    b.info(b"T" * 41, b"x" * 201, b"w" * 101, 1)
    t = {2: [(t, 17, 30 + t) for t in range(2, 60, 4)],
         3: [(t, 17, 110 - t) for t in range(3, 60, 6)],
         4: [(8, 7, 90), (40, 7, 100)]}
    # after the end of track 4: the 808 off (cc 15), which is never read
    return midi(b, t, running=True, sysex_track=2, no_end=(2,), carried=(3,),
                after_end={4: b"\0\xb2\x0f\0"}, alien=True, initial=False)


SONGS = {
    "303_pair": (s303_pair, "3.1", "Both 303s: every step flag, notes above 12, rests, odd and even "
                 "pattern lengths, both waveforms, a pattern change; 808 muted"),
    "808_kit": (s808_kit, "3.1", "808: all 12 columns, accent, the knobs, selectors and tom "
                "tunings (v/2 + 64), a short pattern; 303s muted"),
    "808_values": (s808_values, "3.2", "808 step values 2 and 3, sent as they are"),
    "mixer_block": (s_mixer_block, "3.2", "The block alone (no events, pattern mode): master, "
                    "levels, pans, sends, delay mode 1, distortion on 303 2, PCF on the 808"),
    "routing": (s_routing, "3.1", "Song mode: distortion on 303 1, PCF on 303 2, delay mode 0, "
                "the 808's mixer strip off"),
    "pattern_mute": (s_pattern_mute, "3.1", "Pattern mode: selected patterns, 303 2 muted, "
                     "distortion on the 808, PCF on 303 1"),
    "auto_303": (s_auto_303, "3.2", "Every controller of the 303 tracks (level, pan, send, "
                 "pattern, mute, the knobs, waveform)"),
    "auto_808": (s_auto_808, "3.1", "Every controller of the 808 track, the tom tunings included"),
    "auto_fx": (s_auto_fx, "3.1", "Every controller of the effects track; cc 17 and cc 31 with "
                "each channel and values out of range"),
    "unsorted": (s_unsorted, "3.1", "Buffers out of tick order, repeated (tick, controller), a "
                 "loop from bar 2 that chases the events before it"),
    "flush": (s_flush, "3.2", "Track buffers flushed mid-walk at 1284 events; a tick past the "
              "DLL's range; a u32 wrap of 24 x time"),
    "extras": (s_extras, "3.1", "Running status, ignored events, controller changes on other "
               "channels than the track's, division 96, the song information, a loop from bar 3"),
    "parse": (s_parse, "3.1", "A chunk that is not MTrk, the song sysex in track 2, running status "
              "carried to the next track, events after an end of track, information past its "
              "fields' lengths, show on open"),
}


def readme():
    head = ["# Generated ReBirth 1.x songs", "",
            "Songs of the reference corpus set `rb1x` (task-388): the only comparison of a 1.x "
            "song's sound with the original's that runs without a user's collection. Generated: "
            "do not edit this file or `songs/` by hand; edit `build.py` and run it.", "",
            "- References: `tests/refs/rb1x/NAME.flac`, rbhost renders at `--idle-blocks 0` with "
            "the built-in kit (`tools/rbcorpus.py capture rb1x --work DIR`).",
            "- Checked by `crates/orb-cli/tests/rb1x_corpus.rs` (`orb render`), "
            "`crates/orb-ui/tests/menu.rs` (save and reopen) and "
            "`crates/orb-engine/tests/rb1x_messages.rs` (against `tools/rb1x.py`).",
            "- The 909 has no section in a 1.x song: the import only switches it off (every song "
            "here).",
            "- A 1.x song has no shuffle: the import sets the global 64 and no pattern flag.",
            "- The references are rbhost's renders of the messages `tools/rb1x.py` makes from "
            "each song: they check the rendering of an import, not the original exe's reading of "
            "the MIDI file.", "",
            "| Song | Version | Covers |", "|---|---|---|"]
    return "\n".join(head + ["| `%s` | %s | %s |" % (n, v, t)
                             for n, (_, v, t) in sorted(SONGS.items())]) + "\n"


def outputs():
    out = {os.path.join("songs", n + ".rbs"): f() for n, (f, _, _) in SONGS.items()}
    out["README.md"] = readme().encode()
    return out


def main(argv):
    files = outputs()
    if argv == ["--check"]:
        bad = []
        for rel, data in files.items():
            p = os.path.join(HERE, rel)
            if not os.path.exists(p) or open(p, "rb").read() != data:
                bad.append(rel)
        extra = set(os.listdir(os.path.join(HERE, "songs"))) - {n + ".rbs" for n in SONGS}
        for rel in bad + sorted(extra):
            print("differs from build.py: %s" % rel)
        return 1 if bad or extra else 0
    if argv:
        print(__doc__, file=sys.stderr)
        return 2
    os.makedirs(os.path.join(HERE, "songs"), exist_ok=True)
    for rel, data in files.items():
        with open(os.path.join(HERE, rel), "wb") as f:
            f.write(data)
    print("built %d songs" % len(SONGS))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
