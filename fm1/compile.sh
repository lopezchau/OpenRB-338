#!/bin/bash
# Compiles the firmware. Usage: ./compile.sh bench|app [cargo options]
set -e
. "$(dirname "${BASH_SOURCE[0]}")/env.sh"; cd "$ORB/${1:-app}"; shift || true
export RUSTC="$ROOT/tc/rustc/bin/rustc" RUSTC_BOOTSTRAP=1 PI32V2_BIN="$LL" PATH="$LL:$PATH"
export CARGO_TARGET_PI32V2_NONE_LINKER="$ROOT/src/fm1-rust/fm1/scripts/pi32v2-ld.sh"
export RUSTFLAGS="-C link-arg=-Tfm1-assets.ld"
cargo build --release --target "$ROOT/src/fm1-rust/fm1/targets/pi32v2-none.json" -Zbuild-std=core,alloc,compiler_builtins -Zbuild-std-features=compiler-builtins-mem -Zjson-target-spec "$@"
