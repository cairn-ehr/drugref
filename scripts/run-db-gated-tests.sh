#!/bin/bash
# run-db-gated-tests.sh — the full pytest gate, with the database wired in.
#
# WHY THIS EXISTS: most of the suite is DB-gated. Without DRUGREF_TEST_DSN
# those tests SKIP and pytest still exits 0, so a bare `uv run pytest` passes
# while testing almost nothing. Headless techdebt-loop workers cannot write
# `DRUGREF_TEST_DSN=... uv run pytest` either: permission rules match command
# prefixes, and a leading VAR=value can never be allowlisted. So the variable
# is set here, and this one script is what gets allowlisted.
#
# The DSN: an existing DRUGREF_TEST_DSN wins; otherwise the local test
# database docs/HANDOVER.md names under "Current DSN" (if that changes, change
# the default below too). conftest copies it per session, so the role needs
# CREATEDB and concurrent runs are safe.
#
# Usage: scripts/run-db-gated-tests.sh [pytest args, e.g. test paths]
# The selection matches CI's (`-m "not livepage"`): the livepage test reads
# the gitignored downloads/, which a fresh worktree does not have.
set -euo pipefail
cd "$(dirname "$0")/.."
export DRUGREF_TEST_DSN="${DRUGREF_TEST_DSN:-host=localhost port=5532 dbname=drugref_test user=postgres}"
# Say WHICH tree is under test: the script tests the checkout it lives in,
# so a relative path run from the wrong directory would gate the wrong code.
echo "gate: testing $(pwd) at $(git rev-parse --short HEAD)"
# --locked, like CI's `uv sync --locked`: a stale uv.lock fails here instead
# of being silently re-resolved into an environment CI will not have.
exec uv run --locked pytest -q -m "not livepage" "$@"
