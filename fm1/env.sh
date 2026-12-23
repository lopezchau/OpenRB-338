# Project paths. Usage: . ./env.sh   The tools go in external/ (see README.md).
if [ -n "${ZSH_VERSION:-}" ]; then _d="${(%):-%x}"; else _d="${BASH_SOURCE[0]}"; fi
export ORB="$(cd "$(dirname "$_d")" && pwd)"; export ROOT="$ORB/external"
if [ -d "$ROOT/tc/cargo/bin" ]; then export RUSTUP_HOME="$ROOT/tc/rustup" CARGO_HOME="$ROOT/tc/cargo" PATH="$ROOT/tc/cargo/bin:$PATH"; fi
export SONGS="$ORB/../tests/songs/shipped" LL="$ROOT/tc/llvm/bin"
