"""Gap kind unconfirmed_label_class_statement (Task 8). DB-gated.

A machine-read label statement about a (drug, class) pair becomes a curator question;
only a curator's `holds` ruling promotes it (to class_asserted_property).
"""
import psycopg
import pytest

from drugref import spl_evidence
from drugref import citation_audit, curation_property, ids, questions
from tests.test_spl_class_schema import KEY, _label, _occ, world  # noqa: F401  (fixture)

KIND = "unconfirmed_label_class_statement"


def _registered(conn, r, a, k):
    """Run the registry for real and return the pair's question row (or None)."""
    questions.register_from_gaps(conn, r)
    return conn.execute(
        "SELECT question_uuid, question_text, gap_key FROM drugref.open_question "
        "WHERE gap_kind = %s AND gap_key = %s", (KIND, f"SPLCLASS:{a}:{k}")).fetchone()


def _rule(conn, a, k, verdict="holds", question_uuid=None):
    return curation_property.record_property_ruling(
        conn, subject_moiety_uuid=a, relationship="interacts_with", object_kind="class",
        object_uuid=k, verdict=verdict, reviewed_by="t", reviewed_against="t",
        question_uuid=question_uuid)


def test_label_class_question_registered_after_register_from_gaps(conn, world):  # noqa: F811
    r, k, a, _b = world
    _occ(conn, r, k)
    _label(conn, r, a, "S1")
    q, text, _key = _registered(conn, r, a, k)
    assert q == ids.mint_question_uuid(KIND, f"SPLCLASS:{a}:{k}")
    assert "1 of 1 label(s)" in text and "avoid" in text
    assert "machine-read, not confirmed" in text
    assert text.endswith("Answering does not change prescribing alerts.")
    assert "safe" not in text.lower()


def test_question_text_counts_labels_at_the_strongest_level(conn, world):  # noqa: F811
    """3 labels, only 1 saying the strongest level: the text must say '1 of 3'."""
    r, k, a, _b = world
    k2, k3 = "b" * 64, "c" * 64
    spl_evidence.write_wordings(
        conn, [spl_evidence.WordingRow(text_key=t, char_length=1_000, label_count=1)
               for t in (k2, k3)], ingest_run_id=r, source="SPL")
    _occ(conn, r, k, level="avoid")
    _occ(conn, r, k, level="not_read", rule=None, text_key=k2)
    _occ(conn, r, k, level="monitor", rule="monitor.x", text_key=k3)
    for sid, key in (("S1", KEY), ("S2", k2), ("S3", k3)):
        _label(conn, r, a, sid, text_key=key)
    text = _registered(conn, r, a, k)[1]
    assert "1 of 3 label(s)" in text and "say avoid" in text


def test_ruling_may_cite_label_class_question(conn, world):  # noqa: F811
    r, k, a, _b = world
    _occ(conn, r, k)
    _label(conn, r, a, "S1")
    q = _registered(conn, r, a, k)[0]
    assert _rule(conn, a, k, question_uuid=q)[1] is True


def test_ruling_refuses_label_question_for_other_class(conn, world):  # noqa: F811
    from tests import class_profile_world as w
    r, k, a, _b = world
    other = w.klass(conn, r, "Fibrates")
    _occ(conn, r, k)
    _label(conn, r, a, "S1")
    q = _registered(conn, r, a, k)[0]
    with pytest.raises(ValueError, match="does not ask about this row"):
        _rule(conn, a, other, question_uuid=q)


def test_holds_ruling_promotes_and_leaves_worklist(conn, world):  # noqa: F811
    r, k, a, b = world
    _occ(conn, r, k)
    _label(conn, r, a, "S1")
    gap = "SELECT count(*) FROM drugref.gap_unconfirmed_label_class_statement"
    # A drug -> class rule is asserted on the OBJECT class: (class, interacts_with, drug).
    prop = ("SELECT count(*) FROM drugref.class_asserted_property WHERE class_uuid = %s "
            "AND relationship = 'interacts_with' AND object_kind = 'moiety' "
            "AND object_uuid = %s")
    # Machine-read alone promotes nothing.
    assert conn.execute(gap).fetchone() == (1,)
    assert conn.execute(prop, (k, a)).fetchone() == (0,)
    _rule(conn, a, k, "holds")
    assert conn.execute(gap).fetchone() == (0,)
    assert conn.execute(prop, (k, a)).fetchone() == (1,)


def test_citation_census_accepts_label_question(conn, world):  # noqa: F811
    r, k, a, _b = world
    _occ(conn, r, k)
    _label(conn, r, a, "S1")
    _rule(conn, a, k, question_uuid=_registered(conn, r, a, k)[0])
    assert citation_audit.miscited(conn) == []


def test_worklist_orders_label_statements_strongest_level_first(conn, world):  # noqa: F811
    """#217 (design §6.4): a curator meets contraindicated before monitor.

    question_uuid is a hash, so without priority_rank the two pairs come back in an
    order unrelated to strength. The query restates the view's full ORDER BY (db/008:
    it is not guaranteed through a wrapping query); the viewdef check below pins that
    the view itself still sorts by the rank, after the tier and the kind.
    """
    from tests import class_profile_world as w
    r, k, a, b = world
    k2 = "b" * 64
    spl_evidence.write_wordings(
        conn, [spl_evidence.WordingRow(text_key=k2, char_length=1_000, label_count=1)],
        ingest_run_id=r, source="SPL")
    weak = w.klass(conn, r, "Fibrates")
    _occ(conn, r, k, level="contraindicated", rule="contraindicated.x")
    _occ(conn, r, weak, level="monitor", rule="monitor.x", text_key=k2)
    _label(conn, r, a, "S1")
    _label(conn, r, b, "S2", text_key=k2)
    questions.register_from_gaps(conn, r)
    rows = conn.execute(
        "SELECT gap_key, priority_rank FROM drugref.question_worklist WHERE gap_kind = %s "
        "ORDER BY cheapest_unchecked_rank NULLS LAST, gap_kind, priority_rank NULLS LAST, "
        "question_uuid", (KIND,)).fetchall()
    assert rows == [(f"SPLCLASS:{a}:{k}", 1), (f"SPLCLASS:{b}:{weak}", 4)]
    (viewdef,) = conn.execute(
        "SELECT pg_get_viewdef('drugref.question_worklist'::regclass)").fetchone()
    # Postgres renders the view's ORDER BY without NULLS LAST (the ASC default).
    assert viewdef.rstrip().endswith("q.gap_kind, q.priority_rank, q.question_uuid;")
    # A kind without rank_sql stores NULL, never a rank borrowed from another kind.
    ranked, unranked_kind_rows = conn.execute(
        "SELECT count(*) FILTER (WHERE priority_rank IS NOT NULL), count(*) "
        "FROM drugref.open_question WHERE gap_kind <> %s", (KIND,)).fetchone()
    assert ranked == 0 and unranked_kind_rows > 0


def test_priority_rank_follows_the_reading_on_re_derivation(conn, world):  # noqa: F811
    """The rank is derived like the text: a re-run refreshes it, never keeps a stale one."""
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    rank = ("SELECT priority_rank FROM drugref.open_question WHERE gap_kind = %s "
            "AND gap_key = %s")
    key = f"SPLCLASS:{a}:{k}"
    questions.register_from_gaps(conn, r)
    assert conn.execute(rank, (KIND, key)).fetchone() == (4,)
    conn.execute("UPDATE drugref.spl_class_occurrence SET advice_level = 'avoid', "
                 "advice_rule = 'avoid.x' WHERE class_uuid = %s", (k,))
    questions.register_from_gaps(conn, r)
    assert conn.execute(rank, (KIND, key)).fetchone() == (2,)


# ---- #222: a ruling made against a weaker label reading is asked again --------


def _read_as(conn, k, level):
    """The labels' reading of class `k` becomes `level`, as a later release's would."""
    conn.execute("UPDATE drugref.spl_class_occurrence SET advice_level = %s, "
                 "advice_rule = CASE WHEN %s = 'not_read' THEN NULL ELSE %s || '.x' END "
                 "WHERE class_uuid = %s", (level, level, level, k))


def _asked(conn, a, k):
    """(strongest level now, ruled verdict, level at ruling), or None: not asked."""
    return conn.execute(
        "SELECT strongest_level, ruled_verdict, label_level_at_ruling "
        "FROM drugref.gap_unconfirmed_label_class_statement "
        "WHERE moiety_uuid = %s AND class_uuid = %s", (a, k)).fetchone()


@pytest.mark.parametrize("verdict", ["does_not_hold", "cannot_establish"])
def test_a_negative_ruling_is_asked_again_when_labels_read_stronger(
        conn, world, verdict):  # noqa: F811
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    question = _registered(conn, r, a, k)[0]
    _rule(conn, a, k, verdict, question_uuid=question)
    assert _asked(conn, a, k) is None
    current = "SELECT is_current FROM drugref.open_question WHERE question_uuid = %s"
    _registered(conn, r, a, k)     # the registry runs while the ruling stands
    assert conn.execute(current, (question,)).fetchone() == (False,)
    _read_as(conn, k, "contraindicated")
    assert _asked(conn, a, k) == ("contraindicated", verdict, "monitor")
    # Same question id, and the text says why it is back.
    back, text, _key = _registered(conn, r, a, k)
    assert back == question
    assert conn.execute(current, (back,)).fetchone() == (True,)
    said = {"does_not_hold": "does not hold",
            "cannot_establish": "cannot be established"}[verdict]
    assert f'ruled "{said}" when the labels read monitor' in text
    assert "safe" not in text.lower()


@pytest.mark.parametrize("now", ["avoid", "adjust_dose", "monitor", "not_read"])
def test_a_ruling_stands_while_labels_read_no_stronger(conn, world, now):  # noqa: F811
    r, k, a, _b = world
    _occ(conn, r, k, level="avoid")
    _label(conn, r, a, "S1")
    _rule(conn, a, k, "does_not_hold")
    _read_as(conn, k, now)
    assert _asked(conn, a, k) is None


def test_a_holds_ruling_is_never_asked_again(conn, world):  # noqa: F811
    """`holds` already confirms the interaction; stronger wording contradicts nothing."""
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    _rule(conn, a, k, "holds")
    _read_as(conn, k, "contraindicated")
    assert _asked(conn, a, k) is None


@pytest.mark.parametrize("before", [None, "not_read"])
def test_a_ruling_made_before_any_strength_was_read_is_asked_once_one_is(
        conn, world, before):  # noqa: F811
    r, k, a, _b = world
    _occ(conn, r, k, level=before or "monitor", rule=None if before else "monitor.x")
    if before:
        _label(conn, r, a, "S1")
    _rule(conn, a, k, "does_not_hold")
    if not before:
        _label(conn, r, a, "S1")
    _read_as(conn, k, "monitor")
    assert _asked(conn, a, k) == ("monitor", "does_not_hold", before)
    text = _registered(conn, r, a, k)[1]
    assert 'ruled "does not hold" when no label advice strength was on record' in text


def test_ruling_again_closes_it_but_repeating_the_old_ruling_does_not(
        conn, world):  # noqa: F811
    """A re-run of an old curation file has the old `reviewed_against`: nobody looked
    again, so it must not close the question."""
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    first, _ = _rule(conn, a, k, "does_not_hold")
    _read_as(conn, k, "avoid")
    assert _rule(conn, a, k, "does_not_hold") == (first, False)
    assert _asked(conn, a, k) is not None
    second, written = curation_property.record_property_ruling(
        conn, subject_moiety_uuid=a, relationship="interacts_with", object_kind="class",
        object_uuid=k, verdict="does_not_hold", reviewed_by="t",
        reviewed_against="next release")
    assert written and _asked(conn, a, k) is None
    assert conn.execute(
        "SELECT curated_property_ruling_id, label_level_at_ruling "
        "FROM drugref.curated_property_ruling ORDER BY 1").fetchall() == [
        (first, "monitor"), (second, "avoid")]


@pytest.mark.parametrize("changed", ["question_uuid", "reviewed_by"])
def test_new_paperwork_on_the_old_review_does_not_close_it(
        conn, world, changed):  # noqa: F811
    """Citing the question, or another name, on the same verdict and the same
    `reviewed_against` is a new row (new provenance) but not a new look at the labels:
    the row keeps the level the review was made against, so the question stays."""
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    question = _registered(conn, r, a, k)[0]
    first, _ = _rule(conn, a, k, "does_not_hold")
    _read_as(conn, k, "avoid")
    paperwork = {"question_uuid": {"question_uuid": question, "reviewed_by": "t"},
                 "reviewed_by": {"reviewed_by": "someone else"}}[changed]
    second, written = curation_property.record_property_ruling(
        conn, subject_moiety_uuid=a, relationship="interacts_with", object_kind="class",
        object_uuid=k, verdict="does_not_hold", reviewed_against="t", **paperwork)
    assert written and second != first
    assert _asked(conn, a, k) == ("avoid", "does_not_hold", "monitor")
    assert curation_property.reopened_by(conn, second) == ("monitor", "avoid")


def test_a_changed_verdict_is_a_new_look_and_records_todays_reading(
        conn, world):  # noqa: F811
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    _rule(conn, a, k, "does_not_hold")
    _read_as(conn, k, "avoid")
    _rule(conn, a, k, "cannot_establish")
    assert _asked(conn, a, k) is None


def test_only_a_drug_class_interaction_may_carry_a_label_level(conn, world):  # noqa: F811
    _r, k, a, b = world
    with pytest.raises(psycopg.errors.CheckViolation), conn.transaction():
        conn.execute(
            "INSERT INTO drugref.curated_property_ruling (subject_moiety_uuid, "
            "object_moiety_uuid, relationship, verdict, source, reviewed_by, "
            "reviewed_against, label_level_at_ruling) VALUES "
            "(least(%(a)s, %(b)s), greatest(%(a)s, %(b)s), 'interacts_with', 'holds', "
            "'DRUGREF', 't', 't', 'avoid')", {"a": a, "b": b})
