#!/bin/bash
# Selects the newest Xcode 27 on a GitHub runner that can compile Metal (MLX needs it). The runner images also carry
# release candidates and betas, which come without the Metal toolchain.
set -euo pipefail

while IFS= read -r XCODE; do
  if DEVELOPER_DIR="$XCODE/Contents/Developer" xcrun metal --version >/dev/null 2>&1; then
    sudo xcode-select -s "$XCODE"
    xcodebuild -version
    exit 0
  fi
  echo "Skipped $XCODE: no Metal toolchain."
done < <(ls -d /Applications/Xcode_27*.app | sort -rV)
echo "::error::No Xcode 27 with the Metal toolchain on this runner."
exit 1
