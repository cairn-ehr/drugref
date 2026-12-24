"""`drugref profile` -- pure renderers (no DB) and the ruling write path (DB-gated)."""
import contextlib
import uuid

import pytest

from drugref import class_profile_read as cpr
from drugref import cli, cli_class_profile as ccp, curation_property
from tests import class_profile_world as w
from tests.test_spl_class_schema import _label, _occ, world  # noqa: F401  (fixture)

_U = uuid.UUID(int=1)


def _line(name="Asthma"):
    return cpr.PropertyLine("CI_with", "condition", _U, name)


def _profile():
    p = cpr.ClassProperty(_line(), True, ("K class",), ("MED-RT",), True, 3, 4,
                          ("edrug",), ("fdrug",))
    return cpr.ClassProfile(_U, "K class", "MED-RT", "EPC", ("adrug", "edrug"), (p,),
                            {"adrug": (_line("Gout"),)},
                            (cpr.SubclassOnlyDrug("ddrug", "S class", (_line(),), ()),
                             cpr.SubclassOnlyDrug("gdrug", "S class", (),
                                                  (_line(),))))


def test_class_renderer_uses_the_exact_copy():
    text = "\n".join(ccp.render_class_profile(_profile()))
    for s in ("not confirmed for: edrug", "confirmed exception: fdrug",
              "in subclasses only:", "asserted (MED-RT)", "observed in 3 of 4 members",
              "ddrug (via S class): inherits every asserted property above",
              "gdrug (via S class): inherits 0 of the 1 asserted properties above; "
              "confirmed exception: CI_with condition Asthma"):
        assert s in text
    low = text.lower().replace("confirmed exception", "")
    assert "safe" not in low and "exception" not in low and "does not apply" not in low


def test_an_interaction_with_a_member_names_who_is_left_out_of_the_count():
    """#206: 'observed in 3 of 4' under a 5-member header must say why it is 4."""
    x = cpr.PropertyLine("interacts_with", "moiety", _U, "xdrug")
    p = cpr.ClassProperty(x, False, (), (), True, 3, 4, ("udrug",), ())
    prof = cpr.ClassProfile(_U, "C", "MED-RT", "EPC",
                            ("udrug", "vdrug", "xdrug", "ydrug", "zdrug"), (p,), {}, ())
    assert ("    observed in 3 of the 4 members other than xdrug"
            in ccp.render_class_profile(prof))


def test_a_subclass_only_drug_says_it_never_inherits_an_interaction_with_itself():
    x = cpr.PropertyLine("interacts_with", "moiety", _U, "xdrug")
    y = cpr.PropertyLine("interacts_with", "moiety", _U, "ydrug")
    props = tuple(cpr.ClassProperty(pl, True, ("K",), ("MED-RT",), False, 0, 0, (), ())
                  for pl in (x, y))
    prof = cpr.ClassProfile(_U, "K", "MED-RT", "EPC", (), props, {},
                            (cpr.SubclassOnlyDrug("xdrug", "S", (y,), ()),))
    assert ("    xdrug (via S): inherits 1 of the 2 asserted properties above; "
            "not with itself: interacts_with moiety xdrug"
            in ccp.render_class_profile(prof))


def test_drug_renderer_shows_all_four_groups():
    lens = cpr.DrugLens(_U, "K class", ((_line(), "inherits via P"),), (_line("Gout"),),
                        (_line("Asthma2"),), (_line("Gout2"),))
    out = "\n".join(ccp.render_drug_profile(
        cpr.DrugProfile(_U, "adrug", ((_U, "K class"),), (lens,), ())))
    assert "inherits via P" in out and "peculiar: CI_with condition Gout" in out
    assert "not confirmed for this drug: CI_with condition Asthma2" in out
    assert "confirmed exception: CI_with condition Gout2" in out
    low = out.lower().replace("confirmed exception", "")
    assert "safe" not in low and "does not apply" not in low


def test_drug_renderer_shows_own_properties_without_a_class_tag():
    out = "\n".join(ccp.render_drug_profile(
        cpr.DrugProfile(_U, "loner", (), (), (_line("Gout"),))))
    assert "own properties (no class tag):" in out and "CI_with condition Gout" in out


def _wire(conn, monkeypatch):
    """Run the CLI on the test's own connection; keep the rollback isolation. Returns
    the list each (stubbed) commit appends to, so a test can see the CLI committed."""
    commits = []
    monkeypatch.setattr(cli.db, "connect", lambda dsn: contextlib.nullcontext(conn))
    monkeypatch.setattr(conn, "commit", lambda: commits.append(True))
    return commits


def test_profile_class_and_drug_through_cli_main(conn, monkeypatch, capsys):
    _wire(conn, monkeypatch)
    r = w.run(conn)
    k = w.klass(conn, r, "Cli class")
    c = w.condition(conn, r, "Clicond")
    ms = [w.moiety(conn, r, n) for n in ("cli1", "cli2", "cli3", "cli4")]
    for m in ms:
        w.member(conn, r, m, k)
    for m in ms[:3]:                               # 3 of 4: observed
        w.contraindication(conn, r, m, c)
    assert cli.main(["--dsn", "x", "profile", "class", str(k)]) == 0
    assert "not confirmed for: cli4" in capsys.readouterr().out
    assert cli.main(["--dsn", "x", "profile", "drug", str(ms[3])]) == 0
    assert "not confirmed for this drug: CI_with condition Clicond" in \
        capsys.readouterr().out
    assert cli.main(["--dsn", "x", "profile", "drug", str(ms[3]), "--lens", str(k)]) == 0
    capsys.readouterr()
    for argv in (["class", str(uuid.uuid4())], ["drug", str(uuid.uuid4())],
                 ["drug", str(ms[3]), "--lens", str(uuid.uuid4())]):
        assert cli.main(["--dsn", "x", "profile", *argv]) == 2
        out = capsys.readouterr()
        assert out.out == "" and out.err.startswith("drugref: ")  # errors to stderr


def test_profile_rule_with_a_bad_verdict_exits_2(conn, monkeypatch, capsys):
    _wire(conn, monkeypatch)
    r = w.run(conn)
    m, c = w.moiety(conn, r, "bdrug"), w.condition(conn, r, "Bcond")
    rc = cli.main(["--dsn", "x", "profile", "rule", "--moiety", str(m),
                   "--relationship", "CI_with", "--object-kind", "condition",
                   "--object", str(c), "--verdict", "maybe", "--reviewed-by", "t",
                   "--reviewed-against", "t"])
    assert rc == 2
    refused, constraint = capsys.readouterr().err.splitlines()
    assert refused.startswith("drugref: ") and "violates check constraint" in refused
    assert constraint.startswith("drugref: that constraint is CHECK")


def test_profile_rule_with_an_unknown_object_names_it_on_one_line(
        conn, monkeypatch, capsys):
    m = w.moiety(conn, w.run(conn), "bdrug")
    _wire(conn, monkeypatch)
    unknown = str(uuid.uuid4())
    assert cli.main(["--dsn", "x", "profile", "rule", "--moiety", str(m),
                     "--relationship", "CI_with", "--object-kind", "condition",
                     "--object", unknown, "--verdict", "holds", "--reviewed-by", "t",
                     "--reviewed-against", "t"]) == 2
    (line,) = capsys.readouterr().err.splitlines()
    assert line.startswith("drugref: ") and unknown in line


def test_profile_rule_writes_through_the_writer(conn, monkeypatch, capsys):
    r = w.run(conn)
    m, c = w.moiety(conn, r, "rdrug"), w.condition(conn, r, "Rcond")
    commits = _wire(conn, monkeypatch)
    argv = ["--dsn", "x", "profile", "rule", "--moiety", str(m),
            "--relationship", "CI_with", "--object-kind", "condition",
            "--object", str(c), "--verdict", "holds", "--reviewed-by", "t",
            "--reviewed-against", "t"]
    assert cli.main(argv) == 0
    assert "recorded" in capsys.readouterr().out
    assert commits == [True]
    assert conn.execute(
        "SELECT count(*) FROM drugref.curated_property_ruling "
        "WHERE subject_moiety_uuid = %s AND verdict = 'holds'", (m,)).fetchone()[0] == 1
    # The same answer again writes nothing, and says so instead of "recorded".
    assert cli.main(argv) == 0
    assert "already live (unchanged)" in capsys.readouterr().out


def test_a_class_does_not_hold_warns_what_it_does_not_do(conn, monkeypatch, capsys):
    """A class-subject does_not_hold only withdraws the class's own holds; a curator
    trying to refute an observed property must be told it still stands."""
    r = w.run(conn)
    k, c = w.klass(conn, r, "Wclass"), w.condition(conn, r, "Wcond")
    _wire(conn, monkeypatch)
    assert cli.main(["--dsn", "x", "profile", "rule", "--class", str(k),
                     "--relationship", "may_treat", "--object-kind", "condition",
                     "--object", str(c), "--verdict", "does_not_hold",
                     "--reviewed-by", "t", "--reviewed-against", "t"]) == 0
    assert "only withdraws" in capsys.readouterr().err


def _stmt(drug="qdrug", level="avoid", n=2, **kw):
    return cpr.LabelStatement(drug, level, n, **{
        "level_labels": n, "mixed": False, "ambiguous": False,
        "subject_in_class": False, "ruling": None, "cite_set_id": "S1",
        "cite_version": "3", "quote": None, **kw})


def test_render_omits_section_when_empty():
    assert "What labels say" not in "\n".join(ccp.render_class_profile(_profile()))


def test_render_section_lines():
    import dataclasses
    prof = dataclasses.replace(_profile(), label_statements=(
        _stmt(level_labels=1, quote="avoid with X"),
        _stmt("rdrug", "monitor", 1, mixed=True, ambiguous=True,
              subject_in_class=True, ruling="does_not_hold"),
        _stmt("sdrug", "not_read", 4, ambiguous=True, ruling="holds"),
        _stmt("tdrug", "no_meaningful_interaction", 2)))
    out = ccp.render_class_profile(prof)
    i = out.index("  What labels say about this class (machine-read, not confirmed):")
    assert out[i + 1:i + 8] == [
        "    qdrug's label: avoid (1 of 2 label(s))",
        "      cited: SPL set S1 version 3: \"avoid with X\"",
        "    rdrug's label: monitor (1 of 1 label(s)); mixed; name also matches another "
        "class; its own class; curator ruled: does_not_hold (a reviewer's class answer, "
        "which itself removes no prescribing alert)",
        "      cited: SPL set S1 version 3",
        "    sdrug's label mentions the class; advice not read (4 label(s)); name also "
        "matches another class; curator ruled: holds (a reviewer's class answer, which "
        "itself raises no prescribing alert)",
        "    tdrug's label says no meaningful interaction (2 of 2 label(s))",
        "      cited: SPL set S1 version 3"]


def _label_rule_argv(a, k, *extra):
    return ["--dsn", "x", "profile", "rule", "--moiety", str(a),
            "--relationship", "interacts_with", "--object-kind", "class",
            "--object", str(k), "--verdict", "does_not_hold", "--reviewed-by", "t",
            "--reviewed-against", "2026-08", *extra]


def test_repeating_a_ruling_the_labels_outgrew_says_the_question_stays_open(
        conn, world, monkeypatch, capsys):  # noqa: F811
    """#222: "already live (unchanged)" alone would read as answered. Re-running a
    curation file stays a clean no-op (exit 0); a new look states the new level."""
    r, k, a, _b = world
    _occ(conn, r, k, level="monitor", rule="monitor.x")
    _label(conn, r, a, "S1")
    _wire(conn, monkeypatch)
    argv = _label_rule_argv(a, k, "--label-level", "monitor")
    assert cli.main(argv) == 0
    assert "stays open" not in capsys.readouterr().err
    conn.execute("UPDATE drugref.spl_class_occurrence SET advice_level = 'avoid', "
                 "advice_rule = 'avoid.x'")
    assert cli.main(argv) == 0
    out = capsys.readouterr()
    assert "already live (unchanged)" in out.out
    assert "now read avoid, stronger than when it was made (monitor)" in out.err
    assert "--label-level" in out.err
    assert cli.main([*argv[:-1], "avoid"]) == 0
    assert "stays open" not in capsys.readouterr().err


def test_a_drug_class_ruling_must_state_the_label_level(
        conn, world, monkeypatch, capsys):  # noqa: F811
    """#412: required, compared, and nothing saved unless it matches."""
    r, k, a, _b = world
    commits = _wire(conn, monkeypatch)
    monkeypatch.setattr(conn, "rollback", lambda: None)   # keep the fixture's rows
    rows = "SELECT count(*) FROM drugref.curated_property_ruling"
    assert cli.main(_label_rule_argv(a, k)) == 2
    (line,) = capsys.readouterr().err.splitlines()
    assert "--label-level" in line and "none" in line
    _occ(conn, r, k, level="contraindicated", rule="contraindicated.x")
    _label(conn, r, a, "S1")
    for stale in ("monitor", "none", "contradicted"):       # the last is a typo
        assert cli.main(_label_rule_argv(a, k, "--label-level", stale)) == 2
        (line,) = capsys.readouterr().err.splitlines()
        assert "the labels read contraindicated" in line and f"not {stale}" in line
    assert commits == [] and conn.execute(rows).fetchone() == (0,)
    assert cli.main(_label_rule_argv(a, k, "--label-level", "contraindicated")) == 0
    assert conn.execute(rows).fetchone() == (1,)


def test_none_states_that_no_label_names_the_class(
        conn, world, monkeypatch, capsys):  # noqa: F811
    _r, k, a, _b = world
    _wire(conn, monkeypatch)
    assert cli.main(_label_rule_argv(a, k, "--label-level", "none")) == 0
    assert "recorded" in capsys.readouterr().out


def test_the_level_may_be_typed_as_the_question_shows_it(
        conn, world, monkeypatch, capsys):  # noqa: F811
    """The question prints "adjust dose"; the stored word is adjust_dose."""
    r, k, a, _b = world
    _occ(conn, r, k, level="adjust_dose", rule="adjust_dose.x")
    _label(conn, r, a, "S1")
    _wire(conn, monkeypatch)
    assert cli.main(_label_rule_argv(a, k, "--label-level", "adjust dose")) == 0
    assert "recorded" in capsys.readouterr().out


@pytest.mark.parametrize("verdict,now,said", [
    ("holds", "contraindicated", "the labels now read contraindicated, not avoid"),
    ("does_not_hold", "monitor", "the labels now read monitor, not avoid")])
def test_repeating_a_ruling_says_when_the_labels_read_something_else(
        conn, world, monkeypatch, capsys, verdict, now, said):  # noqa: F811
    """A "holds", or labels grown weaker, reopens no question: still say it."""
    r, k, a, _b = world
    _occ(conn, r, k, level="avoid")
    _label(conn, r, a, "S1")
    _wire(conn, monkeypatch)
    argv = [verdict if x == "does_not_hold" else x
            for x in _label_rule_argv(a, k, "--label-level", "avoid")]
    assert cli.main(argv) == 0
    assert "labels now read" not in capsys.readouterr().err
    assert cli.main(argv) == 0
    assert "labels now read" not in capsys.readouterr().err       # nothing changed yet
    conn.execute("UPDATE drugref.spl_class_occurrence SET advice_level = %s, "
                 "advice_rule = %s", (now, f"{now}.x"))
    assert cli.main(argv) == 0
    out = capsys.readouterr()
    assert "already live (unchanged)" in out.out and said in out.err


def test_an_empty_label_level_is_not_none(
        conn, world, monkeypatch, capsys):  # noqa: F811
    """`--label-level "$LEVEL"` with the variable unset states nothing."""
    _r, k, a, _b = world
    _wire(conn, monkeypatch)
    assert cli.main(_label_rule_argv(a, k, "--label-level", "")) == 2
    assert "needs --label-level" in capsys.readouterr().err


def test_a_label_level_on_two_drugs_is_refused_not_ignored(
        conn, world, monkeypatch, capsys):  # noqa: F811
    _r, _k, a, b = world
    _wire(conn, monkeypatch)
    monkeypatch.setattr(conn, "rollback", lambda: None)
    argv = ["moiety" if x == "class" else x
            for x in _label_rule_argv(a, b, "--label-level", "avoid")]
    assert cli.main(argv) == 2
    assert "only a drug and a class" in capsys.readouterr().err
    assert conn.execute("SELECT count(*) FROM drugref.curated_property_ruling"
                        ).fetchone() == (0,)


def test_a_mistyped_uuid_is_not_reported_as_a_label_reading(
        conn, world, monkeypatch, capsys):  # noqa: F811
    _r, k, a, _b = world
    _wire(conn, monkeypatch)
    monkeypatch.setattr(conn, "rollback", lambda: None)
    typo = uuid.uuid4()
    for drug, klass, kind in ((typo, k, "drug"), (a, typo, "class")):
        assert cli.main(_label_rule_argv(drug, klass, "--label-level", "monitor")) == 2
        err = capsys.readouterr().err
        assert f"no {kind} {typo}" in err and "label" not in err


@pytest.mark.parametrize("page", ["class", "drug"])
def test_a_page_on_a_database_without_db_109_says_what_to_run(
        conn, world, monkeypatch, capsys, page):  # noqa: F811
    r, k, a, b = world
    w.member(conn, r, b, k)
    curation_property.record_property_ruling(
        conn, subject_moiety_uuid=a, relationship="interacts_with",
        object_kind="class", object_uuid=k, verdict="does_not_hold", reviewed_by="t",
        reviewed_against="t")
    conn.execute("DROP VIEW drugref.alerting_pair CASCADE")
    conn.execute("DELETE FROM drugref.schema_migration WHERE filename LIKE '109%'")
    _wire(conn, monkeypatch)
    assert cli.main(["--dsn", "x", "profile", page, str(k if page == "class" else b)])
    assert "db/109" in capsys.readouterr().err
