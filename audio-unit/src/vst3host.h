// OpenRB-338 AU: hosts the official OpenRB-338.vst3 (nice-plug) inside an AUv2.
// SPDX-License-Identifier: GPL-3.0-only
#pragma once
#include "pluginterfaces/base/funknown.h"
#include "pluginterfaces/base/ibstream.h"
#include "pluginterfaces/base/ipluginbase.h"
#include "pluginterfaces/gui/iplugview.h"
#include "pluginterfaces/vst/ivstaudioprocessor.h"
#include "pluginterfaces/vst/ivstcomponent.h"
#include "pluginterfaces/vst/ivsteditcontroller.h"
#include "pluginterfaces/vst/ivstevents.h"
#include "pluginterfaces/vst/ivstparameterchanges.h"
#include "pluginterfaces/vst/ivstprocesscontext.h"
#include <CoreFoundation/CoreFoundation.h>
#include <atomic>
#include <functional>
#include <memory>
#include <mutex>
#include <os/lock.h>
#include <string>
#include <unordered_map>
#include <vector>

namespace orb {
using namespace Steinberg;
using namespace Steinberg::Vst;

// The Mix, four devices and 22 drums. nice-plug 0.4.2 skips the whole call when any
// output bus has no buffer, so all of them always get one.
constexpr int kMaxBuses = 32;
constexpr size_t kMaxPending = 4096;

struct Param {
	ParamID id;
	CFStringRef name;
	double min, max, def; // plain values, as the panel shows them (0..127, ...)
	int32 steps;
};

struct ParamPoint {
	ParamID id;
	int32 offset;
	double value;
};

// One VST3 instance. Shared by the audio unit and its view: a host may release either first.
class Host {
public:
	static std::shared_ptr<Host> create();
	~Host();

	// What the plugin tells its host; set by the audio unit, cleared when it goes away.
	struct Callbacks {
		std::function<void(ParamID, double)> edit;
		std::function<void(ParamID, bool)> gesture;
		std::function<void(int32)> restart;
	};
	void setCallbacks(Callbacks c);
	void withCallbacks(const std::function<void(Callbacks&)>& f);

	bool activate(double rate, int32 maxFrames);
	void deactivate();
	bool process(int32 frames, float* (*channels)[2], int buses, ProcessContext& ctx);
	// Hands queued parameter changes over when the host is not rendering.
	void flushIfIdle();

	void pushParam(ParamID id, double normalized, int32 offset);
	void pushEvent(const Event& e);
	void clearPending();

	bool getState(std::vector<char>& out);
	bool setState(const void* data, size_t size);

	const Param* find(ParamID id) const;
	double toPlain(ParamID id, double n) const;
	double toNormalized(ParamID id, double p) const;

	IComponent* component = nullptr;
	IAudioProcessor* processor = nullptr;
	IEditController* controller = nullptr;
	std::vector<Param> params;
	std::vector<std::string> busNames;
	ParamID ccIds[16][130]{};
	bool ccValid[16][130]{};

private:
	Host() = default;
	bool init();
	bool processLocked(int32 frames, float* (*channels)[2], int buses, ProcessContext& ctx);

	std::unordered_map<ParamID, size_t> index_;
	std::mutex run_; // held around activation and process
	bool active_ = false;
	std::atomic<bool> processing_{false};
	std::atomic<uint64_t> lastRender_{0};
	double rate_ = 44100;

	os_unfair_lock pendingLock_ = OS_UNFAIR_LOCK_INIT;
	std::vector<ParamPoint> pendingParams_, nowParams_;
	std::vector<Event> pendingEvents_, nowEvents_;

	std::recursive_mutex callbackLock_;
	Callbacks callbacks_;
	struct Handler;
	Handler* handler_ = nullptr;
	struct Changes;
	Changes* changes_ = nullptr;
};
} // namespace orb
