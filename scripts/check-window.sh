#!/usr/bin/env bash
# The window driven in a headless Chrome, Chromium or Helium (or the one of $CHROME), its
# screenshots in target/window. In English, whatever the language of the system: the checks read its texts.
set -euo pipefail
cd "$(dirname "$0")/.."
export LC_ALL=en_US.UTF-8 LANG=en_US.UTF-8 LANGUAGE=en
out="$PWD/target/window"
rm -rf "$out"
mkdir -p "$out"
(cd ui && trunk build)
ANSWERS="$out/answers.json" cargo test -q -p mince-email answers_for_the_browser -- --ignored
node scripts/window/drive.mjs ui/dist "$out/answers.json" "$out"
