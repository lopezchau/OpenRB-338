//! Memory handed out only at startup. Nothing should be allocated after `seal`.
use core::{alloc::{GlobalAlloc, Layout}, cell::UnsafeCell, sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}};
const TOTAL: usize = 384 * 1024;
#[repr(align(32))] struct Arena(UnsafeCell<[u8; TOTAL]>);
// SAFETY: each byte is handed out only once.
unsafe impl Sync for Arena {}
static ARENA: Arena = Arena(UnsafeCell::new([0; TOTAL]));
/// Bytes handed out, and allocations made once the instrument was running.
#[unsafe(no_mangle)] pub static HEAP_STATS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static SEALED: AtomicBool = AtomicBool::new(false);
pub fn seal() { SEALED.store(true, Relaxed); }
struct Bump;
#[global_allocator] static ALLOCATOR: Bump = Bump;
unsafe impl GlobalAlloc for Bump {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        critical_section::with(|_| {
            if SEALED.load(Relaxed) { HEAP_STATS[1].store(HEAP_STATS[1].load(Relaxed) + 1, Relaxed); }
            let a = l.align().max(4);
            let p = (HEAP_STATS[0].load(Relaxed) as usize + a - 1) & !(a - 1);
            match p.checked_add(l.size()) {
                Some(e) if e <= TOTAL && a <= 32 => { HEAP_STATS[0].store(e as u32, Relaxed); unsafe { ARENA.0.get().cast::<u8>().add(p) } }
                _ => core::ptr::null_mut(),
            }
        })
    }
    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}
