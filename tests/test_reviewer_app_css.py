"""Issues 313, 368 and 371: layout rules of the reviewer app's stylesheet, read as text.

The reviewer app (``reviewer-app/``) has no frontend test runner, and adding one
would be a new dependency. Every rule below is a single declaration in
``reviewer-app/src/app.css``, so reading the file is enough to pin them. No
database and no browser are needed.
"""

import pathlib
import re

import pytest

CSS = pathlib.Path(__file__).parent.parent / "reviewer-app" / "src" / "app.css"

# The smallest font for text a reviewer must read to check a record. It is NOT a
# floor for all text: badges, pills and field labels stay at 7px on purpose (owner
# decision on issue 368).
MIN_MUST_READ_PX = 8

# The rules that carry such text. Add a selector here only when its text is
# something a reviewer has to read to check a record.
MUST_READ_SELECTORS = [
    ".lab-quote footer",  # the label set id and section a quote came from (issue 313)
    ".lab-quote .lab-quote-warning",  # the warning shown under a label quote
    ".provenance-card dd",  # the provenance values themselves
    ".signed-field-list dt code",  # the field names of the content being signed
    ".decision-preview .no-effect-unread",  # "no label was read" beside a drug given "no effect" (issue 321)
    ".decision-revision .class-joiner-notice",  # members a class "does not hold" does not cover (issue 321)
    # The ingest-made "no effect" list (issue 406): what is listed, from which ingest, and
    # that no label was read.
    ".ingest-no-effect-hint", ".ingest-no-effect-run", ".ingest-no-effect-row span",
    ".decision-preview .lab-preview-line",  # bold preview lines, e.g. "the record changed since this preview" (321)
]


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


@pytest.mark.parametrize("selector", MUST_READ_SELECTORS)
def test_text_a_reviewer_must_read_is_at_least_the_minimum_size(selector):
    """Text a reviewer checks a record against must not be set in 7px or 6px type."""
    font = re.search(r"font:\s*(?:\d+ )?(\d+)px", _declarations(CSS.read_text(), selector))
    assert font, f"the {selector!r} rule no longer sets its size with a `font:` shorthand"
    assert int(font.group(1)) >= MIN_MUST_READ_PX


def test_nothing_on_the_ingest_no_effect_list_is_cut_off():
    """Issue 406: a reviewer vouches for having read every entry. So the list scrolls
    inside its panel (the panel hides what overflows it), and a long name wraps."""
    css = CSS.read_text()
    assert "flex-direction: column" in _declarations(css, ".ingest-no-effect-panel")
    listed = _declarations(css, ".ingest-no-effect-list")
    assert "overflow-y: scroll" in listed and "min-height: 0" in listed
    for selector in (".ingest-no-effect-run", ".ingest-no-effect-row"):
        assert "overflow-wrap: anywhere" in _declarations(css, selector)
    assert not re.search(r"\.ingest-no-effect[^{]*\{[^}]*(ellipsis|nowrap|hidden)", css)


def test_the_quote_warning_stays_amber_inside_an_open_reading_card():
    """Issue 371: the open-reading cards are ``.decision-revision`` articles.

    There ``.decision-revision small`` (a class plus an element) outranks a rule
    on ``.lab-quote-warning`` alone and turns the warning grey. Two classes outrank it.
    """
    assert "color: #8a4b12" in _declarations(CSS.read_text(), ".lab-quote .lab-quote-warning")


def test_a_long_signed_field_name_wraps_inside_its_cell():
    """A field name such as ``co_medication_moiety_uuid`` has no place to break.

    At 8px it is wider than a cell of the two-column signed field list in a small
    window, so without this declaration it would run past the cell's border.
    """
    assert "overflow-wrap: anywhere" in _declarations(
        CSS.read_text(), ".signed-field-list dt code"
    )


def test_the_metrics_grid_collapses_to_two_columns_in_narrow_windows():
    """Four summary cards side by side do not fit a window 760px wide or less."""
    narrow = _media_block(CSS.read_text(), "(max-width: 760px)")
    assert "grid-template-columns: repeat(2, minmax(0, 1fr))" in _declarations(
        narrow, ".metrics"
    )
