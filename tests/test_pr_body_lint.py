"""The pull-request description check (issue 124): the half the commit hook cannot see.

GitHub closes an issue from a PR DESCRIPTION with the same keywords it reads in a commit
message, when the PR merges. PR 377 wrote "Found, not fixed" next to an issue number, in
a sentence saying the issue was still open, and closed it on merge.

THE RULE (owner ruling, 2026-12-17): a close counts as intended only when it stands
alone on its own line, the way this repo's PRs already write it. A closing keyword next
to a reference anywhere else in the description fails the check.

NOTE FOR WHOEVER EDITS THIS FILE: none of these strings reach GitHub (they are not in a
commit message or a PR description), so they can spell real references.
"""
import pathlib
import subprocess
import sys

import pytest

from drugref import pr_body_lint

ROOT = pathlib.Path(__file__).resolve().parent.parent

# THE LINE THAT ACTUALLY HAPPENED, copied from PR 377's description
# (`gh pr view 377 --json body`). It says the issue is NOT fixed and closed it anyway.
_PR_377 = ("**Found, not fixed: #376.** If the two commits overlap, the trigger passes "
           "twice and the key has two live rulings (reproduced).")


def _closes(body: str) -> list[tuple[str, str]]:
    """The (keyword, issue) pairs the check reports for `body`, in order."""
    return [(r.keyword, r.issue) for r in pr_body_lint.unintended_closes(body)]


def test_reports_the_sentence_that_closed_issue_376() -> None:
    assert _closes(_PR_377) == [("fixed", "376")]


@pytest.mark.parametrize("line", [
    "Closes #314",
    "Closes #379.",                 # PR 381's spelling, with the full stop
    "  fixes #368  ",               # any of the nine keywords, any case, any indent
    "Resolves: #12",                # the colon GitHub also accepts
    "Closes https://github.com/cairn-ehr/drugref/issues/314",
    "Closes #314, closes #315",     # GitHub's own form for two issues
])
def test_a_close_alone_on_its_line_is_intended(line: str) -> None:
    body = f"What this PR does.\n\n{line}\n\nMore detail."
    assert _closes(body) == []


def test_an_intended_close_does_not_excuse_an_accidental_one() -> None:
    """Why the opt-out is per line and not per PR: one description can do both."""
    body = f"Closes #314\n\n{_PR_377}"
    assert _closes(body) == [("fixed", "376")]


@pytest.mark.parametrize("line", [
    "- Closes #314",                      # a list item is part of a list, not alone
    "> Closes #314",                      # quoted text
    "This closes #314 for good.",         # inside a sentence
    "Closes #314, #315",                  # GitHub closes 314 only; say each one in full
    "Closes #314 (the lockfile bump)",    # trailing prose
])
def test_a_close_with_anything_else_on_the_line_is_reported(line: str) -> None:
    assert [issue for _keyword, issue in _closes(line)] == ["314"]


@pytest.mark.parametrize("body", [
    "",                                                       # no description at all
    "Found, not fixed: issue 376, which needs a migration.",  # the number without `#`
    "Follows #375; the epic #322 stays open.",                # references, no keyword
])
def test_accepts_descriptions_that_close_nothing(body: str) -> None:
    assert _closes(body) == []


def test_a_heading_that_looks_like_gits_boilerplate_does_not_end_the_scan() -> None:
    """The commit check stops reading at git's own "# On branch ..." block, which git
    deletes before the commit exists. A PR description has no such block: the same
    words there are a markdown heading, and everything after it still reaches GitHub.
    """
    body = "# On branch protection\n\nThis also fixes #12 along the way."
    assert _closes(body) == [("fixes", "12")]


def test_the_report_shows_the_line_and_both_ways_out() -> None:
    text = pr_body_lint.report(pr_body_lint.unintended_closes(_PR_377))
    assert _PR_377 in text
    assert "issue 376" in text              # how to NOT close it
    assert "alone on its own line" in text  # how to close it on purpose
    # The commit hook's escape does not exist for a PR description.
    assert "--no-verify" not in text
    assert "commit message" not in text


def test_main_fails_on_an_accidental_close(capsys) -> None:
    assert pr_body_lint.main({"PR_BODY": _PR_377}) == 1
    assert "#376" in capsys.readouterr().err


def test_main_passes_a_clean_description(capsys) -> None:
    assert pr_body_lint.main({"PR_BODY": "Closes #314\n\nLockfile only."}) == 0
    assert capsys.readouterr().err == ""


def test_main_refuses_to_pass_when_it_was_given_no_description_variable(capsys) -> None:
    """An EMPTY description arrives as an empty string and is fine. A MISSING variable
    means the workflow stopped passing the description, and a check that then passes
    is a check that reads nothing. It must fail, with a different status from a finding.
    """
    assert pr_body_lint.main({}) == 2
    assert "PR_BODY" in capsys.readouterr().err


def test_the_module_runs_the_way_the_workflow_runs_it() -> None:
    """`python -m drugref.pr_body_lint` with the description in the environment and
    only `src` on the path: no `uv sync`, no installed package, standard library only.
    `-I` is not used because it would also drop PYTHONPATH.
    """
    result = subprocess.run(
        [sys.executable, "-m", "drugref.pr_body_lint"],
        env={"PYTHONPATH": str(ROOT / "src"), "PR_BODY": _PR_377},
        capture_output=True, text=True, check=False)
    assert result.returncode == 1
    assert "#376" in result.stderr


def test_the_workflow_hands_the_description_over_safely_and_on_every_edit() -> None:
    """Three things a later edit to the workflow must not lose.

    1. `edited`: the description changes without a push, and the fix for a failed check
       is to edit the description. Without it the check would never go green.
    2. The description travels in an environment variable. It is text anyone opening a
       PR controls; written into the `run:` script it would be executed as shell.
    3. It runs the module these tests cover, not a second copy of the rule in YAML.
    """
    text = (ROOT / ".github" / "workflows" / "pr-body.yml").read_text(encoding="utf-8")
    assert "types: [opened, edited, reopened, synchronize]" in text
    assert "PR_BODY: ${{ github.event.pull_request.body }}" in text
    assert "python3 -m drugref.pr_body_lint" in text
    run_lines = [line for line in text.splitlines() if line.lstrip().startswith("run:")]
    assert run_lines and not any("${{" in line for line in run_lines)
