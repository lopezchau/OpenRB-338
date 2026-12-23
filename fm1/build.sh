#!/bin/bash
# Compiles, checks and packages the final firmware. Leaves OpenRB338-FM1.fwsc here.
set -e
cd "$(dirname "$0")"; . ./env.sh; mkdir -p out
./compile.sh app "$@" > out/compile.txt 2>&1 || { grep -E '^error' -A12 out/compile.txt; exit 1; }
python3 check_stack.py
E=app/target/pi32v2-none/release/orb-fm1; "$ROOT/src/fm1-rust/target/release/fm1" package $E | tail -1
[ $# -gt 0 ] || cp $E.fwsc OpenRB338-FM1.fwsc
