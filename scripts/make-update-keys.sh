#!/bin/sh
# Makes the keys updates are signed with, once, and with --upload stores the private halves in this repository's
# secrets (through `gh`): SPARKLE_PRIVATE_KEY for the Mac app (Sparkle, EdDSA) and TAURI_SIGNING_PRIVATE_KEY with
# TAURI_SIGNING_PRIVATE_KEY_PASSWORD for the Windows app (Tauri's updater, minisign). The public halves go into the
# apps: SUPublicEDKey in project.yml and plugins.updater.pubkey in windows/src-tauri/tauri.conf.json; the script prints
# them.
#
# Keep the folder safe. Installed apps only accept updates signed with these keys: a new key means everyone has to
# download the next version by hand once.
set -eu
umask 077
UPLOAD=0
if [ "${1:-}" = "--upload" ]; then UPLOAD=1; shift; fi
OUT="${1:-tabwise-update-keys}"
if [ -e "$OUT" ]; then echo "$OUT already exists; remove it or pass another folder." >&2; exit 1; fi
mkdir -p "$OUT"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

# Sparkle reads a base64 Ed25519 seed; the public key is the raw 32 bytes in base64.
openssl genpkey -algorithm ed25519 -out "$OUT/sparkle.pem" 2>/dev/null
openssl pkey -in "$OUT/sparkle.pem" -outform DER | tail -c 32 | base64 > "$OUT/sparkle-private.txt"
openssl pkey -in "$OUT/sparkle.pem" -pubout -outform DER | tail -c 32 | base64 > "$OUT/sparkle-public.txt"

openssl rand -hex 24 > "$OUT/tauri-password.txt"
(cd "$ROOT/windows" && npx tauri signer generate -w "$OLDPWD/$OUT/tauri.key" -p "$(cat "$OLDPWD/$OUT/tauri-password.txt")" --ci >/dev/null)

echo "Made the update keys in $OUT."
echo "SUPublicEDKey (project.yml):                 $(cat "$OUT/sparkle-public.txt")"
echo "plugins.updater.pubkey (tauri.conf.json):    $(cat "$OUT/tauri.key.pub")"
if [ "$UPLOAD" = 1 ]; then
  gh secret set SPARKLE_PRIVATE_KEY < "$OUT/sparkle-private.txt"
  gh secret set TAURI_SIGNING_PRIVATE_KEY < "$OUT/tauri.key"
  gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD < "$OUT/tauri-password.txt"
  echo "Stored SPARKLE_PRIVATE_KEY, TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD in the repository secrets."
fi
