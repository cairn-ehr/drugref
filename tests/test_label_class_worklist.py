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


_NOW = object()     # "the curator states what the labels read now"


def _rule(conn, a, k, verdict="holds", question_uuid=None, *, level=_NOW, by="t",
          against="t"):
    return curation_property.record_property_ruling(
        conn, subject_moiety_uuid=a, relationship="interacts_with", object_kind="class",
        object_uuid=k, verdict=verdict, reviewed_by=by, reviewed_against=against,
        question_uuid=question_uuid,
        reviewed_level=(curation_property.label_level(conn, a, k) if level is _NOW
                        else level))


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
    """A re-run of an old curation file states the old level: nobody looked again, so
    it writes nothing and must not close the question. Stating today's level is the new
    look, whatever else the ruling repeats (#412)."""
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    first, _ = _rule(conn, a, k, "does_not_hold")
    _read_as(conn, k, "avoid")
    assert _rule(conn, a, k, "does_not_hold", level="monitor") == (first, False)
    assert _asked(conn, a, k) == ("avoid", "does_not_hold", "monitor")
    assert curation_property.reopened_by(conn, first) == ("monitor", "avoid")
    second, written = _rule(conn, a, k, "does_not_hold", level="avoid")
    assert written and _asked(conn, a, k) is None
    assert conn.execute(
        "SELECT curated_property_ruling_id, label_level_at_ruling "
        "FROM drugref.curated_property_ruling ORDER BY 1").fetchall() == [
        (first, "monitor"), (second, "avoid")]


# ---- #412: a ruling is made against the level the curator reviewed ------------


@pytest.mark.parametrize("change", [
    {"verdict": "cannot_establish"}, {"by": "someone else"}, {"against": "next"},
    {"question_uuid": "registered"}])
def test_a_ruling_against_an_outdated_level_is_refused(conn, world, change):  # noqa: F811
    """The race: the curator read "monitor", an ingest landed, and the labels now read
    "contraindicated". Saving would dismiss a contraindication nobody looked at."""
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    if "question_uuid" in change:
        change = {"question_uuid": _registered(conn, r, a, k)[0]}
    first, _ = _rule(conn, a, k, "does_not_hold")
    _read_as(conn, k, "contraindicated")
    with pytest.raises(ValueError, match="read contraindicated .* not monitor"):
        _rule(conn, a, k, **{"verdict": "does_not_hold", "level": "monitor", **change})
    assert _asked(conn, a, k) == ("contraindicated", "does_not_hold", "monitor")
    assert conn.execute("SELECT count(*) FROM drugref.curated_property_ruling "
                        ).fetchone() == (1,)


@pytest.mark.parametrize("verdict", ["holds", "does_not_hold", "cannot_establish"])
def test_a_first_ruling_against_the_wrong_level_is_refused(
        conn, world, verdict):  # noqa: F811
    """Whichever way it is wrong: weaker, stronger, or "no label names this class"."""
    r, k, a, _b = world
    _occ(conn, r, k, level="avoid")
    _label(conn, r, a, "S1")
    for level in ("monitor", "contraindicated", None):
        with pytest.raises(ValueError, match="read avoid"):
            _rule(conn, a, k, verdict, level=level)
    assert _rule(conn, a, k, verdict, level="avoid")[1] is True


def test_a_level_stated_where_no_label_names_the_class_is_refused(
        conn, world):  # noqa: F811
    _r, k, a, b = world
    with pytest.raises(ValueError, match="no label .* not avoid"):
        _rule(conn, a, k, level="avoid")
    # Two drugs, or a condition, have no label reading at all.
    with pytest.raises(ValueError, match="only a drug and a class"):
        curation_property.record_property_ruling(
            conn, subject_moiety_uuid=a, relationship="interacts_with",
            object_kind="moiety", object_uuid=b, verdict="holds", reviewed_by="t",
            reviewed_against="t", reviewed_level="avoid")


def test_a_changed_verdict_is_a_new_look_and_records_todays_reading(
        conn, world):  # noqa: F811
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    _rule(conn, a, k, "does_not_hold")
    _read_as(conn, k, "avoid")
    _rule(conn, a, k, "cannot_establish")
    assert _asked(conn, a, k) is None


# ---- #413: a question that comes back is open again ----------------------------


def _state(conn, question):
    """The question's state as the worklist shows it, or None: not listed."""
    found = conn.execute("SELECT state FROM drugref.question_worklist "
                         "WHERE question_uuid = %s", (question,)).fetchone()
    return found and found[0]


@pytest.mark.parametrize("seen_closed", [True, False])
@pytest.mark.parametrize("state", ["withdrawn", "answered"])
def test_labels_that_strengthen_reopen_a_put_away_question(
        conn, world, state, seen_closed):  # noqa: F811
    """seen_closed=False is the usual order: the ruling is made between two ingests and
    the second one already reads stronger, so no ingest ever saw the gap closed."""
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    question = _registered(conn, r, a, k)[0]
    _rule(conn, a, k, "does_not_hold", question_uuid=question)
    questions.set_state(conn, question, state, "ruled on", r)
    if seen_closed:
        _registered(conn, r, a, k)
        assert _state(conn, question) is None
    _read_as(conn, k, "contraindicated")
    _registered(conn, r, a, k)
    assert _state(conn, question) == "open"
    # Put away again after the stronger reading was seen: the next ingest leaves it.
    questions.set_state(conn, question, state, "seen it", r)
    _registered(conn, r, a, k)
    assert _state(conn, question) == (None if state == "withdrawn" else state)


@pytest.mark.parametrize("state", ["withdrawn", "answered"])
def test_labels_that_strengthen_reopen_a_question_put_away_with_no_ruling(
        conn, world, state):  # noqa: F811
    """Its gap never closed, so only the rank rule of `questions._came_back` brings it
    back. The test above no longer reaches that rule: its ruling closes the gap, and
    `set_state` then records the closure (issue 417)."""
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    question = _registered(conn, r, a, k)[0]
    questions.set_state(conn, question, state, "not worth asking", r)
    _read_as(conn, k, "contraindicated")
    _registered(conn, r, a, k)
    assert _state(conn, question) == "open"


def test_only_a_drug_class_interaction_may_carry_a_label_level(conn, world):  # noqa: F811
    _r, k, a, b = world
    with pytest.raises(psycopg.errors.CheckViolation), conn.transaction():
        conn.execute(
            "INSERT INTO drugref.curated_property_ruling (subject_moiety_uuid, "
            "object_moiety_uuid, relationship, verdict, source, reviewed_by, "
            "reviewed_against, label_level_at_ruling) VALUES "
            "(least(%(a)s, %(b)s), greatest(%(a)s, %(b)s), 'interacts_with', 'holds', "
            "'DRUGREF', 't', 't', 'avoid')", {"a": a, "b": b})
