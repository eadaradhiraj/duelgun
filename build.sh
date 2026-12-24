#!/usr/bin/env bash
set -euo pipefail

wasm-pack build --target web --out-dir web/pkg --release
echo "Build complete -> web/pkg/"
