"""Lab-effect quote windows (#294): the pure builder and db/094's budget trigger.

The trigger is watched REFUSING, not only accepting (db/050's lesson, as in
tests/test_spl_schema.py's budget tests): a budget nobody saw reject anything is a
guard that may pass vacuously. Its second rule is the lab ingest's own: no quote for a
wording any label carries in its drug_interactions section, which the DDI ingest
already quotes up to the same 25% (design spec 6.4).
"""
import psycopg
import pytest

from drugref import spl_evidence
from drugref import spl_lab_evidence as ev
from drugref.ingest import spl_lab, spl_lab_quote, spl_quote
from tests import lab_effect_world as lw


def _occ(key, start, end, term="hyperkalemia", role="causes"):
    return ev.OccurrenceRow(
        text_key=key, char_start=start, char_end=end, term_id=term,
        direction_read="high", role_read=role,
        role_rule=None if role == "not_read" else "r",
        co_medication_moiety_uuid=None, co_medication_class_uuid=None,
        scope="sentence", scope_start=start, scope_end=end)


def _label(set_id, *sections):
    return spl_lab.LabLabel(set_id=set_id, version="1", effective_time=None, uniis=(),
                            sections=tuple(sections))


# --------------------------------------------------------------------------
# The pure builder
# --------------------------------------------------------------------------

def test_a_wording_carried_in_drug_interactions_ANYWHERE_is_unquotable():
    """One label's drug_interactions is enough: the same bytes are the DDI ingest's
    wording, and two quote tables on one wording could publish 50% of it."""
    labels = [_label("a", ("warnings", "k1"), ("drug_interactions", "k2")),
              _label("b", ("precautions", "k2"), ("warnings", "k3"))]
    assert spl_lab_quote.unquotable_wordings(labels) == frozenset({"k2"})


def test_the_first_occurrence_of_each_term_earns_a_window_in_document_order():
    text = "x" * 2_000                                  # budget 500
    rows = spl_lab_quote.quote_rows(
        {"k1": text},
        [_occ("k1", 500, 512), _occ("k1", 100, 112),                # hyperkalemia twice
         _occ("k1", 800, 815, term="thrombocytopenia")],
        unquotable=frozenset())
    assert [(r.ordinal, r.char_start, r.char_end) for r in rows] == [
        (0, 40, 172), (1, 740, 875)]
    assert all(r.quote_text == text[r.char_start:r.char_end] for r in rows)


def test_the_same_term_in_ANOTHER_ROLE_is_another_statement_and_earns_a_window():
    """Keyed on the reading, not the term: measured on the corpus, term-keyed windows
    covered 99.4% of terms but only 82.2% of statements, because "hyperkalemia" read
    first as a cause left its later monitoring reading unquoted."""
    rows = spl_lab_quote.quote_rows(
        {"k1": "x" * 2_000},
        [_occ("k1", 100, 112), _occ("k1", 300, 312),              # causes twice
         _occ("k1", 800, 812, role="monitoring")],
        unquotable=frozenset())
    assert [(r.char_start, r.char_end) for r in rows] == [(40, 172), (740, 872)]


def test_a_precondition_spends_no_budget():
    """not_an_effect never reaches the read view, so it earns no quote."""
    rows = spl_lab_quote.quote_rows(
        {"k1": "x" * 1_000}, [_occ("k1", 100, 112, role="not_an_effect")],
        unquotable=frozenset())
    assert rows == []


def test_an_unquotable_wording_gets_no_rows():
    rows = spl_lab_quote.quote_rows(
        {"k1": "x" * 1_000}, [_occ("k1", 100, 112)], unquotable=frozenset({"k1"}))
    assert rows == []


def test_the_builder_never_spends_more_than_the_budget():
    text = "x" * 400                                    # budget 100
    rows = spl_lab_quote.quote_rows(
        {"k1": text}, [_occ("k1", s, s + 5, term=t) for s, t in
                       ((0, "hyperkalemia"), (150, "hypokalemia"), (300, "anemia"))],
        unquotable=frozenset())
    assert sum(r.char_end - r.char_start for r in rows) <= spl_quote.quote_budget(400)


# --------------------------------------------------------------------------
# db/094: the table and its budget trigger
# --------------------------------------------------------------------------

@pytest.fixture
def run(conn):
    run = lw.lab_run(conn)
    lw.label(conn, run, "set-1", None)
    lw.section(conn, run, "set-1", "warnings", "k1")      # char_count 1,000: budget 250
    return run


def _quotes(conn, run, *spans, key="k1"):
    ev.write(conn, spl_evidence.QuoteRow,
             [spl_evidence.QuoteRow(text_key=key, ordinal=i, char_start=s, char_end=e,
                                    quote_text="x" * (e - s))
              for i, (s, e) in enumerate(spans)],
             ingest_run_id=run, source=spl_lab.SOURCE)


def test_windows_within_the_budget_are_accepted(conn, run):
    _quotes(conn, run, (0, 120), (500, 620))
    conn.execute("SET CONSTRAINTS ALL IMMEDIATE")


def test_a_wording_quoted_EXACTLY_to_the_budget_is_accepted(conn, run):
    _quotes(conn, run, (0, spl_quote.quote_budget(1_000)))
    conn.execute("SET CONSTRAINTS ALL IMMEDIATE")


def test_ONE_CHARACTER_over_the_budget_is_REFUSED(conn, run):
    _quotes(conn, run, (0, spl_quote.quote_budget(1_000) + 1))
    with pytest.raises(psycopg.errors.RaiseException, match="over the budget"):
        conn.execute("SET CONSTRAINTS ALL IMMEDIATE")


def test_OVERLAPPING_windows_are_refused(conn, run):
    _quotes(conn, run, (0, 100), (50, 150))
    with pytest.raises(psycopg.errors.RaiseException, match="overlapping"):
        conn.execute("SET CONSTRAINTS ALL IMMEDIATE")


def test_a_window_past_the_END_of_the_wording_is_refused(conn, run):
    _quotes(conn, run, (950, 1_050))
    with pytest.raises(psycopg.errors.RaiseException, match="end past"):
        conn.execute("SET CONSTRAINTS ALL IMMEDIATE")


def test_a_quote_on_a_DRUG_INTERACTIONS_wording_is_REFUSED(conn, run):
    """Even when another label carries the same wording in a quotable section."""
    lw.label(conn, run, "set-2", None)
    conn.execute("INSERT INTO drugref.spl_lab_label_section (ingest_run, source, "
                 "set_id, version, section, text_key) "
                 "VALUES (%s, 'SPL_LAB', 'set-2', '1', %s, 'k1')",
                 (run, spl_lab_quote.UNQUOTED_SECTION))
    _quotes(conn, run, (0, 10))
    with pytest.raises(psycopg.errors.RaiseException, match="drug_interactions"):
        conn.execute("SET CONSTRAINTS ALL IMMEDIATE")


def test_the_quote_table_refuses_the_ddi_source(conn, run):
    with pytest.raises(psycopg.errors.CheckViolation):
        conn.execute("INSERT INTO drugref.spl_lab_wording_quote (ingest_run, source, "
                     "text_key, ordinal, char_start, char_end, quote_text) "
                     "VALUES (%s, 'SPL', 'k1', 0, 0, 1, 'x')", (run,))


def test_the_stored_text_must_be_as_long_as_its_offsets_claim(conn, run):
    with pytest.raises(psycopg.errors.CheckViolation):
        conn.execute("INSERT INTO drugref.spl_lab_wording_quote (ingest_run, source, "
                     "text_key, ordinal, char_start, char_end, quote_text) "
                     "VALUES (%s, 'SPL_LAB', 'k1', 0, 0, 100, 'short')", (run,))


def test_the_trigger_spends_the_SAME_budget_and_names_the_SAME_section(conn):
    """Read off the deployed trigger, never retyped (test_spl_schema's rule)."""
    (prosrc,) = conn.execute(
        "SELECT prosrc FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace "
        " WHERE n.nspname = 'drugref' AND p.proname = 'spl_lab_wording_quote_budget'"
    ).fetchone()
    assert f"ceil({spl_quote.QUOTE_SHARE} * wording_length)" in prosrc, prosrc
    assert f"'{spl_lab_quote.UNQUOTED_SECTION}'" in prosrc, prosrc


# --------------------------------------------------------------------------
# The evidence view carries the window containing each span
# --------------------------------------------------------------------------

def test_the_evidence_view_carries_the_containing_window(conn, run):
    from tests import class_profile_world as w
    drug = w.moiety(conn, w.run(conn), "spironolactone")
    lw.label(conn, run, "set-3", drug)
    lw.section(conn, run, "set-3", "warnings", "k1")
    lw.reading(conn, run, "k1", "hyperkalemia", char_start=100)    # span 100:110
    lw.reading(conn, run, "k1", "hypokalemia", char_start=600)     # no window
    _quotes(conn, run, (40, 170))
    assert conn.execute(
        "SELECT term_id, quote_start, length(quote_text) "
        "FROM drugref.lab_effect_label_evidence WHERE subject_moiety = %s "
        "ORDER BY term_id", (drug,)).fetchall() == [
        ("hyperkalemia", 40, 130), ("hypokalemia", None, None)]
