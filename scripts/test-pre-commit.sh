#!/bin/sh
# End-to-end test of a hook from .pre-commit-hooks.yaml with `pre-commit try-repo`, on throwaway
# git repositories made from tests/fixtures/pre-commit/{invalid,valid}.
#
#   scripts/test-pre-commit.sh [hook-id]   # default: adrmap-check
#
# Needs pre-commit and git; adrmap-check also cargo, adrmap-check-system an `adrmap` on PATH.
# try-repo uses the committed hook definitions plus the uncommitted changes of this checkout.
set -eu

hook=${1:-adrmap-check}
repo=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

# A git repository in $work/$1 with the fixture $1, everything staged.
fixture_repo() {
  cp -R "$repo/tests/fixtures/pre-commit/$1" "$work/$1"
  git -C "$work/$1" init -q
  git -C "$work/$1" add -A
}

# Runs the hook in $work/$1 with the remaining arguments; output in $work/$1.log, status in $status.
try_hook() {
  dir=$1
  shift
  status=0
  (cd "$work/$dir" && pre-commit try-repo "$repo" "$hook" "$@") >"$work/$dir.log" 2>&1 || status=$?
  cat "$work/$dir.log"
}

echo "== $hook: invalid ADR → fails with the error line"
fixture_repo invalid
try_hook invalid --all-files
[ "$status" -ne 0 ] || fail "the hook passed on an invalid ADR"
grep -q 'docs/adr/20261201-use-postgres.md.*: unknown status "foo"' "$work/invalid.log" ||
  fail "the error line is missing"

echo "== $hook: valid ADRs → passes"
fixture_repo valid
try_hook valid --all-files
[ "$status" -eq 0 ] || fail "the hook failed on valid ADRs"
grep -q 'adrmap check\.*Passed' "$work/valid.log" || fail "no Passed line"

echo "== $hook: only non-ADR files staged → skipped"
git -C "$work/valid" -c user.name=ci -c user.email=ci@example.invalid commit -qm fixture --no-verify
echo 'fn main() {}' >"$work/valid/main.rs"
git -C "$work/valid" add main.rs
try_hook valid
[ "$status" -eq 0 ] || fail "the hook failed without ADR changes"
grep -q 'adrmap check\.*(no files to check)Skipped' "$work/valid.log" || fail "not skipped"

echo "OK: $hook"
