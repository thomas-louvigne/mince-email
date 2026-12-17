#!/usr/bin/env bash
# File size, lints as errors, tests and coverage, the window in a browser.
set -euo pipefail
cd "$(dirname "$0")/.."
export RUSTFLAGS="-D warnings" CARGO_TERM_COLOR=never
MIN_COVERAGE=85

step() { printf '\n\033[1;35m==> %s\033[0m\n' "$*"; }

step "No code file over 500 lines (split it by theme)"
too_long=$(git ls-files -co --exclude-standard -- '*.rs' '*.css' '*.sh' '*.py' '*.js' '*.mjs' \
    | xargs wc -l | awk '$1 > 500 && $2 != "total" { print "  " $1 "  " $2 }')
if [[ -n "$too_long" ]]; then echo "$too_long"; exit 1; fi

step "The window (built in the program)"
(cd ui && trunk build)

step "Lints"
cargo clippy --workspace --exclude mince-ui --all-targets
cargo clippy -p mince-ui --target wasm32-unknown-unknown

step "Tests, line coverage of at least $MIN_COVERAGE %"
cargo llvm-cov --version >/dev/null 2>&1 || { echo "Missing: cargo install cargo-llvm-cov"; exit 1; }
cargo llvm-cov --workspace --exclude mince-ui --fail-under-lines "$MIN_COVERAGE" --summary-only

step "The window in a browser"
scripts/check-window.sh

step "All checks passed"
