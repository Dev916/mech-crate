#!/bin/bash
# scripts/release-notes.sh: which versions need a notes file, and what is
# printed for each.
#
#   scripts/tests/release-notes.sh        # exits non-zero on failure
set -u
REPO=$(cd "$(dirname "$0")/../.." && pwd -P)
T=$(mktemp -d "${TMPDIR:-/tmp}/release-notes.XXXXXX")
trap 'rm -rf "$T"' EXIT
fail=0

mkdir -p "$T/notes"
printf '## Fixes\n\n- One thing.\n' > "$T/notes/1.2.3.md"
printf 'Release candidate notes.\n' > "$T/notes/1.2.4-rc.1.md"
printf '  \n\n' > "$T/notes/1.2.5.md"

run_case() { # name, argument, expected exit, expected stdout pattern, expected stderr pattern
  local name=$1 arg=$2 want_rc=$3 want_out=$4 want_err=$5
  local out err rc
  out=$(RELEASE_NOTES_DIR="$T/notes" bash "$REPO/scripts/release-notes.sh" "$arg" 2>"$T/err")
  rc=$?
  err=$(cat "$T/err")
  if [ "$rc" -eq "$want_rc" ] && grep -Eq "$want_out" <<<"$out" && grep -Eq "$want_err" <<<"$err"; then
    echo "ok   $name (exit $rc)"
  else
    echo "FAIL $name: exit $rc (want $want_rc); stdout: $out; stderr: $err"
    fail=1
  fi
}

run_case stable-with-notes      1.2.3       0 '^- One thing\.$'                    '^$'
run_case leading-v-is-accepted  v1.2.3      0 '^## Fixes$'                         '^$'
run_case stable-without-notes   1.2.6       1 '^$'                                 'add release-notes/1\.2\.6\.md'
run_case stable-with-empty-file 1.2.5       1 '^$'                                 'is empty'
run_case prerelease-with-notes  1.2.4-rc.1  0 '^Release candidate notes\.$'        '^$'
run_case prerelease-placeholder 1.2.6-rc.1  0 '^Automated release for v1\.2\.6-rc\.1\.$' '^$'
run_case invalid-version        '1.2;x'     2 '^$'                                 'invalid version'

# The version this checkout would release must have its notes in the repo.
crate=$(sed -n 's/^version = "\(.*\)"/\1/p' "$REPO/Cargo.toml" | head -n 1)
if bash "$REPO/scripts/release-notes.sh" "$crate" >/dev/null; then
  echo "ok   notes exist for the crate version $crate"
else
  echo "FAIL the crate version $crate has no release notes"
  fail=1
fi

exit "$fail"
