# OpenRB-338 Audio Unit

An unofficial Audio Unit (AUv2) of [OpenRB-338](https://github.com/pingw33n/OpenRB-338) for
Logic Pro and other Audio Unit hosts on Apple silicon Macs.

It is a thin wrapper around the official `OpenRB-338.vst3` of release 2026.1204.1105, which sits
unchanged (only re-signed ad hoc) inside the component. The sound engine, the patterns and the
panel are the original's.

## Requirements

An Apple silicon Mac (arm64). It is built for macOS 12 or later, but has only been run on
macOS 26.6.

## Install

1. Quit your DAW.
2. Unzip the download and copy `OpenRB-338.component` to `~/Library/Audio/Plug-Ins/Components`
   (in Finder: Go > Go to Folder...).
3. The component is not notarized, so macOS blocks it until you clear the download flag. In
   Terminal:

   ```sh
   xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/Components/OpenRB-338.component
   killall -9 AudioComponentRegistrar
   ```

4. Open your DAW and add an instrument track: AU Instruments > OpenRB-338.

To uninstall, delete `OpenRB-338.component` from that folder.

## Use

A new instance starts in **Note** mode and makes no sound until it gets notes. To run the
patterns with the host's transport, choose **Latch Pattern** on the panel.
[Plugin Usage](https://github.com/pingw33n/OpenRB-338/blob/main/docs/plugin_usage.md) explains the
modes and the notes.

| Audio Unit | Codes | MIDI |
|---|---|---|
| OpenRB-338 | `aumu Or38 Orbs` | channel 1: 303-1, 2: 303-2, 3: 808, 4: 909 |
| OpenRB-338 (303-2) | `aumu Orb2 Orbs` | every channel plays the second 303 |
| OpenRB-338 (808) | `aumu Orb8 Orbs` | every channel plays the 808 |
| OpenRB-338 (909) | `aumu Orb9 Orbs` | every channel plays the 909 |

The last three are the same instrument with a fixed channel, for hosts that do not let you choose
the MIDI channel.

- **Outputs:** the Mix, the four devices and 22 single drums, 27 stereo buses.
- **Window size:** drag the grip at the bottom right corner of the panel. New instances open at the
  last size, and each project keeps its own.

## Limits

- Apple silicon only, not notarized.
- GarageBand is untested. Its sandbox may keep File > Open from reaching your song folders.
- ReBirth's four effects are not included as separate Audio Units.
- Program Change messages do not reach the plugin.
- Projects saved with this Audio Unit will not open in another OpenRB-338 Audio Unit: the codes
  differ.

## Build

`./build.sh install` needs only Apple's Command Line Tools. It downloads the official VST3 and
checks its SHA-256. `tests/run.sh` then runs Apple's `auval` and a host test of the installed
component: notes on the four channels, the outputs, the state, host sync, latency, and the panel
opening and closing, also inside an app sandbox.

- `src/vst3host.*`: hosts the VST3
- `src/audiounit.mm`: the Audio Unit and its view
- `src/mkplist.py`: writes `Info.plist` with the Audio Unit codes

## License

GPL-3.0-only, as OpenRB-338
([LICENSE](https://github.com/pingw33n/OpenRB-338/blob/main/LICENSE)). The wrapper's source is
[`audio-unit/`](https://github.com/lopezchau/OpenRB-338/tree/audio-unit/audio-unit) of this fork,
and the wrapped plugin's source is OpenRB-338's tag
[v2026.1204.1105](https://github.com/pingw33n/OpenRB-338/tree/v2026.1204.1105). AudioUnitSDK is
Apache-2.0 and the VST 3 interfaces are MIT: see `THIRD-PARTY-LICENSES.txt`.

VST is a registered trademark of Steinberg Media Technologies GmbH. ReBirth RB-338 is a trademark of
Propellerhead Software (now Reason Studios). This project is not affiliated with or endorsed by
either, by Apple, or by the OpenRB-338 authors.
