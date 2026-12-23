//! Elementary checks: the same code must give the same bits on the computer and on the chip.
use core::hint::black_box as bb;
pub const N: usize = 64;
#[inline(never)]
pub fn run(o: &mut [u32; N], small: &crate::tables::Small, t: &crate::tables::Tables) {
    let mut k = 0; let mut p = |x: u32| { o[k] = x; k += 1; };
    let f = |x: f32| x.to_bits();
    let a = bb(0.3f32); let b = bb(-1.7f32); let c = bb(1234.567f32);
    p(f(a + b)); p(f(a * b)); p(f(b / c)); p(f(a * b + c)); p(f(a * c - b)); p(f(-(a * c) + b));
    p(c as i32 as u32); p((-c) as i32 as u32); p(b as i32 as u32); p((bb(3e9f32)) as i32 as u32); p(bb(-3e9f32) as i32 as u32);
    p((c * 100.0) as i64 as i32 as u32); p((c) as u32); p((c) as i16 as u32); p(bb(70000f32) as i16 as u32); p(bb(-70000f32) as i16 as u32);
    p(f(bb(-12345i32) as f32)); p(f(bb(0x7fffffffi32) as f32)); p(f(bb(0x80000001u32) as i32 as f32)); p(f(bb(-12345i16) as f32)); p(f(bb(200u8) as f32));
    p(f(bb(0x01234567i32) as f32)); p(f(bb(0x01234569i32) as f32 * (1.0 / 2147483648.0)));
    p((a > b) as u32); p((a < b) as u32); p((b > 0.0) as u32); p((bb(f32::NAN) > 0.0) as u32); p((bb(f32::NAN) < 0.0) as u32); p(bb(f32::NAN).is_nan() as u32); p(c.is_nan() as u32);
    p(f(bb(1e-20f32) * bb(1e-20f32))); p(f(bb(1e-39f32) + bb(1e-39f32))); p(f(a.max(b))); p(f(b.abs()));
    p((bb(0.0140625f32) * bb(2147483648.0f32)) as i32 as u32);
    p(bb(0x7ffffff0i32).wrapping_add(0x100) as u32); p(bb(1000u32).wrapping_mul(11).wrapping_add(77) / 12);
    
    p(f(small.level[100])); p(f(small.s3.a)); p(f(small.s3.b2)); p(f(small.dec[15])); p(small.t8[64] as u32);
    p(f(t.tb303_inc(bb(3075)))); p(f(t.filt(bb(3), bb(501))[2])); p(f(t.c.pcf[4][200][1])); p(f(t.c.shaper[9][100]));
    let q = t.pan(100, 90); p(f(q[0])); p(f(q[1]));
    p(crate::frame::to_i16(bb(0.5)) as i32 as u32); p(crate::frame::to_i16(bb(1.5)) as i32 as u32); p(crate::frame::to_i16(bb(-1.5)) as i32 as u32); p(crate::frame::to_i16(bb(-0.25)) as i32 as u32);
    // 2-pole filter, 200 steps
    let (mut y1, mut y2, mut s) = (0f32, 0f32, 0f32); for i in 0..200 { let x = if i % 20 < 10 { a } else { b }; s = s * bb(0.8) + x; let y = (s * bb(0.01) + y1 * bb(1.9)) - y2 * bb(0.92); y2 = y1; y1 = y; } p(f(y1));
    let mut z = [0i16; 2]; z[0] = (bb(0.7f32) * 8192.0) as i16; p(f((bb(z)[0]) as f32 * (4.0 / 32768.0))); p(f((bb(-5.0f32) * 8192.0) as i16 as u16 as i16 as f32));
}
