#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if command -v cargo >/dev/null 2>&1; then
  cargo_bin="$(command -v cargo)"
else
  cargo_bin="$HOME/.cargo/bin/cargo"
fi
"$cargo_bin" build --locked --release --target wasm32-wasip2 --lib
mkdir -p dist
cp target/wasm32-wasip2/release/git_commit_auto.wasm dist/plugin.wasm
"$cargo_bin" run --locked --example validate_component -- dist/plugin.wasm
python3 -m unittest discover -s tests -p 'test_*.py'
python3 scripts/package.py
