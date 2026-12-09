#!/usr/bin/env bash
# Writes the notes of a GitHub Release to stdout: the logo, download buttons for the Mac and Windows builds, how to get
# past the first-launch warnings, and what changed.
#
#   scripts/release-notes.sh <version> <owner/repo> <dir with the release files> > notes.md
#
# The files in the directory give the sizes on the buttons. CHANGES (optional, base64) holds one change per line, the
# merged pull requests' titles, as the release workflow's version job makes it.
set -euo pipefail

VERSION="$1"
REPO="$2"
DIR="$3"
TAG="v$VERSION"
DL="https://github.com/$REPO/releases/download/$TAG"
RAW="https://raw.githubusercontent.com/$REPO/$TAG"

DMG="Tabwise-$VERSION-macOS.dmg"
ZIP="Tabwise-$VERSION-macOS.zip"
EXE="Tabwise-$VERSION-Windows-setup.exe"

# The size in whole megabytes, as "19 MB".
size() {
  local bytes
  bytes="$(wc -c < "$DIR/$1" | tr -d ' ')"
  echo "$(( (bytes + 524288) / 1048576 )) MB"
}
# A shields.io path part: "_" is a space, "-" must be doubled, "·" is percent-encoded.
badge_text() { printf '%s' "$1" | sed 's/-/--/g; s/ /_/g; s/·/%C2%B7/g'; }

# The Windows logo (four squares), as shields.io has none of its own.
WINDOWS_LOGO="data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyMyAyMyI+PHBhdGggZmlsbD0iI0YyNTAyMiIgZD0iTTEgMWgxMHYxMEgxeiIvPjxwYXRoIGZpbGw9IiM3RkJBMDAiIGQ9Ik0xMiAxaDEwdjEwSDEyeiIvPjxwYXRoIGZpbGw9IiMwMEE0RUYiIGQ9Ik0xIDEyaDEwdjEwSDF6Ii8+PHBhdGggZmlsbD0iI0ZGQjkwMCIgZD0iTTEyIDEyaDEwdjEwSDEyeiIvPjwvc3ZnPg=="
STYLE="style=for-the-badge&logoColor=0B0B0D&labelColor=F5F5F5&color=D6D6D6"
MAC_BADGE="https://img.shields.io/badge/Mac-$(badge_text ".dmg · $(size "$DMG")")-F5F5F5?$STYLE&logo=apple"
WIN_BADGE="https://img.shields.io/badge/Windows-$(badge_text ".exe · $(size "$EXE")")-F5F5F5?$STYLE&logo=$WINDOWS_LOGO"

cat <<NOTES
<p align="center">
  <img src="$RAW/docs/logo.png" alt="Tabwise" width="96" height="96">
</p>

<p align="center"><b>Inline autocomplete in any app, from a model on your own computer.</b></p>

<p align="center">
  <a href="$DL/$DMG"><img src="$MAC_BADGE" alt="Download Tabwise for Mac (.dmg)" height="40"></a>
  <a href="$DL/$EXE"><img src="$WIN_BADGE" alt="Download Tabwise for Windows (.exe)" height="40"></a>
</p>

<p align="center">
  <sub><b>Mac:</b> Apple silicon (M1 or newer) · macOS 15 Sequoia or newer · <a href="$DL/$ZIP">.zip instead</a> · $(size "$ZIP")</sub><br>
  <sub><b>Windows:</b> 10 or 11 · needs Ollama or LM Studio with a model · <a href="$DL/SHA256SUMS.txt">SHA-256 checksums</a> · <a href="https://github.com/$REPO/releases">all releases</a></sub>
</p>

Already have Tabwise? Nothing to download: from 0.3.0 on it installs this version by itself when you have not used your computer for two minutes. Right away, or on 0.2.x: **Update to …** in the menu bar or tray menu.

## Install on a Mac

1. **Open** \`$DMG\` and drag **Tabwise** onto **Applications**.
2. **Allow the first launch.** Unless the build is notarized, macOS says it cannot check Tabwise the first time. You only do this once:
   1. Open **Tabwise** from Applications. When macOS warns you, click **Done** (not "Move to Trash").
   2. Open **System Settings › Privacy & Security** and scroll down to the **Security** section.
   3. Next to *"Tabwise" was blocked to protect your Mac*, click **Open Anyway** and confirm.

   Prefer Terminal? Run this once instead:
   \`\`\`sh
   xattr -dr com.apple.quarantine /Applications/Tabwise.app
   \`\`\`
3. **Allow Accessibility and Input Monitoring** when Tabwise asks. Every release is signed the same way, so updates keep these permissions.

## Install on Windows

Run \`$EXE\`. The installer is not code-signed yet: when SmartScreen warns, click **More info › Run anyway**.
NOTES

if [ -n "${CHANGES:-}" ]; then
  COUNT="$(printf '%s' "$CHANGES" | base64 -d | sed '/^$/d' | wc -l | tr -d ' ')"
  [ "$COUNT" = 1 ] && WORD=change || WORD=changes
  echo
  echo "## What changed"
  echo
  echo "<details open>"
  echo "<summary><b>$COUNT $WORD</b></summary>"
  echo
  printf '%s' "$CHANGES" | base64 -d | sed '/^$/d; s/^/- /'
  echo
  echo "</details>"
fi
