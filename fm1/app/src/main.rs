//! OpenRB-338 on the M-VAVE FM-1. Holding OCT- and OCT+ for two seconds enters USB download mode.
#![no_std]
#![no_main]
extern crate alloc;

mod assets;
mod draw;
mod heap;

use core::{cell::RefCell, sync::atomic::{AtomicU32, Ordering::Relaxed}};
use critical_section::Mutex;
use panel_ui::Cmd;

/// Panel commands wait here until the next audio block.
pub const QUEUE_LEN: usize = 256;
pub static COMMANDS: Mutex<RefCell<heapless::Deque<Cmd, QUEUE_LEN>>> = Mutex::new(RefCell::new(heapless::Deque::new()));
/// Steps played since the start; `u32::MAX` when stopped.
pub static PLAYHEAD: AtomicU32 = AtomicU32::new(u32::MAX);
/// For the tests: blocks, late blocks, the longest one (in 24 MHz ticks), engine faults, lost
/// commands, lost panel scans, total time, the last late block, and the block in which the last
/// PLAY was applied.
#[unsafe(no_mangle)] pub static STATS: [AtomicU32; 9] = [const { AtomicU32::new(0) }; 9];
#[cfg(feature = "trace")] #[unsafe(no_mangle)] pub static TRACE: [AtomicU32; 1024] = [const { AtomicU32::new(0) }; 1024];
pub fn bump(i: usize, n: u32) { STATS[i].store(STATS[i].load(Relaxed).wrapping_add(n), Relaxed); }

#[fm1_rticx::app(dispatchers = [SOFT0, SOFT1])]
mod app {
    use super::*;
    use alloc::{boxed::Box, sync::Arc};
    use fm1_audio::{MasterLevel, Output, Refill};
    use fm1_controls::{Button, Controls, Encoder, Event, Leds, PianoKey, PlayLedState, ScanQueue, ScanReceiver, ScanSender, Switch, TapHold, TrySendError};
    use fm1_rticx::bsp::{Board, Cpu0, display::{DisplayPort, SpiClock}, enter_download_mode, time::{Timers, cycles, ticks}};
    use fm1_rticx::time::{Clock, ExtU32, Timebase, Timer5};
    use panel_ui::{Ev, Ui, apply};
    use orb_engine::{blob, frame::{Devices, Engine}};
    use static_cell::ConstStaticCell;

    const SCANS: usize = 16;

    #[shared]
    struct Shared { ui: Box<Ui>, leds: Leds, volume: Option<MasterLevel> }

    /// Prepares the engine. It uses about 31 KB of stack, more than the 8 KB of the main program, so
    /// it is only valid with interrupts disabled (inside `init`), and it has to be a separate
    /// function so that the space is released before they are enabled. `check_stack.py` checks it.
    #[inline(never)]
    fn prepare() -> (Box<Ui>, Box<Engine>) {
        // SAFETY: all-zero bytes are a valid `Ui`; `init` writes the rest.
        let mut ui: Box<Ui> = unsafe { Box::new_zeroed().assume_init() };
        ui.init();
        let samples = Arc::new(blob::samples(assets::samples()));
        let mut engine = Box::new(Engine::new(Arc::new(assets::tables()), Devices::implemented(Some(samples))));
        ui.dump(|c| apply(&mut engine, c));
        engine.stop(); engine.locate(0); engine.render(&mut [], 0);
        (ui, engine)
    }

    #[init]
    fn init() -> (Shared, TaskInits) {
        static PANEL_QUEUE: ConstStaticCell<ScanQueue<SCANS>> = ConstStaticCell::new(ScanQueue::new());
        let (sender, receiver) = PANEL_QUEUE.take().split();
        let board = Board::take().expect("CPU0");
        let (ui, engine) = prepare();
        let output = Output::start(board.audio).expect("audio");
        let timer = Clock::start(board.timers.with_panel_scan_rate());
        heap::seal();
        (
            Shared { ui, leds: Leds::default(), volume: None },
            TaskInits {
                panel: Panel { timer, controls: board.panel.into_controls().into(), sender, leds: Leds::default(), reload: false, octaves: TapHold::new(2 * Timers::TICK_HZ + 1) },
                audio: Audio { output, engine, buf: [0; 256] },
                input: Input { receiver },
                screen: Screen { port: Some(board.display.into()) },
            },
        )
    }

    #[post_init]
    fn start() {
        // Test: mark the free RAM under the still empty interrupt stack, to measure its use later.
        #[cfg(feature = "trace")] critical_section::with(|_| unsafe {
            unsafe extern "C" { static __fm1_statics_end: u8; static __sstack_top: u8; }
            let mut p = (&raw const __fm1_statics_end) as usize;
            while p < (&raw const __sstack_top) as usize { (p as *mut u32).write_volatile(0xA55A_C33C); p += 4; }
        });
        Input::spawn(()).expect("input");
        Screen::spawn(()).expect("screen");
    }

    #[task(binds = TIMER5, priority = 4, shared = [leds, volume])]
    struct Panel { timer: Timer5, controls: Cpu0<Controls>, sender: ScanSender<'static, SCANS>, leds: Leds, reload: bool, octaves: TapHold }
    impl RticTask for Panel {
        fn exec(&mut self) {
            self.timer.on_interrupt();
            if self.reload { self.leds = self.shared().leds.lock(|l| *l); self.reload = false; }
            let Some(scan) = self.controls.scan(&self.leds) else { return };
            self.reload = true;
            if self.octaves.update_level(scan.is_down(Button::OctaveDown) && scan.is_down(Button::OctaveUp), ticks()) { enter_download_mode(); }
            let m = scan.master();
            self.shared().volume.lock(|v| *v = m);
            // A scan without events stays out of the queue, so that none with events is lost.
            if scan.events().next().is_some() && matches!(self.sender.try_send(scan, cycles()), Err(TrySendError::Full(_))) { bump(5, 1); }
        }
    }

    #[task(binds = ALNK0, priority = 3, shared = [volume])]
    struct Audio { output: Output, engine: Box<Engine>, buf: [i16; 256] }
    impl RticTask for Audio {
        fn exec(&mut self) {
            let t0 = cycles();
            let volume = self.shared().volume.lock(|v| *v).unwrap_or(MasterLevel::MIN);
            let (engine, buf) = (&mut self.engine, &mut self.buf);
            let r = self.output.render(volume, |block| {
                while let Some(c) = critical_section::with(|cs| COMMANDS.borrow_ref_mut(cs).pop_front()) {
                    #[cfg(feature = "trace")] { let n = TRACE[0].load(Relaxed) as usize + 1; if n < 1024 { TRACE[n].store(STATS[0].load(Relaxed) << 16 | c.fingerprint() as u32, Relaxed); TRACE[0].store(n as u32, Relaxed); } }
                    if c == Cmd::Play { STATS[8].store(STATS[0].load(Relaxed), Relaxed); }
                    apply(engine, c);
                }
                buf.fill(0); // a faulted engine writes nothing: silence remains
                engine.render(buf, 128);
                for (o, x) in block.iter_mut().zip(buf.as_chunks::<2>().0) { *o = [(x[0] as i32) << 8, (x[1] as i32) << 8]; }
            });
            if r == Refill::WouldBlock { return; }
            let seq = &self.engine.frame.seq;
            PLAYHEAD.store(if self.engine.playing() { seq.tick_pos() as u32 / 48 } else { u32::MAX }, Relaxed);
            let d = cycles().wrapping_sub(t0);
            bump(0, 1); bump(6, d);
            if r == Refill::Late || d > fm1_audio::BLOCK_TICKS { bump(1, 1); STATS[7].store(STATS[0].load(Relaxed), Relaxed); }
            if d > STATS[2].load(Relaxed) { STATS[2].store(d, Relaxed); }
            if self.engine.fault().is_some() { bump(3, 1); }
        }
    }

    #[async_task(priority = 2, shared = [ui])]
    struct Input { receiver: ScanReceiver<'static, SCANS> }
    impl RticAsyncTask for Input {
        type SpawnInput = ();
        async fn exec(&mut self, (): ()) {
            while let Ok(f) = self.receiver.recv().await {
                let ms = f.captured_at / (Timers::CRYSTAL_HZ / 1000);
                for e in f.scan.events() {
                    // Clearing a pattern takes 192 commands: wait for room before each event.
                    while critical_section::with(|cs| COMMANDS.borrow_ref(cs).len()) > QUEUE_LEN - 200 { Clock::delay(3.millis()).await; }
                    let ev = match e {
                        Event::Pressed(Switch::Button(b)) => Ev::Button(b as u8, true),
                        Event::Released(Switch::Button(b)) => Ev::Button(b as u8, false),
                        Event::Pressed(Switch::Piano(k)) => Ev::Key(k.index(), true),
                        Event::Released(Switch::Piano(k)) => Ev::Key(k.index(), false),
                        Event::Turned { encoder, detents } => Ev::Turn(match encoder {
                            Encoder::Select => 0, Encoder::Presets => 1, Encoder::Algorithm => 2,
                            Encoder::Knob1 => 3, Encoder::Knob2 => 4, Encoder::Knob3 => 5, Encoder::Knob4 => 6 }, detents),
                        Event::MasterChanged(_) => continue,
                    };
                    self.shared().ui.lock(|ui| ui.event(ev, ms, |c| {
                        if critical_section::with(|cs| COMMANDS.borrow_ref_mut(cs).push_back(c)).is_err() { bump(4, 1); }
                    }));
                }
            }
        }
    }

    #[async_task(priority = 1, shared = [ui, leds])]
    struct Screen { port: Option<Cpu0<DisplayPort>> }
    impl RticAsyncTask for Screen {
        type SpawnInput = ();
        async fn exec(&mut self, (): ()) {
            let Some(port) = self.port.take() else { return };
            let mut lcd = port.into_inner().init_with_clock(SpiClock::Div1).ok();
            let mut d = draw::Painter::new();
            if let Some(l) = &mut lcd && d.clear(l).is_err() { lcd = None; }
            loop {
                let c = PLAYHEAD.load(Relaxed);
                let v = self.shared().ui.lock(|ui| ui.view((c != u32::MAX).then_some(c)));
                let mut leds = Leds::default();
                for b in Button::ALL { if b != Button::Play { leds.set(b, v.leds >> b as u8 & 1 != 0); } }
                for k in PianoKey::all() { leds.set(k, v.keys >> k.index() & 1 != 0); }
                leds.set_play(if v.playing { PlayLedState::Green } else { PlayLedState::Off });
                self.shared().leds.lock(|l| *l = leds);
                // Without a screen the instrument and its lights keep working.
                if let Some(l) = &mut lcd && d.paint(l, &v).is_err() { lcd = None; }
                Clock::delay(15.millis()).await;
            }
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! { fm1_rticx::bsp::enter_download_mode() }
