//! task-384 at the VST3 level: what a host reads from the edit controller during an edit. The
//! delay plugin's process side, parameters and editor app run in nice-plug's own VST3 wrapper
//! (`IComponent`, `IEditController`, `IAudioProcessor`, `IPlugView`), with a stand-in for the
//! editor's window only (the app's frames run in a headless egui context). The host's
//! `IComponentHandler` reads `getParamNormalized` inside every call, while processing is on and
//! the host plays old automation into the parameter.

mod common;

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use egui::{Event, Pos2, Rect, Vec2};
use nice_plug::context::gui::GuiContext;
use nice_plug::context::process::SendEventError;
use nice_plug::editor::dpi::NativeSize;
use nice_plug::editor::{DummyEditorError, EditorHandle, HostMethods, SpawnedEditor};
use nice_plug::prelude::*;
use nice_plug::wrapper::vst3::Wrapper;
use orb_plugin::fx::{DelayPlugin, FxParams};
use orb_plugin::fx_editor::FxApp;
use vst3::Steinberg::Vst::{
    AudioBusBuffers, AudioBusBuffers__type0, IAudioProcessor, IAudioProcessorTrait, IComponent,
    IComponentHandler, IComponentHandlerTrait, IComponentTrait, IEditController,
    IEditControllerTrait, IParamValueQueue, IParamValueQueueTrait, IParameterChanges,
    IParameterChangesTrait, ParamID, ParamValue, ParameterInfo, ProcessData, ProcessModes_,
    ProcessSetup, SymbolicSampleSizes_,
};
use vst3::Steinberg::{
    IPlugView, IPlugViewTrait, IPluginBaseTrait, kResultFalse, kResultOk, tresult,
};
use vst3::{Class, ComPtr, ComWrapper};

const SIZE: Vec2 = Vec2::new(480.0, 333.0);

thread_local! {
    /// The app of the window the wrapper holds, and the plugin's parameters.
    static APP: RefCell<Weak<RefCell<FxApp>>> = const { RefCell::new(Weak::new()) };
    static PARAMS: RefCell<Option<Arc<FxParams>>> = const { RefCell::new(None) };
}

/// The delay plugin with the stand-in window.
#[derive(Default)]
struct Delay(DelayPlugin);

impl Plugin for Delay {
    const NAME: &'static str = "test";
    const VENDOR: &'static str = "test";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = "0";
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = DelayPlugin::AUDIO_IO_LAYOUTS;
    const SAMPLE_ACCURATE_AUTOMATION: bool = DelayPlugin::SAMPLE_ACCURATE_AUTOMATION;
    type Editor = TestEditor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.0.params()
    }

    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<TestEditor> {
        Some(TestEditor(self.0.fx_params().clone()))
    }

    fn activate(
        &mut self,
        layout: &AudioIOLayout,
        config: &BufferConfig,
        _: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.0.activate(layout, config, &mut NoContext)
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let mut c = NoProcessContext(context.transport());
        self.0.process(buffer, aux, &mut c)
    }
}

impl Vst3Plugin for Delay {
    const VST3_CLASS_ID: [u8; 16] = *b"orb test delay..";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx];
}

/// The contexts for the inner plugin (their types name the plugin's own).
struct NoContext;

impl ActivateContext<DelayPlugin> for NoContext {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Vst3
    }
    fn execute(&self, _: ()) {}
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

struct NoProcessContext<'a>(&'a Transport);

impl ProcessContext<DelayPlugin> for NoProcessContext<'_> {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Vst3
    }
    fn execute_background(&self, _: ()) {}
    fn execute_gui(&self, _: ()) {}
    fn transport(&self) -> &Transport {
        self.0
    }
    fn next_event(&mut self) -> Option<PluginNoteEvent<DelayPlugin>> {
        None
    }
    fn try_send_event(
        &mut self,
        e: PluginNoteEvent<DelayPlugin>,
    ) -> Result<(), (PluginNoteEvent<DelayPlugin>, SendEventError)> {
        Err((e, SendEventError::NoOutputBuffer))
    }
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
    fn request_restart(&self) {}
}

struct TestEditor(Arc<FxParams>);

impl Editor for TestEditor {
    type Handle = TestHandle;

    fn spawn(
        &self,
        _: Option<ParentWindowHandle>,
        _: bool,
        _: Option<f64>,
        gui: GuiContext,
        _: Option<HostMethods>,
    ) -> Result<SpawnedEditor<TestHandle>, Box<dyn Error>> {
        let mut app = FxApp::new(self.0.clone());
        app.set_gui(gui);
        let window = Rc::new(RefCell::new(app));
        APP.with(|a| *a.borrow_mut() = Rc::downgrade(&window));
        PARAMS.with(|p| *p.borrow_mut() = Some(self.0.clone()));
        let handle = TestHandle;
        Ok(SpawnedEditor { handle, window })
    }

    fn size(&self) -> NativeSize<u32> {
        NativeSize::new(SIZE.x as u32, SIZE.y as u32)
    }
}

/// The window: the wrapper drops the app with it in `IPlugView::removed`, as the real one.
struct TestHandle;

impl EditorHandle for TestHandle {
    type Window = Rc<RefCell<FxApp>>;
    type Error = DummyEditorError;

    fn run_until_closed(_: Self::Window) -> Result<(), Self::Error> {
        Ok(())
    }
    fn set_parent(&self, _: ParentWindowHandle, _: &Self::Window) -> Result<(), Self::Error> {
        Ok(())
    }
    fn show(&self, _: &Self::Window) -> Result<(), Self::Error> {
        Ok(())
    }
    fn hide(&self, _: &Self::Window) -> Result<(), Self::Error> {
        Ok(())
    }
    fn set_size(&self, _: NativeSize<u32>, _: &Self::Window) -> Result<(), Self::Error> {
        Ok(())
    }
    fn host_main_thread_callback(&self, _: &Self::Window) {}
    fn param_value_changed(&self, _: &str, _: f32) {}
    fn param_modulation_changed(&self, _: &str, _: f32) {}
}

/// The host's side of the edits: each call with its value and the value the controller has then.
#[derive(Default)]
struct Handler {
    controller: Cell<Option<*mut IEditController>>,
    calls: RefCell<Vec<(&'static str, ParamID, f64, f64)>>,
}

impl Handler {
    fn call(&self, what: &'static str, id: ParamID, value: f64) -> tresult {
        let c = self.controller.get().expect("the controller");
        // SAFETY: the test holds the controller as long as the handler is called
        let c = unsafe { vst3::ComRef::from_raw(c) }.unwrap();
        let got = unsafe { c.getParamNormalized(id) };
        self.calls.borrow_mut().push((what, id, value, got));
        kResultOk
    }
}

impl Class for Handler {
    type Interfaces = (IComponentHandler,);
}

impl IComponentHandlerTrait for Handler {
    unsafe fn beginEdit(&self, id: ParamID) -> tresult {
        self.call("begin", id, 0.0)
    }
    unsafe fn performEdit(&self, id: ParamID, value: ParamValue) -> tresult {
        self.call("perform", id, value)
    }
    unsafe fn endEdit(&self, id: ParamID) -> tresult {
        self.call("end", id, 0.0)
    }
    unsafe fn restartComponent(&self, _: i32) -> tresult {
        kResultOk
    }
}

/// One parameter change at frame 0 of a buffer: a list of one queue of one point.
struct Queue(ParamID, f64);

impl Class for Queue {
    type Interfaces = (IParamValueQueue,);
}

impl IParamValueQueueTrait for Queue {
    unsafe fn getParameterId(&self) -> ParamID {
        self.0
    }
    unsafe fn getPointCount(&self) -> i32 {
        1
    }
    unsafe fn getPoint(&self, _: i32, offset: *mut i32, value: *mut ParamValue) -> tresult {
        unsafe {
            *offset = 0;
            *value = self.1;
        }
        kResultOk
    }
    unsafe fn addPoint(&self, _: i32, _: ParamValue, _: *mut i32) -> tresult {
        kResultFalse
    }
}

struct Changes(ComPtr<IParamValueQueue>);

impl Class for Changes {
    type Interfaces = (IParameterChanges,);
}

impl IParameterChangesTrait for Changes {
    unsafe fn getParameterCount(&self) -> i32 {
        1
    }
    unsafe fn getParameterData(&self, _: i32) -> *mut IParamValueQueue {
        self.0.as_ptr()
    }
    unsafe fn addParameterData(&self, _: *const ParamID, _: *mut i32) -> *mut IParamValueQueue {
        null_mut()
    }
}

/// A buffer of 64 frames, with the host's automation `change`.
unsafe fn process(p: &ComPtr<IAudioProcessor>, change: Option<(ParamID, f64)>) {
    let mut chans = [[0f32; 64]; 4];
    let [a, b, c, d] = &mut chans;
    let (mut i, mut o) = (
        [a.as_mut_ptr(), b.as_mut_ptr()],
        [c.as_mut_ptr(), d.as_mut_ptr()],
    );
    let bus = |x: &mut [*mut f32; 2]| AudioBusBuffers {
        numChannels: 2,
        silenceFlags: 0,
        __field0: AudioBusBuffers__type0 {
            channelBuffers32: x.as_mut_ptr(),
        },
    };
    let (mut input, mut output) = (bus(&mut i), bus(&mut o));
    let changes = change.map(|(id, v)| {
        let q = ComWrapper::new(Queue(id, v)).to_com_ptr().unwrap();
        ComWrapper::new(Changes(q))
            .to_com_ptr::<IParameterChanges>()
            .unwrap()
    });
    let mut data = ProcessData {
        processMode: ProcessModes_::kRealtime as _,
        symbolicSampleSize: SymbolicSampleSizes_::kSample32 as _,
        numSamples: 64,
        numInputs: 1,
        numOutputs: 1,
        inputs: &mut input,
        outputs: &mut output,
        inputParameterChanges: changes.as_ref().map_or(null_mut(), |c| c.as_ptr()),
        outputParameterChanges: null_mut(),
        inputEvents: null_mut(),
        outputEvents: null_mut(),
        processContext: null_mut(),
    };
    assert_eq!(unsafe { p.process(&mut data) }, kResultOk);
}

/// The title of a parameter.
fn title(info: &ParameterInfo) -> String {
    let n = info.title.iter().position(|&c| c == 0).unwrap();
    String::from_utf16(&info.title[..n]).unwrap()
}

#[test]
fn the_controller_holds_the_users_value_during_an_edit_while_the_host_plays() {
    // the ways a drag ends: the button is released, or the host closes the editor in mid-drag
    for closes in [false, true] {
        unsafe { drag(closes) };
    }
}

unsafe fn drag(closes: bool) {
    let wrapper = ComWrapper::new(Wrapper::<Delay>::new());
    let component = wrapper.to_com_ptr::<IComponent>().unwrap();
    let controller = wrapper.to_com_ptr::<IEditController>().unwrap();
    let processor = wrapper.to_com_ptr::<IAudioProcessor>().unwrap();
    let handler = ComWrapper::new(Handler::default());
    handler.controller.set(Some(controller.as_ptr()));
    let handler_ptr = handler.to_com_ptr::<IComponentHandler>().unwrap();
    unsafe {
        assert_eq!(component.initialize(null_mut()), kResultOk);
        controller.setComponentHandler(handler_ptr.as_ptr());
        let mut setup = ProcessSetup {
            processMode: ProcessModes_::kRealtime as _,
            symbolicSampleSize: SymbolicSampleSizes_::kSample32 as _,
            maxSamplesPerBlock: 64,
            sampleRate: 44100.0,
        };
        assert_eq!(processor.setupProcessing(&mut setup), kResultOk);
        assert_eq!(component.setActive(1), kResultOk);
        assert_eq!(processor.setProcessing(1), kResultOk);

        // the feedback knob's parameter
        let view = ComPtr::<IPlugView>::from_raw(controller.createView(c"editor".as_ptr()));
        let view = view.expect("a view");
        let kind = if cfg!(target_os = "macos") {
            c"NSView"
        } else if cfg!(windows) {
            c"HWND"
        } else {
            c"X11EmbedWindowID"
        };
        // (the stand-in window does not look at its parent)
        let parent = std::ptr::dangling_mut::<c_void>();
        assert_eq!(view.attached(parent, kind.as_ptr()), kResultOk);
        let app = APP.with(|a| a.borrow().clone());
        let params = PARAMS.with(|p| p.borrow_mut().take()).unwrap();
        let index = params
            .effect
            .params()
            .iter()
            .position(|f| f.ui == "delay.feedback")
            .unwrap();
        let name = params.params()[index].as_ptr().name().to_string();
        let id = (0..controller.getParameterCount())
            .find_map(|i| {
                let mut info: ParameterInfo = std::mem::zeroed();
                assert_eq!(controller.getParameterInfo(i, &mut info), kResultOk);
                (title(&info) == name).then_some(info.id)
            })
            .expect("the parameter");

        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut time = 0.0;
        let mut frame = |events: Vec<Event>| {
            time += 1.0 / 30.0;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                time: Some(time),
                events,
                ..Default::default()
            };
            let app = app.upgrade().expect("the editor is open");
            let mut out = ctx.run_ui(input, |ui| app.borrow_mut().show(ui));
            out.textures_delta.clear();
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![]);
        let c = {
            let app = app.upgrade().unwrap();
            let app = app.borrow();
            common::fx_center(app.view().unwrap(), SIZE, "delay.feedback")
        };
        // the old curve: at the far end of the range, played at every buffer
        const OLD: f64 = 0.0;
        process(&processor, Some((id, OLD)));
        frame(vec![Event::PointerMoved(c)]);
        frame(vec![button(c, true)]);
        for k in 1..=8 {
            frame(vec![Event::PointerMoved(
                c - Vec2::new(0.0, 6.0 * k as f32),
            )]);
            let (_, _, last, _) = *handler.calls.borrow().last().unwrap();
            process(&processor, Some((id, OLD)));
            // the process side plays the hand's value; the parameter had the host's
            let plays = params.values()[index];
            assert_eq!(plays, (last * 127.0).round() as i32);
            assert_eq!(controller.getParamNormalized(id), OLD);
        }
        if closes {
            assert_eq!(view.removed(), kResultOk);
            assert!(app.upgrade().is_none(), "the wrapper dropped the window");
        } else {
            frame(vec![button(c - Vec2::new(0.0, 48.0), false)]);
        }
        let calls = handler.calls.borrow().clone();
        let n = calls.len();
        assert!(n >= 7, "{calls:?}");
        assert!(calls.iter().all(|c| c.1 == id), "{calls:?}");
        assert_eq!(calls[0].0, "begin");
        assert_eq!(calls[n - 1].0, "end");
        for &(what, _, value, got) in &calls[1..n - 1] {
            assert_eq!(what, "perform");
            assert!((value - got).abs() < 1e-5, "{got} read at {value}");
            assert!(value > 0.0);
        }
        // at the end the host reads the last value, not its own old one
        assert!((calls[n - 1].3 - calls[n - 2].2).abs() < 1e-5, "{calls:?}");
        // after the edit the host's automation plays again
        process(&processor, Some((id, OLD)));
        assert_eq!(params.values()[index], 0);
        if !closes {
            assert_eq!(view.removed(), kResultOk);
        }
        assert_eq!(handler.calls.borrow().len(), n, "no more calls");
        assert_eq!(processor.setProcessing(0), kResultOk);
        assert_eq!(component.setActive(0), kResultOk);
        controller.setComponentHandler(null_mut());
        assert_eq!(component.terminate(), kResultOk);
    }
}
