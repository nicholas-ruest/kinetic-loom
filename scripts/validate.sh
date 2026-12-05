#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm --prefix frontend test
"$repo_root/scripts/build-web.sh"
test -s frontend/dist/index.html
find frontend/dist/assets -name 'kinetic_core_bg-*.wasm' -type f -size +0c | grep -q .
echo "validated: Rust core, TypeScript view, WASM artifact, production bundle"
