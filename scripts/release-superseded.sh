#!/usr/bin/env bash
# Tells a release run that main moved on past the commit it builds, so that only the newest commit is published.
#
#   scripts/release-superseded.sh <owner/repo> <commit> <version>
#
# Prints "false" when <commit> is still the top of main: publish it. Otherwise prints "true" and the run should stop:
# GitHub refuses to let the workflow's token tag an older commit once a workflow file on main has changed (HTTP 403),
# and a newer release carries these changes anyway.
#   - When a newer commit changes the apps, its own push started a release run, which lists these changes as well.
#   - When the newer commits only change files the workflow ignores (docs, scripts, .github), no run started. Then this
#     script starts one from main by hand, with <version>, so the release still goes out. That needs `actions: write`.
# Needs GH_TOKEN. The ignored paths mirror paths-ignore in .github/workflows/release.yml.
set -euo pipefail

REPO="$1"
SHA="$2"
VERSION="$3"

HEAD="$(gh api "repos/$REPO/commits/main" --jq .sha)"
if [ "$HEAD" = "$SHA" ]; then
  echo false
  exit 0
fi

ships() {
  case "$1" in
    *.md | docs/* | scripts/* | .github/* | LICENSE | .editorconfig | .gitattributes) return 1 ;;
    *) return 0 ;;
  esac
}

SHIPS=false
while IFS= read -r FILE; do
  if [ -n "$FILE" ] && ships "$FILE"; then SHIPS=true; break; fi
done < <(gh api "repos/$REPO/compare/$SHA...$HEAD" --jq '.files[].filename')

if [ "$SHIPS" = true ]; then
  echo "main moved on to ${HEAD:0:7}, which changes the apps: its own release run publishes these changes too." >&2
else
  echo "main moved on to ${HEAD:0:7} without app changes: starting a release of $VERSION from main." >&2
  gh workflow run release.yml --repo "$REPO" --ref main -f version="$VERSION" >&2
fi
echo true
