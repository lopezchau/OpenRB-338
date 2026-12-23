//! The 46 built-in drum samples, read at run time from the user's `ReBirth.dll` (task-016: no
//! Windows API, nothing of Propellerhead's embedded or redistributed).
//!
//! The DLL keeps them as resources of the named type `"AIFF"`, IDs 1000..=1045
//! (`docs/initial_investigation.md` section 7.4). [`SampleSet::from_dll`] finds them with a
//! small PE reader and parses each AIFF as `CAIFFReader` does: 16-bit only, channel 0 only, the
//! sample rate ignored. Each sample keeps its audio as raw `i16` followed by 512 zero samples,
//! the padding of `CWaveSample` (0x1000A9C0), which the voices may read past the end.
//!
//! The engine takes a loaded [`SampleSet`]; finding the file is the caller's job.

#[allow(unused_imports)]
use alloc::{boxed::Box, format, string::{String, ToString}, vec, vec::Vec};
mod aiff;
pub mod pe;

use core::fmt;
use alloc::sync::Arc;

pub use aiff::PADDING;

/// The first built-in sample's resource ID.
pub const FIRST_ID: u16 = 1000;
/// The last built-in sample's resource ID.
pub const LAST_ID: u16 = 1045;
/// The number of built-in samples.
pub const COUNT: usize = (LAST_ID - FIRST_ID + 1) as usize;
/// The startup sound's ID. It is not a drum sample; the DLL loads it last, into slot 46.
pub const STARTUP_ID: u16 = 1024;

/// The TR-808 sample names in ID order, IDs 1000..=1023.
pub const NAMES_808: [&str; 24] = [
    "BD", "SD1", "SD2", "SD3", "SD4", "SD5", "N1", "N2", "N3", "N4", "CB", "CH", "CL", "CP", "CY",
    "HC", "HT", "LC", "LT", "MA", "MC", "MT", "OH", "RS",
];
/// The TR-909 sample names in ID order, IDs 1025..=1045.
pub const NAMES_909: [&str; 21] = [
    "bd1", "bd2", "bd3", "bd4", "sd1", "sd2", "sd3", "sd4", "sd5", "sdn1", "sdn2", "sdn3", "lt",
    "mt", "ht", "rs", "hc", "chh", "ohh", "ccy", "rcy",
];

/// The resource ID of TR-808 sample `i` (an index into [`NAMES_808`]).
pub const fn id_808(i: usize) -> u16 {
    FIRST_ID + i as u16
}

/// The resource ID of TR-909 sample `i` (an index into [`NAMES_909`]).
pub const fn id_909(i: usize) -> u16 {
    STARTUP_ID + 1 + i as u16
}

/// Why the samples could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SampleError {
    /// The file is not a PE image, or its resource directory is damaged.
    Pe(String),
    /// A resource is not a usable AIFF (the ID is in [`SampleError::Resource`]).
    Aiff(String),
    /// A built-in sample's ID is missing: not a ReBirth DLL.
    Missing(u16),
    /// An AIFF resource failed to parse.
    Resource(u16, Box<SampleError>),
    /// The file is a PE image with no `"AIFF"` resources.
    NoAiffResources,
}

impl fmt::Display for SampleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SampleError::Pe(m) => write!(f, "{m}"),
            SampleError::Aiff(m) => write!(f, "{m}"),
            SampleError::Missing(id) => write!(f, "the AIFF resource {id} is missing"),
            SampleError::Resource(id, e) => write!(f, "AIFF resource {id}: {e}"),
            SampleError::NoAiffResources => write!(f, "the file has no \"AIFF\" resources"),
        }
    }
}

impl core::error::Error for SampleError {}

/// One sample: 4-bit ADPCM (IMA steps, a two-tap predictor chosen per sample). A computer may
/// hold the original audio instead (`pcm`), for the reference render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    data: &'static [u8],
    frames: u32,
    /// The predictor `(a*s[-1] + b*s[-2]) >> 12`.
    coef: [i16; 2],
    #[cfg(feature = "host")]
    pub pcm: Option<&'static [i16]>,
}

pub static STEPS: [i16; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97,
    107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796,
    876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871,
    5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623,
    27086, 29794, 32767,
];
static MOVE: [i8; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// The decoder of one playing sample: it only moves forward.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursor {
    /// The frames decoded; `s1` is frame `n - 1`, `s2` the one before.
    pub n: u32,
    pub s1: i32,
    pub s2: i32,
    pub step: u8,
}

impl Cursor {
    #[inline(always)]
    pub fn push(&mut self, nibble: u8, coef: [i16; 2]) {
        let st = STEPS[(self.step as usize).min(88)] as i32;
        let m = (nibble & 7) as i32;
        let d = ((2 * m + 1) * st) >> 3;
        let pred = (coef[0] as i32 * self.s1 + coef[1] as i32 * self.s2) >> 12;
        let v = (if nibble & 8 != 0 { pred - d } else { pred + d }).clamp(-32768, 32767);
        self.s2 = self.s1;
        self.s1 = v;
        self.step = (self.step as i32 + MOVE[m as usize] as i32).clamp(0, 88) as u8;
        self.n += 1;
    }
    #[inline(always)]
    fn next(&mut self, s: &Sample) {
        #[cfg(feature = "host")]
        if let Some(p) = s.pcm {
            self.s2 = self.s1;
            self.s1 = p.get(self.n as usize).copied().unwrap_or(0) as i32;
            self.n += 1;
            return;
        }
        if self.n < s.frames {
            let b = s.data[self.n as usize >> 1];
            self.push(if self.n & 1 == 0 { b & 15 } else { b >> 4 }, s.coef);
        } else {
            self.s2 = self.s1;
            self.s1 = 0;
            self.n += 1;
        }
    }
    /// The next 64 frames, 0 past the end.
    pub fn block(&mut self, s: &Option<Arc<Sample>>, out: &mut [f32; 64]) {
        let Some(s) = s.as_deref() else { out.fill(0.0); return };
        for o in out.iter_mut() {
            self.next(s);
            *o = self.s1 as f32;
        }
    }
    /// Frames `i` and `i + 1`; `i` must not be below the last call's.
    #[inline(always)]
    pub fn pair(&mut self, s: &Sample, i: u32) -> (i32, i32) {
        while self.n < i + 2 {
            self.next(s);
        }
        (self.s2, self.s1)
    }
}

impl Sample {
    pub const fn from_flash(data: &'static [u8], frames: u32, coef: [i16; 2]) -> Sample {
        Sample { data, frames, coef, #[cfg(feature = "host")] pcm: None }
    }
    #[cfg(feature = "host")]
    pub fn from_aiff(bytes: &[u8]) -> Result<Sample, SampleError> { { let d = aiff::parse(bytes)?; Ok(Self::from_audio(&d[..d.len() - PADDING])) } }
    #[cfg(not(feature = "host"))]
    pub fn from_aiff(_: &[u8]) -> Result<Sample, SampleError> { Err(SampleError::NoAiffResources) }
    #[cfg(feature = "host")]
    pub fn from_audio(audio: &[i16]) -> Sample {
        Sample { data: &[], frames: audio.len() as u32, coef: [4096, 0], pcm: Some(Box::leak(audio.to_vec().into_boxed_slice())) }
    }
    pub fn frames(&self) -> usize { self.frames as usize }
}

/// The 46 built-in samples, by resource ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleSet {
    samples: Vec<Arc<Sample>>,
}

impl SampleSet {
    /// Loads the samples from the bytes of `ReBirth.dll`. The check that it is a ReBirth DLL is
    /// the resource set: every ID 1000..=1045 must be present and a valid AIFF (the same 46
    /// resources are in the 2.01 DLL; a DLL without them has nothing the engine could use).
    pub fn from_dll(dll: &[u8]) -> Result<SampleSet, SampleError> {
        let res = pe::named_type_resources(dll, "AIFF")?;
        if res.is_empty() {
            return Err(SampleError::NoAiffResources);
        }
        let mut samples = Vec::with_capacity(COUNT);
        for id in FIRST_ID..=LAST_ID {
            let r = res
                .iter()
                .find(|r| r.id == id)
                .ok_or(SampleError::Missing(id))?;
            samples.push(Arc::new(
                Sample::from_aiff(r.data).map_err(|e| SampleError::Resource(id, Box::new(e)))?,
            ));
        }
        Ok(SampleSet { samples })
    }

    /// The sample with resource ID `id` (1000..=1045).
    ///
    /// # Panics
    /// If `id` is outside the range.
    pub fn get(&self, id: u16) -> &Sample {
        &self.samples[(id - FIRST_ID) as usize]
    }

    /// The sample with resource ID `id`, shared (the drum voices keep the sample they play).
    ///
    /// # Panics
    /// If `id` is outside the range.
    pub fn shared(&self, id: u16) -> Arc<Sample> {
        self.samples[(id - FIRST_ID) as usize].clone()
    }

    /// A set made of `samples`, in resource ID order from 1000 (for tests and tools).
    ///
    /// # Panics
    /// If there are not exactly [`COUNT`] samples.
    pub fn from_samples(samples: Vec<Sample>) -> SampleSet {
        assert_eq!(samples.len(), COUNT);
        SampleSet {
            samples: samples.into_iter().map(Arc::new).collect(),
        }
    }

    /// A set made of shared `samples`, in resource ID order from 1000 (a mod's samples with the
    /// built-in ones in the slots it lacks).
    ///
    /// # Panics
    /// If there are not exactly [`COUNT`] samples.
    pub fn from_shared(samples: Vec<Arc<Sample>>) -> SampleSet {
        assert_eq!(samples.len(), COUNT);
        SampleSet { samples }
    }

    /// TR-808 sample `i` (an index into [`NAMES_808`]).
    pub fn tr808(&self, i: usize) -> &Sample {
        self.get(id_808(i))
    }

    /// TR-909 sample `i` (an index into [`NAMES_909`]).
    pub fn tr909(&self, i: usize) -> &Sample {
        self.get(id_909(i))
    }
}

/// What a mod change ([`crate::frame::Engine::set_samples`]) lets go of: the drum machines' old
/// sample tables and the samples their silenced voices still held. It has room for all of them
/// up front, so that the change frees nothing where it runs (the real-time player's audio
/// callback); its owner drops it elsewhere.
#[derive(Debug, Default)]
pub struct Retired {
    sets: [Option<Arc<SampleSet>>; Retired::SETS],
    samples: [Option<Arc<Sample>>; Retired::SAMPLES],
}

impl Retired {
    /// Room for the old tables: the TR-808's and the TR-909's.
    pub const SETS: usize = 2;
    /// Room for the voices' samples: 13 per drum machine (the 808's 5 SIMPLE, 3 FILTER,
    /// 3 PITCHED and the DUAL's two; the 909's 4, 2, 5 and two), with room to spare.
    pub const SAMPLES: usize = 32;

    /// Keeps `s`, or hands it back when full.
    pub fn keep_set(&mut self, s: Arc<SampleSet>) -> Result<(), Arc<SampleSet>> {
        match self.sets.iter_mut().find(|x| x.is_none()) {
            Some(slot) => {
                *slot = Some(s);
                Ok(())
            }
            None => Err(s),
        }
    }

    /// Keeps `s`, or hands it back when full.
    pub fn keep_sample(&mut self, s: Arc<Sample>) -> Result<(), Arc<Sample>> {
        match self.samples.iter_mut().find(|x| x.is_none()) {
            Some(slot) => {
                *slot = Some(s);
                Ok(())
            }
            None => Err(s),
        }
    }

    /// The tables kept.
    pub fn sets(&self) -> impl Iterator<Item = &Arc<SampleSet>> {
        self.sets.iter().flatten()
    }

    /// The samples kept.
    pub fn samples(&self) -> impl Iterator<Item = &Arc<Sample>> {
        self.samples.iter().flatten()
    }
}
