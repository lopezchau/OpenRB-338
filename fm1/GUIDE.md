# OpenRB-338 on the M-VAVE FM-1: quick guide

Four instruments in a single FM-1: two TB-303s, a TR-808 and a TR-909, with PCF filter, delay, distortion and
compressor. It starts with a one-bar demo in pattern A1: turn MASTER up and press PLAY.

## Buttons
| Button | What it does |
|---|---|
| HOME, SAVE, ARP, SEQ | Select 303A, 303B, 808 or 909 |
| PLAY | Starts and stops |
| REC | Mutes or unmutes the selected instrument (its name turns red) |
| SEL | Changes what the four knobs control: sound, then channel (level, pan, delay, distortion) |
| FX | Effects: PCF filter, PCF pattern, delay, distortion, compressor |
| GLO | Pattern length, swing, shuffle amount, "vintage" sound |
| EDIT | 303 only: switches between toggling steps and entering notes |
| ENV / LFO | 303 only: accent / slide on the selected step |
| OCT- / OCT+ | 303: moves the step down or up an octave. 808 and 909: selects the drum |
| OCT- and OCT+ together, 2 seconds | USB download mode, for installing another firmware |

## Knobs
MASTER: volume. SELECT: tempo. PRESETS: pattern (32 per instrument, A1 to D8).
ALGORITHM: step (303) or drum (808 and 909). KNOB 1 to 4: whatever the screen shows.

## Keys
- **White**: the 16 steps. On the 303 they turn the note on or off; on the 808, the hit; on the 909 they cycle through
  loud, soft, flam and off.
- **Black 1 to 8**: pattern within the bank. **9 and 10**: previous and next bank.
- **REC + the last black key**: clears the pattern (on the 303, with EDIT off). This cannot be undone.
- **303 with EDIT on**: all 27 keys are notes; each one is written to the selected step, then the next step is selected.

## Installing
**Not yet tested on a real FM-1.** It works in the emulator; if you install it, you may be the first person to try it.

1. You need an FM-1 that already has **M-Bootloader**.
2. Turn it on while holding **REC** to enter USB mode. Connect it with a data cable.
3. In **[M-Flasher](https://github.com/jvitkauskas/m-flasher/blob/main/docs/usage.md)**, first make a **backup** of the device and keep it safe.
4. Choose **Firmware**, select the `OpenRB338-FM1.fwsc` you built, and restart when it finishes.
5. Start with MASTER turned down.

To go back, turn it on while holding **REC** and restore the backup with M-Flasher. That relies on the bootloader, not on
this firmware, so it is the way out if the firmware hangs. OCT- and OCT+ only work while it is running.

## Sound
The drum sounds were compressed to 4 bits so that they would fit. They are very close to the original but not identical;
some of them, especially the noisier ones, lose more detail.

## What it does not do yet
- **It does not save**: patterns and settings are lost when it is turned off.
- It has no song mode, cannot open ReBirth songs, and does not use MIDI.

## Do not share the compiled file
The `.fwsc` contains the original ReBirth sounds. That is why it is not published here: you have to build it yourself
(see README.md), for personal use.
