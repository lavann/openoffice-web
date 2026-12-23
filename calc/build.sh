#!/usr/bin/env bash
# Tests the Calc engine and compiles it to WebAssembly. Run inside WSL.
set -euo pipefail
. "$HOME/.cargo/env"
calc="${1:-/mnt/c/Users/lavann/git/openoffice-web/calc}"
export CARGO_TARGET_DIR="$HOME/calc-target"
cd "$calc/engine"
cargo test --release
# Validation: recalculates the spreadsheets in the OpenOffice checkout and compares with their stored results.
if [ -d "$HOME/aoo" ]; then
  cargo build --release --bin validate
  (cd "$HOME/aoo" && find main test -iname '*.ods' -not -path '*/openssl/*' -not -path '*/solver/*' -print0 \
    | sort -z | xargs -0 "$CARGO_TARGET_DIR/release/validate" | tail -n 3 | cut -c1-400)
fi
cargo build --release --target wasm32-unknown-unknown --lib
cp "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/calc_engine.wasm" "$calc/web/calc.wasm"
ls -l "$calc/web/calc.wasm"
