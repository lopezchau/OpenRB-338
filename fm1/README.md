# OpenRB-338 for the M-VAVE FM-1

An unofficial port of the OpenRB-338 engine to the M-VAVE FM-1 synth, as a standalone firmware: two 303s, an 808 and
a 909, with PCF filter, delay, distortion and compressor.

![The firmware running in the emulator](screen.png)

**Status:** tested only in the [fm1-emu](https://github.com/joakimeriksson/fm1-emu) emulator, never on a real FM-1.
There is no pattern saving, song mode or MIDI yet, and no binaries are published.

## Credits
This is a derivative of [OpenRB-338](https://github.com/pingw33n/OpenRB-338) (commit 9baaccd), GPL-3.0-only.
The engine, the reverse engineering of ReBirth and the format documentation are the work of
**[pingw33n](https://github.com/pingw33n)** and the
[OpenRB-338 contributors](https://github.com/pingw33n/OpenRB-338/graphs/contributors). Without that work this port would
not exist.

`crates/orb-engine`, `crates/rbs` and `crates/rbm` are modified copies (December 2026) of the original project's crates.
The engine was moved to `no_std` and `f32`, with smaller tables and 4-bit samples, so it does **not** sound identical to
OpenRB-338. Apart from the fork's front page, everything added is in this folder. This is independent work, not endorsed
by the OpenRB-338 authors or by M-VAVE. The other projects it relies on are credited on the
[front page](../.github/README.md).

See [GUIDE.md](GUIDE.md) for the controls and installation.

## Building
Tested on an Apple Silicon Mac. You need Rust (rustup), Python 3 and two compilers, unpacked as follows:

- [pi32v2-rust 1.100.1-3](https://github.com/jvitkauskas/pi32v2-rust/releases/tag/pi32v2-1.100.1-3) in `external/tc/rustc` (giving `external/tc/rustc/bin/rustc`)
- [pi32v2-llvm 23.1.8-5](https://github.com/jvitkauskas/pi32v2-llvm/releases/tag/pi32v2-23.1.8-5) in `external/tc/llvm` (giving `external/tc/llvm/bin`)

Then, from this folder:

```sh
./setup.sh   # downloads and builds fm1-rust and fm1-emu, and creates the data files
./build.sh   # produces OpenRB338-FM1.fwsc
```

The `.fwsc` contains ReBirth sounds taken from `assets/Standard.rbm`. It is for personal use; do not publish it.

## Layout
- `app`: the firmware (RTICX on CPU0). Priorities: panel 4, audio 3, input 2, screen 1. Only the audio task touches the engine; commands reach it through a queue.
- `crates/panel-ui`: buttons, knobs, patterns and screen contents, free of hardware access. Test with `cargo test -p panel-ui`.
- `crates/orb-engine`: the engine, `no_std` and `f32`. Samples are 4-bit ADPCM; the 303 filter table keeps one point in four and interpolates.
- `crates/export`: `kit` creates `data/{kit,tables,small}.bin`; `export` (with `QUALITY=1`) measures the loss against the original; `simulate` runs an emulator script on the computer.
- `bench`: a firmware that only measures the engine playing a song.

| Command | Purpose |
|---|---|
| `./build.sh` | Compiles, checks the stack and produces `OpenRB338-FM1.fwsc` |
| `./build.sh --features trace` | Test build that records the commands |
| `./run_case.sh name ms "script"` | Emulates the test build and compares its audio with the computer's |
| `python3 run_emu.py name ms "script"` | Emulates either build |

Run `. ./env.sh` before `run_emu.py` and `run_case.sh`. A script is a comma-separated list of timed panel events, for
example `100:pot:1023,1000:PLAY,1060:PLAY^` (MASTER up, then press and release PLAY). `bench` also needs the data of a
song, for example `target/release/export "$SONGS/A Taste of Haste.rbs" 20 4 normal data`; then run
`./compile.sh bench && python3 measure.py`.

Things to watch:
- **opt-level 2**: at level 3, pi32v2-rust 1.100.1-3 generates incorrect audio.
- **Stack**: `prepare()` uses about 31 KB. It must stay `inline(never)` and be called only from `init`; `check_stack.py` checks this.
- **Flash**: the application must not go past physical 0xE0000; `fm1-assets.ld` enforces it.
- `data/kit.bin` and the `.fwsc` contain original ReBirth samples and are in `.gitignore` on purpose.
