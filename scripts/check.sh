#!/usr/bin/env bash
# File size, lints as errors, tests and coverage, the window in a browser.
# With --quick: file size, lints and tests only, no coverage and no browser.
set -euo pipefail
cd "$(dirname "$0")/.."
# No RUSTFLAGS here: they would build everything a second time, apart from a plain `cargo test`.
export CARGO_TERM_COLOR=never
MIN_COVERAGE=85

quick=false
case "${1:-}" in
    "") ;;
    --quick) quick=true ;;
    *) echo "Usage: scripts/check.sh [--quick]" >&2; exit 2 ;;
esac

step() { printf '\n\033[1;35m==> %s\033[0m\n' "$*"; }

step "No code file over 500 lines (split it by theme)"
too_long=$(git ls-files -co --exclude-standard -- '*.rs' '*.css' '*.sh' '*.py' '*.js' '*.mjs' \
    | xargs wc -l | awk '$1 > 500 && $2 != "total" { print "  " $1 "  " $2 }')
if [[ -n "$too_long" ]]; then echo "$too_long"; exit 1; fi

step "The window (built in the program)"
(cd ui && trunk build)

step "Lints"
cargo clippy --workspace --exclude mince-ui --all-targets -- -D warnings
cargo clippy -p mince-ui --target wasm32-unknown-unknown -- -D warnings

if $quick; then
    step "Tests"
    cargo test --workspace --exclude mince-ui
    step "Quick checks passed (no coverage, no browser)"
    exit 0
fi

step "Tests, line coverage of at least $MIN_COVERAGE %"
cargo llvm-cov --version >/dev/null 2>&1 || { echo "Missing: cargo install cargo-llvm-cov"; exit 1; }
cargo llvm-cov --workspace --exclude mince-ui --fail-under-lines "$MIN_COVERAGE" --summary-only

step "The window in a browser"
scripts/check-window.sh

step "All checks passed"
