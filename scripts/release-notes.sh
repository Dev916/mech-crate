#!/usr/bin/env bash
# Print the release notes for a version, from release-notes/<version>.md.
#
#   scripts/release-notes.sh 0.1.10      # or v0.1.10
#
# The notes file is written in the version-bump pull request, so the notes are
# reviewed with the release and release.yml publishes them with the binaries.
#
# - A stable version (1.2.3) must have a non-empty notes file: exit 1 without.
# - A prerelease (1.2.3-rc.1) may have one; without it a placeholder is
#   printed, so a release rehearsal needs no notes.
#
# RELEASE_NOTES_DIR overrides the directory (the test uses it).
set -euo pipefail

if [[ $# -ne 1 || -z "$1" ]]; then
  echo "usage: scripts/release-notes.sh <version>" >&2
  exit 2
fi
version="${1#v}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$ ]]; then
  echo "error: invalid version '$1'" >&2
  exit 2
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
dir="${RELEASE_NOTES_DIR:-$root/release-notes}"
file="$dir/$version.md"

if [[ -f "$file" ]]; then
  if ! grep -q '[^[:space:]]' "$file"; then
    echo "error: $file is empty; write the release notes for $version in it" >&2
    exit 1
  fi
  cat "$file"
  exit 0
fi

if [[ "$version" == *-* ]]; then
  echo "Automated release for v$version."
  exit 0
fi

echo "error: no release notes for $version: add release-notes/$version.md in the version-bump pull request (see release-notes/README.md)" >&2
exit 1
