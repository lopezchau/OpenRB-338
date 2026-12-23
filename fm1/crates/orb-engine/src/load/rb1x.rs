//! The import of a ReBirth 1.x song (a MIDI file), as Rebirth.exe 2.01 does it in `sub_430BA0`
//! (`docs/song_load.md` section 12): the song sysex gives msg 36 and the msg-41 blocks
//! (`sub_431747`), the controller tracks give the msg-37 events through nine track buffers
//! (`sub_4300E0`), with no validation. `tools/rb1x.py` is the Python twin.

#[allow(unused_imports)]
use alloc::{boxed::Box, format, string::{String, ToString}, vec, vec::Vec};
use super::{BATCH_EVENTS, LoadError, Loaded, TrackBatch};
use crate::song::*;
use rbs::rb1x::{Block, Kind, Song1x};

/// The 909's msg-41 `4/74 {0, 0}` (0x431747's last device message): live enabled = 0.
pub(super) const TR909_OFF: [u8; 4] = [4, 74, 0, 0];

/// The oldest file version the exe imports: `CVersion(3, 1)` at 0x4DAD60, compared with
/// `sub_47DA1C` (0x425E01: file >= 3.1).
pub const MIN_VERSION: (u32, u32) = (3, 1);

/// 0x431920 and 0x430EFF: the PCF's channel 0, 1, 2 (303 #1, 303 #2, 808) is PCF id 1, 2, 3; 3
/// is off; any other value leaves the id at 0 (the mixer struct's default, `sub_4233F1`).
fn pcf_target(v: u8) -> u8 {
    match v {
        0..=2 => v + 1,
        _ => 0,
    }
}

/// `sub_43132C`: the 808 tom tunings of a 1.x song, `v/2 + 64`.
pub fn tom_tune(v: u8) -> u8 {
    v / 2 + 64
}

/// `sub_43067F` (the device) and `sub_430847` (the controller) of control change `cc` on MIDI
/// track `track`; `None` where the exe's switch gives -1.
pub fn map_cc(track: usize, cc: u8) -> Option<(Device, u8)> {
    let dev = match track {
        2 => Device::Tb303_1,
        3 => Device::Tb303_2,
        4 => Device::Tr808,
        5 => {
            return match cc {
                16 => Some((Device::Distortion, 1)),
                18 => Some((Device::Distortion, 0)),
                19 => Some((Device::Delay, 1)),
                20 => Some((Device::Delay, 3)),
                21 => Some((Device::Delay, 4)),
                22 => Some((Device::Delay, 0)),
                23 => Some((Device::Delay, 2)),
                24..=29 => Some((Device::Pcf, cc - 23)),
                30 => Some((Device::Pcf, 0)),
                _ => None,
            };
        }
        _ => return None,
    };
    let c = 6 * (track as u8 - 2);
    let last = if dev == Device::Tr808 { 42 } else { 22 };
    match cc {
        7 => Some((Device::Mixer, c + 6)),
        10 => Some((Device::Mixer, c + 7)),
        12 => Some((Device::Mixer, c + 8)),
        14 => Some((dev, 1)),
        15 => Some((dev, 0)),
        16.. if cc <= last => Some((dev, cc - 14)),
        _ => None,
    }
}

/// The nine track buffers of `sub_430BA0` (`sub_43005E`): `sub_4300E0` appends an event and
/// sends the buffer as one msg 37 (`sub_430163`) when it holds 1284; the rest go out at the end
/// (`sub_43035E`, tracks 0..8).
struct Buffers {
    pending: [Vec<TrackEvent>; 9],
    batches: [Vec<TrackBatch>; 9],
    sent: [u32; 9],
    order: Vec<(usize, usize)>,
}

impl Buffers {
    fn new() -> Self {
        Buffers {
            pending: Default::default(),
            batches: Default::default(),
            sent: [0; 9],
            order: Vec::new(),
        }
    }

    fn add(&mut self, track: Device, tick: u32, ctrl: u8, value: u8) {
        let t = track.id() as usize;
        self.pending[t].push(TrackEvent { tick, ctrl, value });
        if self.pending[t].len() == BATCH_EVENTS {
            self.flush(t);
        }
    }

    fn flush(&mut self, t: usize) {
        if self.pending[t].is_empty() {
            return;
        }
        let events = core::mem::take(&mut self.pending[t]);
        let first = self.sent[t];
        self.sent[t] += events.len() as u32;
        self.order.push((t, self.batches[t].len()));
        self.batches[t].push(TrackBatch {
            track: t as u8,
            first,
            last: self.sent[t],
            events,
        });
    }
}

/// The 16 pattern lengths bytes of a device record (`rec[7..23]`): pattern 2k is the high
/// nibble + 1 (`sub_466B80`), 2k + 1 the low nibble + 1 (`sub_466B93`).
fn lengths(rec: &[u8]) -> [u8; 32] {
    core::array::from_fn(|p| {
        let b = rec[7 + p / 2];
        if p % 2 == 0 { b >> 4 } else { b & 15 }.wrapping_add(1)
    })
}

/// The device record of device j (0 303 #1, 1 303 #2, 2 808): 32 bytes at `0x100 + 32j`.
fn record(b: &[u8], j: usize) -> &[u8] {
    &b[0x100 + 32 * j..0x120 + 32 * j]
}

/// The pattern area of device j: 4096 bytes at `352 + 4096j`.
fn area(b: &[u8], j: usize) -> &[u8] {
    &b[352 + 4096 * j..352 + 4096 * (j + 1)]
}

fn globals(blk: &Block) -> Globals {
    let b = blk.bytes();
    let start = blk.u32_at(10);
    let len = blk.u32_at(14);
    Globals {
        song_mode: (b[0x12] != 0) as u8,
        play: 0,
        byte2: 0,
        loop_on: (b[0x2E] != 0) as u8,
        tempo: blk.u32_at(0x2A),
        locate: 0,
        // imul ecx, 300h (0x431855, 0x431861)
        loop_start: start.wrapping_mul(768),
        loop_end: start.wrapping_add(len).wrapping_mul(768),
        // sub_420A81's default
        shuffle: 64,
        // mov [ebp+var_2B], 1 (0x43186A): the Vintage sound model
        vintage: 1,
        byte22: 1,
    }
}

fn mixer(b: &[u8]) -> Mixer {
    let ch = |j: usize| {
        let r = record(b, j);
        MixerChannel {
            enabled: r[0x17],
            level: r[2],
            pan: r[3],
            delay_send: r[4],
            dist: (b[0x37] as usize == j) as u8,
        }
    };
    Mixer {
        master: b[9],
        comp_id: 0,
        pcf_id: pcf_target(b[0x40]),
        // channel 3 (the 909): sub_423560's defaults
        channels: [
            ch(0),
            ch(1),
            ch(2),
            MixerChannel {
                enabled: 1,
                level: 100,
                pan: 64,
                delay_send: 0,
                dist: 0,
            },
        ],
    }
}

fn tb303(b: &[u8], j: usize) -> Tb303 {
    let rec = record(b, j);
    let p = area(b, j);
    let mut params = [0u8; 12];
    params[0] = (rec[5] == 0) as u8;
    params[1] = rec[1];
    params[2..9].copy_from_slice(&p[16..23]);
    let len = lengths(rec);
    let patterns = core::array::from_fn(|pat| Pattern303 {
        shuffle: 0,
        length: len[pat],
        steps: core::array::from_fn(|s| {
            let st = &p[30 + 68 * pat + 4 * s..34 + 68 * pat + 4 * s];
            let fl = st[2];
            let (mut note, mut up) = (st[0], fl >> 2 & 1);
            if note > 12 {
                up = 1;
                note -= 12;
            }
            Step303 {
                note,
                slide: fl & 1,
                accent: fl >> 1 & 1,
                up,
                down: fl >> 3 & 1,
                rest: st[3],
            }
        }),
    });
    Tb303 { params, patterns }
}

fn tr808(b: &[u8]) -> Tr808 {
    let rec = record(b, 2);
    let p = area(b, 2);
    let mut params = [0u8; 32];
    params[0] = (rec[5] == 0) as u8;
    params[1] = rec[1];
    params[2..29].copy_from_slice(&p[16..43]);
    for i in [10, 13, 16] {
        params[i] = tom_tune(p[i + 14]);
    }
    let len = lengths(rec);
    let patterns = core::array::from_fn(|pat| {
        // sub_43285C: four 2-bit values per byte, the high ones first
        let src = &p[48 + 64 * pat..112 + 64 * pat];
        let v: Vec<u8> = src
            .iter()
            .flat_map(|&x| [x >> 6 & 3, x >> 4 & 3, x >> 2 & 3, x & 3])
            .collect();
        DrumPattern {
            shuffle: 0,
            length: len[pat],
            steps: core::array::from_fn(|s| core::array::from_fn(|i| v[s + 16 * i])),
        }
    });
    Tr808 { params, patterns }
}

/// The 909 the song ctor leaves (`crate::tr909::Tr909::new`): the defaults, every pattern 16
/// empty steps. The import sends no 909 block.
fn tr909_ctor() -> Tr909 {
    Tr909 {
        params: crate::tr909::DEFAULT_PARAMS,
        patterns: [DrumPattern {
            shuffle: 0,
            length: 16,
            steps: [[0; 12]; 16],
        }; 32],
    }
}

/// Imports a 1.x song as `sub_430BA0` does.
pub fn load_1x(song: &Song1x) -> Result<Loaded, LoadError> {
    let bad = |m: String| Err(LoadError::Rb1x(m));
    if song.format != 1 {
        // 0x430CBC
        return bad(format!(
            "MIDI format {} (the exe imports format 1)",
            song.format
        ));
    }
    if song.version < MIN_VERSION {
        return bad(format!(
            "file version {}.{} (the exe imports 3.1 and later)",
            song.version.0, song.version.1
        ));
    }
    let mut buf = Buffers::new();
    // 0x430CFA: the 909 off at tick 0
    buf.add(Device::Tr909, 0, 0, 0);
    let mut block = None;
    for (ti, track) in song.tracks.iter().enumerate().skip(1) {
        for e in track {
            // 0x430D72: the division is forced to 8, so tick = 192 / 8 * time (imul, u32)
            let tick = e.time.wrapping_mul(24);
            match &e.kind {
                &Kind::Cc { ctrl: 17, value } if ti == 5 => {
                    // 0x430E47: the distortion's channel
                    buf.add(Device::Mixer, tick, 9, (value == 0) as u8);
                    buf.add(Device::Mixer, tick, 15, (value == 1) as u8);
                    buf.add(Device::Mixer, tick, 21, (value == 2) as u8);
                    buf.add(Device::Mixer, tick, 27, 0);
                }
                &Kind::Cc { ctrl: 31, value } if ti == 5 => {
                    // 0x430ED2: the PCF's channel
                    buf.add(Device::Mixer, tick, 2, pcf_target(value));
                }
                &Kind::Cc { ctrl, value } => {
                    let Some((dev, c)) = map_cc(ti, ctrl) else {
                        // 0x430FEF reads var_3C[255]: no defined behavior
                        return bad(format!(
                            "MIDI track {ti}: controller {ctrl} has no mapping (the exe would \
                             index its track buffers with -1)"
                        ));
                    };
                    let v = if dev == Device::Tr808 && matches!(c, 10 | 13 | 16) {
                        tom_tune(value)
                    } else {
                        value
                    };
                    buf.add(dev, tick, c, v);
                }
                Kind::Sysex(data) => {
                    // a sysex that is not the song's makes the exe skip its length again
                    // (0x4304C5's else branch), which this model does not follow
                    let b = Block::decode(data).map_err(|e| LoadError::Rb1x(e.to_string()))?;
                    if block.is_some() {
                        return bad("a second song sysex".into());
                    }
                    block = Some(b);
                }
                // other events are skipped (sub_4A0D77); FF 2F ends the track
                _ => {}
            }
        }
    }
    let Some(block) = block else {
        return bad("no song sysex".into());
    };
    for t in 0..9 {
        buf.flush(t);
    }
    let b = &block.bytes()[..];
    let tracks = core::array::from_fn(|t| {
        buf.batches[t]
            .iter()
            .flat_map(|x| x.events.iter().copied())
            .collect()
    });
    let out = Song {
        form: LoadForm::Rb1x,
        // 0x425E17: the built-in mod
        mod_name: "Standard ReBirth".into(),
        globals: globals(&block),
        mixer: mixer(b),
        delay: Delay {
            params: [
                b[0x35],
                b[0x2F] & 0x7F,
                (b[0x2F] & 0x80 != 0) as u8,
                b[0x33],
                b[0x34],
                0,
            ],
        },
        pcf: Pcf {
            params: [
                b[0x3F], b[0x39], b[0x3A], b[0x3B], b[0x3C], b[0x3D], b[0x3E], 0,
            ],
        },
        dist: Distortion {
            params: [b[0x38], b[0x36], 0, 0],
        },
        // no compressor block: the ctor's (= the exe's defaults, docs/song_load.md 4.9)
        comp: Compressor {
            params: crate::comp::DEFAULTS,
        },
        tb303: [tb303(b, 0), tb303(b, 1)],
        tr808: tr808(b),
        tr909: tr909_ctor(),
        tracks,
        batches: super::send_plan(&buf.batches, &buf.order),
    };
    Ok(Loaded {
        song: out,
        batches: buf.batches,
        order: buf.order,
    })
}

/// The engine-side model of a 1.x song.
pub fn convert_1x(song: &Song1x) -> Result<Song, LoadError> {
    Ok(load_1x(song)?.song)
}

