// OpenRB-338 as an Audio Unit (AUv2) instrument.
// SPDX-License-Identifier: GPL-3.0-only
#include "vst3host.h"
#include <AudioUnitSDK/AudioUnitSDK.h>
#import <AppKit/AppKit.h>
#import <AudioToolbox/AUCocoaUIView.h>
#import <AudioToolbox/AudioToolbox.h>
#include <cmath>
#include <dlfcn.h>

using orb::Host;
namespace V = Steinberg::Vst;

static const AudioUnitPropertyID kHostProperty = 64338; // the view's way to the Host
static CFStringRef const kStateKey = CFSTR("OpenRB-338 VST3 state");

@class OrbAUView_338A1;

// ---------------------------------------------------------------- the editor's view

namespace {
struct Frame final : Steinberg::IPlugFrame {
	__weak OrbAUView_338A1* view;
	Steinberg::tresult PLUGIN_API queryInterface(const Steinberg::TUID iid, void** obj) override
	{
		if (Steinberg::FUnknownPrivate::iidEqual(iid, Steinberg::IPlugFrame::iid) ||
			Steinberg::FUnknownPrivate::iidEqual(iid, Steinberg::FUnknown::iid)) {
			*obj = this;
			return Steinberg::kResultOk;
		}
		*obj = nullptr;
		return Steinberg::kNoInterface;
	}
	Steinberg::uint32 PLUGIN_API addRef() override { return 1000; }
	Steinberg::uint32 PLUGIN_API release() override { return 1000; }
	Steinberg::tresult PLUGIN_API resizeView(
		Steinberg::IPlugView*, Steinberg::ViewRect* r) override;
};
} // namespace

@interface OrbAUView_338A1 : NSView
- (instancetype)initWithHost:(std::shared_ptr<Host>)host;
- (void)detach;
@end

// The open view of each instance: the plugin has one editor at a time.
static NSMapTable<NSValue*, OrbAUView_338A1*>* openViews()
{
	static NSMapTable* t = [NSMapTable strongToWeakObjectsMapTable];
	return t;
}

static NSString* const kWidthKey = @"EditorWidth";
static NSString* const kHeightKey = @"EditorHeight";
static NSUserDefaults* editorDefaults()
{
	static NSUserDefaults* d = [[NSUserDefaults alloc] initWithSuiteName:@"local.openrb338.audiounit.editor"];
	return d;
}

// The size an editor opens at. A project keeps the size its panel was given; an instance
// that still has the plugin's own small default gets the last size the user dragged, or
// one and a half times the default, as far as the screen allows.
static NSSize openingSize(NSSize plugin)
{
	const NSSize small = NSMakeSize(656, 532);
	NSSize want = plugin;
	if (NSEqualSizes(plugin, small)) {
		want = NSMakeSize([editorDefaults() doubleForKey:kWidthKey],
			[editorDefaults() doubleForKey:kHeightKey]);
		if (want.width < 536 || want.height < 485)
			want = NSMakeSize(small.width * 1.5, small.height * 1.5);
	}
	NSScreen* screen = NSScreen.mainScreen;
	if (screen) { // room for the host's own window header
		const NSSize room = screen.visibleFrame.size;
		const double k =
			std::min({1.0, room.width * 0.95 / want.width, (room.height - 90) / want.height});
		want = NSMakeSize(std::floor(want.width * k), std::floor(want.height * k));
	}
	return NSMakeSize(std::max(want.width, 536.0), std::max(want.height, 485.0));
}

@implementation OrbAUView_338A1 {
	std::shared_ptr<Host> _host;
	Steinberg::IPlugView* _plug;
	Frame _frameObject;
	BOOL _attached;
}

- (instancetype)initWithHost:(std::shared_ptr<Host>)host
{
	Steinberg::IPlugView* plug = host->controller->createView("editor");
	Steinberg::ViewRect r{0, 0, 656, 532};
	if (plug)
		plug->getSize(&r);
	const NSSize size = openingSize(NSMakeSize(r.right - r.left, r.bottom - r.top));
	self = [super initWithFrame:NSMakeRect(0, 0, size.width, size.height)];
	if (self) {
		_host = std::move(host);
		_plug = plug;
		_frameObject.view = self;
		self.autoresizingMask = NSViewNotSizable; // the panel has its own resize corner
		if (_plug)
			_plug->setFrame(&_frameObject);
	} else if (plug)
		plug->release();
	return self;
}

- (void)viewDidMoveToWindow
{
	[super viewDidMoveToWindow];
	if (!self.window) {
		[self detach];
		return;
	}
	if (_attached || !_plug)
		return;
	NSValue* key = [NSValue valueWithPointer:_host.get()];
	OrbAUView_338A1* other = [openViews() objectForKey:key];
	if (other && other != self)
		[other detach];
	[openViews() setObject:self forKey:key];
	_attached = _plug->attached((__bridge void*)self, Steinberg::kPlatformTypeNSView) ==
		Steinberg::kResultOk;
	if (_attached)
		[self setFrameSize:self.frame.size]; // the plugin's panel takes the opening size
}

- (void)detach
{
	if (_attached) {
		_attached = NO;
		_plug->removed();
	}
}

- (void)setFrameSize:(NSSize)size
{
	[super setFrameSize:size];
	if (_attached && size.width > 0 && size.height > 0) {
		Steinberg::ViewRect r{0, 0, int(size.width), int(size.height)};
		_plug->onSize(&r);
	}
}

- (void)dealloc
{
	[self detach];
	if (_plug) {
		_plug->setFrame(nullptr);
		_plug->release();
	}
}
@end

Steinberg::tresult PLUGIN_API Frame::resizeView(Steinberg::IPlugView*, Steinberg::ViewRect* r)
{
	OrbAUView_338A1* v = view;
	if (!v || !r)
		return Steinberg::kResultFalse;
	const NSSize size = NSMakeSize(r->right - r->left, r->bottom - r->top);
	[v setFrameSize:size];
	[editorDefaults() setDouble:size.width forKey:kWidthKey];
	[editorDefaults() setDouble:size.height forKey:kHeightKey];
	return Steinberg::kResultOk;
}

@interface OrbAUViewFactory_338A1 : NSObject <AUCocoaUIBase>
@end
@implementation OrbAUViewFactory_338A1
- (unsigned)interfaceVersion
{
	return 0;
}
- (NSString*)description
{
	return @"OpenRB-338";
}
- (NSView*)uiViewForAudioUnit:(AudioUnit)unit withSize:(NSSize)size
{
	std::shared_ptr<Host>* host = nullptr;
	UInt32 n = sizeof host;
	if (AudioUnitGetProperty(unit, kHostProperty, kAudioUnitScope_Global, 0, &host, &n) != noErr ||
		!host)
		return nil;
	return [[OrbAUView_338A1 alloc] initWithHost:*host];
}
@end

// ---------------------------------------------------------------- the audio unit

class OpenRB338 final : public ausdk::MusicDeviceBase {
public:
	explicit OpenRB338(AudioComponentInstance ci) : OpenRB338(ci, makeHost()) {}

	~OpenRB338() override
	{
		if (mTimer)
			dispatch_source_cancel(mTimer);
		mHost->setCallbacks({});
		mHost->deactivate();
	}

	// ---- audio
	bool StreamFormatWritable(AudioUnitScope, AudioUnitElement) override { return !IsInitialized(); }
	bool ValidFormat(
		AudioUnitScope s, AudioUnitElement e, const AudioStreamBasicDescription& f) override
	{
		return f.mChannelsPerFrame == 2 && MusicDeviceBase::ValidFormat(s, e, f);
	}
	UInt32 SupportedNumChannels(const AUChannelInfo** out) override
	{
		static const AUChannelInfo info{0, 2};
		if (out)
			*out = &info;
		return 1;
	}
	bool CanScheduleParameters() const override { return false; }

	OSStatus Initialize() override
	{
		mRate = Output(0).GetStreamFormat().mSampleRate;
		if (!mHost->activate(mRate, int(GetMaxFramesPerSlice())))
			return kAudioUnitErr_FailedInitialization;
		PropertyChanged(kAudioUnitProperty_Latency, kAudioUnitScope_Global, 0);
		return noErr;
	}
	void Cleanup() override { mHost->deactivate(); }
	OSStatus Reset(AudioUnitScope, AudioUnitElement) override
	{
		if (IsInitialized())
			for (UInt8 ch = 0; ch < 4; ++ch)
				control(ch, 123, 0, 0); // all notes off: a held 303 note would sound on
		return noErr;
	}
	Float64 GetLatency() override
	{
		return mHost->processor->getLatencySamples() / Output(0).GetStreamFormat().mSampleRate;
	}
	bool SupportsTail() override { return true; }
	Float64 GetTailTime() override { return 5.0; } // the delay's echoes

	OSStatus Render(
		AudioUnitRenderActionFlags&, const AudioTimeStamp& ts, UInt32 frames) override
	{
		float* ch[orb::kMaxBuses][2];
		const int buses = int(mHost->busNames.size());
		for (int i = 0; i < buses; ++i) {
			AudioBufferList& b = Output(UInt32(i)).PrepareBuffer(frames);
			ch[i][0] = static_cast<float*>(b.mBuffers[0].mData);
			ch[i][1] = static_cast<float*>(b.mBuffers[1].mData);
		}
		V::ProcessContext ctx = transport(ts);
		if (!mHost->process(int(frames), ch, buses, ctx))
			for (int i = 0; i < buses; ++i)
				for (float* c : ch[i])
					memset(c, 0, frames * sizeof(float));
		return noErr;
	}

	// ---- MIDI
	OSStatus HandleNoteOn(UInt8 ch, UInt8 note, UInt8 vel, UInt32 frame) override
	{
		V::Event e{};
		e.type = V::Event::kNoteOnEvent;
		e.sampleOffset = int(frame);
		e.noteOn.channel = channel(ch);
		e.noteOn.pitch = note;
		e.noteOn.velocity = float(vel) / 127.f;
		e.noteOn.noteId = -1;
		mHost->pushEvent(e);
		return noErr;
	}
	OSStatus HandleNoteOff(UInt8 ch, UInt8 note, UInt8 vel, UInt32 frame) override
	{
		V::Event e{};
		e.type = V::Event::kNoteOffEvent;
		e.sampleOffset = int(frame);
		e.noteOff.channel = channel(ch);
		e.noteOff.pitch = note;
		e.noteOff.velocity = float(vel) / 127.f;
		e.noteOff.noteId = -1;
		mHost->pushEvent(e);
		return noErr;
	}
	OSStatus HandleNonNoteEvent(UInt8 status, UInt8 ch, UInt8 d1, UInt8 d2, UInt32 frame) override
	{
		switch (status & 0xF0) {
		case 0xA0: {
			V::Event e{};
			e.type = V::Event::kPolyPressureEvent;
			e.sampleOffset = int(frame);
			e.polyPressure.channel = channel(ch);
			e.polyPressure.pitch = d1;
			e.polyPressure.pressure = float(d2) / 127.f;
			e.polyPressure.noteId = -1;
			mHost->pushEvent(e);
			break;
		}
		case 0xB0: control(ch, d1, d2 / 127.0, frame); break;
		case 0xD0: control(ch, 128, d1 / 127.0, frame); break;
		case 0xE0: control(ch, 129, (d1 | (d2 << 7)) / 16383.0, frame); break;
		default: break;
		}
		return noErr;
	}
#if AUSDK_HAVE_MIDI2
	// Hosts that send Universal MIDI Packets: the MIDI 1.0 and 2.0 channel voice messages.
	OSStatus MIDIEventList(UInt32 offset, const struct MIDIEventList* list) override
	{
		if (!IsInitialized())
			return kAudioUnitErr_Uninitialized;
		const MIDIEventPacket* p = &list->packet[0];
		for (UInt32 i = 0; i < list->numPackets; ++i, p = MIDIEventPacketNext(p)) {
			for (UInt32 w = 0; w < p->wordCount;) {
				static const UInt8 size[16] = {1, 1, 1, 2, 2, 4, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4};
				const UInt32 a = p->words[w];
				const UInt32 type = a >> 28;
				if (w + size[type] > p->wordCount)
					break;
				const UInt8 st = (a >> 16) & 0xF0, ch = (a >> 16) & 0x0F;
				const UInt8 d1 = (a >> 8) & 0x7F, d2 = a & 0x7F;
				if (type == 2)
					HandleMIDIEvent(st, ch, d1, d2, offset);
				else if (type == 4) {
					const UInt32 v = p->words[w + 1];
					if (st == 0x90) // MIDI 2.0: velocity 0 is still a note-on
						HandleNoteOn(ch, d1, std::max<UInt8>(1, UInt8(v >> 25)), offset);
					else if (st == 0x80)
						HandleNoteOff(ch, d1, UInt8(v >> 25), offset);
					else if (st == 0xE0)
						HandleNonNoteEvent(st, ch, (v >> 18) & 0x7F, UInt8(v >> 25), offset);
					else if (st == 0xD0)
						HandleNonNoteEvent(st, ch, UInt8(v >> 25), 0, offset);
					else if (st == 0xA0 || st == 0xB0)
						HandleNonNoteEvent(st, ch, d1, UInt8(v >> 25), offset);
				}
				w += size[type];
			}
		}
		return noErr;
	}
#endif

	// ---- parameters
	OSStatus GetParameterList(
		AudioUnitScope scope, AudioUnitParameterID* out, UInt32& count) override
	{
		if (scope != kAudioUnitScope_Global) {
			count = 0;
			return noErr;
		}
		count = UInt32(mHost->params.size());
		if (out)
			for (const auto& p : mHost->params) // the panel's order
				*out++ = p.id;
		return noErr;
	}
	OSStatus GetParameterInfo(
		AudioUnitScope scope, AudioUnitParameterID id, AudioUnitParameterInfo& i) override
	{
		if (scope != kAudioUnitScope_Global)
			return kAudioUnitErr_InvalidScope;
		const orb::Param* p = mHost->find(id);
		if (!p)
			return kAudioUnitErr_InvalidParameter;
		i.flags = kAudioUnitParameterFlag_IsReadable | kAudioUnitParameterFlag_IsWritable;
		CFRetain(p->name);
		FillInParameterName(i, p->name, true);
		i.minValue = float(p->min);
		i.maxValue = float(p->max);
		i.defaultValue = float(p->def);
		if (p->steps == 1)
			i.unit = kAudioUnitParameterUnit_Boolean;
		else if (p->steps > 1)
			i.unit = kAudioUnitParameterUnit_Indexed;
		else {
			i.unit = kAudioUnitParameterUnit_Generic;
			i.flags |= kAudioUnitParameterFlag_ValuesHaveStrings;
		}
		return noErr;
	}
	OSStatus GetParameterValueStrings(
		AudioUnitScope scope, AudioUnitParameterID id, CFArrayRef* out) override
	{
		const orb::Param* p = scope == kAudioUnitScope_Global ? mHost->find(id) : nullptr;
		if (!p || p->steps <= 1)
			return kAudioUnitErr_InvalidProperty;
		if (out) {
			NSMutableArray* a = [NSMutableArray array];
			for (int i = 0; i <= p->steps; ++i)
				[a addObject:text(id, double(i) / p->steps)];
			*out = CFArrayRef(CFBridgingRetain(a));
		}
		return noErr;
	}
	OSStatus SetParameter(AudioUnitParameterID id, AudioUnitScope scope, AudioUnitElement el,
		AudioUnitParameterValue v, UInt32 offset) override
	{
		if (scope == kAudioUnitScope_Global) {
			const orb::Param* p = mHost->find(id);
			if (!p)
				return kAudioUnitErr_InvalidParameter;
			if (!std::isfinite(v))
				return kAudioUnitErr_InvalidParameterValue;
			v = std::clamp(v, float(p->min), float(p->max));
			mHost->pushParam(id, mHost->toNormalized(id, v), int(offset));
		}
		return MusicDeviceBase::SetParameter(id, scope, el, v, offset);
	}

	// ---- state
	OSStatus SaveState(CFPropertyListRef* out) override
	{
		const OSStatus err = MusicDeviceBase::SaveState(out);
		if (err != noErr)
			return err;
		std::vector<char> s;
		if (mHost->getState(s)) {
			CFDataRef d = CFDataCreate(
				nullptr, reinterpret_cast<const UInt8*>(s.data()), CFIndex(s.size()));
			CFDictionarySetValue(CFMutableDictionaryRef(*out), kStateKey, d);
			CFRelease(d);
		}
		return noErr;
	}
	OSStatus RestoreState(CFPropertyListRef in) override
	{
		const OSStatus err = MusicDeviceBase::RestoreState(in);
		if (err != noErr)
			return err;
		const auto d = CFDataRef(CFDictionaryGetValue(CFDictionaryRef(in), kStateKey));
		if (d && CFGetTypeID(d) == CFDataGetTypeID()) {
			if (!mHost->setState(CFDataGetBytePtr(d), size_t(CFDataGetLength(d))))
				return kAudioUnitErr_InvalidPropertyValue;
			pullParameters();
		} else // a preset of the parameters alone
			for (const auto& p : mHost->params)
				mHost->pushParam(
					p.id, mHost->toNormalized(p.id, Globals()->GetParameter(p.id)), 0);
		notifyAll();
		return noErr;
	}

	// ---- properties
	OSStatus GetPropertyInfo(AudioUnitPropertyID id, AudioUnitScope scope, AudioUnitElement el,
		UInt32& size, bool& writable) override
	{
		if (scope == kAudioUnitScope_Global) {
			writable = false;
			switch (id) {
			case kAudioUnitProperty_CocoaUI: size = sizeof(AudioUnitCocoaViewInfo); return noErr;
			case kHostProperty: size = sizeof(void*); return noErr;
			case kAudioUnitProperty_ParameterStringFromValue:
				size = sizeof(AudioUnitParameterStringFromValue);
				return noErr;
			case kAudioUnitProperty_ParameterValueFromString:
				size = sizeof(AudioUnitParameterValueFromString);
				return noErr;
			default: break;
			}
		}
		return MusicDeviceBase::GetPropertyInfo(id, scope, el, size, writable);
	}
	OSStatus GetProperty(
		AudioUnitPropertyID id, AudioUnitScope scope, AudioUnitElement el, void* out) override
	{
		if (scope == kAudioUnitScope_Global) {
			switch (id) {
			case kAudioUnitProperty_CocoaUI: {
				auto* info = static_cast<AudioUnitCocoaViewInfo*>(out);
				NSURL* url = [NSBundle bundleForClass:OrbAUViewFactory_338A1.class].bundleURL;
				info->mCocoaAUViewBundleLocation = CFURLRef(CFBridgingRetain(url));
				info->mCocoaAUViewClass[0] =
					CFStringRef(CFBridgingRetain(NSStringFromClass(OrbAUViewFactory_338A1.class)));
				return noErr;
			}
			case kHostProperty: *static_cast<std::shared_ptr<Host>**>(out) = &mHost; return noErr;
			case kAudioUnitProperty_ParameterStringFromValue: {
				auto* q = static_cast<AudioUnitParameterStringFromValue*>(out);
				if (!mHost->find(q->inParamID))
					return kAudioUnitErr_InvalidParameter;
				const float v =
					q->inValue ? *q->inValue : Globals()->GetParameter(q->inParamID);
				q->outString = CFStringRef(
					CFBridgingRetain(text(q->inParamID, mHost->toNormalized(q->inParamID, v))));
				return noErr;
			}
			case kAudioUnitProperty_ParameterValueFromString: {
				auto* q = static_cast<AudioUnitParameterValueFromString*>(out);
				if (!mHost->find(q->inParamID) || !q->inString)
					return kAudioUnitErr_InvalidParameter;
				V::String128 s{};
				NSString* str = (__bridge NSString*)q->inString;
				[str getCharacters:reinterpret_cast<unichar*>(s)
							 range:NSMakeRange(0, std::min<NSUInteger>(str.length, 127))];
				V::ParamValue n = 0;
				if (mHost->controller->getParamValueByString(q->inParamID, s, n) !=
					Steinberg::kResultOk)
					return kAudioUnitErr_InvalidPropertyValue;
				q->outValue = float(mHost->toPlain(q->inParamID, n));
				return noErr;
			}
			default: break;
			}
		}
		return MusicDeviceBase::GetProperty(id, scope, el, out);
	}

private:
	static std::shared_ptr<Host> makeHost()
	{
		auto h = Host::create();
		if (!h)
			ausdk::Throw(kAudioUnitErr_FailedInitialization);
		return h;
	}

	OpenRB338(AudioComponentInstance ci, std::shared_ptr<Host> host)
		: MusicDeviceBase(ci, 0, UInt32(host->busNames.size())), mHost(std::move(host))
	{
		CreateElements();
		for (size_t i = 0; i < mHost->busNames.size(); ++i) {
			CFStringRef n = CFStringCreateWithCString(
				nullptr, mHost->busNames[i].c_str(), kCFStringEncodingUTF8);
			Output(UInt32(i)).SetName(n);
			CFRelease(n);
		}
		for (const auto& p : mHost->params)
			Globals()->SetParameter(p.id, float(p.def));

		// The components "(303-2)", "(808)" and "(909)" play one section whatever the note's
		// channel: GarageBand gives an instrument no choice of the MIDI channel.
		AudioComponentDescription d{};
		AudioComponentGetDescription(AudioComponentInstanceGetComponent(ci), &d);
		switch (d.componentSubType) {
		case 'Orb2': mFixedChannel = 1; break;
		case 'Orb8': mFixedChannel = 2; break;
		case 'Orb9': mFixedChannel = 3; break;
		default: break;
		}

		Host::Callbacks c;
		c.edit = [this](V::ParamID id, double n) {
			Globals()->SetParameter(id, float(mHost->toPlain(id, n)));
			notify(id, kAudioUnitEvent_ParameterValueChange);
		};
		c.gesture = [this](V::ParamID id, bool begin) {
			notify(id, begin ? kAudioUnitEvent_BeginParameterChangeGesture
							 : kAudioUnitEvent_EndParameterChangeGesture);
		};
		c.restart = [this](int flags) {
			if (flags & V::kLatencyChanged)
				PropertyChanged(kAudioUnitProperty_Latency, kAudioUnitScope_Global, 0);
			if (flags & V::kParamValuesChanged) {
				pullParameters();
				notifyAll();
			}
		};
		mHost->setCallbacks(std::move(c));

		// Changes made while the host renders nothing still reach the plugin and its panel.
		mTimer = dispatch_source_create(
			DISPATCH_SOURCE_TYPE_TIMER, 0, 0, dispatch_get_main_queue());
		dispatch_source_set_timer(mTimer, DISPATCH_TIME_NOW, 50 * NSEC_PER_MSEC, 20 * NSEC_PER_MSEC);
		std::weak_ptr<Host> weak = mHost;
		dispatch_source_set_event_handler(mTimer, ^{
			if (auto h = weak.lock())
				h->flushIfIdle();
		});
		dispatch_resume(mTimer);
	}

	Steinberg::int16 channel(UInt8 ch) const
	{
		return Steinberg::int16(mFixedChannel >= 0 ? mFixedChannel : ch);
	}
	void control(UInt8 ch, int cc, double v, UInt32 frame)
	{
		const int c = channel(ch) & 15;
		if (mHost->ccValid[c][cc])
			mHost->pushParam(mHost->ccIds[c][cc], v, int(frame));
	}
	NSString* text(V::ParamID id, double n) const
	{
		V::String128 s{};
		mHost->controller->getParamStringByValue(id, n, s);
		NSUInteger len = 0;
		while (len < 127 && s[len])
			++len;
		return [NSString stringWithCharacters:reinterpret_cast<const unichar*>(s) length:len];
	}
	void pullParameters()
	{
		for (const auto& p : mHost->params)
			Globals()->SetParameter(p.id,
				float(mHost->toPlain(p.id, mHost->controller->getParamNormalized(p.id))));
	}
	void notify(V::ParamID id, AudioUnitEventType type)
	{
		AudioUnitEvent e{};
		e.mEventType = type;
		e.mArgument.mParameter = {GetComponentInstance(), id, kAudioUnitScope_Global, 0};
		AUEventListenerNotify(nullptr, nullptr, &e);
	}
	void notifyAll()
	{
		AudioUnitParameter p{
			GetComponentInstance(), kAUParameterListener_AnyParameter, kAudioUnitScope_Global, 0};
		AUParameterListenerNotify(nullptr, nullptr, &p);
	}
	V::ProcessContext transport(const AudioTimeStamp& ts) const
	{
		using C = V::ProcessContext;
		C c{};
		c.sampleRate = mRate;
		c.systemTime = Steinberg::int64(ts.mHostTime);
		Float64 beat = 0, tempo = 0;
		if (CallHostBeatAndTempo(&beat, &tempo) == noErr && tempo > 0) {
			c.state |= C::kTempoValid | C::kProjectTimeMusicValid;
			c.tempo = tempo;
			c.projectTimeMusic = beat;
		}
		UInt32 toBeat = 0, den = 0;
		Float32 num = 0;
		Float64 down = 0;
		if (CallHostMusicalTimeLocation(&toBeat, &num, &den, &down) == noErr && den > 0) {
			c.state |= C::kTimeSigValid | C::kBarPositionValid;
			c.timeSigNumerator = int(num);
			c.timeSigDenominator = int(den);
			c.barPositionMusic = down;
		}
		Boolean playing = false, changed = false, cycling = false;
		Float64 sample = 0, from = 0, to = 0;
		if (CallHostTransportState(&playing, &changed, &sample, &cycling, &from, &to) == noErr) {
			c.projectTimeSamples = Steinberg::int64(sample);
			if (playing)
				c.state |= C::kPlaying;
			if (cycling) {
				c.state |= C::kCycleActive | C::kCycleValid;
				c.cycleStartMusic = from;
				c.cycleEndMusic = to;
			}
		}
		return c;
	}

	std::shared_ptr<Host> mHost;
	dispatch_source_t mTimer = nullptr;
	double mRate = 44100;
	int mFixedChannel = -1;
};

AUSDK_COMPONENT_ENTRY(ausdk::AUMusicDeviceFactory, OpenRB338)
