#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

cd "$repo_root"
wasm-pack build crates/kinetic-core --target web --release --out-dir "$repo_root/frontend/pkg"
npm --prefix frontend run build
