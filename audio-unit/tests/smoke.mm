// Hosts the registered Audio Unit: sound, buses, state, host sync and the editor.
// SPDX-License-Identifier: GPL-3.0-only
#import <AppKit/AppKit.h>
#import <AudioToolbox/AUCocoaUIView.h>
#import <AudioToolbox/AudioToolbox.h>
#include <cmath>
#include <map>
#include <vector>
#define OK(x) do { OSStatus e_ = (x); if (e_) { printf("FAILED %s = %d (line %d)\n", #x, int(e_), __LINE__); exit(1); } } while (0)
static bool gPlaying = false; static double gBeat = 0;
static OSStatus beatProc(void*, Float64* b, Float64* t) { if (b) *b = gBeat; if (t) *t = 125; return noErr; }
static OSStatus transProc(void*, Boolean* p, Boolean* c, Float64* s, Boolean* cy, Float64* a, Float64* z)
{ if (p) *p = gPlaying; if (c) *c = false; if (s) *s = gBeat * 60 / 125 * 44100; if (cy) *cy = false; if (a) *a = 0; if (z) *z = 0; return noErr; }
struct AU {
	AudioUnit u; double t = 0; UInt32 buses = 0;
	explicit AU(OSType sub, double rate = 44100) {
		AudioComponentDescription d{'aumu', sub, 'Orbs', 0, 0};
		AudioComponent c = AudioComponentFindNext(nullptr, &d);
		if (!c) { printf("FAILED: not registered\n"); exit(1); }
		OK(AudioComponentInstanceNew(c, &u));
		UInt32 n = 4; OK(AudioUnitGetProperty(u, kAudioUnitProperty_ElementCount, kAudioUnitScope_Output, 0, &buses, &n));
		AudioStreamBasicDescription f{rate, kAudioFormatLinearPCM, UInt32(kAudioFormatFlagsNativeFloatPacked) | UInt32(kAudioFormatFlagIsNonInterleaved), 4, 1, 4, 2, 32, 0};
		for (UInt32 i = 0; i < buses; ++i) OK(AudioUnitSetProperty(u, kAudioUnitProperty_StreamFormat, kAudioUnitScope_Output, i, &f, sizeof f));
		HostCallbackInfo h{}; h.beatAndTempoProc = beatProc; h.transportStateProc = transProc;
		OK(AudioUnitSetProperty(u, kAudioUnitProperty_HostCallbacks, kAudioUnitScope_Global, 0, &h, sizeof h));
		OK(AudioUnitInitialize(u));
	}
	~AU() { AudioComponentInstanceDispose(u); }
	std::map<int, float> peaks(int blocks, std::vector<int> which) {
		std::map<int, float> pk; std::vector<float> l(512), r(512);
		for (int b = 0; b < blocks; ++b) {
			for (int bus : which) {
				struct { AudioBufferList l; AudioBuffer more; } a; a.l.mNumberBuffers = 2;
				a.l.mBuffers[0] = {1, 2048, l.data()}; a.l.mBuffers[1] = {1, 2048, r.data()};
				AudioTimeStamp ts{}; ts.mSampleTime = t; ts.mFlags = kAudioTimeStampSampleTimeValid;
				AudioUnitRenderActionFlags fl = 0; OK(AudioUnitRender(u, &fl, &ts, bus, 512, &a.l));
				for (int i = 0; i < 512; ++i) pk[bus] = std::max(pk[bus], std::max(fabsf(l[i]), fabsf(r[i])));
			}
			t += 512; if (gPlaying) gBeat += 512 / 44100.0 * 125 / 60;
		}
		return pk;
	}
};
static int fails = 0; static double gDragged = 0;
static void check(bool ok, const char* what, double v = 0) { printf("%s %s (%.4f)\n", ok ? "ok   " : "FAILED", what, v); fails += !ok; }
int main(int argc, char** argv) { @autoreleasepool {
	[NSApplication sharedApplication]; [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory]; [NSApp finishLaunching];
	{
		AU a('Or38'); printf("buses %u\n", a.buses);
		check(a.peaks(20, {0})[0] == 0, "silent without notes");
		const char* names[] = {"303-1", "303-2", "808", "909"};
		for (int ch = 0; ch < 4; ++ch) {
			OK(MusicDeviceMIDIEvent(a.u, 0x90 | ch, 36, 100, 0));
			auto p = a.peaks(40, {0, 1, 2, 3, 4});
			OK(MusicDeviceMIDIEvent(a.u, 0x80 | ch, 36, 0, 0)); 
			char s[80]; snprintf(s, 80, "note on channel %d: Mix", ch + 1); check(p[0] > .05, s, p[0]);
			snprintf(s, 80, "  output %s", names[ch]); check(p[ch + 1] > .05, s, p[ch + 1]);
			a.peaks(200, {0});
		}
		UInt32 sz = 0; OK(AudioUnitGetPropertyInfo(a.u, kAudioUnitProperty_ParameterList, 0, 0, &sz, nullptr));
		std::vector<AudioUnitParameterID> ids(sz / 4); OK(AudioUnitGetProperty(a.u, kAudioUnitProperty_ParameterList, 0, 0, ids.data(), &sz));
		check(ids.size() == 119, "visible parameters", ids.size());
		AudioUnitParameterID cut = 0, level = 0;
		for (auto id : ids) { AudioUnitParameterInfo i{}; UInt32 n = sizeof i; OK(AudioUnitGetProperty(a.u, kAudioUnitProperty_ParameterInfo, 0, id, &i, &n));
			NSString* nm = (__bridge NSString*)i.cfNameString; if ([nm isEqual:@"303-1 Cutoff"]) cut = id; if ([nm containsString:@"Master"] && !level) { level = id; printf("master: %s\n", nm.UTF8String); } }
		check(cut != 0, "303-1 Cutoff exists");
		OK(AudioUnitSetParameter(a.u, cut, 0, 0, 101, 0)); a.peaks(4, {0});
		CFPropertyListRef st = nullptr; UInt32 n = sizeof st; OK(AudioUnitGetProperty(a.u, kAudioUnitProperty_ClassInfo, 0, 0, &st, &n));
		{ AU b('Or38'); OK(AudioUnitSetProperty(b.u, kAudioUnitProperty_ClassInfo, 0, 0, &st, sizeof st)); float v = 0; OK(AudioUnitGetParameter(b.u, cut, 0, 0, &v)); check(v == 101, "the state restores Cutoff", v); }
		// Latch: a 909 bass drum on each quarter must fall on the host's beat (125 BPM: 21168 frames)
		NSString* K = @"OpenRB-338 VST3 state";
		NSMutableDictionary* d = [(__bridge NSDictionary*)st mutableCopy];
		NSMutableDictionary* js = [NSJSONSerialization JSONObjectWithData:d[K] options:NSJSONReadingMutableContainers error:nil];
		NSMutableDictionary* orb = [NSJSONSerialization JSONObjectWithData:[js[@"fields"][@"orb"] dataUsingEncoding:NSUTF8StringEncoding] options:NSJSONReadingMutableContainers error:nil];
		check([orb[@"mode"] isEqual:@"note"], "starts in Note mode");
		orb[@"mode"] = @"latch";
		NSMutableData* pat = [[NSMutableData alloc] initWithBase64EncodedString:orb[@"patterns"][3] options:0];
		for (int step = 0; step < 16; step += 4) ((UInt8*)pat.mutableBytes)[2 + 12 * step + 1] = 1;
		orb[@"patterns"][3] = [pat base64EncodedStringWithOptions:0];
		js[@"fields"][@"orb"] = [[NSString alloc] initWithData:[NSJSONSerialization dataWithJSONObject:orb options:0 error:nil] encoding:NSUTF8StringEncoding];
		d[K] = [NSJSONSerialization dataWithJSONObject:js options:0 error:nil]; CFPropertyListRef pl = (__bridge CFPropertyListRef)d;
		{ AU b('Or38'); OK(AudioUnitSetProperty(b.u, kAudioUnitProperty_ClassInfo, 0, 0, &pl, sizeof pl));
		  check(b.peaks(50, {4})[4] == 0, "Latch: silent with the host stopped");
		  gPlaying = true; gBeat = 0; std::vector<int> on; std::vector<float> envs; float env = 0; const double t0 = b.t;
		  while (b.t - t0 < 100000) { std::vector<float> l(512), r(512); struct { AudioBufferList l; AudioBuffer more; } x; x.l.mNumberBuffers = 2; x.l.mBuffers[0] = {1, 2048, l.data()}; x.l.mBuffers[1] = {1, 2048, r.data()};
			AudioTimeStamp ts{}; ts.mSampleTime = b.t; ts.mFlags = kAudioTimeStampSampleTimeValid; AudioUnitRenderActionFlags fl = 0; OK(AudioUnitRender(b.u, &fl, &ts, 4, 512, &x.l));
			for (int i = 0; i < 512; ++i) { float v = fabsf(l[i]); env = std::max(v, env * .9998f); envs.push_back(env); int k = int(envs.size()) - 1; float was = k >= 200 ? envs[k - 200] : 0; if (v > .1f && v > 1.6f * was && (on.empty() || k - on.back() > 6000)) on.push_back(k); }
			b.t += 512; gBeat += 512 / 44100.0 * 125 / 60; }
		  printf("hits at:"); for (int o : on) printf(" %d", o); printf("\n");
		  bool ok = true; for (int i = 0; i < 5; ++i) { bool hit = false; for (int o : on) hit |= abs(o - i * 21168 - 64) < 140; ok &= hit; }
		  check(ok, "Latch: follows the host's beat", on.size()); gPlaying = false; gBeat = 0; }
	}
	{ AU b('Orb8', 48000); OK(MusicDeviceMIDIEvent(b.u, 0x90, 36, 110, 0)); auto p = b.peaks(40, {0, 1, 3}); check(p[3] > .05 && p[1] == 0, "808 variant: channel 1 plays the 808, 48 kHz", p[3]);
	  Float64 lat = 0; UInt32 n = 8; OK(AudioUnitGetProperty(b.u, kAudioUnitProperty_Latency, 0, 0, &lat, &n)); check(fabs(lat * 48000 - 105) < .01, "latency 105 at 48 kHz", lat * 48000); }
	{ // the editor
		AU a('Or38'); AudioUnitCocoaViewInfo i{}; UInt32 n = sizeof i; OK(AudioUnitGetProperty(a.u, kAudioUnitProperty_CocoaUI, 0, 0, &i, &n));
		NSBundle* bu = [NSBundle bundleWithURL:(__bridge NSURL*)i.mCocoaAUViewBundleLocation]; id<AUCocoaUIBase> f = [[bu classNamed:(__bridge NSString*)i.mCocoaAUViewClass[0]] new];
		for (int round = 0; round < 2; ++round) {
			NSView* v = [f uiViewForAudioUnit:a.u withSize:NSZeroSize]; check(v != nil, "view created", v.frame.size.width);
			NSWindow* w = [[NSWindow alloc] initWithContentRect:v.frame styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO]; w.releasedWhenClosed = NO;
			[w.contentView addSubview:v]; w.level = NSFloatingWindowLevel; [w center]; [w orderFrontRegardless]; [NSApp activateIgnoringOtherApps:YES];
			for (int k = 0; k < 50; ++k) { while (NSEvent* e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:[NSDate dateWithTimeIntervalSinceNow:.05] inMode:NSDefaultRunLoopMode dequeue:YES]) [NSApp sendEvent:e]; a.peaks(2, {0}); }
			check(v.subviews.count > 0, "panel attached", v.subviews.count);
			if (argc > 1 && round == 0) { NSTask* t = [NSTask new]; t.executableURL = [NSURL fileURLWithPath:@"/usr/sbin/screencapture"]; t.arguments = @[@"-x", @"-o", [NSString stringWithFormat:@"-l%ld", (long)w.windowNumber], @(argv[1])]; [t launchAndReturnError:nil]; [t waitUntilExit]; }
			check(NSEqualSizes(v.subviews.firstObject.frame.size, v.frame.size), "the panel fills the view", v.subviews.firstObject.frame.size.height);
			if (argc > 2 && round == 0) { // drags the resize grip 50 points outwards
				NSSize was = v.frame.size; [w setContentSize:NSMakeSize(was.width + 200, was.height + 200)]; [v setFrameOrigin:NSMakePoint(0, 200)]; const double top = 200 + was.height;
				// as a DAW does: the top edge stays while the view grows
				id obs = [NSNotificationCenter.defaultCenter addObserverForName:NSViewFrameDidChangeNotification object:v queue:nil usingBlock:^(NSNotification*) { double y = top - v.frame.size.height; if (fabs(v.frame.origin.y - y) > .5) [v setFrameOrigin:NSMakePoint(0, y)]; }];
				auto pump = [&] { for (int k = 0; k < 8; ++k) { while (NSEvent* e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:[NSDate dateWithTimeIntervalSinceNow:.02] inMode:NSDefaultRunLoopMode dequeue:YES]) [NSApp sendEvent:e]; } };
				auto mouse = [&](NSEventType t, double d) { NSPoint q = NSMakePoint(was.width - 26 + d, 205 - d); [w sendEvent:[NSEvent mouseEventWithType:t location:q modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:w.windowNumber context:nil eventNumber:0 clickCount:1 pressure:1]]; pump(); };
				pump(); NSView* in = v.subviews.firstObject; NSEvent* mv = [NSEvent mouseEventWithType:NSEventTypeMouseMoved location:NSMakePoint(was.width - 26, 205) modifierFlags:0 timestamp:0 windowNumber:w.windowNumber context:nil eventNumber:0 clickCount:0 pressure:0]; [in mouseMoved:mv]; pump();
				mouse(NSEventTypeLeftMouseDown, 0); for (int d = 10; d <= 50; d += 10) mouse(NSEventTypeLeftMouseDragged, d); mouse(NSEventTypeLeftMouseUp, 50);
				printf("grip: %.0fx%.0f -> %.0fx%.0f\n", was.width, was.height, v.frame.size.width, v.frame.size.height);
				check(fabs(v.frame.size.width - was.width - 50) < 25, "the grip follows the mouse (50 points)", v.frame.size.width - was.width); [NSNotificationCenter.defaultCenter removeObserver:obs]; printf("screen: %.0fx%.0f\n", NSScreen.mainScreen.visibleFrame.size.width, NSScreen.mainScreen.visibleFrame.size.height); gDragged = v.frame.size.width;
			} else if (gDragged) check(v.frame.size.width <= gDragged + 1 && (fabs(v.frame.size.width - gDragged) < 1 || fabs(v.frame.size.height - (NSScreen.mainScreen.visibleFrame.size.height - 90)) < 2), "reopens at the chosen size or the screen's maximum", v.frame.size.width);
			[v removeFromSuperview]; [w close];
		}
	}
	printf("%s\n", fails ? "FAILURES" : "ALL OK"); return fails != 0;
} }
