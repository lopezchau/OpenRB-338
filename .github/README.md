# OpenRB-338 on the M-VAVE FM-1

An unofficial port of **[OpenRB-338](https://github.com/pingw33n/OpenRB-338)**, created by
**[pingw33n](https://github.com/pingw33n)**, to the M-VAVE FM-1 pocket synth. It runs as a standalone firmware: two 303s,
an 808 and a 909, with PCF filter, delay, distortion and compressor.

![The firmware running in the emulator](../fm1/screen.png)

> **Looking for OpenRB-338 itself?** For the macOS, Windows and Linux app, the plugin or the web version, go to the
> **[original project](https://github.com/pingw33n/OpenRB-338)** or its [website](https://pingw33n.github.io/OpenRB-338/).

**Status:** experimental. Tested only in an emulator, never on a real FM-1. No pattern saving, song mode or MIDI yet.

- [About the port, and how to build it](../fm1/README.md)
- [Quick guide: controls and installation](../fm1/GUIDE.md)

## Credits
The engine, the reverse engineering of ReBirth and the format documentation are the work of
**[pingw33n](https://github.com/pingw33n)** and the
[OpenRB-338 contributors](https://github.com/pingw33n/OpenRB-338/graphs/contributors). Without that work this port would
not exist.

What this fork adds is the adaptation to the FM-1, in the [`fm1`](../fm1) folder: a reduced version of the engine that
fits the device, the controls and screen, and the emulator tests. Because of that reduction it does not sound identical
to OpenRB-338, which is built to match ReBirth exactly. Any fault in this port comes from the adaptation, not from their
work: please do not report its problems to the original project.

It also relies on:
- [fm1-rust](https://github.com/fm1-rust/fm1-rust): Rust support for the FM-1 hardware.
- [fm1-emu](https://github.com/joakimeriksson/fm1-emu) by Joakim Eriksson: the emulator used for all the tests.
- [pi32v2-rust](https://github.com/jvitkauskas/pi32v2-rust), [pi32v2-llvm](https://github.com/jvitkauskas/pi32v2-llvm),
  [M-Bootloader](https://github.com/jvitkauskas/m-bootloader) and [M-Flasher](https://github.com/jvitkauskas/m-flasher)
  by jvitkauskas: the compilers, and the tools to install firmware.

ReBirth RB-338 was created by Propellerhead Software (now Reason Studios) and is their trademark.

This is independent work. It is not affiliated with or endorsed by the OpenRB-338 authors, Reason Studios or M-VAVE.

## License
[GPL-3.0-only](../LICENSE), the same as OpenRB-338. Copyright (C) 2026 the OpenRB-338 authors; changes for the FM-1 by
the author of this fork. The rest of the repository is the original project's code, unchanged, with its own
[README](../README.md).
