"""Fail a pull request whose DESCRIPTION would close an issue by accident (issue 124).

THE OTHER HALF OF `commit_lint`. GitHub closes an issue when a merged pull request's
description puts a closing keyword immediately before a reference to it, exactly as it
does for a commit message. The commit hook never sees a description. PR 377 wrote

    **Found, not fixed: #376.** If the two commits overlap, ...

a sentence saying the issue was still open, and GitHub closed it on merge.

HOW A DESCRIPTION SAYS A CLOSE IS MEANT (owner ruling, 2026-12-17): the close stands
ALONE ON ITS OWN LINE, which is how this repo's PRs already write it. Any other closing
keyword next to a reference fails the check. The rule is per LINE, not per PR, so a
description that closes one issue on purpose is still checked for a second, accidental
one. (A label on the PR was the other candidate. It would switch the check off for the
whole description.)

WHERE THE RULE LIVES. The keyword list, the adjacency rule and the "alone on its line"
test are all in `commit_lint`. This module adds only the PR wording and the entry point.

HOW IT RUNS: `.github/workflows/pr-body.yml`, on every pull request event that can
change the description or the commit the check is reported on. The description arrives
in the `PR_BODY` environment variable.

STANDARD LIBRARY ONLY, and `from __future__ import annotations`, for `commit_lint`'s
reason: the workflow runs it with the runner's own `python3`, without installing the
project, so the check takes seconds and cannot fail on a dependency.

WHAT IT STILL CANNOT COVER: a commit message that reaches `main` without passing the
local hook (a clone where the hook was never installed). CI does not read the commits'
messages.
"""
from __future__ import annotations

import os
import sys
from collections.abc import Mapping, Sequence

from drugref import commit_lint
from drugref.commit_lint import ClosingReference

#: The environment variable the workflow puts the description in.
BODY_VARIABLE = "PR_BODY"


def unintended_closes(body: str) -> tuple[ClosingReference, ...]:
    """Every close in `body` that does not stand alone on its own line. PURE.

    Lines that are nothing but closes are the deliberate form
    (`commit_lint.closes_alone`) and are dropped first. Whatever `commit_lint.scan` then
    finds is a closing keyword sitting next to a reference inside other text, which is
    how an accident looks.

    An empty description returns `()`: it closes nothing.
    """
    prose = "\n".join(line for line in body.splitlines()
                      if not commit_lint.closes_alone(line))
    return commit_lint.scan(prose)


# The same three fields as `commit_lint._REPORT`, with advice a PR author can act on.
_REPORT = """\
drugref: this pull request description would CLOSE {plural} on GitHub when the
pull request merges, and nothing in it says that is intended.

{offences}
GitHub closes an issue whenever one of its keywords -- close/closes/closed,
fix/fixes/fixed, resolve/resolves/resolved -- sits immediately before a reference to
it, EVEN IN A SENTENCE THAT SAYS THE OPPOSITE: "Found, not fixed" in front of an issue
number closed that issue when PR 377 merged.

  * If you did NOT mean to close it, write the number WITHOUT the `#`: {suggestion}.
  * If you DID mean to close it, put the close alone on its own line: the keyword, a
    space and the reference, with nothing else on that line.

Then edit the description. This check runs again on every edit.
"""


def report(found: Sequence[ClosingReference]) -> str:
    """The notice shown in the failed check's log. PURE."""
    return commit_lint.report(found, template=_REPORT)


def main(environ: Mapping[str, str] | None = None) -> int:
    """Check the description in `PR_BODY`: 0 passes, 1 is a finding, 2 a broken setup.

    `environ` is a parameter so the tests call this directly instead of patching the
    process environment.

    A MISSING VARIABLE IS NOT AN EMPTY DESCRIPTION. GitHub hands an empty description
    over as an empty string, which closes nothing and passes. A variable that is not
    set at all means the workflow no longer passes the description, and a check that
    passed then would read nothing for ever. That is status 2, not 0.
    """
    environ = os.environ if environ is None else environ
    if BODY_VARIABLE not in environ:
        print(f"drugref: {BODY_VARIABLE} is not set, so there is no pull request "
              "description to check. The workflow must pass it.", file=sys.stderr)
        return 2
    found = unintended_closes(environ[BODY_VARIABLE])
    if not found:
        return 0
    print(report(found), file=sys.stderr)
    return 1


if __name__ == "__main__":                                  # pragma: no cover
    # Covered by `tests/test_pr_body_lint.py`, which runs this module as a subprocess
    # the way the workflow does.
    sys.exit(main())
