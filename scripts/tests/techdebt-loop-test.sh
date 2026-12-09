#!/bin/bash
# Tests for scripts/techdebt-loop.sh — the tech-debt loop driver.
#
# How this works: the driver ends with a guard so that when TECHDEBT_TEST=1
# it defines its functions but does not run main. We source it here and test
# each function directly. Later tasks add scenario tests that stub the
# `claude` / `gh` / `sleep` binaries via a PATH shim directory.
#
# Run: bash scripts/tests/techdebt-loop-test.sh
set -u

TESTS_RUN=0
TESTS_FAILED=0
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
DRIVER="$SCRIPT_DIR/../techdebt-loop.sh"

# t_setup: fresh scratch dir per test so tests never share state.
t_setup() {
  T_TMP="$(mktemp -d)"
}

t_teardown() {
  rm -rf "$T_TMP"
}

# t_assert_eq DESC EXPECTED ACTUAL — the workhorse assertion.
t_assert_eq() {
  TESTS_RUN=$((TESTS_RUN + 1))
  if [ "$2" = "$3" ]; then
    echo "ok   - $1"
  else
    TESTS_FAILED=$((TESTS_FAILED + 1))
    echo "FAIL - $1: expected [$2] got [$3]"
  fi
}

# t_assert_ok / t_assert_fail DESC CMD... — assert a command's exit status.
t_assert_ok() {
  local desc="$1"; shift
  TESTS_RUN=$((TESTS_RUN + 1))
  if "$@"; then echo "ok   - $desc"; else
    TESTS_FAILED=$((TESTS_FAILED + 1)); echo "FAIL - $desc: expected success"; fi
}
t_assert_fail() {
  local desc="$1"; shift
  TESTS_RUN=$((TESTS_RUN + 1))
  if "$@"; then
    TESTS_FAILED=$((TESTS_FAILED + 1)); echo "FAIL - $desc: expected failure"
  else echo "ok   - $desc"; fi
}

t_summary() {
  echo "----"
  echo "$TESTS_RUN tests, $TESTS_FAILED failed"
  [ "$TESTS_FAILED" -eq 0 ]
}

# Source the driver in test mode: functions defined, main not run.
# shellcheck disable=SC2034 # TECHDEBT_TEST passed to driver to control guard
TECHDEBT_TEST=1
# shellcheck source=../techdebt-loop.sh
# shellcheck disable=SC1091 # source directive above tells shellcheck to follow
. "$DRIVER"

# ---- parse_reset_epoch ----
t_setup
printf 'blah\nClaude AI usage limit reached|1753900000\nmore\n' > "$T_TMP/t1"
t_assert_eq "parse_reset_epoch extracts epoch" "1753900000" "$(parse_reset_epoch "$T_TMP/t1")"
printf 'no limits here\n' > "$T_TMP/t2"
t_assert_eq "parse_reset_epoch empty when absent" "" "$(parse_reset_epoch "$T_TMP/t2")"
t_teardown

# ---- is_rate_limited ----
t_setup
printf 'Claude AI usage limit reached|1753900000\n' > "$T_TMP/a"
printf "You've hit your session limit. resets 4pm\n" > "$T_TMP/b"
printf 'normal transcript text\n' > "$T_TMP/c"
t_assert_ok  "is_rate_limited matches epoch form" is_rate_limited "$T_TMP/a"
t_assert_ok  "is_rate_limited matches prose form" is_rate_limited "$T_TMP/b"
t_assert_fail "is_rate_limited ignores normal text" is_rate_limited "$T_TMP/c"
t_teardown

# ---- classify_result ----
t_setup
printf '{"outcome":"merged","issue":227,"pr":301,"step":"cleanup","detail":""}' > "$T_TMP/out.json"
printf 'Claude AI usage limit reached|1753900000\n' > "$T_TMP/rl"
printf 'irrelevant\n' > "$T_TMP/plain"
t_assert_eq "outcome.json wins over transcript" "merged" \
  "$(classify_result "$T_TMP/out.json" "$T_TMP/rl")"
t_assert_eq "no outcome + limit pattern = rate-limited" "rate-limited" \
  "$(classify_result "$T_TMP/absent.json" "$T_TMP/rl")"
t_assert_eq "no outcome + no pattern = crashed (post-mortem decides)" "crashed" \
  "$(classify_result "$T_TMP/absent.json" "$T_TMP/plain")"
printf 'not json at all' > "$T_TMP/garbage.json"
t_assert_eq "garbage outcome.json = crashed (post-mortem decides)" "crashed" \
  "$(classify_result "$T_TMP/garbage.json" "$T_TMP/plain")"
# A worker that finished and HONESTLY reported failure is a failure, never a
# crash — the post-mortem must not second-guess a deliberate outcome write.
printf '{"outcome":"failed","issue":11,"pr":null,"step":"gate","detail":"x"}' > "$T_TMP/honest.json"
t_assert_eq "worker-written failed stays failed" "failed" \
  "$(classify_result "$T_TMP/honest.json" "$T_TMP/plain")"
t_teardown

# ---- merged_loop_pr_after (crash post-mortem, issue cairn-ehr#320) ----
# The timing filter is load-bearing: a loop/<n>-* PR merged BEFORE this
# iteration began (e.g. a stale in-progress label left by an ancient crash)
# must never be adopted as THIS cycle's success. Start epoch 1000000000 is
# 2001; the two mergedAt values straddle it. The function is pure — the
# caller pre-fetches the merged-PR payload — so no gh stub is needed.
t_setup
LATE_PR='[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]'
EARLY_PR='[{"headRefName":"loop/424242-fix-slug","mergedAt":"2000-01-01T00:00:00Z"}]'
merged_loop_pr_after 424242 1000000000 "$LATE_PR"; RC=$?
t_assert_eq "loop/<n> PR merged after iteration start is found" "0" "$RC"
merged_loop_pr_after 4242 1000000000 "$LATE_PR"; RC=$?
t_assert_eq "issue number must match exactly (4242 != 424242)" "1" "$RC"
merged_loop_pr_after 424242 1000000000 "$EARLY_PR"; RC=$?
t_assert_eq "merge older than iteration start is ignored" "1" "$RC"
merged_loop_pr_after 424242 1000000000 ""; RC=$?
t_assert_eq "empty payload (gh failed) is no evidence, not an error" "1" "$RC"
t_teardown

# ---- compute_wait_secs ----
t_assert_eq "future epoch: delta + 5min buffer" "1300" "$(compute_wait_secs 1000001000 1000000000)"
t_assert_eq "no epoch: 30min fallback" "1800" "$(compute_wait_secs "" 1000000000)"
t_assert_eq "past epoch: 30min fallback" "1800" "$(compute_wait_secs 999999000 1000000000)"

# ---- run_with_timeout ----
t_setup
run_with_timeout 5 true
t_assert_eq "fast command exit 0 passes through" "0" "$?"
run_with_timeout 5 sh -c 'exit 7'
t_assert_eq "fast command exit code passes through" "7" "$?"
START=$(date +%s)
run_with_timeout 1 sleep 30
RC=$?
ELAPSED=$(( $(date +%s) - START ))
t_assert_eq "hanging command killed with 124" "124" "$RC"
# The watcher polls the deadline in 5s chunks, so a 1s timeout fires at
# ~5s; 15 leaves load headroom while still discriminating from the 30s hang.
t_assert_ok "hanging command killed promptly" [ "$ELAPSED" -lt 15 ]
t_teardown

# ---- lock ----
# NOTE: "holder alive" passes because acquire_lock greps the holder's ps
# command line for "techdebt-loop" — and THIS test script's own path
# contains that string. Renaming this test file would break the assertion
# below (a false "stale lock" reclaim), not the lock itself.
t_setup
LOOP_HOME="$T_TMP/loophome"
mkdir -p "$LOOP_HOME"
t_assert_ok "first acquire succeeds" acquire_lock
t_assert_fail "second acquire fails while holder alive" acquire_lock
release_lock
t_assert_ok "acquire after release succeeds" acquire_lock
release_lock
# stale lock: a PID that cannot exist is dead; the lock must be reclaimed
mkdir -p "$LOOP_HOME/lock"
echo 999999 > "$LOOP_HOME/lock/pid"
t_assert_ok "stale lock (dead pid) is reclaimed" acquire_lock
# Pins ownership semantics only — the two-contender reclaim race that the
# atomic `mv` closes is not deterministically testable from one process.
t_assert_eq "reclaimed lock records the reclaimer's pid" "$$" \
  "$(cat "$LOOP_HOME/lock/pid")"
release_lock
t_teardown

# ---- run_with_timeout: descendants killed (group kill) ----
t_setup
run_with_timeout 1 sh -c 'sleep 37 & wait'
t_assert_eq "forked descendant killed with parent" "124" "$?"
t_assert_fail "child process reaped" pgrep -f "sleep 37"
t_teardown

# ---- run_with_timeout: elapsed-time timeout (SIGTERM-trap evasion) ----
t_setup
run_with_timeout 1 bash -c 'trap "exit 0" TERM; while :; do sleep 1; done'
t_assert_eq "SIGTERM trap to exit 0 still times out" "124" "$?"
t_teardown

# ---- run_with_timeout: no full-duration watcher sleep may exist ----
# Old bug: the watcher armed itself with one `sleep SECS`; reaping the
# watcher raced bash 3.2 signal delivery and could orphan that sleep for
# up to the full per-iteration timeout (hours) — and a survivor holds the
# caller's stdout pipe open besides. The fix polls the deadline in <=5s
# chunks, so a process whose command line is the FULL duration ("sleep
# 971") must never exist at all — if one appears, someone reverted to a
# long arming sleep. 971 is a distinctive duration for pgrep. The command
# must OUTLIVE the watcher's setup (hence /bin/sleep 1, not `true`): with
# an instant command the old watcher never reached its arming sleep either,
# and this test would pass vacuously against the old code.
t_setup
run_with_timeout 971 /bin/sleep 1
for _ in 1 2 3 4 5 6 7 8 9 10; do
  pgrep -f "sleep 971" >/dev/null || break
  /bin/sleep 0.2
done
t_assert_fail "no full-duration watcher sleep after fast completion" \
  pgrep -fl "sleep 971"
# Insurance against a regression: a survivor would hold this suite's
# stdout PIPE open for 971s whenever the suite runs piped (grep/tee).
pkill -f "sleep 971" >/dev/null 2>&1 || true
t_teardown

# ---- acquire_lock: empty pid file grace period ----
t_setup
LOOP_HOME="$T_TMP/loophome2"
mkdir -p "$LOOP_HOME/lock"
# No pid file: a race-window stale lock from an in-flight write
t_assert_ok "empty lock dir reclaimed after grace" acquire_lock
release_lock
t_teardown

# ---- acquire_lock: PID reuse safety (unrelated process) ----
t_setup
LOOP_HOME="$T_TMP/loophome3"
mkdir -p "$LOOP_HOME"
# Start a long-lived unrelated process and grab its PID
sleep 41 &
UNRELATED_PID=$!
mkdir -p "$LOOP_HOME/lock"
echo "$UNRELATED_PID" > "$LOOP_HOME/lock/pid"
# acquire_lock should recognize it's not our loop and reclaim the lock
t_assert_ok "unrelated process PID treated as stale" acquire_lock
release_lock
# Clean up the background process
kill "$UNRELATED_PID" 2>/dev/null || true
wait "$UNRELATED_PID" 2>/dev/null || true
t_teardown

# ---- setup_labels (stubbed gh) ----
t_setup
STUB="$T_TMP/bin"
mkdir -p "$STUB"
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
EOF
chmod +x "$STUB/gh"
GH_CALLS="$T_TMP/gh-calls"
export GH_CALLS
PATH="$STUB:$PATH" setup_labels
# Eight: the seven classification/lifecycle labels plus loop:agent-filed, which
# is PROVENANCE and coexists with any of them. The count is pinned so adding a
# label is a deliberate act that updates this line and its sibling below.
t_assert_eq "eight labels created" "8" "$(wc -l < "$GH_CALLS" | tr -d ' ')"
t_assert_eq "all creates are idempotent (--force)" "8" \
  "$(grep -c -- '--force' "$GH_CALLS")"
t_assert_ok "loop:ready label present" grep -q "label create loop:ready" "$GH_CALLS"
t_assert_ok "loop:failed label present" grep -q "label create loop:failed" "$GH_CALLS"
t_assert_ok "loop:agent-filed label present" \
  grep -q "label create loop:agent-filed" "$GH_CALLS"
t_teardown

# ---- required_checks_present (the auto-merge preflight) ----
# With NO required checks on main, `gh pr merge --auto` merges at once,
# before CI has run. The driver refuses to launch in that state. The probe
# asks which checks GitHub marks required on the last few merged PRs (364
# here stands for one merged by hand before its checks started: no rows).
t_setup
STUB="$T_TMP/bin"; mkdir -p "$STUB"
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"pr list"*"--state merged"*"--limit 3"*) printf '364\n363\n' ;;
  *"pr checks 363 --required"*)
    # gh exits 8 while a required check is still pending. Rows, not the exit
    # code, are the evidence.
    printf 'lint\tpass\t7s\turl\npytest\tpending\t0\turl\n'; exit 8 ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
t_assert_ok "required checks found (rows count, gh's exit code does not)" \
  env PATH="$STUB:$PATH" bash -c "TECHDEBT_TEST=1; . '$DRIVER'; required_checks_present"
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"pr list"*"--state merged"*"--limit 3"*) printf '364\n363\n' ;;
  *"pr checks 363 --required"*)
    echo "no required checks reported on the 'x' branch" >&2; exit 1 ;;
  *) exit 0 ;;
esac
EOF
t_assert_fail "no required checks -> the preflight fails" \
  env PATH="$STUB:$PATH" bash -c "TECHDEBT_TEST=1; . '$DRIVER'; required_checks_present"
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
exit 1
EOF
# 2, not 1: "GitHub could not be asked" and "GitHub lists none" need
# different fixes, so the driver must be able to tell the operator which.
t_assert_eq "gh failing -> the preflight fails closed, as 'could not ask'" "2" \
  "$(env PATH="$STUB:$PATH" bash -c \
       "TECHDEBT_TEST=1; . '$DRIVER'; interruptible_sleep() { :; }; required_checks_present; echo \$?")"
t_teardown

# ---- dry_is_confirmed (the driver's own check of a worker's `dry`) ----
# 0 = confirmed, 1 = GitHub still lists work, 2 = could not ask.
t_setup
STUB="$T_TMP/bin"; mkdir -p "$STUB"
# dry_rc ASSIGNMENTS — run the real function under the current gh stub. The
# assignments go in AFTER sourcing: the driver resets its flags at the top.
dry_rc() {
  env PATH="$STUB:$PATH" bash -c \
    "TECHDEBT_TEST=1; . '$DRIVER'; $1; sleep() { :; }; dry_is_confirmed; echo \$?" 2>/dev/null | tail -1
}
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in *"issue list"*) echo 0 ;; esac
EOF
chmod +x "$STUB/gh"
t_assert_eq "an empty queue confirms dry" "0" "$(dry_rc 'INCLUDE_EPICS=0; FORCE_ISSUE=')"
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"loop:retry"*) echo 2 ;;
  *"issue list"*) echo 0 ;;
esac
EOF
t_assert_eq "a loop:retry issue contradicts dry" "1" "$(dry_rc 'INCLUDE_EPICS=0; FORCE_ISSUE=')"
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"loop:epic"*) echo 1 ;;
  *"issue list"*) echo 0 ;;
esac
EOF
t_assert_eq "an epic does not count without --include-epics" "0" "$(dry_rc 'INCLUDE_EPICS=0; FORCE_ISSUE=')"
t_assert_eq "an epic counts with --include-epics" "1" "$(dry_rc 'INCLUDE_EPICS=1; FORCE_ISSUE=')"
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
exit 1
EOF
t_assert_eq "gh failing leaves dry unconfirmed" "2" "$(dry_rc 'INCLUDE_EPICS=0; FORCE_ISSUE=')"
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue view 77"*) echo "CLOSED" ;;
  *"issue view 78"*) echo "OPEN" ;;
esac
EOF
t_assert_eq "--issue N: a closed issue confirms dry" "0" "$(dry_rc 'INCLUDE_EPICS=0; FORCE_ISSUE=77')"
t_assert_eq "--issue N: an open issue contradicts dry" "1" "$(dry_rc 'INCLUDE_EPICS=0; FORCE_ISSUE=78')"
t_assert_eq "--issue N: an unreadable issue is unconfirmed" "2" "$(dry_rc 'INCLUDE_EPICS=0; FORCE_ISSUE=79')"
t_teardown

# ---- gh_retry ----
# One failed GitHub query must not decide a cycle's fate: retry, bounded.
t_setup
STUB="$T_TMP/bin"; mkdir -p "$STUB"
GH_TRIES="$T_TMP/tries"; echo 0 > "$GH_TRIES"; export GH_TRIES
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
n=$(cat "${GH_TRIES:?}"); n=$((n + 1)); echo "$n" > "$GH_TRIES"
if [ "$n" -lt "${GH_FAIL_UNTIL:?}" ]; then exit 1; fi
echo "answer"
EOF
chmod +x "$STUB/gh"
t_assert_eq "gh_retry returns the answer once gh recovers" "answer" \
  "$(env PATH="$STUB:$PATH" GH_FAIL_UNTIL=3 bash -c \
       "TECHDEBT_TEST=1; . '$DRIVER'; interruptible_sleep() { :; }; gh_retry issue list")"
t_assert_eq "it took three tries" "3" "$(cat "$GH_TRIES")"
echo 0 > "$GH_TRIES"
t_assert_fail "gh_retry gives up after its bound" \
  env PATH="$STUB:$PATH" GH_FAIL_UNTIL=99 bash -c \
    "TECHDEBT_TEST=1; . '$DRIVER'; interruptible_sleep() { :; }; gh_retry issue list"
t_assert_eq "the bound is three tries" "3" "$(cat "$GH_TRIES")"
t_teardown

# ---- the worker guard hook (scripts/techdebt-loop-guard.sh) ----
# A PreToolUse hook. The allowlist's `Bash(gh:*)` permits `gh pr merge
# --admin`, and the operator's login can merge past the ruleset, so the
# guard refuses the commands that would put unchecked code on main. Exit 2
# is "block"; it acts only inside a worker session (TECHDEBT_OUTCOME_FILE).
GUARD="$SCRIPT_DIR/../techdebt-loop-guard.sh"
guard_rc() {   # guard_rc OUTCOME_FILE_VALUE COMMAND — the guard's exit code
  jq -n --arg c "$2" '{tool_name:"Bash",tool_input:{command:$c}}' \
    | TECHDEBT_OUTCOME_FILE="$1" bash "$GUARD" >/dev/null 2>&1
  echo $?
}
t_assert_eq "guard blocks gh pr merge --admin" "2" "$(guard_rc /x 'gh pr merge 12 --admin')"
t_assert_eq "guard blocks --admin wherever it sits" "2" "$(guard_rc /x 'gh pr merge --admin --merge 12')"
t_assert_eq "guard blocks --admin inside a chain" "2" "$(guard_rc /x 'cd /tmp && gh pr merge 5 --auto --admin')"
t_assert_eq "guard blocks a merge without --auto" "2" "$(guard_rc /x 'gh pr merge 12 --merge')"
t_assert_eq "guard allows the one sanctioned merge" "0" "$(guard_rc /x 'gh pr merge 12 --auto --merge')"
t_assert_eq "guard allows disarming auto-merge" "0" "$(guard_rc /x 'gh pr merge 12 --disable-auto')"
t_assert_eq "guard blocks git push origin main" "2" "$(guard_rc /x 'git push origin main')"
t_assert_eq "guard blocks git push origin HEAD:main" "2" "$(guard_rc /x 'git push origin HEAD:main')"
t_assert_eq "guard blocks a refs/heads/main refspec" "2" "$(guard_rc /x 'git push origin +HEAD:refs/heads/main')"
t_assert_eq "guard allows pushing a loop branch" "0" "$(guard_rc /x 'git push -u origin loop/12-fix-main-menu')"
t_assert_eq "guard reads each chained command by itself" "0" \
  "$(guard_rc /x 'git fetch origin main && git merge origin/main && git push origin loop/12-x')"
t_assert_eq "guard allows unrelated commands" "0" "$(guard_rc /x 'gh pr view 12 --json state')"
t_assert_eq "guard is inert outside a worker session" "0" "$(guard_rc '' 'gh pr merge 12 --admin')"
# Shapes an honest worker really types: a capture, a subshell, a line
# continuation, a shell keyword in front.
t_assert_eq "guard sees a merge inside \$( )" "2" "$(guard_rc /x "out=\$(gh pr merge 12 --merge 2>&1); echo \"\$out\"")"
t_assert_eq "guard sees a merge inside ( )" "2" "$(guard_rc /x '(gh pr merge 12 --merge)')"
t_assert_eq "guard sees a merge after 'if !'" "2" "$(guard_rc /x 'if ! gh pr merge 5 --admin; then echo no; fi')"
t_assert_eq "guard sees a push to main inside \$( )" "2" "$(guard_rc /x "out=\$(git push origin main)")"
t_assert_eq "guard sees git -C DIR push" "2" "$(guard_rc /x 'git -C /tmp/wt push origin main')"
t_assert_eq "guard joins a continued push" "2" "$(guard_rc /x "git push \\
  origin main")"
t_assert_eq "guard joins a continued merge before judging it" "0" "$(guard_rc /x "gh pr merge 12 \\
  --auto --merge")"
# Text that only MENTIONS a refused command is not that command.
t_assert_eq "guard allows a commit message about pushing to main" "0" \
  "$(guard_rc /x 'git commit -m "docs: workers never push to main"')"
t_assert_eq "guard allows a comment that mentions gh pr merge" "0" \
  "$(guard_rc /x 'gh pr comment 12 --body "second review done, gh pr merge --admin is never used"')"
# A guard nobody wired up guards nothing: the settings file must call it.
settings_run_guard() {
  jq -e '.hooks.PreToolUse[] | select(.matcher == "Bash") | .hooks[]
         | select(.type == "command") | .command | test("techdebt-loop-guard.sh")' \
     "$SCRIPT_DIR/../../.claude/settings.json" >/dev/null
}
t_assert_ok "settings.json runs the guard before every Bash call" settings_run_guard

# ---- main loop scenarios (stubbed claude / gh / sleep / osascript) ----
# Scenario tests bypass the real timeout machinery: its watcher calls
# `sleep`, which the stub turns into an instant no-op, so the watcher would
# TERM the fake claude in a race. run_with_timeout has its own tests
# (Task 2); here we run the worker command directly — but backgrounded and
# explicitly `wait`ed (like the real function), not called synchronously in
# the foreground. Verified empirically: bash only notices a pending TERM/INT
# trap promptly while blocked in the `wait` builtin; a plain foreground
# command defers trap handling until that command itself exits. The
# TERM/INT-terminates-the-loop regression test below depends on the prompt
# behavior to observe a signal reaction within seconds instead of minutes.
#
# ORDERING IS LOAD-BEARING: everything below this override sees the STUB.
# Any new test of the REAL run_with_timeout must go ABOVE this line, or it
# will silently pass against the stub instead of the function under test.
run_with_timeout() {
  # The seconds are recorded (when a test asks) so the budget spawn_worker
  # passes is observed, not just discarded.
  if [ -n "${TIMEOUT_SECS_LOG:-}" ]; then echo "$1" >> "$TIMEOUT_SECS_LOG"; fi
  shift
  "$@" &
  local child_pid=$!
  wait "$child_pid"
}

# The same ORDERING rule covers the three gh-facing helpers below: their real
# bodies are unit-tested ABOVE; the scenarios drive main() through stand-ins
# so that each scenario's static gh stub does not have to answer them too.
#   STUB_NO_REQUIRED_CHECKS=1  -> the auto-merge preflight fails
#   STUB_DRY_RC=<0|1|2>        -> what dry_is_confirmed returns (default 0)
#   STUB_REAL_SWEEP=1          -> run the real startup sweep
required_checks_present() { [ "${STUB_NO_REQUIRED_CHECKS:-0}" != "1" ]; }
dry_is_confirmed() { return "${STUB_DRY_RC:-0}"; }
eval "real_$(declare -f sweep_stale_claims)"
sweep_stale_claims() {
  if [ "${STUB_REAL_SWEEP:-0}" = "1" ]; then real_sweep_stale_claims; fi
}

# make_stub_env SCENARIO_LINES... — builds a PATH shim dir with a fake
# `claude` that consumes one scenario line per invocation:
#   merged | skipped | dry | failed | merge-pending | failed-permission | smoke-ok
#     -> writes that outcome to $TECHDEBT_OUTCOME_FILE. The issue is 11,
#        except that merged/skipped report a DIFFERENT issue per call
#        (10 + call number), as a real run does.
#   TOKEN#N -> the same, reporting issue N (e.g. skipped#11)
#   merge-pending-noissue -> same, but with "issue": null (protocol violation)
#   rate-limit:EPOCH -> prints the CLI limit error, writes nothing
#   crash            -> writes nothing, exits 1
#   timeout          -> writes nothing, exits 124 (run_with_timeout's timeout code)
# Also stubs: `sleep` (records requested seconds instead of sleeping),
# `osascript` (no-op), `gh` (records argv, exits 0).
make_stub_env() {
  STUB="$T_TMP/bin"
  mkdir -p "$STUB"
  SCENARIO="$T_TMP/scenario"
  COUNTER="$T_TMP/count"
  : > "$SCENARIO"
  local line
  for line in "$@"; do echo "$line" >> "$SCENARIO"; done
  echo 0 > "$COUNTER"
  cat > "$STUB/claude" <<'EOF'
#!/bin/bash
# Evidence trail (review finding 2): record argv + the env-var contract the
# driver promised the worker, before doing anything else, so a wrong flag
# or wrong var name fails a test instead of passing silently.
echo "argv=$* smoke=${TECHDEBT_SMOKE:-} force=${TECHDEBT_FORCE_ISSUE:-} epics=${TECHDEBT_INCLUDE_EPICS:-}" \
  >> "${CLAUDE_CALLS:?}"
n=$(cat "${STUB_COUNTER:?}"); n=$((n + 1)); echo "$n" > "$STUB_COUNTER"
line=$(sed -n "${n}p" "${STUB_SCENARIO:?}")
case "$line" in
  rate-limit:*)
    echo "Claude AI usage limit reached|${line#rate-limit:}"
    exit 1 ;;
  crash)
    echo "unexpected death"
    exit 1 ;;
  timeout)
    # What run_with_timeout returns when its watcher killed the worker.
    exit 124 ;;
  merge-pending-noissue)
    # Schema-compliant but protocol-violating: outcome JSON permits
    # "issue": null, and the driver must fail CLOSED on it (an unscoped
    # adoption scan could count another cycle's wreckage as this one's).
    printf '{"outcome":"merge-pending","issue":null,"pr":9999,"step":"automerge-wait","detail":""}' \
      > "${TECHDEBT_OUTCOME_FILE:?}"
    exit 0 ;;
  hang-real)
    # Uses the REAL sleep (absolute path), not the shimmed no-op that's
    # ahead of it on PATH: this token exists so a worker can genuinely
    # still be running when the TERM/INT signal-handling test below
    # signals the driver, instead of the instant-return other scenarios.
    /bin/sleep 30 ;;
  *)
    issue=11
    case "$line" in
      *'#'*) issue="${line##*#}"; line="${line%%#*}" ;;
      merged|skipped) issue=$((10 + n)) ;;
    esac
    printf '{"outcome":"%s","issue":%s,"pr":null,"step":"test","detail":"denied: uv run pytest"}' \
      "$line" "$issue" > "${TECHDEBT_OUTCOME_FILE:?}"
    exit 0 ;;
esac
EOF
  cat > "$STUB/sleep" <<'EOF'
#!/bin/bash
echo "$1" >> "${SLEEP_CALLS:?}"
EOF
  cat > "$STUB/osascript" <<'EOF'
#!/bin/bash
exit 0
EOF
  cat > "$STUB/gh" <<'EOF'
#!/bin/bash
exit 0
EOF
  # git is stubbed too: the crash post-mortem's finish_adopted_cycle runs
  # `git worktree remove` / `git branch -D` / `git push origin --delete`,
  # which must never touch the developer's real repo from a test. Records
  # argv; prints nothing (individual tests overwrite it to answer queries).
  cat > "$STUB/git" <<'EOF'
#!/bin/bash
echo "$@" >> "${GIT_CALLS:?}"
EOF
  chmod +x "$STUB/claude" "$STUB/sleep" "$STUB/osascript" "$STUB/gh" "$STUB/git"
  SLEEP_CALLS="$T_TMP/sleep-calls"
  : > "$SLEEP_CALLS"
  CLAUDE_CALLS="$T_TMP/claude-calls"
  : > "$CLAUDE_CALLS"
  GIT_CALLS="$T_TMP/git-calls"
  : > "$GIT_CALLS"
  export STUB_COUNTER="$COUNTER" STUB_SCENARIO="$SCENARIO" SLEEP_CALLS CLAUDE_CALLS GIT_CALLS
}

# run_main FLAGS... — run main with the stub PATH in a subshell so each
# scenario is isolated; captures exit code in MAIN_RC.
run_main() {
  ( PATH="$STUB:$PATH" LOOP_HOME="$T_TMP/loophome" main "$@" ) \
    > "$T_TMP/main-out" 2>&1
  MAIN_RC=$?
}

t_setup; make_stub_env merged merged dry
run_main
t_assert_eq "merged,merged,dry exits 0" "0" "$MAIN_RC"
t_assert_ok "summary reports 2 merged" grep -q "merged: 2" "$T_TMP/main-out"
t_teardown

t_setup; make_stub_env failed failed
run_main
t_assert_eq "two consecutive failures exit 1" "1" "$MAIN_RC"
t_teardown

t_setup; make_stub_env failed merged failed failed
run_main
t_assert_eq "failure counter resets on success" "1" "$MAIN_RC"
t_assert_ok "ran all four scenario calls" grep -q "^4$" "$COUNTER"
t_teardown

t_setup; make_stub_env failed-permission
run_main
t_assert_eq "permission denial exits 2 immediately" "2" "$MAIN_RC"
t_assert_ok "denied command surfaced" grep -q "denied: uv run pytest" "$T_TMP/main-out"
t_teardown

t_setup; make_stub_env "rate-limit:$(( $(date +%s) + 1000 ))" merged dry
run_main
t_assert_eq "rate limit then recovery exits 0" "0" "$MAIN_RC"
WAITED=$(head -1 "$SLEEP_CALLS")
t_assert_ok "slept roughly delta+300 (1250..1350)" \
  sh -c "[ \"$WAITED\" -ge 1250 ] && [ \"$WAITED\" -le 1350 ]"
t_teardown

t_setup; make_stub_env "rate-limit:$(( $(date +%s) + 90000 ))"
run_main --max-wait 1
t_assert_eq "wait beyond --max-wait exits 4" "4" "$MAIN_RC"
t_teardown

t_setup; make_stub_env crash dry
run_main
t_assert_eq "crash without limit pattern counts as failed, loop continues" "0" "$MAIN_RC"
t_assert_ok "summary reports 1 failed" grep -q "failed: 1" "$T_TMP/main-out"
t_teardown

t_setup; make_stub_env merged merged merged
run_main --max-issues 2
t_assert_eq "--max-issues 2 stops after 2" "0" "$MAIN_RC"
t_assert_ok "only two claude calls made" grep -q "^2$" "$COUNTER"
t_teardown

t_setup; make_stub_env smoke-ok
run_main --smoke
t_assert_eq "--smoke exits 0 on smoke-ok" "0" "$MAIN_RC"
t_assert_ok "only one claude call in smoke" grep -q "^1$" "$COUNTER"
t_teardown

t_setup; make_stub_env skipped dry
run_main
t_assert_eq "skipped continues without failure" "0" "$MAIN_RC"
t_assert_ok "summary reports 1 skipped" grep -q "skipped: 1" "$T_TMP/main-out"
t_teardown

# ---- single-shot mode exit code reflects the sole attempt's outcome ----
# (review finding 1: a scripting caller invoking --issue N or --smoke needs
# a non-zero exit when that one attempt failed, not a blanket exit 0.)
t_setup; make_stub_env failed
run_main --issue 11
t_assert_eq "single-shot failed exits 1" "1" "$MAIN_RC"
t_assert_ok "summary still reports 1 failed" grep -q "failed: 1" "$T_TMP/main-out"
t_teardown

t_setup; make_stub_env merged
run_main --issue 11
t_assert_eq "single-shot merged exits 0" "0" "$MAIN_RC"
t_assert_ok "--issue 11 passes force=11 to the worker" grep -q "force=11" "$CLAUDE_CALLS"
t_teardown

# An outcome token the driver does not know is a failed attempt, and the
# single-shot exit code must say so: `--issue N` exiting 0 reads as "fixed".
t_setup; make_stub_env no-such-token
run_main --issue 11
t_assert_eq "single-shot off-vocabulary outcome exits 1" "1" "$MAIN_RC"
t_assert_ok "off-vocabulary outcome counted failed" grep -q "failed: 1" "$T_TMP/main-out"
t_teardown

# A smoke worker has exactly one honest success token. One that reports
# `merged`, `skipped` or `dry` did something other than the plumbing check.
for SMOKE_TOKEN in merged skipped dry; do
  t_setup; make_stub_env "$SMOKE_TOKEN"
  run_main --smoke
  t_assert_eq "--smoke exits 1 when the worker reports $SMOKE_TOKEN" "1" "$MAIN_RC"
  t_teardown
done

# ---- a timed-out worker is NAMED in the log ----
# Without this line a 4-hour hang and an instant crash look identical
# ("outcome=crashed"), and the operator cannot tell which budget to raise.
t_setup; make_stub_env timeout dry
run_main
t_assert_ok "a timed-out worker is logged as timed out" \
  grep -q "timed out" "$T_TMP/main-out"
t_teardown

t_setup; make_stub_env crash dry
run_main
t_assert_fail "an ordinary crash is not logged as a timeout" \
  grep -q "timed out" "$T_TMP/main-out"
t_teardown

# ---- the two time budgets fit THIS repo's CI ----
# drugref's CI takes up to 75 min (the pytest job). cairn-ehr's values (3 h,
# 1800 s) pass every other test here, so a re-sync from that repo would
# silently count every slow-but-green run as a failure. Pin the requirement.
t_assert_eq "default worker timeout is 4 h" "4" "$TIMEOUT_HOURS"
t_assert_ok "adopted CI watch covers a 75-minute CI run" \
  [ "$ADOPT_WAIT_SECS" -ge 4500 ]
t_setup; make_stub_env merged dry
export TIMEOUT_SECS_LOG="$T_TMP/timeout-secs"
run_main --timeout 5
t_assert_eq "--timeout 5 gives the worker 18000 s" "18000" "$(head -1 "$TIMEOUT_SECS_LOG")"
unset TIMEOUT_SECS_LOG
t_teardown

# ---- the driver refuses to launch without required checks ----
t_setup; make_stub_env merged dry
STUB_NO_REQUIRED_CHECKS=1 run_main
t_assert_eq "no required checks: the driver refuses to start (exit 3)" "3" "$MAIN_RC"
t_assert_ok "no required checks: no worker was spawned" grep -q "^0$" "$COUNTER"
t_assert_ok "no required checks: the log says why" \
  grep -q "required checks" "$T_TMP/main-out"
t_teardown

# A smoke run opens no PR, so it does not need the merge gate to exist.
t_setup; make_stub_env smoke-ok
STUB_NO_REQUIRED_CHECKS=1 run_main --smoke
t_assert_eq "--smoke runs without the required-checks preflight" "0" "$MAIN_RC"
t_teardown

# ---- a worker's `dry` is checked, not believed ----
# A worker whose `gh issue list` failed can report an empty queue. Exiting 0
# on that word alone tells the operator the backlog is done when it is not.
t_setup; make_stub_env dry merged dry
STUB_DRY_RC=1 run_main --max-issues 2
t_assert_ok "a contradicted dry is counted failed" grep -q "failed: 1" "$T_TMP/main-out"
t_assert_ok "a contradicted dry does not end the run" grep -q "merged: 1" "$T_TMP/main-out"
t_teardown

t_setup; make_stub_env dry dry
STUB_DRY_RC=2 run_main
t_assert_eq "two unconfirmed dry reports stop the run as a failure" "1" "$MAIN_RC"
t_assert_ok "the log says dry could not be confirmed" \
  grep -q "could not confirm" "$T_TMP/main-out"
t_teardown

t_setup; make_stub_env dry
STUB_DRY_RC=1 run_main --issue 11
t_assert_eq "--issue N: dry on an open issue exits 1" "1" "$MAIN_RC"
t_teardown

t_setup; make_stub_env dry
run_main --issue 11
t_assert_eq "--issue N: dry on a closed issue exits 0" "0" "$MAIN_RC"
t_assert_ok "--issue N: the log names the issue, not the backlog" \
  grep -q "issue #11 is not open" "$T_TMP/main-out"
t_assert_fail "--issue N: no 'backlog dry' message" grep -q "backlog dry" "$T_TMP/main-out"
t_teardown

# ---- an issue that comes back is a loop, not progress ----
# A worker whose relabel failed still writes `skipped`; the issue keeps its
# loop:ready label and is picked again, one full session per pass, for ever.
t_setup; make_stub_env "skipped#11" "skipped#11" "skipped#11" dry
run_main
t_assert_eq "the same issue skipped twice stops the run (exit 2)" "2" "$MAIN_RC"
t_assert_ok "it stopped on the second pass" grep -q "^2$" "$COUNTER"
t_assert_ok "the log names the issue" grep -q "issue #11 came back" "$T_TMP/main-out"
t_teardown

t_setup; make_stub_env "merged#11" "merged#11" dry
run_main
t_assert_eq "the same issue merged twice stops the run (exit 2)" "2" "$MAIN_RC"
t_teardown

# ---- the loop home must be creatable, and the error must say so ----
t_setup; make_stub_env merged dry
: > "$T_TMP/afile"
( PATH="$STUB:$PATH" LOOP_HOME="$T_TMP/afile/loophome" main ) > "$T_TMP/main-out" 2>&1
t_assert_eq "an uncreatable loop home is fatal (exit 3)" "3" "$?"
t_assert_ok "and is not reported as another loop running" \
  grep -q "cannot create" "$T_TMP/main-out"
t_assert_fail "no 'already running' message" grep -q "already running" "$T_TMP/main-out"
# The same for the lock itself (acquire_lock alone, loop home missing).
( LOOP_HOME="$T_TMP/nope"; acquire_lock ) > "$T_TMP/lock-out" 2>&1
t_assert_eq "an uncreatable lock directory is fatal (exit 3)" "3" "$?"
t_assert_ok "and says so" grep -q "cannot create the lock directory" "$T_TMP/lock-out"
t_teardown

# ---- numeric flags are validated ----
# `[ three -gt 0 ]` is an ERROR in bash, not false: the --max-issues cap
# silently vanished and the run went unbounded. A value that is not a whole
# number must stop the driver (exit 3) before any worker is spawned.
for BAD_FLAGS in "--max-issues three" "--max-issues --bypass" "--timeout 4h" \
                 "--max-wait soon" "--issue abc"; do
  t_setup; make_stub_env merged dry
  # shellcheck disable=SC2086 # BAD_FLAGS is deliberately word-split into argv
  run_main $BAD_FLAGS
  t_assert_eq "[$BAD_FLAGS] is refused (exit 3)" "3" "$MAIN_RC"
  t_assert_ok "[$BAD_FLAGS] spawned no worker" grep -q "^0$" "$COUNTER"
  t_teardown
done

# ---- driver-contract fidelity (review finding 2): assert on the fake
# claude's recorded argv/env, not just on the outcome it produces, so a
# wrong flag name or wrong env var would fail these tests. ----
t_setup; make_stub_env merged dry
run_main
t_assert_ok "default invocation calls the /techdebt-next skill" \
  grep -q -- "-p /techdebt-next" "$CLAUDE_CALLS"
t_assert_ok "default invocation uses --permission-mode acceptEdits" \
  grep -q -- "--permission-mode acceptEdits" "$CLAUDE_CALLS"
t_assert_fail "default invocation never bypasses permissions" \
  grep -q -- "dangerously" "$CLAUDE_CALLS"
t_teardown

t_setup; make_stub_env merged dry
run_main --bypass
t_assert_ok "--bypass uses --dangerously-skip-permissions" \
  grep -q -- "--dangerously-skip-permissions" "$CLAUDE_CALLS"
t_assert_fail "--bypass does not also pass acceptEdits" \
  grep -q -- "acceptEdits" "$CLAUDE_CALLS"
t_teardown

t_setup; make_stub_env smoke-ok
run_main --smoke
t_assert_ok "--smoke sets TECHDEBT_SMOKE=1 for the worker" grep -q "smoke=1" "$CLAUDE_CALLS"
t_teardown

t_setup; make_stub_env merged dry
run_main --include-epics
t_assert_ok "--include-epics sets TECHDEBT_INCLUDE_EPICS=1 for the worker" \
  grep -q "epics=1" "$CLAUDE_CALLS"
t_teardown

# ---- parse_args direct unit test (review finding 3a): --timeout/--max-wait/
# --max-issues had no direct coverage; run parse_args itself rather than
# only inferring its effect through a full main() scenario. ----
t_setup
parse_args --timeout 5 --max-wait 2 --max-issues 3
t_assert_eq "parse_args sets TIMEOUT_HOURS" "5" "$TIMEOUT_HOURS"
t_assert_eq "parse_args sets MAX_WAIT_HOURS" "2" "$MAX_WAIT_HOURS"
t_assert_eq "parse_args sets MAX_ISSUES" "3" "$MAX_ISSUES"
# Reset config globals to their script defaults: this call runs in the
# top-level test shell (not inside a run_main subshell), so leaving these
# mutated would leak into later scenarios that rely on the defaults.
TIMEOUT_HOURS=4; MAX_WAIT_HOURS=6; MAX_ISSUES=0
t_teardown

# ---- main --setup-labels dispatch (review finding 3b): exits 0, creates
# all 8 labels via the stubbed gh, and never takes the run lock. ----
t_setup
STUB="$T_TMP/bin"
mkdir -p "$STUB"
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
EOF
cat > "$STUB/claude" <<'EOF'
#!/bin/bash
exit 0
EOF
chmod +x "$STUB/gh" "$STUB/claude"
GH_CALLS="$T_TMP/gh-calls"
: > "$GH_CALLS"
export GH_CALLS
SETUP_LOOP_HOME="$T_TMP/loophome-setup"
( PATH="$STUB:$PATH" LOOP_HOME="$SETUP_LOOP_HOME" main --setup-labels ) \
  > "$T_TMP/setup-labels-out" 2>&1
SETUP_RC=$?
t_assert_eq "main --setup-labels exits 0" "0" "$SETUP_RC"
t_assert_eq "main --setup-labels creates exactly 8 labels" "8" \
  "$(grep -c "label create" "$GH_CALLS")"
t_assert_fail "main --setup-labels never takes the run lock" \
  [ -d "$SETUP_LOOP_HOME/lock" ]
t_teardown

# A label that could not be created must fail the preflight: a worker's
# `gh issue edit --add-label` on a missing label fails mid-cycle, after it
# has already claimed the issue.
t_setup
STUB="$T_TMP/bin"
mkdir -p "$STUB"
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in *"loop:needs-human"*) exit 1 ;; esac
exit 0
EOF
cat > "$STUB/claude" <<'EOF'
#!/bin/bash
exit 0
EOF
chmod +x "$STUB/gh" "$STUB/claude"
( PATH="$STUB:$PATH" LOOP_HOME="$T_TMP/loophome-setup" main --setup-labels ) \
  > "$T_TMP/setup-labels-out" 2>&1
t_assert_eq "main --setup-labels exits 3 when a label create fails" "3" "$?"
t_teardown

# ---- TERM/INT must actually terminate the loop (review finding, task 7) ----
# Old bug: `trap release_lock EXIT INT TERM` ran release_lock on TERM/INT
# but never exited — bash resumes the interrupted loop afterward, so a
# `kill <pid>` released the lock while the driver kept running and spawned
# another worker; a subsequent /techdebt-loop launch then sees no lock and
# double-launches. This scenario's fake claude genuinely hangs (real sleep,
# not the shimmed no-op) so the worker is still "running" when we signal it.
t_setup; make_stub_env hang-real
(
  PATH="$STUB:$PATH" LOOP_HOME="$T_TMP/loophome" main
) > "$T_TMP/main-out" 2>&1 &
MAIN_BG_PID=$!
# Synchronize on the worker having actually STARTED (its first action is
# the CLAUDE_CALLS append): freshly-written stubs can take seconds to
# first-exec on macOS, and TERMing before the spawn would race the test.
TRIES=0
while [ "$TRIES" -lt 40 ]; do
  [ -s "$CLAUDE_CALLS" ] && break
  /bin/sleep 0.5; TRIES=$((TRIES + 1))
done
kill -TERM "$MAIN_BG_PID" 2>/dev/null
wait "$MAIN_BG_PID" 2>/dev/null
sleep 1   # settle: let the EXIT trap's release_lock finish before we check
t_assert_fail "TERM terminates the loop: lock is released" \
  [ -d "$T_TMP/loophome/lock" ]
t_assert_eq "TERM terminates the loop: no post-kill respawn" "1" \
  "$(cat "$COUNTER")"
# Best-effort cleanup: the fake claude's real `/bin/sleep 30` is orphaned
# once main exits (never signaled itself) and finishes on its own shortly.
pkill -f '/bin/sleep 30' >/dev/null 2>&1 || true
t_teardown

# ---- TERM during a RATE-LIMIT WAIT must terminate promptly (review) ----
# Old bug: the rate-limited arm slept in the FOREGROUND. Bash defers trap
# handling until a foreground command exits, so `kill <pid>` during a
# usage-limit wait (30 min to hours) did nothing until the sleep ran out —
# and the lock stayed held, so a re-launch reported "already running".
# The fix (interruptible_sleep) backgrounds the sleep and blocks in the
# `wait` builtin, where traps fire immediately. To discriminate, this
# scenario's sleep stub sleeps for REAL (30s): the buggy driver outlives
# TERM by that whole sleep, the fixed one dies within the 2s poll below.
# Synchronization matters: freshly-written stub scripts can take seconds
# to FIRST-exec on macOS (new-binary scan), so we wait for the driver's
# own "usage limit hit" log line — proof it is entering the wait — rather
# than signaling after a fixed delay and racing the spawn.
t_setup; make_stub_env "rate-limit:$(( $(date +%s) + 1000 ))"
cat > "$STUB/sleep" <<'EOF'
#!/bin/bash
echo "$1" >> "${SLEEP_CALLS:?}"
exec /bin/sleep 30
EOF
chmod +x "$STUB/sleep"
(
  PATH="$STUB:$PATH" LOOP_HOME="$T_TMP/loophome" main
) > "$T_TMP/main-out" 2>&1 &
MAIN_BG_PID=$!
TRIES=0   # allow up to 20s for the slow first-exec path
while [ "$TRIES" -lt 40 ]; do
  grep -q "usage limit hit" "$T_TMP/main-out" 2>/dev/null && break
  /bin/sleep 0.5; TRIES=$((TRIES + 1))
done
t_assert_ok "driver reached the rate-limit wait" \
  grep -q "usage limit hit" "$T_TMP/main-out"
/bin/sleep 0.3   # let it enter interruptible_sleep's wait builtin
kill -TERM "$MAIN_BG_PID" 2>/dev/null
TRIES=0   # fixed driver dies well within 2s; buggy one lives ~30s more
while [ "$TRIES" -lt 10 ] && kill -0 "$MAIN_BG_PID" 2>/dev/null; do
  /bin/sleep 0.2; TRIES=$((TRIES + 1))
done
t_assert_fail "TERM during rate-limit wait kills the driver promptly" \
  sh -c "kill -0 $MAIN_BG_PID 2>/dev/null"
wait "$MAIN_BG_PID" 2>/dev/null
t_assert_fail "rate-limit wait TERM releases the lock" \
  [ -d "$T_TMP/loophome/lock" ]
# The orphaned real sleep exits on its own; reap best-effort anyway.
pkill -f '/bin/sleep 30' >/dev/null 2>&1 || true
t_teardown

# ---- crash post-mortem scenarios (issue cairn-ehr#320) ----
# A worker that ends its turn with a background wait pending dies instantly
# (headless sessions terminate at turn end) and never writes outcome.json —
# even when its actual work SUCCEEDED. The driver must consult GitHub before
# counting such a crash as a failure: two false failures in a row would trip
# the systemic-halt breaker and strand the rest of the run.

# (A) LANDED: the dead worker's PR already auto-merged and the issue closed.
# The cycle is a merge; the driver also finishes the dead worker's label
# cleanup (the stale loop:in-progress would otherwise linger forever).
t_setup; make_stub_env crash dry
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *"issue view 424242"*) echo "CLOSED" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
# git stub answers the branch discovery so the cleanup path is exercised.
cat > "$STUB/git" <<'EOF'
#!/bin/bash
echo "$@" >> "${GIT_CALLS:?}"
case "$*" in
  *"branch --list"*) echo "loop/424242-fix-slug" ;;
esac
EOF
chmod +x "$STUB/git"
run_main
t_assert_eq "crashed-but-landed cycle exits 0" "0" "$MAIN_RC"
t_assert_ok "landed crash counted as merged" grep -q "merged: 1" "$T_TMP/main-out"
t_assert_ok "landed crash adds no failure" grep -q "failed: 0" "$T_TMP/main-out"
t_assert_ok "stale loop:in-progress removed from the adopted issue" \
  grep -q "issue edit 424242 --remove-label loop:in-progress" "$GH_CALLS"
t_assert_ok "adopted worktree removed" grep -q "worktree remove" "$GIT_CALLS"
t_assert_ok "adopted local branch deleted" \
  grep -q -- "branch -D loop/424242-fix-slug" "$GIT_CALLS"
t_assert_ok "adopted remote branch deleted" \
  grep -q -- "push origin --delete loop/424242-fix-slug" "$GIT_CALLS"
t_teardown

# (A2) LANDED, but the issue is still OPEN: the merged PR lacked a closing
# keyword, so the merge landed without closing its issue — and the worker
# died before its own Step-9 verify-and-close. The PENDING arm cannot catch
# this (the PR is no longer open), so the LANDED scan must also read the
# OPEN claimed-issue list; finish_adopted_cycle then closes the issue, as
# it already does when a watched merge lands. (PR cairn-ehr#321 review finding 1.)
t_setup; make_stub_env crash dry
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) : ;;
  *"issue list"*"--state open"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *"issue view 424242"*) echo "OPEN" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_eq "merged-PR-but-open-issue crash exits 0" "0" "$MAIN_RC"
t_assert_ok "open-issue landed crash counted as merged" \
  grep -q "merged: 1" "$T_TMP/main-out"
t_assert_ok "open-issue landed crash adds no failure" \
  grep -q "failed: 0" "$T_TMP/main-out"
t_assert_ok "the keyword-less issue is closed by the post-mortem" \
  grep -q "issue close 424242" "$GH_CALLS"
t_assert_ok "claim label removed from the adopted issue" \
  grep -q "issue edit 424242 --remove-label loop:in-progress" "$GH_CALLS"
# The close comment is posted on a drugref issue. A `owner/repo#N` reference
# in it is a live cross-link: every adopted crash would add a "mentioned
# this" event to an unrelated issue in the cairn-ehr repo.
t_assert_fail "the close comment cross-references no other repo's issue" \
  grep -q "cairn-ehr/cairn-ehr#" "$GH_CALLS"
t_teardown

# (A3) LANDED, but the issue could NOT be confirmed closed: either its state
# could not be read (gh failed) or the close itself failed. Stripping the
# claim label then would leave an OPEN issue with no loop:* label and its fix
# already in main: triage would relabel it and a worker would redo it. The
# label must stay, so the next worker's Step-0 recovery finishes the job.
for A3_CASE in view-fails close-fails; do
  t_setup; make_stub_env crash dry
  GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
  export A3_CASE
  cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) : ;;
  *"issue list"*"--state open"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *"issue view 424242"*)
    if [ "${A3_CASE:?}" = "view-fails" ]; then exit 1; fi
    echo "OPEN" ;;
  *"issue close 424242"*) exit 1 ;;
  *) exit 0 ;;
esac
EOF
  chmod +x "$STUB/gh"
  run_main
  t_assert_ok "[$A3_CASE] the landed merge still counts as merged" \
    grep -q "merged: 1" "$T_TMP/main-out"
  t_assert_fail "[$A3_CASE] claim label kept on an issue not confirmed closed" \
    grep -q "issue edit 424242 --remove-label loop:in-progress" "$GH_CALLS"
  t_assert_ok "[$A3_CASE] the operator is told the label was left" \
    grep -q "leaving loop:in-progress on #424242" "$T_TMP/main-out"
  t_teardown
done

# (A3b) The mirror case: the issue came off the CLOSED list, and only the
# state re-read failed. It IS closed, so the label must still come off. A
# closed issue that keeps loop:in-progress is never revisited (worker Step 0
# lists open issues only).
t_setup; make_stub_env crash dry
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *"issue view 424242"*) exit 1 ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_ok "a listed-closed issue loses its claim label even if the re-read fails" \
  grep -q "issue edit 424242 --remove-label loop:in-progress" "$GH_CALLS"
t_assert_fail "a listed-closed issue is not closed a second time" \
  grep -q "issue close 424242" "$GH_CALLS"
t_teardown

# (A5) One failed query must not decide the cycle: the post-mortem retries,
# and a merge that landed is found on the second try.
t_setup; make_stub_env crash dry
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
GH_MERGED_TRIES="$T_TMP/merged-tries"; echo 0 > "$GH_MERGED_TRIES"; export GH_MERGED_TRIES
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    n=$(cat "${GH_MERGED_TRIES:?}"); n=$((n + 1)); echo "$n" > "$GH_MERGED_TRIES"
    if [ "$n" -lt 2 ]; then exit 1; fi
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *"issue view 424242"*) echo "CLOSED" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_ok "a merge found on the retry counts as merged" grep -q "merged: 1" "$T_TMP/main-out"
t_assert_ok "and adds no failure" grep -q "failed: 0" "$T_TMP/main-out"
t_teardown

# (A6) STARTUP SWEEP. A closed issue that still carries loop:in-progress is
# never revisited: workers list open issues only, and a later post-mortem's
# time floor excludes the older merge. The driver clears such leftovers when
# it starts, without counting them as this run's merges.
t_setup; make_stub_env dry
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) printf '424242\n555\n' ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2001-01-01T00:00:00Z"}]' ;;
  *"issue view 424242"*) echo "CLOSED" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
STUB_REAL_SWEEP=1 run_main
t_assert_eq "a run that only swept exits 0" "0" "$MAIN_RC"
t_assert_ok "sweep: stale claim removed from the closed, merged issue" \
  grep -q "issue edit 424242 --remove-label loop:in-progress" "$GH_CALLS"
# The label is ALL the sweep touches. An old merged loop PR does not prove
# that every loop/<n>-* branch is merged (the issue may have been reopened
# and worked again), so no worktree and no branch is deleted here.
t_assert_fail "sweep: no worktree is removed" grep -q "worktree remove" "$GIT_CALLS"
t_assert_fail "sweep: no branch is deleted" grep -q "branch -D\|push origin --delete" "$GIT_CALLS"
t_assert_ok "sweep: the swept issue is not counted as this run's merge" \
  grep -q "merged: 0" "$T_TMP/main-out"
# 555 is closed with NO merged loop PR: somebody closed it by hand. Its
# branch may hold unmerged work, so nothing is deleted; the operator is told.
t_assert_fail "sweep: an issue with no merged PR is left alone" \
  grep -q "issue edit 555" "$GH_CALLS"
t_assert_ok "sweep: and is reported" grep -q "#555" "$T_TMP/main-out"
t_teardown

# A smoke run touches nothing, so it must not sweep either.
t_setup; make_stub_env smoke-ok
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
EOF
chmod +x "$STUB/gh"
STUB_REAL_SWEEP=1 run_main --smoke
t_assert_fail "--smoke does not run the startup sweep" grep -q "issue list" "$GH_CALLS"
t_teardown

# (A7) The same for the ARMED-merge scan: when the open-PR list cannot be
# fetched, "no armed merge" is not known, and the log must say so. (This
# scan runs inside a $(…) capture, so its log line travels on stderr.)
t_setup; make_stub_env crash dry
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state open"*) echo "424242" ;;
  *"pr list"*"--state merged"*) printf '[]' ;;
  *"pr list"*"--state open"*) exit 1 ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_ok "a failed open-PR query is logged, not read as 'none armed'" \
  grep -q "could not query GitHub (gh pr list --state open" "$T_TMP/main-out"
t_assert_ok "and the cycle is counted failed" grep -q "failed: 1" "$T_TMP/main-out"
t_teardown

# (A4) The post-mortem could not ASK GitHub. An empty answer from a failed
# `gh` is not "no merge landed", and the log must say which one it was, or a
# network blip reads as a real failure (two of those halt the whole run).
t_setup; make_stub_env crash dry
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"pr list"*"--state merged"*) exit 1 ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_ok "a failed merged-PR query is logged, not read as 'no merge'" \
  grep -q "post-mortem could not query GitHub" "$T_TMP/main-out"
t_teardown

# (B) PENDING: the dead worker armed auto-merge and died waiting for CI.
# The driver adopts the CI watch: polls the PR until it merges, then counts
# the cycle merged. (pr view answers OPEN twice, then MERGED.)
t_setup; make_stub_env crash dry
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
GH_PRVIEW_COUNT="$T_TMP/prview-count"; echo 0 > "$GH_PRVIEW_COUNT"; export GH_PRVIEW_COUNT
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) : ;;
  *"issue list"*"--state open"*) echo "424242" ;;
  *"pr list"*"--state open"*)
    printf '[{"number":9999,"headRefName":"loop/424242-fix-slug","autoMergeRequest":{"enabledAt":"2026-01-01T00:00:00Z"}}]' ;;
  *"pr view 9999"*)
    v="$(cat "${GH_PRVIEW_COUNT:?}")"; v=$((v + 1)); echo "$v" > "$GH_PRVIEW_COUNT"
    if [ "$v" -ge 3 ]; then echo "MERGED"; else echo "OPEN"; fi ;;
  *"issue view 424242"*) echo "OPEN" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_eq "crashed-with-armed-automerge cycle exits 0" "0" "$MAIN_RC"
t_assert_ok "adopted CI watch counts the landing as merged" \
  grep -q "merged: 1" "$T_TMP/main-out"
t_assert_ok "the driver actually polled the PR" grep -q "pr view 9999" "$GH_CALLS"
t_assert_ok "the watch used the poll cadence" grep -q "^60$" "$SLEEP_CALLS"
# A PR without a closing keyword merges without closing its issue. Stripping
# the claim label from a still-open issue would leave it with NO loop:*
# label at all — invisible to triage, untouchable by every future worker —
# so the post-mortem must close it, as the worker's own Step 9 would have.
t_assert_ok "adopted-but-unclosed issue is closed by the post-mortem" \
  grep -q "issue close 424242" "$GH_CALLS"
t_teardown

# (C) PENDING, never lands: the adopted watch must give up at the budget —
# the cycle counts failed (accurately: nothing merged) and the next worker's
# crash recovery can still adopt the issue.
t_setup; make_stub_env crash dry
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state closed"*) : ;;
  *"issue list"*"--state open"*) echo "424242" ;;
  *"pr list"*"--state open"*)
    printf '[{"number":9999,"headRefName":"loop/424242-fix-slug","autoMergeRequest":{"enabledAt":"2026-01-01T00:00:00Z"}}]' ;;
  *"pr view 9999"*) echo "OPEN" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_eq "unlanded adopted watch still exits 0 (single failure, then dry)" "0" "$MAIN_RC"
t_assert_ok "unlanded crash counted failed" grep -q "failed: 1" "$T_TMP/main-out"
# Pins the watch budget: exactly ADOPT_WAIT_SECS / ADOPT_POLL_SECS polls.
t_assert_eq "watch gave up after exactly the adopt budget (ADOPT_WAIT_SECS/ADOPT_POLL_SECS polls)" "$((ADOPT_WAIT_SECS / ADOPT_POLL_SECS))" \
  "$(grep -c '^60$' "$SLEEP_CALLS")"
t_teardown

# (C2) PENDING, then the PR is CLOSED without merging: a failure, at once,
# and NONE of the adopted-merge cleanup may run. Counting it merged would
# close the issue with "the fix merged" and delete the branch holding the
# only copy of the work.
t_setup; make_stub_env crash dry
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) : ;;
  *"issue list"*"--state open"*) echo "424242" ;;
  *"pr list"*"--state open"*)
    printf '[{"number":9999,"headRefName":"loop/424242-fix-slug","autoMergeRequest":{"enabledAt":"2026-01-01T00:00:00Z"}}]' ;;
  *"pr view 9999"*) echo "CLOSED" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_ok "closed-unmerged PR counted failed" grep -q "failed: 1" "$T_TMP/main-out"
t_assert_ok "closed-unmerged PR adds no merge" grep -q "merged: 0" "$T_TMP/main-out"
t_assert_eq "the watch stopped at the first CLOSED answer" "1" \
  "$(grep -c '^60$' "$SLEEP_CALLS")"
t_assert_fail "closed-unmerged PR: the issue is not closed" \
  grep -q "issue close" "$GH_CALLS"
t_assert_fail "closed-unmerged PR: no branch is deleted" \
  grep -q "push origin --delete" "$GIT_CALLS"
t_teardown

# (D) An adopted crash RESETS the consecutive-failure breaker: an honest
# failure followed by a crashed-but-landed cycle is one failure + one merge,
# not the two-in-a-row that halts the run.
t_setup; make_stub_env failed crash dry
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state closed"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_eq "adopted crash resets the consecutive-failure breaker" "0" "$MAIN_RC"
t_assert_ok "ledger shows the merge and the single failure" \
  grep -q "merged: 1, skipped: 0, failed: 1" "$T_TMP/main-out"
t_teardown

# (E) SMOKE guard: a smoke worker touches nothing adoptable by contract
# (SKILL.md smoke mode: "no labels, no issues, no branches"), so a smoke
# crash is a broken environment, full stop. The post-mortem must not scan
# GitHub — stale wreckage from a previous real run (exactly what cairn-ehr#320
# leaves behind) could otherwise make a broken plumbing check exit 0.
t_setup; make_stub_env crash
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state closed"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main --smoke
t_assert_eq "smoke crash never adopts — exits 1" "1" "$MAIN_RC"
t_assert_fail "smoke crash runs no post-mortem" \
  grep -q "post-mortem" "$T_TMP/main-out"
t_teardown

# (F) FORCED-ISSUE scope: with --issue N the driver knows exactly which
# issue the worker owned; wreckage of any OTHER issue must not be adopted —
# the single-shot exit code must reflect the forced issue's fate alone.
t_setup; make_stub_env crash
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state closed"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main --issue 320
t_assert_eq "forced-issue crash ignores other issues' wreckage — exits 1" "1" "$MAIN_RC"
t_assert_fail "no cross-issue adoption in forced mode" \
  grep -q "adopted issue #424242" "$T_TMP/main-out"
t_teardown

# (G) Once only: an issue adopted by one iteration's post-mortem must never
# be adopted again by a later one — the same wreckage re-matched would
# double-count the merge and mask the later crash's real fate.
t_setup; make_stub_env crash crash dry
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state closed"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_eq "re-offered wreckage run still exits 0 (dry after two crashes)" "0" "$MAIN_RC"
t_assert_ok "second crash counted failed, not merged again" \
  grep -q "merged: 1, skipped: 0, failed: 1" "$T_TMP/main-out"
t_teardown

# (H) A watch that gave up is not re-armed: the abandoned issue goes on the
# same once-only list, so a second crash fails FAST (no second adopted
# watch) and the two-failure breaker still fires.
t_setup; make_stub_env crash crash dry
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state closed"*) : ;;
  *"issue list"*"--state open"*) echo "424242" ;;
  *"pr list"*"--state open"*)
    printf '[{"number":9999,"headRefName":"loop/424242-fix-slug","autoMergeRequest":{"enabledAt":"2026-01-01T00:00:00Z"}}]' ;;
  *"pr view 9999"*) echo "OPEN" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_eq "two pending crashes halt the run" "1" "$MAIN_RC"
t_assert_eq "the second crash never re-armed the watch (still one budget of polls)" "$((ADOPT_WAIT_SECS / ADOPT_POLL_SECS))" \
  "$(grep -c '^60$' "$SLEEP_CALLS")"
t_teardown

# (J) merge-pending: a worker that finished its work, saw all checks green
# but auto-merge not yet fired, and wrote the honest outcome instead of
# spinning out its turn (or backgrounding — cairn-ehr#320). The driver owns the
# wait from there: same adoption machinery as a crash, and here the merge
# has landed by the time the driver looks (LANDED path, issue closed by
# the PR's closing keyword).
t_setup; make_stub_env merge-pending dry
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) echo "11" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/11-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *"issue view 11"*) echo "CLOSED" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_eq "merge-pending cycle exits 0" "0" "$MAIN_RC"
t_assert_ok "merge-pending worker's landed merge counted" \
  grep -q "merged: 1" "$T_TMP/main-out"
t_assert_ok "merge-pending is not a failure" \
  grep -q "failed: 0" "$T_TMP/main-out"
t_teardown

# (K) The merge-pending adoption is scoped to the issue the worker DECLARED
# in its outcome file (the stub claude writes issue 11): another cycle's
# wreckage — a different closed claimed issue with a fresh merged PR — must
# never be counted as THIS cycle's merge. (Crashes have no declaration and
# scan wide; merge-pending is the one arm that knows exactly which issue
# the worker owned.)
t_setup; make_stub_env merge-pending dry
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state closed"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_ok "declared-issue scope refuses foreign wreckage" \
  grep -q "merged: 0" "$T_TMP/main-out"
t_assert_ok "unadoptable merge-pending counts failed" \
  grep -q "failed: 1" "$T_TMP/main-out"
t_teardown

# (L) SMOKE guard, merge-pending flavor: a smoke worker opens no PRs by
# contract, so a smoke-mode merge-pending is a broken environment — the
# driver must not scan GitHub, where stale wreckage could green a broken
# plumbing check (same rationale as the smoke-crash guard in (E)).
t_setup; make_stub_env merge-pending
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state closed"*) echo "11" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/11-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main --smoke
t_assert_eq "smoke merge-pending never adopts — exits 1" "1" "$MAIN_RC"
t_assert_fail "smoke merge-pending runs no adoption" \
  grep -q "adopted" "$T_TMP/main-out"
t_teardown

# (F2) Forced-issue precedence, merge-pending flavor: under --issue N the
# OPERATOR's scope is authoritative — a worker whose outcome declares a
# DIFFERENT issue (a bug, or it claimed the wrong one) must not widen the
# adoption to its own declaration: destructive cleanup would land on an
# issue the operator never asked about, and the single-shot exit code
# would report the wrong issue's fate.
t_setup; make_stub_env merge-pending
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state closed"*) echo "11" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/11-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *"issue view 11"*) echo "CLOSED" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main --issue 320
t_assert_eq "forced scope beats the worker's declaration — exits 1" "1" "$MAIN_RC"
t_assert_fail "no adoption of the self-declared issue in forced mode" \
  grep -q "adopted" "$T_TMP/main-out"
t_teardown

# (N) A merge-pending outcome whose issue is null fails CLOSED: with no
# declared issue and no forced issue there is NO legitimate scope, and
# falling back to a wide crash-style scan would reintroduce exactly the
# foreign-wreckage adoption (K) forbids — silently. The worker violated
# the protocol (issue is mandatory for merge-pending); the cycle fails
# and the claimed issue stays recoverable by the next worker's Step 0.
t_setup; make_stub_env merge-pending-noissue dry
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
case "$*" in
  *"issue list"*"--state closed"*) echo "424242" ;;
  *"pr list"*"--state merged"*)
    printf '[{"headRefName":"loop/424242-fix-slug","mergedAt":"2999-01-01T00:00:00Z"}]' ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_ok "null-issue merge-pending adopts nothing" \
  grep -q "merged: 0" "$T_TMP/main-out"
t_assert_ok "null-issue merge-pending counts failed" \
  grep -q "failed: 1" "$T_TMP/main-out"
t_assert_ok "the missing declaration is logged" \
  grep -q "without an issue number" "$T_TMP/main-out"
t_teardown

# (M) merge-pending, PENDING flavor — the shape the outcome was invented
# for: the PR is still open with auto-merge armed when the driver looks,
# so the driver adopts the CI watch under the worker-declared scope
# (issue 11) and counts the landing. This is the one path that exercises
# pending_automerge_pr with a NON-empty scope: (F)/(F2) reject before the
# PR scan runs, and (B)/(C)/(H) adopt unscoped.
t_setup; make_stub_env merge-pending dry
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
GH_PRVIEW_COUNT="$T_TMP/prview-count"; echo 0 > "$GH_PRVIEW_COUNT"; export GH_PRVIEW_COUNT
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) : ;;
  *"issue list"*"--state open"*) echo "11" ;;
  *"pr list"*"--state open"*)
    printf '[{"number":9999,"headRefName":"loop/11-fix-slug","autoMergeRequest":{"enabledAt":"2026-01-01T00:00:00Z"}}]' ;;
  *"pr view 9999"*)
    v="$(cat "${GH_PRVIEW_COUNT:?}")"; v=$((v + 1)); echo "$v" > "$GH_PRVIEW_COUNT"
    if [ "$v" -ge 2 ]; then echo "MERGED"; else echo "OPEN"; fi ;;
  *"issue view 11"*) echo "CLOSED" ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_eq "scoped pending adoption exits 0" "0" "$MAIN_RC"
t_assert_ok "the adopted watch counted the landing as merged" \
  grep -q "merged: 1" "$T_TMP/main-out"
t_assert_ok "the driver polled the declared issue's armed PR" \
  grep -q "pr view 9999" "$GH_CALLS"
t_teardown

# (I) One merged-PR fetch per post-mortem, not one per candidate issue:
# wreckage-heavy runs (exactly what cairn-ehr#320 leaves behind) can carry several
# stale claimed issues across both states, and every extra `gh pr list`
# call is another chance for a throttled/failed response — silently eaten
# by 2>/dev/null — to hide a landed merge and feed the failure breaker.
t_setup; make_stub_env crash dry
GH_CALLS="$T_TMP/gh-calls"; : > "$GH_CALLS"; export GH_CALLS
cat > "$STUB/gh" <<'EOF'
#!/bin/bash
echo "$@" >> "${GH_CALLS:?}"
case "$*" in
  *"issue list"*"--state closed"*) printf '424242\n555555\n' ;;
  *"issue list"*"--state open"*) : ;;
  *"pr list"*"--state merged"*) printf '[]' ;;
  *) exit 0 ;;
esac
EOF
chmod +x "$STUB/gh"
run_main
t_assert_eq "two stale candidates, one merged-PR fetch" "1" \
  "$(grep -c -- "pr list --state merged" "$GH_CALLS")"
t_teardown

# ---- label taxonomy: agent-filed provenance + skill/driver drift ----
#
# Two independent silent failures are guarded here.
#
# (1) PROVENANCE. Both skills' author gate admits an issue whose author is
#     `hherb`, the operator. But a worker session runs under the operator's
#     OWN gh credentials, so every issue a worker files is authored by
#     `hherb` too and sails through that gate. That closes a loop with no
#     human in it: an agent files an issue, a later agent picks it up as
#     authoritative, works it, and merges it — green CI the only gate. So a
#     worker that misdiagnoses something can promote its own misdiagnosis
#     into main. `loop:agent-filed` is what breaks the loop, and a label the
#     driver never creates cannot break anything.
#
# (2) DRIFT. `gh issue edit --add-label X` FAILS when label X does not
#     exist, so a skill naming a label the driver never creates kills a
#     worker mid-cycle — after it has already claimed the issue. Assert the
#     labels the skills name are a subset of the labels the driver creates.
#     (A `loop:*` glob in prose yields no match: the pattern requires at
#     least one trailing character.)
t_setup
DRIVER_LABELS="$(declare -f setup_labels | grep -oE 'loop:[a-z-]+' | sort -u)"
t_assert_eq "setup_labels creates loop:agent-filed" "loop:agent-filed" \
  "$(printf '%s\n' "$DRIVER_LABELS" | grep -x 'loop:agent-filed' || true)"

SKILLS_DIR="$SCRIPT_DIR/../../.claude/skills"
SKILL_LABELS="$(cat "$SKILLS_DIR/techdebt-loop/SKILL.md" \
                    "$SKILLS_DIR/techdebt-next/SKILL.md" \
                | grep -oE 'loop:[a-z-]+' | sort -u)"
UNCREATED="$(comm -23 <(printf '%s\n' "$SKILL_LABELS") \
                      <(printf '%s\n' "$DRIVER_LABELS") | tr '\n' ' ')"
t_assert_eq "every loop:* label the skills name is created by the driver" "" \
  "$(printf '%s' "$UNCREATED" | sed 's/ *$//')"

# The gate is only real if the WORKER refuses to claim such an issue — triage
# is an LLM judgment call, the claim step is mechanical. Pin both skills'
# prose so the rule cannot be dropped by a later edit without a red test.
# Each pin greps the gate's OWN sentence. The bare label also appears in the
# "label every issue you file" rules, so a pin on the label alone stayed
# green with the whole gate paragraph deleted.
# shellcheck disable=SC2016 # literal backticks: the skill's own markdown
t_assert_ok "worker skill refuses to claim a loop:agent-filed issue" \
  grep -q 'must NOT contain `loop:agent-filed`' "$SKILLS_DIR/techdebt-next/SKILL.md"
t_assert_ok "triage skill withholds eligibility from loop:agent-filed" \
  grep -q "NEVER receives an eligibility label" "$SKILLS_DIR/techdebt-loop/SKILL.md"
# Auto-merge with no required checks merges BEFORE CI runs. The preflight
# that checks for them is prose in the entry skill, so pin that it is there.
t_assert_ok "entry skill probes for required checks before launching" \
  grep -q -- '--required' "$SKILLS_DIR/techdebt-loop/SKILL.md"
t_teardown

t_summary
