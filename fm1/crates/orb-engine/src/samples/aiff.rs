//! The AIFF reader of ReBirth.dll (`CAIFFReader`), for the built-in samples: 16-bit only, channel
//! 0 only, the sample rate ignored.
//!
//! The DLL's path, for reference (docs/initial_investigation.md section 7.4 has the details):
//! the chunk walk 0x10004F94 (chunks padded to even sizes), COMM found by 0x10003170 and its
//! fields read by 0x10001674 (checked by 0x100016F4), SSND read by 0x10002FC4 (its offset and
//! block size by 0x10001774), the mono read and byte swap 0x10009990, the multichannel
//! de-interleave 0x10009DD0.

#[allow(unused_imports)]
use alloc::{boxed::Box, format, string::{String, ToString}, vec, vec::Vec};
use super::SampleError;

fn bad(msg: impl Into<String>) -> SampleError {
    SampleError::Aiff(msg.into())
}

/// The padding after the audio: `CWaveSample` (0x1000A9C0) allocates `2 * frames + 1024` bytes
/// and zeroes them, so 512 zero samples follow the data.
pub const PADDING: usize = 512;

/// Whether the DLL sees the sample rate as zero. `sub_10001674` (0x100016B2..0x100016DE) converts
/// the 80-bit rate with `fistp` under a truncating control word (|0xC00) into a 64-bit slot and
/// keeps the low 32 bits; `sub_100016F4` rejects 0. So a rate below 1 Hz (it truncates to 0) is
/// rejected too, and so is one whose integer has zero low 32 bits (2^32), or one that does not
/// fit 63 bits (the integer indefinite 0x8000000000000000, an infinity or a NaN).
fn rate_is_zero(r: &[u8]) -> bool {
    let exp = i32::from(u16::from_be_bytes([r[0], r[1]]) & 0x7FFF);
    let mant = u64::from_be_bytes(r[2..10].try_into().unwrap());
    let e = exp - 16383;
    if e < 0 {
        return true; // |value| < 1 (or the mantissa is zero with a small exponent)
    }
    if e >= 63 {
        return true; // overflow of the 64-bit integer: the indefinite, low dword 0
    }
    (mant >> (63 - e)) as u32 == 0
}

/// One search of the chunk walk `sub_10004F94` for `id`: the offset of the first chunk header
/// with that id, or `None` when the walk reaches the FORM's end (`form_end`, the FORM size + 8,
/// 32-bit) first.
///
/// The DLL reads the first header at 12 unchecked (0x10005071), then on a mismatch moves to
/// `pos + size + 8`, +1 after an odd size (0x100050B1..0x100050CA), all in wrapping 32-bit
/// arithmetic, and stops unfound when `pos + 8 >= form_end` as signed integers
/// (0x100050CD..0x100050D6, the `jge` at 0x100050D6). No chunk size is compared with the stream,
/// and the memory stream (vtable 0x10030824) has no bounds check, so a header the DLL would read
/// outside the file is an out-of-bounds read there; orb rejects the file instead. A walk that comes
/// back to a position (a size of -8, or -9 with the pad) never ends in the DLL; orb rejects that
/// too.
fn find(d: &[u8], id: &[u8; 4], form_end: u32) -> Result<Option<usize>, SampleError> {
    let mut pos: u32 = 12;
    // Every header read lies in the file, so more steps than the file has bytes repeat one.
    for _ in 0..d.len() {
        let p = pos as usize;
        let h = d.get(p..p.saturating_add(8)).ok_or_else(|| {
            bad(format!(
                "the {} chunk search reads a chunk header outside the file (at {pos:#x})",
                String::from_utf8_lossy(id)
            ))
        })?;
        if &h[..4] == id {
            return Ok(Some(p));
        }
        let size = u32::from_be_bytes(h[4..8].try_into().unwrap());
        pos = pos
            .wrapping_add(size)
            .wrapping_add(8)
            .wrapping_add(size & 1);
        if pos.wrapping_add(8) as i32 >= form_end as i32 {
            return Ok(None);
        }
    }
    Err(bad(format!(
        "the {} chunk search never ends (a chunk size sends it back)",
        String::from_utf8_lossy(id)
    )))
}

/// Parses an AIFF file into its channel 0 samples, `frames` of them, then [`PADDING`] zeros.
pub fn parse(d: &[u8]) -> Result<Vec<i16>, SampleError> {
    // sub_100054D4 accepts the header when its id is "FORM" and its size is at least 4
    // (unsigned, 0x1000550C); the FORM type is decoded but never compared (task-155).
    if d.len() < 12 || &d[..4] != b"FORM" {
        return Err(bad("not an AIFF file (no FORM header)"));
    }
    let form_size = u32::from_be_bytes(d[4..8].try_into().unwrap());
    if form_size < 4 {
        return Err(bad("not an AIFF file (the FORM size is below 4)"));
    }
    let form_end = form_size.wrapping_add(8);

    // COMM and SSND are each found by their own walk from the file's start, which stops at the
    // first chunk with the id, so nothing after it is read: junk after SSND is ignored. The
    // COMM fields are read from the file at the chunk's start, whatever its size: the
    // Metallicon mod's AIFFs have a 12-byte COMM (a 4-byte rate field) and the DLL reads the 18
    // bytes straight through into the SSND header (task-032).
    let comm = &d[find(d, b"COMM", form_end)?.ok_or_else(|| bad("missing COMM chunk"))? + 8..];
    // Likewise the audio: sub_10002FC4 reads the SSND offset and block size, skips the offset,
    // then reads `2 * frames` bytes from the stream (0x10003060..0x1000306F) with no check
    // against the chunk's size. The 8tRack and DJ Turn's MOD mods have a TR808BD.aif whose FORM
    // and SSND sizes are stale (smaller than the audio that follows), and the DLL plays the
    // whole sample (task-058); Black_Steel.rbm and others have an SSND size 8 short, then 8
    // bytes the walk would take for a chunk header (task-155).
    let ssnd = &d[find(d, b"SSND", form_end)?.ok_or_else(|| bad("missing SSND chunk"))? + 8..];

    if comm.len() < 18 {
        return Err(bad(
            "the COMM chunk is shorter than 18 bytes and the file ends before 18 bytes of it \
             are available",
        ));
    }
    let channels = u16::from_be_bytes([comm[0], comm[1]]) as usize;
    let frames = u32::from_be_bytes(comm[2..6].try_into().unwrap()) as usize;
    let bits = u16::from_be_bytes([comm[6], comm[7]]);
    // sub_100016F4 rejects a zero channel count, frame count or sample rate, and a depth
    // outside 8..=32. The rate (an 80-bit extended float) is otherwise ignored; it is tested
    // as the integer sub_10001674 makes of it (see `rate_is_zero`).
    if channels == 0 || frames == 0 || !(8..=32).contains(&bits) || rate_is_zero(&comm[8..18]) {
        return Err(bad(
            "the COMM chunk is invalid (zero channels, frames or rate, or a bad depth)",
        ));
    }
    if bits != 16 {
        return Err(bad(format!(
            "unsupported sample size: {bits} bits (only 16-bit is supported)"
        )));
    }

    if ssnd.len() < 8 {
        return Err(bad("the SSND chunk is shorter than 8 bytes"));
    }
    // The offset is skipped only when it is positive as a signed 32-bit value
    // (0x1000302D..0x10003033, `test eax,eax; jle`).
    let offset = i32::from_be_bytes(ssnd[..4].try_into().unwrap()).max(0) as usize;
    let data = ssnd[8..]
        .get(offset..)
        .ok_or_else(|| bad("the SSND offset is past the end of the file"))?;
    let need = frames
        .checked_mul(channels)
        .and_then(|n| n.checked_mul(2))
        .ok_or_else(|| bad("the frame count overflows"))?;
    if data.len() < need {
        return Err(bad(format!(
            "the file holds {} bytes of audio after the SSND header, the COMM chunk says {need}",
            data.len()
        )));
    }

    let mut out = Vec::with_capacity(frames + PADDING);
    out.extend(
        data[..need]
            .chunks_exact(2 * channels)
            .map(|f| i16::from_be_bytes([f[0], f[1]])),
    );
    out.resize(frames + PADDING, 0);
    Ok(out)
}

