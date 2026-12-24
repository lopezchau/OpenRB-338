// SPDX-License-Identifier: GPL-3.0-only
#include "vst3host.h"
#include "pluginterfaces/vst/ivstmidicontrollers.h"
#include <algorithm>
#include <cstring>
#include <dlfcn.h>
#include <mach/mach_time.h>

namespace Steinberg {
DEF_CLASS_IID(IPlugView)
DEF_CLASS_IID(IPlugFrame)
namespace Vst {
DEF_CLASS_IID(IComponent)
DEF_CLASS_IID(IAudioProcessor)
DEF_CLASS_IID(IEditController)
DEF_CLASS_IID(IComponentHandler)
DEF_CLASS_IID(IMidiMapping)
DEF_CLASS_IID(IEventList)
DEF_CLASS_IID(IParameterChanges)
DEF_CLASS_IID(IParamValueQueue)
} // namespace Vst
} // namespace Steinberg

namespace orb {
namespace {
constexpr int32 kHidden = 1 << 4;

// The class id of the instrument (crates/orb-plugin/src/lib.rs, VST3_CLASS_ID).
IPluginFactory* loadFactory()
{
	static IPluginFactory* factory = [] () -> IPluginFactory* {
		Dl_info info{};
		if (!dladdr(reinterpret_cast<const void*>(&loadFactory), &info) || !info.dli_fname)
			return nullptr;
		std::string path = info.dli_fname; // X.component/Contents/MacOS/X
		for (int i = 0; i < 2; ++i) {
			const auto cut = path.rfind('/');
			if (cut == std::string::npos)
				return nullptr;
			path.resize(cut);
		}
		path += "/PlugIns/OpenRB-338.vst3";
		CFURLRef url = CFURLCreateFromFileSystemRepresentation(
			nullptr, reinterpret_cast<const UInt8*>(path.data()), CFIndex(path.size()), true);
		if (!url)
			return nullptr;
		CFBundleRef bundle = CFBundleCreate(nullptr, url); // kept for the process's life
		CFRelease(url);
		if (!bundle || !CFBundleLoadExecutable(bundle))
			return nullptr;
		using Entry = bool (*)(CFBundleRef);
		using GetFactory = IPluginFactory* (*)();
		auto entry = reinterpret_cast<Entry>(
			CFBundleGetFunctionPointerForName(bundle, CFSTR("bundleEntry")));
		auto get = reinterpret_cast<GetFactory>(
			CFBundleGetFunctionPointerForName(bundle, CFSTR("GetPluginFactory")));
		if (!get || (entry && !entry(bundle)))
			return nullptr;
		return get();
	}();
	return factory;
}

// Objects the plugin only borrows: no counting.
#define ORB_BORROWED(Iface)                                                         \
	tresult PLUGIN_API queryInterface(const TUID iid, void** obj) override          \
	{                                                                               \
		if (FUnknownPrivate::iidEqual(iid, Iface::iid) ||                           \
			FUnknownPrivate::iidEqual(iid, FUnknown::iid)) {                        \
			*obj = this;                                                            \
			return kResultOk;                                                       \
		}                                                                           \
		*obj = nullptr;                                                             \
		return kNoInterface;                                                        \
	}                                                                               \
	uint32 PLUGIN_API addRef() override { return 1000; }                            \
	uint32 PLUGIN_API release() override { return 1000; }

struct PointQueue final : IParamValueQueue {
	const ParamPoint* p = nullptr;
	ORB_BORROWED(IParamValueQueue)
	ParamID PLUGIN_API getParameterId() override { return p->id; }
	int32 PLUGIN_API getPointCount() override { return 1; }
	tresult PLUGIN_API getPoint(int32 i, int32& offset, ParamValue& value) override
	{
		if (i != 0)
			return kInvalidArgument;
		offset = p->offset;
		value = p->value;
		return kResultOk;
	}
	tresult PLUGIN_API addPoint(int32, ParamValue, int32&) override { return kResultFalse; }
};

struct Events final : IEventList {
	std::vector<Event>* list = nullptr;
	ORB_BORROWED(IEventList)
	int32 PLUGIN_API getEventCount() override { return list ? int32(list->size()) : 0; }
	tresult PLUGIN_API getEvent(int32 i, Event& e) override
	{
		if (!list || i < 0 || size_t(i) >= list->size())
			return kInvalidArgument;
		e = (*list)[size_t(i)];
		return kResultOk;
	}
	tresult PLUGIN_API addEvent(Event&) override { return kResultOk; } // no MIDI output
};

struct Stream final : IBStream {
	std::vector<char> data;
	int64 pos = 0;
	ORB_BORROWED(IBStream)
	tresult PLUGIN_API read(void* b, int32 n, int32* done) override
	{
		const int64 k = std::clamp<int64>(int64(data.size()) - pos, 0, std::max(n, 0));
		std::memcpy(b, data.data() + pos, size_t(k));
		pos += k;
		if (done)
			*done = int32(k);
		return kResultOk;
	}
	tresult PLUGIN_API write(void* b, int32 n, int32* done) override
	{
		if (n < 0)
			return kInvalidArgument;
		if (size_t(pos + n) > data.size())
			data.resize(size_t(pos + n));
		std::memcpy(data.data() + pos, b, size_t(n));
		pos += n;
		if (done)
			*done = n;
		return kResultOk;
	}
	tresult PLUGIN_API seek(int64 p, int32 mode, int64* result) override
	{
		const int64 base = mode == kIBSeekSet ? 0 : mode == kIBSeekCur ? pos : int64(data.size());
		if (base + p < 0 || base + p > int64(data.size()))
			return kInvalidArgument;
		pos = base + p;
		if (result)
			*result = pos;
		return kResultOk;
	}
	tresult PLUGIN_API tell(int64* p) override
	{
		*p = pos;
		return kResultOk;
	}
};

std::string utf8(const TChar* s)
{
	CFIndex n = 0;
	while (s[n])
		++n;
	CFStringRef c = CFStringCreateWithCharacters(nullptr, reinterpret_cast<const UniChar*>(s), n);
	char buf[512] = "";
	CFStringGetCString(c, buf, sizeof buf, kCFStringEncodingUTF8);
	CFRelease(c);
	return buf;
}

CFStringRef cfString(const TChar* s)
{
	return CFStringCreateWithCString(nullptr, utf8(s).c_str(), kCFStringEncodingUTF8);
}

double secondsSince(uint64_t t)
{
	static const mach_timebase_info_data_t tb = [] {
		mach_timebase_info_data_t t{};
		mach_timebase_info(&t);
		return t;
	}();
	return double(mach_absolute_time() - t) * tb.numer / tb.denom * 1e-9;
}
} // namespace

struct Host::Handler final : IComponentHandler {
	Host* host;
	explicit Handler(Host* h) : host(h) {}
	ORB_BORROWED(IComponentHandler)
	tresult PLUGIN_API beginEdit(ParamID id) override { return gesture(id, true); }
	tresult PLUGIN_API endEdit(ParamID id) override { return gesture(id, false); }
	tresult PLUGIN_API performEdit(ParamID id, ParamValue v) override
	{
		// While it is processing, the plugin applies the change only once it comes back
		// through process().
		if (host->processing_)
			host->pushParam(id, v, 0);
		host->withCallbacks([&](Callbacks& c) {
			if (c.edit)
				c.edit(id, v);
		});
		return kResultOk;
	}
	tresult PLUGIN_API restartComponent(int32 flags) override
	{
		host->withCallbacks([&](Callbacks& c) {
			if (c.restart)
				c.restart(flags);
		});
		return kResultOk;
	}
	tresult gesture(ParamID id, bool begin)
	{
		host->withCallbacks([&](Callbacks& c) {
			if (c.gesture)
				c.gesture(id, begin);
		});
		return kResultOk;
	}
};

struct Host::Changes final : IParameterChanges {
	std::vector<PointQueue> queues{kMaxPending};
	int32 count = 0;
	ORB_BORROWED(IParameterChanges)
	int32 PLUGIN_API getParameterCount() override { return count; }
	IParamValueQueue* PLUGIN_API getParameterData(int32 i) override
	{
		return i >= 0 && i < count ? &queues[size_t(i)] : nullptr;
	}
	IParamValueQueue* PLUGIN_API addParameterData(const ParamID&, int32&) override
	{
		return nullptr;
	}
};

std::shared_ptr<Host> Host::create()
{
	static std::mutex creating; // one instance at a time, as on a host's main thread
	std::lock_guard lock(creating);
	std::shared_ptr<Host> h(new Host);
	return h->init() ? h : nullptr;
}

bool Host::init()
{
	IPluginFactory* factory = loadFactory();
	if (!factory)
		return false;
	for (int32 i = 0; i < factory->countClasses() && !component; ++i) {
		PClassInfo ci{};
		if (factory->getClassInfo(i, &ci) == kResultOk &&
			std::strcmp(ci.category, kVstAudioEffectClass) == 0 &&
			std::strcmp(ci.name, "OpenRB-338") == 0)
			factory->createInstance(ci.cid, IComponent::iid, reinterpret_cast<void**>(&component));
	}
	if (!component || component->initialize(nullptr) != kResultOk)
		return false;
	component->queryInterface(IAudioProcessor::iid, reinterpret_cast<void**>(&processor));
	component->queryInterface(IEditController::iid, reinterpret_cast<void**>(&controller));
	if (!processor || !controller)
		return false;

	handler_ = new Handler(this);
	changes_ = new Changes;
	controller->setComponentHandler(handler_);
	pendingParams_.reserve(kMaxPending);
	nowParams_.reserve(kMaxPending);
	pendingEvents_.reserve(kMaxPending);
	nowEvents_.reserve(kMaxPending);

	const int32 buses = std::min<int32>(component->getBusCount(kAudio, kOutput), kMaxBuses);
	for (int32 i = 0; i < buses; ++i) {
		BusInfo bi{};
		if (component->getBusInfo(kAudio, kOutput, i, bi) != kResultOk || bi.channelCount != 2)
			return false;
		busNames.push_back(utf8(bi.name));
	}

	// The panel's controls. The 2080 hidden parameters after them only carry MIDI control
	// changes into the plugin and must not show up in Logic.
	for (int32 i = 0; i < controller->getParameterCount(); ++i) {
		ParameterInfo pi{};
		if (controller->getParameterInfo(i, pi) != kResultOk || (pi.flags & kHidden))
			continue;
		index_[pi.id] = params.size();
		params.push_back({pi.id, cfString(pi.title), controller->normalizedParamToPlain(pi.id, 0),
			controller->normalizedParamToPlain(pi.id, 1),
			controller->normalizedParamToPlain(pi.id, pi.defaultNormalizedValue), pi.stepCount});
	}

	IMidiMapping* map = nullptr;
	if (controller->queryInterface(IMidiMapping::iid, reinterpret_cast<void**>(&map)) == kResultOk) {
		for (int16 ch = 0; ch < 16; ++ch)
			for (int16 cc = 0; cc < 130; ++cc)
				ccValid[ch][cc] =
					map->getMidiControllerAssignment(0, ch, cc, ccIds[ch][cc]) == kResultOk;
		map->release();
	}
	return !busNames.empty() && !params.empty();
}

Host::~Host()
{
	deactivate();
	if (controller) {
		controller->setComponentHandler(nullptr);
		controller->release();
	}
	if (processor)
		processor->release();
	if (component) {
		component->terminate();
		component->release();
	}
	for (auto& p : params)
		CFRelease(p.name);
	delete handler_;
	delete changes_;
}

void Host::setCallbacks(Callbacks c)
{
	std::lock_guard lock(callbackLock_);
	callbacks_ = std::move(c);
}

void Host::withCallbacks(const std::function<void(Callbacks&)>& f)
{
	std::lock_guard lock(callbackLock_);
	f(callbacks_);
}

bool Host::activate(double rate, int32 maxFrames)
{
	deactivate();
	std::lock_guard lock(run_);
	ProcessSetup setup{kRealtime, kSample32, maxFrames, rate};
	if (processor->setupProcessing(setup) != kResultOk || component->setActive(true) != kResultOk)
		return false;
	processor->setProcessing(true);
	rate_ = rate;
	active_ = true;
	processing_ = true;
	return true;
}

void Host::deactivate()
{
	std::lock_guard lock(run_);
	if (!active_)
		return;
	ProcessContext ctx{};
	ctx.sampleRate = rate_;
	processLocked(0, nullptr, 0, ctx); // no queued change is lost
	processor->setProcessing(false);
	component->setActive(false);
	active_ = false;
	processing_ = false;
	clearPending();
}

bool Host::process(int32 frames, float* (*channels)[2], int buses, ProcessContext& ctx)
{
	std::unique_lock lock(run_, std::try_to_lock);
	if (!lock || !active_)
		return false;
	lastRender_ = mach_absolute_time();
	return processLocked(frames, channels, buses, ctx);
}

bool Host::processLocked(int32 frames, float* (*channels)[2], int buses, ProcessContext& ctx)
{
	os_unfair_lock_lock(&pendingLock_);
	std::swap(pendingParams_, nowParams_);
	std::swap(pendingEvents_, nowEvents_);
	os_unfair_lock_unlock(&pendingLock_);

	for (size_t i = 0; i < nowParams_.size(); ++i)
		changes_->queues[i].p = &nowParams_[i];
	changes_->count = int32(nowParams_.size());
	Events in, out;
	in.list = &nowEvents_;

	AudioBusBuffers bus[kMaxBuses];
	for (int i = 0; i < buses; ++i) {
		bus[i].numChannels = 2;
		bus[i].silenceFlags = 0;
		bus[i].channelBuffers32 = channels[i];
	}
	ProcessData data;
	data.processMode = kRealtime;
	data.symbolicSampleSize = kSample32;
	data.numSamples = frames;
	data.numOutputs = buses;
	data.outputs = buses ? bus : nullptr;
	data.inputParameterChanges = changes_;
	data.inputEvents = &in;
	data.outputEvents = &out;
	data.processContext = &ctx;
	const bool ok = processor->process(data) == kResultOk;
	nowParams_.clear();
	nowEvents_.clear();
	return ok;
}

void Host::flushIfIdle()
{
	if (!processing_ || secondsSince(lastRender_) < 0.25)
		return;
	os_unfair_lock_lock(&pendingLock_);
	const bool any = !pendingParams_.empty();
	os_unfair_lock_unlock(&pendingLock_);
	if (!any)
		return;
	std::unique_lock lock(run_, std::try_to_lock);
	if (!lock || !active_)
		return;
	ProcessContext ctx{};
	ctx.sampleRate = rate_;
	processLocked(0, nullptr, 0, ctx);
}

void Host::pushParam(ParamID id, double normalized, int32 offset)
{
	if (!processing_) {
		controller->setParamNormalized(id, normalized);
		return;
	}
	os_unfair_lock_lock(&pendingLock_);
	if (pendingParams_.size() < kMaxPending)
		pendingParams_.push_back({id, offset, normalized});
	os_unfair_lock_unlock(&pendingLock_);
}

void Host::pushEvent(const Event& e)
{
	os_unfair_lock_lock(&pendingLock_);
	if (pendingEvents_.size() < kMaxPending)
		pendingEvents_.push_back(e);
	os_unfair_lock_unlock(&pendingLock_);
}

void Host::clearPending()
{
	os_unfair_lock_lock(&pendingLock_);
	pendingParams_.clear();
	pendingEvents_.clear();
	os_unfair_lock_unlock(&pendingLock_);
}

bool Host::getState(std::vector<char>& out)
{
	flushIfIdle();
	Stream s;
	if (component->getState(&s) != kResultOk)
		return false;
	out = std::move(s.data);
	return true;
}

bool Host::setState(const void* data, size_t size)
{
	Stream s;
	s.data.assign(static_cast<const char*>(data), static_cast<const char*>(data) + size);
	clearPending();
	return component->setState(&s) == kResultOk;
}

const Param* Host::find(ParamID id) const
{
	const auto it = index_.find(id);
	return it == index_.end() ? nullptr : &params[it->second];
}

double Host::toPlain(ParamID id, double n) const { return controller->normalizedParamToPlain(id, n); }
double Host::toNormalized(ParamID id, double p) const
{
	return controller->plainParamToNormalized(id, p);
}
} // namespace orb
