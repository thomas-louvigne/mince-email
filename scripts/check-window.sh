#!/usr/bin/env bash
# The window driven in a headless Chrome, its screenshots in target/window.
set -euo pipefail
cd "$(dirname "$0")/.."
out="$PWD/target/window"
rm -rf "$out"
mkdir -p "$out"
(cd ui && trunk build)
ANSWERS="$out/answers.json" cargo test -q -p mince-email answers_for_the_browser -- --ignored
node scripts/window/drive.mjs ui/dist "$out/answers.json" "$out"
