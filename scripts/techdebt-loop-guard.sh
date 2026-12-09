#!/bin/bash
# techdebt-loop-guard.sh — a PreToolUse hook for the tech-debt loop's workers.
#
# WHY: .claude/settings.json allows `Bash(gh:*)` and `Bash(git:*)`, so a
# worker session is PERMITTED to run `gh pr merge <pr> --admin`, and the
# operator's login (which every worker runs under) can merge past the
# `protect_main` ruleset. The worker skill forbids it, but a rule in a
# prompt is not a gate. This script is the gate: Claude Code runs it before
# every Bash call (see "hooks" in .claude/settings.json), and it refuses the
# few commands that would put unchecked code on `main`.
#
# WHO IT APPLIES TO: only a worker. The driver (scripts/techdebt-loop.sh)
# sets TECHDEBT_OUTCOME_FILE for each worker it spawns; without that variable
# this script exits 0 at once, so an interactive session is never affected.
#
# CONTRACT (Claude Code hooks): stdin is a JSON object with the command in
# .tool_input.command. Exit 0 = allow. Exit 2 = block, and stderr is shown to
# the model as the reason.
#
# shortcut: this reads the command as text. It stops an honest mistake, not a
# determined one (`uv run python` can do anything; `gh -R x pr merge` and a
# bare `git push` on a checkout of main are not recognised). It can also
# block a harmless command whose quoted text has a line that itself starts
# with one of the refused commands; the message below says what to do then.
# Upgrade to a separate, non-bypass GitHub login for workers if that ever
# matters.
# Compatible with macOS /bin/bash 3.2.
set -u

[ -n "${TECHDEBT_OUTCOME_FILE:-}" ] || exit 0

block() {
  echo "techdebt-loop guard: blocked — $1" >&2
  echo "A worker's only merge command is: gh pr merge <pr> --auto --merge" >&2
  echo "If that text was only part of a commit message, comment or PR body: reword the text and run the command again." >&2
  echo "If you meant to run it: do not look for another way. This is a cycle failure (not a permission denial)." >&2
  exit 2
}

# Inside a worker, a payload we cannot read is refused, not waved through:
# the driver then sees the failed cycle, which is louder than a guard that
# silently stopped guarding.
cmd="$(jq -r '.tool_input.command // empty')" \
  || block "the hook payload could not be read"

# A backslash at the end of a line continues the command on the next one:
# join them, or `gh pr merge 12 \` + `--auto --merge` reads as two commands.
nl=$'\n'
cmd="${cmd//"\\$nl"/ }"

# One command per line: split on the shell's separators, so that
# `git fetch origin main && git push origin loop/12-x` is judged as two
# commands and the first one's `main` does not condemn the second.
cmd="${cmd//&&/$'\n'}"
cmd="${cmd//||/$'\n'}"
cmd="${cmd//;/$'\n'}"
cmd="${cmd//|/$'\n'}"

# Regexes live in variables: bash 3.2 and 4+ disagree on quoting inside [[ =~ ]].
# `start` is where a command may begin: at the start of the piece, after
# shell keywords (`if ! gh …`), and after an opening `(`, `$(`, backtick or
# `var=$(`. Anchoring there is what lets `git commit -m "never push to main"`
# and a PR comment that merely mentions `gh pr merge` through.
start='^[[:space:]]*((if|then|else|elif|do|while|until|time|!|[{])[[:space:]]+)*([^[:space:]]*[(`])?'
re_merge="${start}gh[[:space:]]+pr[[:space:]]+merge([[:space:])]|\$)"
re_push="${start}git[[:space:]]+(-C[[:space:]]+[^[:space:]]+[[:space:]]+)?push([[:space:])]|\$)"
# `main` as a whole ref: after a space, `:`, `+`, `/` or a quote, and at the
# end of a word. `loop/12-fix-main-menu` does not match.
re_main="(^|[[:space:]:+/\"'])main([[:space:]\"')]|\$)"

while IFS= read -r seg; do
  if [[ "$seg" =~ $re_merge ]]; then
    case "$seg" in
      *--admin*)        block "'gh pr merge --admin' merges past the required checks" ;;
      *--disable-auto*) ;;   # disarming auto-merge is the cycle-failure path
      *--auto*)         ;;   # waits for the required checks
      *)                block "'gh pr merge' without --auto merges at once, before CI" ;;
    esac
  fi
  if [[ "$seg" =~ $re_push ]] && [[ "$seg" =~ $re_main ]]; then
    block "a worker never pushes to main; push the loop/<n>-* branch and open a PR"
  fi
done <<< "$cmd"

exit 0
