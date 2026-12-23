//! Builds the firmware's sample and table images: data/{kit,tables,small}.bin
use orb_engine::{samples::*, tables::*};
fn raw<T>(x: &T) -> &[u8] { unsafe { std::slice::from_raw_parts(x as *const T as *const u8, std::mem::size_of::<T>()) } }
#[derive(Clone, Copy)]
struct St { cost: f64, c: Cursor, back: u32, nib: u8 }
/// Encodes with a beam search: returns (squared error, nibbles).
fn encode(x: &[i16], coef: [i16; 2], width: usize) -> (f64, Vec<u8>) {
    let mut beam = vec![St { cost: 0.0, c: Cursor::default(), back: 0, nib: 0 }];
    let mut trail: Vec<(u32, u8)> = Vec::with_capacity(x.len() * width);
    let mut starts = Vec::with_capacity(x.len() + 1);
    let mut next: Vec<St> = vec![];
    for &v in x {
        next.clear();
        for (i, s) in beam.iter().enumerate() {
            for nib in 0..16u8 {
                let mut c = s.c;
                c.push(nib, coef);
                let e = (c.s1 - v as i32) as f64;
                next.push(St { cost: s.cost + e * e, c, back: i as u32, nib });
            }
        }
        next.sort_unstable_by(|a, b| a.cost.total_cmp(&b.cost));
        beam.clear();
        for s in &next {
            if beam.len() == width { break; }
            if !beam.iter().any(|b| b.c == s.c) { beam.push(*s); }
        }
        starts.push(trail.len());
        trail.extend(beam.iter().map(|s| (s.back, s.nib)));
    }
    let mut k = 0usize;
    let mut out = vec![0; x.len()];
    for i in (0..x.len()).rev() { let (b, n) = trail[starts[i] + k]; out[i] = n; k = b as usize; }
    (beam[0].cost, out)
}
fn lpc(x: &[i16]) -> [f64; 2] {
    let (mut r11, mut r12, mut r22, mut p1, mut p2) = (1.0, 0.0, 1.0, 0.0, 0.0);
    for w in x.windows(3) { let (c, b, a) = (w[0] as f64, w[1] as f64, w[2] as f64);
        r11 += b * b; r12 += b * c; r22 += c * c; p1 += a * b; p2 += a * c; }
    let d = r11 * r22 - r12 * r12;
    [(p1 * r22 - p2 * r12) / d, (p2 * r11 - p1 * r12) / d]
}
fn main() {
    let set = rbm::standard::builtin_samples();
    let res: Vec<([i16; 2], Vec<u8>, f64)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..46u16).map(|i| { let x = set.get(1000 + i).pcm.unwrap(); sc.spawn(move || {
            let l = lpc(x);
            // the optimal predictor, and versions that hold up better against coding noise
            let mut cand = vec![[1.0, 0.0], [0.94, 0.0]];
            for g in [1.0, 0.99, 0.97, 0.94, 0.9, 0.85, 0.75, 0.5] { cand.push([l[0] * g, l[1] * g * g]); }
            let best = cand.iter().map(|c| [(c[0] * 4096.0).round().clamp(-32768.0, 32767.0) as i16, (c[1] * 4096.0).round() as i16])
                .map(|c| (encode(x, c, 2).0, c)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1;
            let (e, n) = encode(x, best, 12);
            let p: f64 = x.iter().map(|v| (*v as f64).powi(2)).sum();
            (best, n, 10.0 * (p / e.max(1e-9)).log10())
        }) }).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let (mut h, mut d): (Vec<u8>, Vec<u8>) = (vec![], vec![]);
    for (i, (c, n, db)) in res.iter().enumerate() {
        println!("{} {:6} samples  {:5.1} dB  {:?}", 1000 + i, n.len(), db, c);
        h.extend((46 * 12 + d.len() as u32).to_le_bytes()); h.extend((n.len() as u32).to_le_bytes());
        h.extend(c[0].to_le_bytes()); h.extend(c[1].to_le_bytes());
        d.extend(n.chunks(2).map(|p| p[0] | p.get(1).unwrap_or(&0) << 4));
    }
    h.extend(d);
    let t = Tables::new(false);
    std::fs::write("data/kit.bin", &h).unwrap(); std::fs::write("data/tables.bin", raw(t.c)).unwrap(); std::fs::write("data/small.bin", raw(&t.small())).unwrap();
    println!("samples {:.1} KB, tables {:.1} KB", h.len() as f64 / 1024.0, std::mem::size_of::<Compact>() as f64 / 1024.0);
}
