# src/drugref/ingest/spl_lab_quote.py
"""Quote windows for the lab-effect ingest (#294). PURE: no database.

The same licensing determination as the DDI ingest (issue #154: bundle a QUOTED
WINDOW only), applied through the same rule, `spl_quote.quotes_for`: +/-60
characters around the FIRST occurrence of each distinct READING, in document
order, merged, until 25% of the wording's characters are spent. The rule is not
restated here; this module only decides which spans feed it.

THREE CHOICES OF THIS MODULE (recorded in the quote-windows results note):

* **What "distinct" means: the reading, not the term.** The DDI rule windows the
  first occurrence of each moiety because a moiety is its statement unit. Here the
  statement unit is (analyte, direction, role, co-medication), so the key is
  `reading_key`. Measured on the corpus, keying on the term alone covered 99.4% of
  terms but only 82.2% of statements: "hyperkalemia" first read as a cause left its
  later monitoring reading with no window, while 89% of the budget went unused.

* **Which spans earn a window.** Every reading except `not_an_effect`: a
  precondition ("do not use in patients with hyperkalemia") never reaches the read
  view, so a quote for it would spend budget on a statement drugref does not make.
  `not_read` readings DO earn one: they are on the curator worklist, and a curator
  reads the window first.
* **Which wordings get none.** Any wording that ANY label carries in its
  `drug_interactions` section. Wordings are de-duplicated across sections, so the
  same bytes may be one label's interactions section and another's precautions;
  the DDI ingest already quotes interactions sections up to 25%, and two quote
  tables on one wording could together publish 50% (design spec 6.4).

db/094's deferred trigger enforces both the budget and the section rule at COMMIT,
so a writer that skipped this module is refused rather than trusted.
"""
from __future__ import annotations

import collections
from collections.abc import Iterable, Mapping

from drugref import spl_evidence
from drugref.ingest import spl_quote

#: The section whose wordings are never quoted here. db/094's trigger is the second
#: home, pinned by `test_the_trigger_spends_the_SAME_budget_and_names_the_SAME_section`.
UNQUOTED_SECTION = "drug_interactions"


def unquotable_wordings(labels: Iterable) -> frozenset[str]:
    """Every text_key some label carries in `UNQUOTED_SECTION`."""
    return frozenset(key for label in labels for section, key in label.sections
                     if section == UNQUOTED_SECTION)


def reading_key(o) -> str:
    """The statement a reading feeds, as one string: term (which fixes the analyte),
    direction, role and co-medication. Two readings with one key need one window."""
    return "|".join((o.term_id, o.direction_read, o.role_read,
                     o.co_medication_moiety_uuid or "",
                     o.co_medication_class_uuid or ""))


def quote_rows(
    wordings: Mapping[str, str], occurrences: Iterable, *, unquotable: frozenset[str],
) -> list[spl_evidence.QuoteRow]:
    """The writable windows for every quotable wording, in key order.

    `wordings` is text_key -> the NORMALISED text the occurrences were read
    against (anything else cuts characters the offsets do not name);
    `occurrences` are `spl_lab_evidence.OccurrenceRow`s.
    """
    spans: dict[str, list[tuple[str, int, int]]] = collections.defaultdict(list)
    for o in occurrences:
        if o.role_read != "not_an_effect" and o.text_key not in unquotable:
            spans[o.text_key].append((reading_key(o), o.char_start, o.char_end))
    rows = []
    for key in sorted(spans):
        text = wordings[key]
        # Document order: `budgeted_windows` keeps the FIRST span per key as given.
        for ordinal, window, _ in spl_quote.quotes_for(text, sorted(
                spans[key], key=lambda s: (s[1], s[2]))):
            rows.append(spl_evidence.QuoteRow.from_window(
                text_key=key, ordinal=ordinal, window=window, text=text))
    return rows
