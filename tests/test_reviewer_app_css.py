"""Issue 313: two layout rules of the reviewer app's stylesheet, read as text.

The reviewer app (``reviewer-app/``) has no frontend test runner, and adding one
would be a new dependency. Both rules below are single declarations in
``reviewer-app/src/app.css``, so reading the file is enough to pin them. No
database and no browser are needed.
"""

import pathlib
import re

CSS = pathlib.Path(__file__).parent.parent / "reviewer-app" / "src" / "app.css"

# The smallest font the quote footer may use. The footer carries provenance (the
# label set id and the section the quote came from), which a reviewer must be able
# to read to check a quote against its source.
MIN_PROVENANCE_PX = 8


def _declarations(css, selector):
    """Return the text between the braces of the first rule for ``selector``.

    ``selector`` must be the whole selector of a one-line rule, as this stylesheet
    writes them: ``.metrics`` does not match ``.metrics article``.
    """
    match = re.search(r"^\s*" + re.escape(selector) + r" \{([^}]*)\}", css, re.M)
    assert match, f"no rule for {selector!r} in {CSS.name}"
    return match.group(1)


def _media_block(css, query):
    """Return the body of the ``@media`` block opened by ``query``.

    The block ends at the first line that starts with ``}``; the rules inside it
    are indented, one per line, so none of them starts that way.
    """
    match = re.search(r"^@media " + re.escape(query) + r" \{\n(.*?)^\}", css, re.M | re.S)
    assert match, f"no @media {query} block in {CSS.name}"
    return match.group(1)


def test_the_quote_footer_is_at_least_the_minimum_provenance_size():
    """The label set id and section under a quote must not be set in 7px type."""
    font = re.search(r"font:\s*(\d+)px", _declarations(CSS.read_text(), ".lab-quote footer"))
    assert font, "the footer rule no longer sets its size with a `font:` shorthand"
    assert int(font.group(1)) >= MIN_PROVENANCE_PX


def test_the_metrics_grid_collapses_to_two_columns_in_narrow_windows():
    """Four summary cards side by side do not fit a window 760px wide or less."""
    narrow = _media_block(CSS.read_text(), "(max-width: 760px)")
    assert "grid-template-columns: repeat(2, minmax(0, 1fr))" in _declarations(
        narrow, ".metrics"
    )
