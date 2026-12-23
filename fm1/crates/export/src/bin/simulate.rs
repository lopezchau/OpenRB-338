//! The same firmware on the computer: simulate "script" ms out.raw trace  (same script format as the emulator)
use panel_ui::*; use orb_engine::{blob, frame::{Devices, Engine}, tables::Tables}; use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut ui: Box<Ui> = unsafe { Box::new_zeroed().assume_init() }; ui.init();
    let kit: &'static [u8] = Box::leak(std::fs::read("data/kit.bin").unwrap().into_boxed_slice());
    let mut e = Engine::new(Arc::new(Tables::new(false)), Devices::implemented(Some(Arc::new(blob::samples(kit)))));
    ui.dump(|c| apply(&mut e, c)); e.stop(); e.locate(0); e.render(&mut [], 0);
    let buttons = ["OCTDN", "OCTUP", "FX", "SEL", "ENV", "LFO", "EDIT", "GLO", "HOME", "SAVE", "ARP", "SEQ", "PLAY", "REC"];
    let mut ev: Vec<(u32, Ev)> = vec![];
    for t in a[1].split([',', '\n']).filter(|t| !t.is_empty()) {
        let (ms, r) = t.split_once(':').unwrap(); let ms = ms.parse().unwrap();
        let (n, down) = (r.trim_end_matches('^'), !r.ends_with('^'));
        if r.starts_with("pot") { continue }
        if let Some(i) = buttons.iter().position(|b| *b == n) { ev.push((ms, Ev::Button(i as u8, down))); }
        else if let Some((e, d)) = r.split_once(':') { ev.push((ms, Ev::Turn([0, 2, 3, 4, 5, 6, 1][e[1..].parse::<usize>().unwrap()], d.parse().unwrap()))); }
        else { let n = n.split('@').next().unwrap(); let b = n.as_bytes(); let s = [9, 11, 0, 2, 4, 5, 7][(b[0] - b'A') as usize] + (b.len() == 3) as i32; let o = (b[b.len() - 1] - b'0') as i32; ev.push((ms, Ev::Key((12 * (o + 1) + s - 53) as u8, down))); }
    }
    ev.sort_by_key(|x| x.0);
    // 4th argument: file with the block in which the firmware applied each command.
    let trace: Vec<u32> = std::fs::read_to_string(&a[4]).unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect();
    let mut cmds = vec![];
    let mut ts = String::new();
    for (t, x) in ev { ui.event(x, t, |c| { ts += &format!("{t} {x:?} {c:?}\n"); cmds.push(c) }); }
    std::fs::write(a[3].clone() + ".commands", ts).unwrap();
    println!("  commands: host {}, firmware {}", cmds.len(), trace.len());
    if let Some(k) = (0..cmds.len().min(trace.len())).find(|k| cmds[*k].fingerprint() != trace[*k] as u16) {
        println!("  FIRST DIFFERENT COMMAND: no. {k}, block {}", trace[k] >> 16);
        let l = std::fs::read_to_string(a[3].clone() + ".commands").unwrap(); for x in l.lines().skip(k.saturating_sub(5)).take(8) { println!("    {x}"); }
    }
    let (mut out, mut i) = (vec![], 0);
    for b in 0..a[2].parse::<u32>().unwrap() * 100 / 290 {
        while i < cmds.len() && i < trace.len() && trace[i] >> 16 <= b { apply(&mut e, cmds[i]); i += 1; }
        let mut x = [0i16; 256]; e.render(&mut x, 128); for v in x { out.extend(v.to_le_bytes()); }
    }
    std::fs::write(&a[3], out).unwrap(); println!("  host: engine fault {}", e.fault().is_some());
}
