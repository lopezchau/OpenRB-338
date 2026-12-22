//! The host gestures of the editors (task-384, `docs/plugin.md` section 10, "Host gestures"):
//! the instrument's and the effect plugins'.
//!
//! A drag of a knob or fader is one gesture: begin at the press ([`Gestures::hold`]), a set for
//! each value ([`Gestures::set`]), end at the release. A begin/set/end for every value looks to
//! the host like many short touches, and in a touch automation mode it returns to the old
//! curve after each. Every other change is a complete gesture of its own, also inside a drag of
//! another parameter (a song loaded in mid-drag): a gesture is per parameter in VST3, and never
//! nested for the same one.
//!
//! **The parameter holds the value before the host hears of it.** While the host processes,
//! nice-plug's setter calls `performEdit` and leaves the parameter as it was until the host
//! sends the change back, so a host that asks (`getParamNormalized`) during the edit got the
//! old value. Steinberg's own editor binding (VSTGUI, not in this repository; `docs/plugin.md` says
//! where) sets the controller first (`ParameterChangeListener::performEdit`: `setParamNormalized`,
//! then `performEdit` with `getParamNormalized`). So the parameter is written here first
//! ([`HostParam::write`]).
//!
//! **The user's hand wins over automation played back.** The host may write its old curve into
//! the parameter at each buffer of a drag. The process side therefore plays the value of the
//! open gesture ([`Held`]) whatever the parameter holds, and the parameter is written again at
//! each frame and before the end of the gesture ([`Gestures::hold`]).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use nice_plug::context::gui::GuiContext;

use crate::editor::guard;
use crate::fx::FxParams;
use crate::instance::{HostParam, OrbParams};

/// The value the user gives a parameter in the gesture going on: the process side plays it
/// instead of the parameter's own (`OrbParams::values`, `FxParams::values`). One atomic word.
#[derive(Default)]
pub struct Held(AtomicU64);

impl Held {
    /// Parameter `i` at `v`, or none.
    fn put(&self, held: Option<(usize, i32)>) {
        let w = held.map_or(0, |(i, v)| (i as u64 + 1) << 32 | u64::from(v as u32));
        self.0.store(w, Ordering::Release);
    }

    pub fn get(&self) -> Option<(usize, i32)> {
        let w = self.0.load(Ordering::Acquire);
        (w != 0).then(|| ((w >> 32) as usize - 1, w as u32 as i32))
    }

    /// Puts the held value into `values`, the parameters' (no lock, no allocation).
    pub fn apply(&self, values: &mut [i32]) {
        if let Some((i, v)) = self.get()
            && let Some(x) = values.get_mut(i)
        {
            *x = v;
        }
    }
}

/// The parameters of a plugin, by index.
pub trait HostParams {
    fn host_param(&self, i: usize) -> &HostParam;
    fn held(&self) -> &Held;
}

impl HostParams for OrbParams {
    fn host_param(&self, i: usize) -> &HostParam {
        self.param_at(i)
    }
    fn held(&self) -> &Held {
        &self.held
    }
}

impl HostParams for FxParams {
    fn host_param(&self, i: usize) -> &HostParam {
        &self.params()[i]
    }
    fn held(&self) -> &Held {
        &self.held
    }
}

/// The way of an open editor to its host's parameters. At most one drag's gesture is open (a
/// complete one of another parameter may come inside it); dropping
/// this (the editor closes, or its frame panicked) ends it.
pub struct Gestures<P: HostParams> {
    params: Arc<P>,
    gui: GuiContext,
    /// The parameter whose gesture is open. Never locked during a call to the host, which may
    /// call the plugin back.
    open: Mutex<Option<usize>>,
}

impl<P: HostParams> Gestures<P> {
    pub fn new(params: Arc<P>, gui: GuiContext) -> Self {
        Gestures {
            params,
            gui,
            open: Mutex::new(None),
        }
    }

    /// The user has hold of the control of parameter `i`, or of none: ends the gesture of
    /// another one and begins this one's. When it is so already, the parameter takes the
    /// drag's value again where the host's playback replaced it.
    pub fn hold(&self, i: Option<usize>) {
        let was = std::mem::replace(&mut *self.open.lock().unwrap_or_else(|e| e.into_inner()), i);
        if was == i {
            i.into_iter().for_each(|p| self.keep(p));
            return;
        }
        if let Some(p) = was {
            self.end(p);
        }
        if let Some(p) = i {
            self.begin(p);
        }
    }

    /// Sets parameter `i` to `v` (a continuous one to the float of the integer, task-275). In
    /// its open gesture the value always goes to the host: the parameter's own value may be the
    /// host's playback. Else a complete gesture, and nothing when it holds `v`.
    pub fn set(&self, i: usize, v: i32) {
        let open = *self.open.lock().unwrap_or_else(|e| e.into_inner()) == Some(i);
        if open {
            self.value(i, v);
        } else if self.params.host_param(i).value() != v {
            // (it may come in mid-drag of another parameter, whose value stays held throughout)
            self.begin(i);
            self.perform(i, v);
            // the host may have written its own value during the call
            self.params.host_param(i).write(v);
            self.end_edit(i);
        }
    }

    /// Writes the value of the gesture of parameter `i` into it again, if it has one yet.
    fn keep(&self, i: usize) {
        if let Some((p, v)) = self.params.held().get()
            && p == i
        {
            self.params.host_param(i).write(v);
        }
    }

    fn begin(&self, i: usize) {
        let s = self.gui.param_setter();
        match self.params.host_param(i) {
            HostParam::Stepped(p) => s.begin_set_parameter(p),
            HostParam::Continuous(p, _) => s.begin_set_parameter(p),
        }
    }

    /// A value of the open gesture.
    fn value(&self, i: usize, v: i32) {
        self.params.held().put(Some((i, v)));
        self.perform(i, v);
    }

    /// Writes the parameter, then tells the host.
    fn perform(&self, i: usize, v: i32) {
        self.params.host_param(i).write(v);
        let s = self.gui.param_setter();
        match self.params.host_param(i) {
            HostParam::Stepped(p) => s.set_parameter(p, v),
            HostParam::Continuous(p, _) => s.set_parameter(p, v as f32),
        }
    }

    /// Ends the open gesture.
    fn end(&self, i: usize) {
        /// Lets go of the held value, also when the host call panics (see `drop`).
        struct Release<'a>(&'a Held);
        impl Drop for Release<'_> {
            fn drop(&mut self) {
                self.0.put(None);
            }
        }
        let _release = Release(self.params.held());
        self.keep(i);
        self.end_edit(i);
    }

    fn end_edit(&self, i: usize) {
        let s = self.gui.param_setter();
        match self.params.host_param(i) {
            HostParam::Stepped(p) => s.end_set_parameter(p),
            HostParam::Continuous(p, _) => s.end_set_parameter(p),
        }
    }
}

impl<P: HostParams> Drop for Gestures<P> {
    fn drop(&mut self) {
        // nice-plug's context panics when the plugin itself is gone (a host that destroys it
        // without closing the window first): there is no host to tell then
        let _ = guard("last gesture", || self.hold(None));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{OnceLock, Weak};

    use nice_plug::prelude::*;

    use super::*;
    use crate::fx::Effect;

    /// A host that calls the editor back from inside every call; `gone`: the plugin is
    /// destroyed, and a call panics as nice-plug's context does.
    #[derive(Default)]
    struct Host {
        log: Mutex<Vec<&'static str>>,
        back: OnceLock<Weak<Gestures<FxParams>>>,
        gone: bool,
        /// The held value at each call.
        held: Mutex<Vec<Option<(usize, i32)>>>,
    }

    impl Host {
        fn call(&self, what: &'static str) {
            self.log.lock().unwrap().push(what);
            assert!(!self.gone, "the plugin is gone");
            if let Some(g) = self.back.get().and_then(Weak::upgrade) {
                self.held.lock().unwrap().push(g.params.held().get());
                let open = *g.open.try_lock().expect("not locked during a host call");
                g.hold(open);
            }
        }
    }

    impl GuiContextInner for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Vst3
        }
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {
            self.call("begin");
        }
        unsafe fn raw_set_parameter_normalized(&self, _: ParamPtr, _: f32) {
            self.call("set");
        }
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {
            self.call("end");
        }
        fn get_state(&self) -> PluginState {
            unimplemented!()
        }
        fn set_state(&self, _: PluginState) {}
        fn request_restart(&self) {}
    }

    fn gestures(host: &Arc<Host>) -> Arc<Gestures<FxParams>> {
        let params = Arc::new(FxParams::new(Effect::Delay));
        Arc::new(Gestures::new(params, GuiContext::new(host.clone())))
    }

    #[test]
    fn a_host_may_call_back_and_dropping_ends_once() {
        let host = Arc::new(Host::default());
        let g = gestures(&host);
        let _ = host.back.set(Arc::downgrade(&g));
        g.hold(Some(0));
        g.hold(Some(0));
        g.set(0, 5);
        // another control: the first one's gesture ends
        g.hold(Some(1));
        drop(g);
        let log = host.log.lock().unwrap().clone();
        assert_eq!(log, ["begin", "set", "end", "begin", "end"]);
    }

    /// Another parameter set in mid-drag: its complete gesture is inside the drag's, whose
    /// value the process side plays at every moment of it.
    #[test]
    fn another_parameters_gesture_leaves_the_drags_value_held() {
        let host = Arc::new(Host::default());
        let g = gestures(&host);
        let _ = host.back.set(Arc::downgrade(&g));
        g.hold(Some(0));
        g.set(0, 5);
        let other = g.params.host_param(1).value() + 1;
        g.set(1, other);
        assert_eq!(g.params.held().get(), Some((0, 5)));
        assert_eq!(g.params.host_param(1).value(), other);
        g.hold(None);
        let log = host.log.lock().unwrap().clone();
        assert_eq!(log, ["begin", "set", "begin", "set", "end", "end"]);
        let held = host.held.lock().unwrap().clone();
        assert_eq!(held[0], None);
        assert_eq!(held[1..], [Some((0, 5)); 5]);
        assert_eq!(g.params.held().get(), None);
    }

    #[test]
    fn dropping_after_the_plugin_is_gone_does_not_panic() {
        let host = Arc::new(Host {
            gone: true,
            ..Host::default()
        });
        let g = gestures(&host);
        let params = g.params.clone();
        *g.open.lock().unwrap() = Some(0);
        params.held().put(Some((0, 5)));
        drop(g);
        assert_eq!(*host.log.lock().unwrap(), ["end"]);
        assert_eq!(
            params.held().get(),
            None,
            "the parameter is the host's again"
        );
    }

    /// The audio thread writes the parameter all the time (old automation) while the editor
    /// writes: the parameter's two atomics (nice-plug's value and its normalized value) agree
    /// after a write made when the other writer has stopped, and the held value always wins.
    #[test]
    fn writes_against_a_playing_host_settle() {
        let params = Arc::new(FxParams::new(Effect::Delay));
        let i = params
            .params()
            .iter()
            .position(HostParam::is_continuous)
            .unwrap();
        let stop = std::sync::atomic::AtomicBool::new(false);
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            s.spawn(|| {
                let p = params.host_param(i).as_ptr();
                let mut n = 0u32;
                start.wait();
                while !stop.load(Ordering::Relaxed) {
                    n += 1;
                    // SAFETY: the parameter outlives the thread
                    unsafe { p._internal_set_normalized_value((n % 97) as f32 / 97.0) };
                }
            });
            start.wait();
            for k in 0..20_000 {
                params.held().put(Some((i, k % 128)));
                params.host_param(i).write(k % 128);
                assert_eq!(params.values()[i], k % 128);
            }
            stop.store(true, Ordering::Relaxed);
        });
        for v in [100, 3] {
            params.held().put(None);
            params.host_param(i).write(v);
            assert_eq!(params.values()[i], v);
            let n = unsafe { params.host_param(i).as_ptr().modulated_normalized_value() };
            assert!((n - v as f32 / 127.0).abs() < 1e-5);
        }
    }
}
