#!/bin/sh
# Makes the stable self-signed signing identity for release builds, once (the same way as Nook's script of this name).
# With --upload it also stores it in this repository's secrets MACOS_SIGNING_P12 and MACOS_SIGNING_P12_PASSWORD
# (through `gh`); otherwise it prints what goes there (Settings › Secrets and variables › Actions).
#
# Release builds signed with the same identity keep one signature across updates, so macOS asks for Accessibility,
# Input Monitoring and Keychain access once instead of after every update. It does not take away Gatekeeper's warning
# on the first launch; only a Developer ID with notarization does (see .github/workflows/release.yml).
#
# Keep the folder it writes somewhere safe: a new identity means granting everything again.
set -eu
umask 077
NAME="Tabwise Release Signing"
UPLOAD=0
if [ "${1:-}" = "--upload" ]; then UPLOAD=1; shift; fi
OUT="${1:-tabwise-release-identity}"
if [ -e "$OUT" ]; then echo "$OUT already exists; remove it or pass another folder." >&2; exit 1; fi
mkdir -p "$OUT"
cat > "$OUT/req.cnf" <<CNF
[req]
distinguished_name = dn
prompt = no
[dn]
CN = $NAME
[ext]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
CNF
LEGACY=""
openssl version 2>/dev/null | grep -q '^OpenSSL 3' && LEGACY="-legacy"
PASS="$(openssl rand -hex 16)"
openssl req -x509 -newkey rsa:3072 -nodes -days 7300 -config "$OUT/req.cnf" -extensions ext \
  -keyout "$OUT/key.pem" -out "$OUT/cert.pem" >/dev/null 2>&1
# shellcheck disable=SC2086 # LEGACY is empty or one flag
openssl pkcs12 -export $LEGACY -inkey "$OUT/key.pem" -in "$OUT/cert.pem" -name "$NAME" -out "$OUT/identity.p12" \
  -passout "pass:$PASS"
printf '%s' "$PASS" > "$OUT/password.txt"
base64 < "$OUT/identity.p12" | tr -d '\n' > "$OUT/identity.p12.base64"
rm "$OUT/req.cnf"
echo "Made \"$NAME\" in $OUT."
if [ "$UPLOAD" = 1 ]; then
  gh secret set MACOS_SIGNING_P12 < "$OUT/identity.p12.base64"
  gh secret set MACOS_SIGNING_P12_PASSWORD < "$OUT/password.txt"
  echo "Stored in the repository secrets MACOS_SIGNING_P12 and MACOS_SIGNING_P12_PASSWORD."
else
  echo "MACOS_SIGNING_P12          = the contents of $OUT/identity.p12.base64"
  echo "MACOS_SIGNING_P12_PASSWORD = the contents of $OUT/password.txt"
fi
