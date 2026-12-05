#!/usr/bin/env bash
set -Eeuo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"
mkdir -p evidence/logs evidence/runtime evidence/screenshots

sha="$(git rev-parse HEAD 2>/dev/null || printf 'uncommitted')"
dirty="$(git status --porcelain 2>/dev/null || true)"
manifest="evidence/validation-summary.txt"
: > "$manifest"
printf 'permit-mirror validation\nsha=%s\ndirty=%s\nstarted_utc=%s\n' "$sha" "${dirty:-clean}" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee -a "$manifest"

failures=0
run_gate() {
  local name="$1"
  shift
  printf '\n[%s]\n' "$name" | tee -a "$manifest"
  if "$@" >"evidence/logs/${name}.log" 2>&1; then
    printf 'PASS %s\n' "$name" | tee -a "$manifest"
  else
    printf 'FAIL %s (see evidence/logs/%s.log)\n' "$name" "$name" | tee -a "$manifest"
    failures=$((failures + 1))
  fi
}

run_gate rust-fmt cargo fmt --all --check
run_gate rust-clippy cargo clippy --workspace --all-targets --all-features -- -D warnings
run_gate rust-tests cargo test --workspace --all-features
run_gate rust-release cargo build --workspace --all-features --release
run_gate rust-docs env RUSTDOCFLAGS=-Dwarnings cargo doc --workspace --all-features --no-deps
run_gate rust-package cargo package --workspace --allow-dirty

if command -v cargo-audit >/dev/null 2>&1; then
  cargo audit --json > evidence/rustsec-audit.json 2>&1 || true
  run_gate rustsec-runtime cargo audit --deny warnings --ignore RUSTSEC-2026-0543
  run_gate chrono-unreachable bash -o pipefail -c '
    tree_output=$(cargo tree --target all -i chrono 2>&1) || {
      printf "%s\n" "$tree_output"
      exit 1
    }
    if grep -q "chrono v" <<<"$tree_output"; then
      printf "%s\n" "$tree_output"
      exit 1
    fi
    printf "%s\n" "$tree_output"
  '
else
  printf 'FAIL rustsec (cargo-audit is not installed)\n' | tee -a "$manifest"
  failures=$((failures + 1))
fi

run_gate forbidden-unsafe bash -c '! rg -n --glob "*.rs" "unsafe[[:space:]]*\\{" crates'
run_gate frontier-benchmark cargo run --release -p permit-bench -- evidence/benchmark.json
run_gate frontend-frozen npm --prefix frontend ci
run_gate frontend-contract npm --prefix frontend run check:contract
run_gate frontend-typecheck npm --prefix frontend run typecheck
run_gate frontend-lint npm --prefix frontend run lint
run_gate frontend-tests npm --prefix frontend test
run_gate frontend-build npm --prefix frontend run build
run_gate frontend-prod-audit npm --prefix frontend audit --omit=dev --audit-level=high

# Development findings are evidence, but not a shipped-runtime gate.
npm --prefix frontend audit --audit-level=high > evidence/logs/frontend-dev-audit.log 2>&1 || true
run_gate browser-e2e npm --prefix frontend run e2e

find Cargo.lock frontend/package-lock.json crates/permit-api/openapi.json frontend/dist evidence/benchmark.json evidence/screenshots \
  -type f -maxdepth 3 -print0 2>/dev/null | sort -z | xargs -0 shasum -a 256 > evidence/artifact-sha256.txt
printf '\nfinished_utc=%s\nfailures=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$failures" | tee -a "$manifest"
test "$failures" -eq 0

