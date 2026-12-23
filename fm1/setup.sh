#!/bin/bash
# Downloads fm1-rust and fm1-emu at the tested versions, builds them and creates the firmware data.
set -e
cd "$(dirname "$0")"; . ./env.sh
[ -x "$ROOT/tc/rustc/bin/rustc" ] && [ -x "$LL/llvm-objcopy" ] || { echo "The compilers are missing from external/tc (see README.md)"; exit 1; }
fetch() { [ -d "$ROOT/src/$1" ] || { git clone "$2" "$ROOT/src/$1"; git -C "$ROOT/src/$1" checkout -q "$3"; }; }
mkdir -p "$ROOT/src" data
fetch fm1-rust https://github.com/fm1-rust/fm1-rust f0a852fdae811c9794780500dea982eefec461fe
fetch fm1-emu https://github.com/joakimeriksson/fm1-emu e8efd2af90113f96818f20a825807b8f816643ed
(cd "$ROOT/src/fm1-rust" && cargo build --release -p fm1-cli)
(cd "$ROOT/src/fm1-emu" && cargo build --release -p fm1-live)
cargo build --release -p export
target/release/kit
