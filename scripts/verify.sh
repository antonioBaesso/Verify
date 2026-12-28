#!/usr/bin/env bash
# The single definition of "it works". Usage: verify.sh quick|full
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
MODE=${1:-quick}
[[ $MODE == quick || $MODE == full ]] || { echo "Usage: verify.sh quick|full"; exit 2; }
PATH="$PATH:$HOME/.cargo/bin"
LOGS=$(mktemp -d)
trap 'rm -rf "$LOGS"' EXIT

NAMES=() PIDS=()
start() { # name, command... : runs together with the other checks that do not depend on it
  local name=$1; shift
  "$@" >"$LOGS/${#PIDS[@]}" 2>&1 &
  NAMES+=("$name") PIDS+=($!)
}
finish() { # waits for every check, shows them in order and stops if any failed
  local i failed=0
  for i in "${!PIDS[@]}"; do
    if wait "${PIDS[$i]}"; then echo "ok    ${NAMES[$i]}"
    else echo "FAIL  ${NAMES[$i]}"; tail -n 60 "$LOGS/$i"; failed=1; fi
  done
  NAMES=() PIDS=()
  [ "$failed" = 0 ] || exit 1
}
compare_real_log() {
  local expected found
  # Counts packages, not transactions: a log may be missing the start of its first one.
  expected=$(grep -cE '\] \[ALPM\] (installed|reinstalled|removed|upgraded|downgraded) ' /var/log/pacman.log)
  found=$(target/release/verify history --all --details | grep -c '^    ')
  echo "log: $expected, Verify: $found"
  [ "$expected" = "$found" ]
}

start "architecture" python3 scripts/check_arch.py
start "personal data and secrets" python3 scripts/check_data.py --all
start "translations" python3 scripts/check_docs.py
start "harness tests" python3 -m unittest discover -s .harness/tests
if command -v cargo >/dev/null; then start "format" cargo fmt --check; fi
finish
command -v cargo >/dev/null || { echo "FAIL  cargo not found. Install it: sudo pacman -S --needed rustup && rustup default stable"; exit 3; }
# Cargo locks its build folder, so these run one after the other.
pkg-config --exists gtk4 || { echo "FAIL  GTK 4 not found. Install it: sudo pacman -S --needed gtk4 pkgconf"; exit 3; }
start "clippy" cargo clippy --locked --workspace --all-targets -- -D warnings; finish
start "tests" cargo test --locked --workspace; finish
[ "$MODE" = full ] || exit 0

export CARGO_TARGET_DIR=$PWD/target
start "release build" cargo build --locked --workspace --release; finish
start "reads the sample log" target/release/verify history --log fixtures/pacman.log
if [ -r /var/log/pacman.log ]; then start "matches the real pacman.log" compare_real_log
else echo "--    real log not compared (no /var/log/pacman.log)"; fi
if command -v cargo-audit >/dev/null; then start "known vulnerabilities" cargo audit
else echo "--    vulnerabilities not checked (cargo-audit is not installed)"; fi
finish
