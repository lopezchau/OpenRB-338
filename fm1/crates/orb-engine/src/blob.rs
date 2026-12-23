//! A song image for the firmware: globals, device blocks and events.
use alloc::{sync::Arc, vec::Vec};
use crate::{samples::*, song::*};
pub struct Blob { pub g: Globals, pub dev: Vec<Vec<u8>>, pub tracks: [Vec<TrackEvent>; 9] }
impl LoadSource for Blob {
    fn form(&self) -> LoadForm { LoadForm::Rbs }
    fn globals(&self) -> &Globals { &self.g }
    fn device_payload(&self, d: Device) -> Vec<u8> { self.dev[d.id() as usize].clone() }
    fn tracks(&self) -> &[Vec<TrackEvent>; 9] { &self.tracks }
    fn batches(&self) -> &[Batch] { &[] }
}
fn u32at(b: &[u8], p: &mut usize) -> usize { let v = u32::from_le_bytes([b[*p], b[*p+1], b[*p+2], b[*p+3]]); *p += 4; v as usize }
impl Blob {
    pub fn parse(b: &[u8]) -> Blob {
        let mut p = 0; let n = u32at(b, &mut p);
        let g = Globals::from_payload(b[p..p + n].try_into().unwrap()); p += n;
        let mut dev = Vec::new();
        for _ in 0..9 { let n = u32at(b, &mut p); dev.push(b[p..p + n].to_vec()); p += n; }
        let tracks = core::array::from_fn(|_| { let n = u32at(b, &mut p);
            (0..n).map(|_| { let v = u32at(b, &mut p) as u32; TrackEvent { tick: (v >> 15) * 24, ctrl: ((v >> 8) & 127) as u8, value: v as u8 } }).collect() });
        Blob { g, dev, tracks }
    }
}
/// The kit image: 46 entries `{offset, frames, a | b << 16}`, then the ADPCM data.
pub fn samples(b: &'static [u8]) -> SampleSet {
    let mut p = 0;
    SampleSet::from_shared((0..46).map(|_| {
        let o = u32at(b, &mut p); let n = u32at(b, &mut p); let c = u32at(b, &mut p);
        Arc::new(Sample::from_flash(&b[o..o + n.div_ceil(2)], n as u32, [c as i16, (c >> 16) as i16]))
    }).collect())
}
