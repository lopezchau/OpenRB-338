#![no_std]
#![no_main]
extern crate alloc;
use alloc::sync::Arc;
use core::{alloc::{GlobalAlloc,Layout},cell::UnsafeCell,sync::atomic::{AtomicU32,Ordering::Relaxed}};
use orb_engine::{blob,frame::{Activation,Devices,Engine},tables::{Compact,Small,Tables}};
mod cfg{include!("../../data/cfg.rs");}
#[repr(align(32))] struct A<T:?Sized>(T);
static TABLES:&[u32]=fm1_assets::flash_asset!(u32,&WORDS);
const fn words<const N:usize>(b:&[u8])->[u32;N]{let mut o=[0;N];let mut i=0;while i<N{o[i]=u32::from_le_bytes([b[4*i],b[4*i+1],b[4*i+2],b[4*i+3]]);i+=1;}o}
#[allow(long_running_const_eval)] const WORDS:[u32;33568]=words(include_bytes!("../../data/tables.bin"));
static SMALL:&A<[u8]>=&A(*include_bytes!("../../data/small.bin"));
static SONG:&[u8]=include_bytes!("../../data/song.bin");
static SAMPLES:&[u8]=fm1_assets::flash_asset!(u8,include_bytes!("../../data/kit.bin"));
const HEAP:usize=400*1024;
struct Bump(UnsafeCell<A<[u8;HEAP]>>); unsafe impl Sync for Bump{}
static H:Bump=Bump(UnsafeCell::new(A([0;HEAP]))); static USED:AtomicU32=AtomicU32::new(0);
struct G; #[global_allocator] static GA:G=G;
unsafe impl GlobalAlloc for G{
 unsafe fn alloc(&self,l:Layout)->*mut u8{let a=l.align().max(4) as u32;let p=(USED.load(Relaxed)+a-1)&!(a-1);let e=p+l.size() as u32;if e as usize>HEAP{return core::ptr::null_mut()}USED.store(e,Relaxed);unsafe{(H.0.get() as *mut u8).add(p as usize)}}
 unsafe fn dealloc(&self,_:*mut u8,_:Layout){}
}
#[repr(C)] pub struct Res{magic:[u32;2],state:u32,heap:u32,blocks:u32,sum:u32,max:u32,over:u32,hash:u32,init:u32,line:u32,hist:[u32;64]}
#[unsafe(no_mangle)] pub static mut RESULT:Res=Res{magic:[0x4f524233,0x33384657],state:1,heap:0,blocks:0,sum:0,max:0,over:0,hash:0,init:0,line:0,hist:[0;64]};
#[unsafe(no_mangle)] pub static mut EN:[u32;2800]=[0;2800];
const CB:u32=0;const CN:usize=60;
#[unsafe(no_mangle)] pub static mut CAP:[i16;256*CN]=[0;256*CN];
#[unsafe(no_mangle)] pub static mut PROBE:[u32;64]=[0;64];
macro_rules! r{($f:ident)=>{(*(&raw mut RESULT)).$f}}
fm1::entry!(app);
fn app(_b:fm1::Board)->!{unsafe{
 let t0=fm1::time::cycles();
 let small:Small=core::ptr::read(SMALL.0.as_ptr() as *const Small);
 let tb=Arc::new(Tables::from_flash(&*(TABLES.as_ptr() as *const Compact),core::ptr::read(&small)));
 orb_engine::probe::run(&mut *(&raw mut PROBE),&small,&tb);
 let mut e=Engine::new(tb,Devices::implemented(Some(Arc::new(blob::samples(SAMPLES)))));
 r!(state)=2;
 if e.load(&blob::Blob::parse(SONG)).is_err(){r!(state)=90;loop{core::hint::black_box(&raw mut RESULT);}}
 e.activate(Activation::ReplacesCurrent{current_playing:false});e.stop();e.render(&mut[],0);e.locate(cfg::START);e.play();e.render(&mut[],0);
 r!(init)=fm1::time::cycles().wrapping_sub(t0);r!(heap)=USED.load(Relaxed);r!(state)=3;
 let mut x=[0i16;256];let mut h=0u32;
 for i in 0..cfg::BLOCKS{
  let t=fm1::time::cycles();e.render(&mut x,128);let d=fm1::time::cycles().wrapping_sub(t);
  if i>=CB&&i<CB+CN as u32{let c=&mut *(&raw mut CAP);let o=(i-CB) as usize*256;c[o..o+256].copy_from_slice(&x);}
  {let mut q=0u32;for v in &x{q=q.rotate_left(5)^(*v as u16 as u32).wrapping_mul(0x9E3779B1);}(*(&raw mut EN))[i as usize]=q;}
  for v in &x{h=h.rotate_left(5)^(*v as u16 as u32).wrapping_mul(0x9E3779B1);}
  r!(sum)+=d;if d>r!(max){r!(max)=d} if d>69632{r!(over)+=1} r!(hist)[(d/2176).min(63) as usize]+=1; r!(blocks)=i+1;r!(hash)=h;
 }
 r!(state)=4;loop{core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);core::hint::black_box(&raw mut RESULT);}
}}
#[panic_handler] fn panic(i:&core::panic::PanicInfo)->!{unsafe{r!(state)=99;r!(line)=i.location().map_or(0,|l|l.line());r!(heap)=USED.load(Relaxed);if let Some(l)=i.location(){for(k,c) in l.file().bytes().rev().take(60).enumerate(){r!(hist)[k]=c as u32;}}}loop{core::hint::black_box(&raw mut RESULT);}}
