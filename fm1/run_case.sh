#!/bin/bash
# run_case.sh name ms script [options]: runs the emulator and compares the audio with the host's
n=$1; ms=$2; g=$3; python3 run_emu.py "$@"
target/release/simulate "$g" $ms out/$n/host.raw out/$n/trace; python3 compare_audio.py out/$n/audio.raw out/$n/host.raw
