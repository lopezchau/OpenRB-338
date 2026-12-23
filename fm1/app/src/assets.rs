//! Tables and samples, read in place from flash.
use orb_engine::tables::{Compact, Small, Tables};
const fn words<const N: usize>(b: &[u8]) -> [u32; N] {
    let mut o = [0; N]; let mut i = 0;
    while i < N { o[i] = u32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]); i += 1; }
    o
}
const N: usize = size_of::<Compact>() / 4;
#[allow(long_running_const_eval)]
const W: [u32; N] = { let b = include_bytes!("../../data/tables.bin"); assert!(b.len() == size_of::<Compact>()); words(b) };
static TABLES: &[u32] = fm1_assets::flash_asset!(u32, &W);
static SMALL: [u32; size_of::<Small>() / 4] = { let b = include_bytes!("../../data/small.bin"); assert!(b.len() == size_of::<Small>()); words(b) };
static SAMPLES: &[u8] = fm1_assets::flash_asset!(u8, include_bytes!("../../data/kit.bin"));
pub fn samples() -> &'static [u8] { SAMPLES }
pub fn tables() -> Tables {
    const { assert!(align_of::<Compact>() <= 4 && align_of::<Small>() <= 4) }
    // SAFETY: both are `repr(C)` structs of numbers, with the size checked above and aligned to 4.
    unsafe { Tables::from_flash(&*TABLES.as_ptr().cast::<Compact>(), core::ptr::read(SMALL.as_ptr().cast::<Small>())) }
}
