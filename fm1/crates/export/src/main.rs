use std::sync::Arc;
use orb_engine::{blob,frame::{Devices,Engine},samples::*,song::*,tables::*};
fn main(){
 let a:Vec<String>=std::env::args().collect(); // song start_bar bars mode out_dir
 let (s0,nb):(u32,u32)=(a[2].parse().unwrap(),a[3].parse().unwrap());
 let mut song=orb_engine::load::convert(&rbs::Song::parse(&std::fs::read(&a[1]).unwrap()).unwrap()).unwrap();
 if a[4]=="worst"{ // everything on: distortion on the 4 channels, PCF, master compressor and delay
  let m=&mut song.mixer; for c in m.channels.iter_mut(){c.enabled=1;c.dist=1;c.delay_send=80;}
  m.pcf_id=1;m.comp_id=1; song.dist.params[0]=1;song.pcf.params[0]=1;song.comp.params[0]=1;song.delay.params[0]=1;
  for d in [0usize,5,6,7,8]{song.tracks[d].clear();}
 }
 if a[4]=="all"{ let m=&mut song.mixer; for c in m.channels.iter_mut(){c.enabled=1;c.dist=1;c.delay_send=80;c.level=c.level.max(90);}
  m.pcf_id=1;m.comp_id=1; song.dist.params[0]=1;song.pcf.params[0]=1;song.comp.params[0]=1;song.delay.params[0]=1;
  song.tracks[0].retain(|e|e.ctrl>=3&&(e.ctrl-3)%5!=0&&(e.ctrl-3)%5!=4);
  for d in [Device::Delay,Device::Pcf,Device::Distortion,Device::Compressor,Device::Tb303_1,Device::Tb303_2,Device::Tr808,Device::Tr909]{song.tracks[d.id() as usize].retain(|e|e.ctrl!=0);}
  song.tb303[0].params[0]=1;song.tb303[1].params[0]=1;song.tr808.params[0]=1;song.tr909.params[0]=1;
 }
 let off=std::env::var("OFF").unwrap_or_default();
 if off.contains('d'){song.delay.params[0]=0;} if off.contains('x'){for c in song.mixer.channels.iter_mut(){c.dist=0;}} if off.contains('p'){song.mixer.pcf_id=0;} if off.contains('c'){song.mixer.comp_id=0;}
 for k in 0..4{if off.contains(&k.to_string()){song.mixer.channels[k].enabled=0;}}
 song.globals.loop_on=0; song.globals.play=0;
 let (t0,t1)=(s0*768,(s0+nb)*768);
 for tr in song.tracks.iter_mut(){ let mut last=std::collections::HashMap::new(); let mut out:Vec<TrackEvent>=vec![];
  for e in tr.iter().filter(|e|e.tick<=t0){last.insert(e.ctrl,*e);} 
  let mut l:Vec<_>=last.into_values().collect(); l.sort_by_key(|e|(e.tick,e.ctrl)); out.extend(l);
  out.extend(tr.iter().filter(|e|e.tick>t0&&e.tick<t1)); *tr=out; }
 let mut b=vec![]; let gp=song.globals.payload(); b.extend((gp.len() as u32).to_le_bytes()); b.extend(gp);
 let mut ds=Device::ALL.to_vec(); ds.sort_by_key(|d|d.id());
 for d in ds{let p=song.device_payload(d);b.extend((p.len() as u32).to_le_bytes());b.extend(p);}
 let mut ne=0;
 for t in &song.tracks{b.extend((t.len() as u32).to_le_bytes());ne+=t.len();for e in t{assert!(e.tick%24==0);b.extend(((e.tick/24)<<15|(e.ctrl as u32)<<8|e.value as u32).to_le_bytes());}}
 let kit:&'static [u8]=Box::leak(std::fs::read("data/kit.bin").unwrap().into_boxed_slice());
 let set:Arc<SampleSet>=rbm::standard::builtin_samples().clone();
 let frames=(nb as f64*768.0/ (song.globals.tempo as f64*192.0/60000.0)*44100.0) as usize/128*128;
 let run=|tb:Tables,set:Arc<SampleSet>|{let mut e=Engine::new(Arc::new(tb),Devices::implemented(Some(set)));
  e.load(&blob::Blob::parse(&b)).unwrap();e.activate(orb_engine::frame::Activation::ReplacesCurrent{current_playing:false});e.stop();e.render(&mut[],0);e.locate(t0);e.play();e.render(&mut[],0);
  let mut o=vec![];let mut x=[0i16;256];for _ in 0..frames/128{e.render(&mut x,128);o.extend(x);}o};
 let o2=run(Tables::new(false),Arc::new(blob::samples(kit)));
 let snr=|a:&[i16],b:&[i16]|{let (mut p,mut e)=(0f64,1e-9);for (x,y) in a.iter().zip(b){p+=(*x as f64).powi(2);e+=(*x as f64-*y as f64).powi(2);}10.0*(p/e).log10()};
 if std::env::var("QUALITY").is_ok(){let r=run(Tables::new(true),set.clone());println!("  total SNR {:.1} dB | tables only {:.1} dB | samples only {:.1} dB",snr(&r,&o2),snr(&r,&run(Tables::new(false),set.clone())),snr(&r,&run(Tables::new(true),Arc::new(blob::samples(kit)))));}
 let mut h=0u32; for x in &o2{h=h.rotate_left(5)^(*x as u16 as u32).wrapping_mul(0x9E3779B1);}
 let d=&a[5]; let w=|n:&str,v:&[u8]|std::fs::write(format!("{d}/{n}"),v).unwrap();
 w("song.bin",&b);
 w("cfg.rs",format!("pub const START:u32={t0};pub const BLOCKS:u32={};",frames/128).as_bytes());
 w("host.raw",&o2.iter().flat_map(|v|v.to_le_bytes()).collect::<Vec<u8>>());
 println!("blocks {} events {} hash {:08x} rms {:.0}",frames/128,ne,h,(o2.iter().map(|x|(*x as f64).powi(2)).sum::<f64>()/o2.len() as f64).sqrt());
}
