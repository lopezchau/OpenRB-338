//! The effect plugins' editors (task-351, `docs/plugin.md` section 14.1), headless: their
//! sizes, the resize grip, the size kept in the state and the compressor's Options > Stereo
//! Link (task-356).

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use egui::{Pos2, Rect, Vec2, ViewportCommand};
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;
use orb_plugin::fx::{EDITOR_SIZE_KEY, Effect, FxParams};
use orb_plugin::fx_editor::{FxApp, editor, min_size, size};

const EFFECTS: [Effect; 4] = [
    Effect::Pcf,
    Effect::Distortion,
    Effect::Delay,
    Effect::Compressor,
];

/// A host that applies a parameter change at once and logs it.
#[derive(Default)]
struct Host {
    sets: Mutex<Vec<String>>,
    /// Every call: begin, set or end, and the parameter's name.
    calls: Mutex<Vec<String>>,
}

impl Host {
    fn call(&self, what: &str, param: ParamPtr) {
        let name = unsafe { param.name() }.to_string();
        self.calls.lock().unwrap().push(format!("{what} {name}"));
    }
}

impl GuiContextInner for Host {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Vst3
    }
    unsafe fn raw_begin_set_parameter(&self, param: ParamPtr) {
        self.call("begin", param);
    }
    unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
        self.sets
            .lock()
            .unwrap()
            .push(format!("{} {normalized}", unsafe { param.name() }));
        self.call("set", param);
        unsafe { param._internal_set_normalized_value(normalized) };
    }
    unsafe fn raw_end_set_parameter(&self, param: ParamPtr) {
        self.call("end", param);
    }
    fn get_state(&self) -> PluginState {
        unimplemented!()
    }
    fn set_state(&self, _state: PluginState) {}
    fn request_restart(&self) {}
}

/// An effect's editor in a headless egui window of `size` points.
struct Harness {
    ctx: egui::Context,
    app: FxApp,
    params: Arc<FxParams>,
    host: Arc<Host>,
    size: Vec2,
    time: f64,
    texts: Vec<(String, Rect)>,
    commands: Vec<ViewportCommand>,
}

impl Harness {
    fn new(e: Effect, size: Vec2) -> Self {
        let params = Arc::new(FxParams::new(e));
        let host = Arc::new(Host::default());
        let mut app = FxApp::new(params.clone());
        app.set_gui(GuiContext::new(host.clone()));
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut h = Harness {
            ctx,
            app,
            params,
            host,
            size,
            time: 0.0,
            texts: Vec::new(),
            commands: Vec::new(),
        };
        h.frame(Vec::new());
        h
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 1.0 / 30.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut o = self.ctx.run_ui(input, |ui| app.show(ui));
        o.textures_delta.clear();
        self.texts.clear();
        for s in &o.shapes {
            if let egui::Shape::Text(t) = &s.shape {
                self.texts
                    .push((t.galley.text().to_string(), t.visual_bounding_rect()));
            }
        }
        self.commands = o
            .viewport_output
            .values()
            .flat_map(|v| v.commands.clone())
            .collect();
    }

    fn click(&mut self, p: Pos2) {
        let ev = |pressed| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        self.frame(vec![egui::Event::PointerMoved(p), ev(true)]);
        self.frame(vec![ev(false)]);
        self.frame(Vec::new());
    }

    fn text(&self, s: &str) -> Option<Rect> {
        self.texts.iter().find(|(t, _)| t == s).map(|(_, r)| *r)
    }
}

/// The default sizes (the section at 3x, at least 480 x 280 for the About window) and the
/// minimums (120 x 120: the menu bar's items, the section at half its size at least), in
/// logical points.
#[test]
fn the_editors_sizes() {
    let want = [
        (Effect::Pcf, (480, 387), (120, 120)),
        (Effect::Distortion, (480, 280), (120, 120)),
        (Effect::Delay, (480, 333), (120, 120)),
        (Effect::Compressor, (480, 333), (120, 120)),
    ];
    for (e, default, min) in want {
        assert_eq!(size(e), default, "{e:?}");
        assert_eq!(min_size(e), min, "{e:?}");
    }
}

/// A drag of the grip on the section's bottom right corner asks for the exact fit of a larger
/// scale (without a host route the window resizes itself), and the section fills the window
/// it gets; a drag inwards stops at the minimum.
#[test]
fn the_grip_resizes_the_window() {
    // the section's rectangle on screen in the harness's window
    fn shown(hs: &Harness) -> Rect {
        let view = hs.app.view().unwrap();
        let s = view.section_size();
        view.view(Rect::from_min_size(Pos2::ZERO, hs.size), 1.0)
            .rect(0.0, 0.0, s.x, s.y)
    }
    // a drag of the grip by `d`, in ten moves: the last size the editor asked for
    fn drag(hs: &mut Harness, d: Vec2) -> Option<Vec2> {
        let corner = shown(hs).max - Vec2::splat(4.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        hs.frame(vec![egui::Event::PointerMoved(corner)]);
        hs.frame(vec![button(corner, true)]);
        let mut asked = None;
        for k in 1..=10 {
            hs.frame(vec![egui::Event::PointerMoved(
                corner + d * (k as f32 / 10.0),
            )]);
            for c in &hs.commands {
                if let ViewportCommand::InnerSize(s) = c {
                    asked = Some(*s);
                }
            }
        }
        hs.frame(vec![button(corner + d, false)]);
        asked
    }
    for e in EFFECTS {
        let (w, h) = size(e);
        let mut hs = Harness::new(e, Vec2::new(w as f32, h as f32));
        let s = hs.app.view().unwrap().section_size();
        // the scale it is shown at (the minimum height may letterbox it larger than 3x)
        let r = shown(&hs);
        let k0 = r.width() / s.x;
        // down by half the section: the scale times 1.5; the host (here the harness) then
        // sizes the window
        let got = drag(&mut hs, Vec2::new(0.0, r.height() / 2.0)).expect("a resize");
        assert_eq!(got, hs.app.view().unwrap().fit_size(k0 * 1.5), "{e:?}");
        assert!(got.y > h as f32, "{e:?}");
        hs.size = got;
        hs.frame(Vec::new());
        // the section fills the new window's height
        let r = shown(&hs);
        assert!(
            (r.height() - (got.y - 22.0 - 32.0)).abs() < 1.0,
            "{e:?}: {r:?} in {got:?}"
        );
        // far inwards: the minimum
        let got = drag(&mut hs, Vec2::new(-3000.0, -3000.0)).expect("a resize");
        let (mw, mh) = min_size(e);
        assert_eq!(got, Vec2::new(mw as f32, mh as f32), "{e:?}");
    }
}

/// The editor's size goes into the state and comes back from it; the editor opens at it, at
/// least the minimum, and at the default size without one.
#[test]
fn the_size_is_kept_in_the_state() {
    let p = Arc::new(FxParams::new(Effect::Delay));
    assert_eq!(
        editor(p.clone()).unwrap().logical_size(),
        size(Effect::Delay)
    );
    assert!(p.serialize_fields().is_empty());
    p.set_editor_size((900, 700));
    let fields = p.serialize_fields();
    assert_eq!(
        fields.get(EDITOR_SIZE_KEY).map(String::as_str),
        Some("[900,700]")
    );
    let q = Arc::new(FxParams::new(Effect::Delay));
    q.deserialize_fields(&fields);
    assert_eq!(q.editor_size(), Some((900, 700)));
    assert_eq!(editor(q.clone()).unwrap().logical_size(), (900, 700));
    // smaller than the minimum (an edited state) opens at the minimum
    let mut small = BTreeMap::new();
    small.insert(EDITOR_SIZE_KEY.to_string(), "[100,100]".to_string());
    q.deserialize_fields(&small);
    assert_eq!(editor(q).unwrap().logical_size(), min_size(Effect::Delay));
}

/// The compressor's Options > Stereo Link sets `comp.link` through the host, shows it checked,
/// and sets it off again; the other effects have no Options menu.
#[test]
fn stereo_link_is_an_option_of_the_compressor() {
    let (w, h) = size(Effect::Compressor);
    let mut hs = Harness::new(Effect::Compressor, Vec2::new(w as f32, h as f32));
    fn hs_link(p: &FxParams) -> i32 {
        p.param("comp.link").unwrap().value()
    }
    assert_eq!(hs_link(&hs.params), 0, "off by default");
    for want in [1, 0] {
        let opt = hs.text("Options").expect("the Options menu").center();
        hs.click(opt);
        let item = hs
            .text("Stereo Link")
            .expect("the Stereo Link item")
            .center();
        hs.click(item);
        assert_eq!(hs_link(&hs.params), want);
    }
    assert_eq!(
        hs.host.sets.lock().unwrap().as_slice(),
        ["Compressor Stereo Link 1", "Compressor Stereo Link 0"]
    );
    for e in [Effect::Pcf, Effect::Distortion, Effect::Delay] {
        let (w, h) = size(e);
        let hs = Harness::new(e, Vec2::new(w as f32, h as f32));
        assert!(hs.text("Options").is_none(), "{e:?}");
        assert!(hs.text("Help").is_some(), "{e:?}");
    }
}

/// The user's check of 2026-12-02 (REAPER's FX window smaller than the editor's old minimum
/// cropped it, the section off to the right and cut off): at any window size from the minimum
/// up, the section is all inside the window under the menu bar, centered across and down in
/// that area, and as large as fits it with the desk around it.
#[test]
fn the_section_fits_any_window() {
    for e in EFFECTS {
        let (mw, mh) = min_size(e);
        let mut hs = Harness::new(e, Vec2::new(mw as f32, mh as f32));
        for (w, h) in [
            (mw, mh),
            (150, 130),
            (232, 300),
            (300, 800),
            (1000, 200),
            (480, 387),
        ] {
            hs.size = Vec2::new(w as f32, h as f32);
            hs.frame(Vec::new());
            let view = hs.app.view().unwrap();
            let s = view.section_size();
            let win = Rect::from_min_size(Pos2::ZERO, hs.size);
            let r = view.view(win, 1.0).rect(0.0, 0.0, s.x, s.y);
            let area = Rect::from_min_max(Pos2::new(0.0, 22.0), win.max);
            assert!(area.expand(0.5).contains_rect(r), "{e:?} at {w}x{h}: {r:?}");
            assert!(
                (r.center().x - area.center().x).abs() < 1.0,
                "{e:?} at {w}x{h}: {r:?}"
            );
            assert!(
                (r.center().y - area.center().y).abs() < 1.0,
                "{e:?} at {w}x{h}: {r:?}"
            );
            // as large as fits: one side touches the area less its margin
            let m = orb_ui::fx_view::margin(area.size());
            let fit_w = (r.width() - (area.width() - 2.0 * m)).abs() < 1.0;
            let fit_h = (r.height() - (area.height() - 2.0 * m)).abs() < 1.0;
            assert!(fit_w || fit_h, "{e:?} at {w}x{h}: {r:?} in {area:?}");
        }
    }
}

fn button(p: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

/// Checks that `calls` are one gesture; how many values it has.
fn one_gesture(calls: &[String]) -> usize {
    let n = calls.len();
    assert!(n >= 2, "{calls:?}");
    let p = calls[0].strip_prefix("begin ").expect("a begin");
    assert_eq!(calls[n - 1], format!("end {p}"), "{calls:?}");
    let set = format!("set {p}");
    assert!(calls[1..n - 1].iter().all(|c| *c == set), "{calls:?}");
    n - 2
}

/// task-384: a knob's and a fader's drag is one host gesture, also held still; it ends once at
/// the release, the focus lost, the About window over the section (its controls take no input)
/// or the editor closed. A switch and a double click are balanced. (The values and the host's
/// playback: `tests/edit_value.rs`.)
#[test]
fn a_drag_is_one_gesture() {
    let calls = |hs: &Harness| std::mem::take(&mut *hs.host.calls.lock().unwrap());
    for (e, id) in [
        (Effect::Delay, "delay.feedback"),
        (Effect::Pcf, "pcf.freq"),
        (Effect::Compressor, "comp.ratio"),
    ] {
        let (w, h) = size(e);
        let start = || {
            let mut hs = Harness::new(e, Vec2::new(w as f32, h as f32));
            let c = common::fx_center(hs.app.view().unwrap(), hs.size, id);
            hs.frame(vec![egui::Event::PointerMoved(c)]);
            hs.frame(vec![button(c, true)]);
            for k in 1..=6 {
                let p = c - Vec2::new(0.0, 6.0 * k as f32);
                hs.frame(vec![egui::Event::PointerMoved(p)]);
            }
            for _ in 0..50 {
                hs.frame(Vec::new());
            }
            (hs, c - Vec2::new(0.0, 36.0))
        };
        let (mut hs, p) = start();
        hs.frame(vec![button(p, false)]);
        hs.frame(Vec::new());
        assert!(one_gesture(&calls(&hs)) >= 5, "{id}");
        // a press without a move
        for _ in 0..30 {
            hs.frame(Vec::new());
        }
        let c = common::fx_center(hs.app.view().unwrap(), hs.size, id);
        hs.click(c);
        one_gesture(&calls(&hs));
        let (mut hs, _) = start();
        hs.frame(vec![egui::Event::WindowFocused(false)]);
        hs.frame(Vec::new());
        one_gesture(&calls(&hs));
        let (mut hs, _) = start();
        hs.app.show_about();
        hs.frame(Vec::new());
        hs.frame(Vec::new());
        one_gesture(&calls(&hs));
        let (hs, _) = start();
        let host = hs.host.clone();
        drop(hs);
        one_gesture(&host.calls.lock().unwrap());
    }
    let (w, h) = size(Effect::Delay);
    let mut hs = Harness::new(Effect::Delay, Vec2::new(w as f32, h as f32));
    let center = |hs: &Harness, id| common::fx_center(hs.app.view().unwrap(), hs.size, id);
    for id in ["delay.triplet", "delay.on"] {
        let c = center(&hs, id);
        hs.click(c);
        assert_eq!(one_gesture(&calls(&hs)), 1, "{id}");
    }
    // a double click on a knob off its default: two gestures, the reset in the second
    let c = center(&hs, "delay.feedback");
    hs.frame(vec![egui::Event::PointerMoved(c), button(c, true)]);
    let up = c - Vec2::new(0.0, 30.0);
    hs.frame(vec![egui::Event::PointerMoved(up)]);
    hs.frame(vec![button(up, false)]);
    for _ in 0..30 {
        hs.frame(Vec::new());
    }
    calls(&hs);
    hs.click(c);
    hs.click(c);
    let c = calls(&hs);
    assert_eq!(one_gesture(&c[..2]), 0);
    assert_eq!(one_gesture(&c[2..]), 1);
}
