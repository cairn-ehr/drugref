# tests/test_spl_class_evidence.py
"""Class evidence rows: pure matching + advice reading, the loader, and the writer.

Wordings are synthetic (rule 6): never real label text.
"""
import dataclasses

from drugref import spl_class_evidence as ce, spl_evidence
from drugref.ingest import spl, spl_match
from tests import class_profile_world as w

CU = "11111111-1111-1111-1111-111111111111"
CU2 = "22222222-2222-2222-2222-222222222222"


def _vocab(*pairs):
    return ce.class_vocabulary([
        spl_match.Entry(kind=spl_match.KIND_CLASS, key=k, display=k, class_uuid=u)
        for k, u in pairs])


def test_class_rows_for_wording_reads_advice():
    text = "Use with strong CYP1A2 inhibitors is contraindicated."
    (row,) = ce.class_rows_for_wording("k", text, _vocab(("strong CYP1A2 inhibitors", CU)))
    assert (row.class_uuid, row.advice_level, row.match_form, row.match_ambiguous) == (
        CU, "contraindicated", "stored", False)
    assert text[row.char_start:row.char_end] == "strong CYP1A2 inhibitors"
    assert row.scope_start <= row.char_start and row.scope_end >= row.char_end


def test_class_rows_for_wording_ambiguous_two_rows():
    rows = ce.class_rows_for_wording(
        "k", "Avoid statins.", _vocab(("statins", CU), ("statins", CU2)))
    assert {r.class_uuid for r in rows} == {CU, CU2}
    assert all(r.match_ambiguous for r in rows)


def test_216_the_scope_index_is_computed_once_per_wording(monkeypatch):
    # #216: the reader used to rescan the whole wording for every mention.
    from drugref.ingest import spl_advice_scope
    calls = []
    real = spl_advice_scope.scope_index
    monkeypatch.setattr(spl_advice_scope, "scope_index",
                        lambda text: calls.append(1) or real(text))
    rows = ce.class_rows_for_wording(
        "k", "Avoid statins. Monitor fibrates. Statins again.",
        _vocab(("statins", CU), ("fibrates", CU2)))
    assert len(rows) == 3 and len(calls) == 1


def test_class_rows_empty_when_no_class():
    assert ce.class_rows_for_wording("k", "Nothing here.", _vocab(("statins", CU))) == []


def test_row_fields_follow_db066_column_order():
    assert [f.name for f in dataclasses.fields(ce.ClassOccurrenceRow)] == [
        "text_key", "char_start", "char_end", "class_uuid", "match_ambiguous",
        "match_form", "advice_level", "advice_mixed", "advice_rule", "advice_scope",
        "scope_start", "scope_end"]


def _run(conn):
    return conn.execute(
        "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, writer) "
        "VALUES (%s, '2026-08-22', 'deadbeef', %s) RETURNING ingest_run_id",
        (spl.SOURCE, spl.WRITER)).fetchone()[0]


def test_load_class_entries_excludes_medrt_pk(conn):
    r = _run(conn)
    w.klass(conn, r, "Hidden PK thing [PK]", concept_type="PK")
    cyp = w.klass(conn, r, "CYP3A strong inhibitor [FDA-CYP]", source="FDA-CYP",
                  concept_type="PK")
    entries = ce.load_class_entries(conn)
    assert {e.class_uuid for e in entries} == {str(cyp)}
    assert {e.key for e in entries} >= {"CYP3A strong inhibitor", "strong CYP3A inhibitor"}
    assert all(e.kind == spl_match.KIND_CLASS for e in entries)


def test_write_and_clear_class_occurrences(conn):
    r = _run(conn)
    key = "a" * 64
    spl_evidence.write_wordings(
        conn, [spl_evidence.WordingRow(text_key=key, char_length=1_000, label_count=1)],
        ingest_run_id=r, source=spl.SOURCE)
    k = w.klass(conn, r, "Statins")
    row = ce.ClassOccurrenceRow(
        text_key=key, char_start=1, char_end=8, class_uuid=str(k), match_ambiguous=False,
        match_form="stored", advice_level="avoid", advice_mixed=False,
        advice_rule="avoid.x", advice_scope="sentence", scope_start=0, scope_end=20)
    assert spl_evidence.write_class_occurrences(
        conn, [row], ingest_run_id=r, source=spl.SOURCE) == 1
    count = "SELECT count(*) FROM drugref.spl_class_occurrence"
    assert conn.execute(count).fetchone() == (1,)
    spl_evidence.clear_source_spl(conn, spl.SOURCE)
    assert conn.execute(count).fetchone() == (0,)


def test_moiety_spans_inside_class_spans_boundaries():
    inside = ce.moiety_spans_inside_class_spans
    cls = [(10, 20)]
    assert inside([(10, 20)], cls) == 1          # equal
    assert inside([(12, 15)], cls) == 1          # nested
    assert inside([(10, 14)], cls) == 1          # shared start
    assert inside([(5, 15)], cls) == 0           # partial overlap
    assert inside([(5, 10), (20, 25)], cls) == 0  # edge-touching only
    assert inside([(12, 15)], [(10, 20), (11, 30)]) == 1  # counted once


def test_class_pass_for_wording_rows_and_overlap():
    text = "Avoid rifampin inducers and rifampin."
    rows, inside, dropped, heads, _ = ce.class_pass_for_wording(
        "k", text, _vocab(("rifampin inducers", CU)), [(6, 14), (30, 37)])
    assert [text[r.char_start:r.char_end] for r in rows] == ["rifampin inducers"]
    assert inside == 1
    assert ce.class_pass_for_wording(
        "k", text, _vocab(("statins", CU)), [(6, 14)]) == ([], 0, 0, 0, 0)


def test_a_class_match_spanning_a_sentence_boundary_is_dropped_and_counted():
    """Tokenising ignores punctuation, so 'Avoid Potassium. Salts are fine.' matches the
    class 'Potassium Salts' across a sentence end -- a false mention (R17)."""
    text = "Avoid Potassium. Salts are fine."
    rows, inside, dropped, _, _ = ce.class_pass_for_wording(
        "k", text, _vocab(("Potassium Salts", CU)), [])
    assert (rows, dropped) == ([], 1)
    # ... while the same words inside one sentence are kept.
    rows, _, dropped, _, _ = ce.class_pass_for_wording(
        "k", "Avoid Potassium Salts today.", _vocab(("Potassium Salts", CU)), [])
    assert len(rows) == 1 and dropped == 0


def test_split_shadowed_keys_drops_keys_that_are_moiety_names():
    ent = lambda k, u: spl_match.Entry(  # noqa: E731
        kind=spl_match.KIND_CLASS, key=k, display=k, class_uuid=u)
    kept, shadowed = ce.split_shadowed_keys(
        [ent("Calcium", CU), ent("Statins", CU2)], {"calcium", "warfarin"})
    assert [e.key for e in kept] == ["Statins"]
    assert shadowed == ["Calcium"]


# ---- R19/P2: a class word that is an adjective on a non-drug head noun ---------

def test_followed_by_non_drug_head_effect_words():
    """The class word describes an EFFECT (or is part of another class name), so the
    span is not a mention of the class: 'enhance the anticoagulant effect of X'."""
    f = ce.followed_by_non_drug_head
    for text, word in (("the anticoagulant effect of X", "anticoagulant"),
                       ("anticoagulant effects", "anticoagulant"),
                       ("the analgesic doses of Y", "analgesic"),
                       ("an analgesic dose of Y", "analgesic"),
                       ("the anticholinergic (drying) effects", "anticholinergic"),
                       ("systemic corticosteroid side effects", "corticosteroid"),
                       ("corticosteroid side-effects", "corticosteroid"),
                       ("a synergistic anticonvulsant action", "anticonvulsant"),
                       ("anticonvulsant actions", "anticonvulsant"),
                       ("an insulin secretagogue", "insulin"),
                       ("Insulin Secretagogues", "Insulin")):
        assert f(text, text.index(word) + len(word)), text


def test_followed_by_non_drug_head_keeps_real_class_phrases():
    """R19 keeps 'activity'/'properties': 'drugs with anticholinergic activity' names a
    real group, and dropping it would under-warn. Bare 'dose' is kept too: 'the PPI dose
    should not exceed' is dose advice ABOUT the class."""
    f = ce.followed_by_non_drug_head
    for text, word in (("drugs with anticholinergic activity", "anticholinergic"),
                       ("agents with anticholinergic properties", "anticholinergic"),
                       ("the proton pump inhibitor dose should not exceed", "inhibitor"),
                       ("reduce the diuretic dosage", "diuretic"),
                       ("anticoagulants such as warfarin", "anticoagulants"),
                       ("diuretic effectiveness", "diuretic"),
                       ("anticoagulant therapy", "anticoagulant"),
                       ("insulin", "insulin")):
        end = text.index(word) + len(word)
        assert not f(text, end), text


def test_a_class_span_on_an_effect_word_is_dropped_and_counted():
    text = "Drug X may enhance the anticoagulant effect of drug Y. Avoid anticoagulants."
    cp = ce.class_pass_for_wording(
        "k", text, _vocab(("anticoagulant", CU), ("anticoagulants", CU)), [])
    assert [text[r.char_start:r.char_end] for r in cp.rows] == ["anticoagulants"]
    assert (cp.boundary_drops, cp.head_drops, cp.non_drops) == (0, 1, 0)


# ---- #214: a class word after 'non-' names the complement group ---------------

def test_preceded_by_non():
    """'non-depolarizing neuromuscular blockers' are atracurium and vecuronium, NOT the
    depolarizing class (succinylcholine) the words match."""
    f = ce.preceded_by_non
    for text, word in (("other non-depolarizing neuromuscular blockers", "depolarizing"),
                       ("Non-potassium-sparing diuretics", "potassium"),
                       ("non- potassium sparing diuretics", "potassium"),
                       ("non benzodiazepine hypnotics", "benzodiazepine"),
                       ("non-insulin dependent", "insulin")):
        assert f(text, text.index(word)), text
    # The tokeniser splits on every non-alphanumeric, so typeset dashes reach the
    # class words too: hyphen, non-breaking hyphen, en and em dash, minus, soft hyphen.
    for dash in ("\u2010", "\u2011", "\u2013", "\u2014", "\u2212", "\u00ad"):
        text = f"non{dash}depolarizing neuromuscular blockers"
        assert f(text, text.index("depolarizing")), repr(dash)
    for text, word in (("anon-benzodiazepine", "benzodiazepine"),
                       ("nonsteroidal anti-inflammatory drugs", "anti"),
                       ("benzodiazepines", "benzodiazepines"),
                       ("Avoid diuretics", "diuretics")):
        assert not f(text, text.index(word)), text


def test_a_class_span_after_non_is_dropped_and_counted():
    text = "Avoid non-potassium-sparing diuretics. Avoid potassium-sparing diuretics."
    cp = ce.class_pass_for_wording(
        "k", text, _vocab(("potassium-sparing diuretics", CU)), [])
    assert [(r.char_start, r.char_end) for r in cp.rows] == [
        (text.rindex("potassium"), len(text) - 1)]
    assert (cp.boundary_drops, cp.head_drops, cp.non_drops) == (0, 0, 1)


# ---- R19/P1: class keys equal to a UNII official name --------------------------

_NAMES_HEADER = "Name\tTYPE\tUNII\tDisplay Name\n"


def test_official_names_reads_type_of_for_held_uniis_only():
    lines = [_NAMES_HEADER,
             "PARACETAMOL-LIKE\tof\tU1\tPARACETAMOL-LIKE\n",   # official, held
             "WIDGETOL\tcn\tU1\tPARACETAMOL-LIKE\n",           # common name: not official
             "GADGETOL\tof\tU9\tGADGETOL\n"]                   # official, NOT held
    assert ce.official_name_rows(lines, {"U1"}) == [("PARACETAMOL-LIKE", "U1")]


def test_official_names_refuses_a_file_without_its_columns():
    """UNII_Records sits beside UNII_Names; handing over the wrong file must raise,
    not silently yield no names (and so drop nothing)."""
    import pytest
    with pytest.raises(ValueError, match="TYPE"):
        ce.official_name_rows(["UNII\tDisplay Name\tRXCUI\n"], {"U1"})


def test_a_names_file_yielding_no_official_name_for_held_uniis_is_refused(tmp_path):
    """The right columns but 0 names (a changed TYPE code, a UNII format drift)
    would skip R19/P1 with no warning; it raises instead."""
    import pytest
    f = tmp_path / "UNII_Names.txt"
    f.write_text(_NAMES_HEADER + "WIDGETOL\tOF\tU1\tWIDGETOL\n")
    with pytest.raises(ValueError, match="0 official names"):
        ce.read_official_name_rows(f, {"U1"})


def test_official_name_rows_keep_each_names_unii():
    """#213 needs the UNII too: the drug pass maps the name onto its moiety."""
    lines = [_NAMES_HEADER, "ACETAMINOPHEN\tof\tU1\tX\n", "NIACIN\tof\tU2\tX\n",
             "TYLENOL\tbn\tU1\tX\n"]
    assert ce.official_name_rows(lines, {"U1", "U2"}) == [
        ("ACETAMINOPHEN", "U1"), ("NIACIN", "U2")]


def test_a_stray_quote_does_not_swallow_the_following_rows():
    """UNII names carry no quoting convention (ingest/unii.py's QUOTE_NONE trap)."""
    lines = [_NAMES_HEADER, '"5-NUCLEOTIDE\tof\tU2\tX\n', "PARACETAMOL\tof\tU1\tX\n"]
    assert ce.official_name_rows(lines, {"U1", "U2"}) == [
        ('"5-NUCLEOTIDE', "U2"), ("PARACETAMOL", "U1")]


def test_class_key_shadowing_counts_moiety_names_and_official_names_apart():
    ent = lambda k, u: spl_match.Entry(  # noqa: E731
        kind=spl_match.KIND_CLASS, key=k, display=k, class_uuid=u)
    kept, keys = ce.drop_shadowed_class_keys(
        [ent("Calcium", CU), ent("Widgetol", CU), ent("Widgetols", CU), ent("Statins", CU2)],
        moiety_names={"calcium"}, official_names={"WIDGETOL"})
    # Per KEY, as R16(b): the plural 'Widgetols' is a different key and survives.
    assert [e.key for e in kept] == ["Widgetols", "Statins"]
    assert (keys.shadowed_by_moieties, keys.shadowed_by_official_names) == (["Calcium"], ["Widgetol"])
    assert keys.kept == 2


def test_load_class_entries_skips_the_named_exclusion(conn):
    r = _run(conn)
    w.klass(conn, r, "Hormones", source="MeSH", concept_type="PA")
    kept = w.klass(conn, r, "Hormone Antagonists", source="MeSH", concept_type="PA")
    assert {e.class_uuid for e in ce.load_class_entries(conn)} == {str(kept)}


def test_class_vocabulary_without_unii_names_warns_that_p1_was_skipped():
    """`unii_names=None` skips R19/P1 silently unless the run summary says so: the
    ingest prints `str(keys)`, so the warning travels on that line."""
    class _NoClasses:  # load_class_entries only iterates conn.execute(...)
        def execute(self, _sql):
            return []

    _, keys = ce.class_vocabulary_for_run(_NoClasses(), [], None)
    assert "WARNING" in str(keys) and "unii" in str(keys).lower()
    assert ce.ClassKeyCounts(0, [], []).official_names_skipped is False


def test_the_class_key_counts_say_NONE_not_zero_when_p1_was_skipped():
    """No UNII_Names file: R19/P1 never ran, so its count is "not measured" (None,
    stored NULL by db/072), not "measured, nothing dropped". The moiety-name drop
    (R16) always runs, so it stays a number."""
    measured = ce.ClassKeyCounts(5, ["a"], ["b", "c"]).summary_fields()
    assert measured == {"class_keys_shadowed_by_moieties": 1,
                        "class_keys_shadowed_by_official_names": 2,
                        "class_exclusions_unused": 0}
    skipped = ce.ClassKeyCounts(5, ["a"], [], official_names_skipped=True)
    assert skipped.summary_fields() == {"class_keys_shadowed_by_moieties": 1,
                                        "class_keys_shadowed_by_official_names": None,
                                        "class_exclusions_unused": 0}


def test_the_run_counts_and_WARNS_on_class_exclusions_matching_no_class(conn):
    """#248: a class exclusion whose class is not in the registry (renamed by a
    release, or a typo) is counted for the census and named in the progress line,
    as `official_name_exclusions_unused` does for the official-name exclusions.
    Here only 'Hormones' exists, so the other three named entries are unused."""
    w.klass(conn, _run(conn), "Hormones", source="MeSH", concept_type="PA")
    _, keys = ce.class_vocabulary_for_run(conn, [], [])
    assert keys.exclusions_unused == (
        "Antacid [PE]", "Electrolyte [EPC]", "Ophthalmic Solutions")
    assert keys.summary_fields()["class_exclusions_unused"] == 3
    assert "WARNING" in str(keys) and "'Electrolyte [EPC]'" in str(keys)
    assert "WARNING" not in str(ce.ClassKeyCounts(0, [], []))


def test_the_run_vocabulary_carries_the_class_aliases_and_names_the_unmatched(conn):
    """#304: the run's class vocabulary adds `CLASS_ALIASES`, so "NSAIDs" in a
    label is the NSAID class (form 'alias'), and every alias whose spelled-out form
    matches no class in this registry is named on the progress line."""
    nsaid = w.klass(conn, _run(conn), "Nonsteroidal Anti-inflammatory Drug [EPC]")
    vocab, keys = ce.class_vocabulary_for_run(conn, [], [])
    occ = spl_match.class_occurrences(spl_match.find_matches(
        "in patients receiving NSAIDs or non-steroidal anti-inflammatory drugs", vocab))
    assert [(o.class_uuid, o.form) for o in occ] == [
        (str(nsaid), spl_match.FORM_ALIAS)] * 2
    assert "NSAID" not in keys.aliases_unmatched and "PPI" in keys.aliases_unmatched
    assert "WARNING" in str(keys) and "'PPI'" in str(keys)
    # The aliases are keys, so the kept count includes them: the stored and number
    # keys, "NSAID(s)", and the two "non-steroidal" spellings.
    assert keys.kept == 6


def test_an_alias_key_equal_to_a_drug_name_is_dropped_like_any_class_key(conn):
    """#304 review: the alias keys pass R16(b) and R19/P1 too. A drug registered
    as "NSAID" would otherwise be both a drug and a class at every mention."""
    w.klass(conn, _run(conn), "Nonsteroidal Anti-inflammatory Drug [EPC]")
    _, keys = ce.class_vocabulary_for_run(conn, ["NSAID"], ["NSAIDS"])
    assert keys.shadowed_by_moieties == ["NSAID"]
    assert keys.shadowed_by_official_names == ["NSAIDs"]
    assert keys.kept == 4   # 6 in the test above, less the two shadowed aliases
