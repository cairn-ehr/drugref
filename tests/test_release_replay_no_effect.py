"""A replay restores who saw which ingest-made "no effect" (#405). DB-gated.

The origin: run 1 files X in class A; a reviewer rules X's four roles out and class A
"holds", which masks them; run 2 takes X out of A, so X reads "no effect" with no ruling
written (db/105's route 3), and a reviewer records having seen that. A crashed run in
between makes the origin's run ids differ from the replay's, so nothing can match by id.

The export carries the findings and the "seen" records. Findings are normally not
loaded: the replay's own runs write them, and each "seen" record goes onto the replayed
one. A finding the replay did not make is written from the export and reported.
"""
import json

import psycopg
import pytest

from drugref import (archive, curation_lab_effect, ids, ingest_no_effect, provenance,
                     release_archive, release_replay, signing)
from tests.test_release_replay import (  # noqa: F401  (`databases` is a fixture)
    A, B, SHA, TAG, X, Y, _edit, _fake_ingest, _replay, databases)
from tests.test_ingest_no_effect import mark_seen

_SEEN = ("SELECT r.source_checksum, f.moiety_uuid, f.analyte_code, f.direction, "
         "s.seen_by, s.seen_at, s.reviewer_uuid FROM drugref.ingest_no_effect_seen s "
         "JOIN drugref.ingest_no_effect_finding f USING (finding_id) "
         "JOIN drugref.ingest_run r USING (ingest_run_id)")


def _rule(c, **kw):
    curation_lab_effect.record_lab_effect_ruling(
        c, analyte_code="potassium", reviewed_by="Dr X", reviewed_against="2026", **kw)


@pytest.fixture
def seen(databases, tmp_path, monkeypatch, request):  # noqa: F811
    """The origin described above. With `indirect` param True, X then rejoins class A
    and leaves again, so the same pair is found a second time and Dr Z sees that one."""
    origin, target = databases
    root = tmp_path / "archive"
    monkeypatch.setenv(archive.ENV_VAR, str(root))
    monkeypatch.setattr(release_archive, "git_commit", lambda: SHA)
    monkeypatch.setitem(release_replay.ADAPTERS, "onchigh_run", _fake_ingest)
    one, two = tmp_path / "in1", tmp_path / "in2"
    one.mkdir(), two.mkdir()
    (one / "members.txt").write_text(f"{A} {X}\n{A} {Y}\n{B} {Y}\n")
    (two / "members.txt").write_text(f"{A} {Y}\n{B} {Y}\n")
    kp = signing.generate_keypair()
    with psycopg.connect(origin) as c:
        _fake_ingest(c, [one / "members.txt"], "r1")
        for role in ("causes", "more_dangerous", "monitoring", "interferes"):
            _rule(c, subject_moiety_uuid=ids.mint_moiety_uuid(X), direction="high",
                  role=role, verdict="does_not_hold")
        _rule(c, subject_class_uuid=ids.mint_class_uuid("MED-RT", A),
              direction="unspecified", role="causes", verdict="holds")
        c.commit()
        provenance.open_run(c, source="ONCHIGH", upstream_release="crashed",
                            source_checksum="never finished", writer="onchigh_run",
                            clock=provenance.start_clock())
        c.commit()
        _fake_ingest(c, [two / "members.txt"], "r2")
        found = ingest_no_effect.unseen(c)
        assert [f.moiety_uuid for f in found] == [ids.mint_moiety_uuid(X)]
        account = c.execute(
            "INSERT INTO drugref.reviewer_account (reviewer_uuid, username) "
            "VALUES (gen_random_uuid(), 'dr-y') RETURNING reviewer_uuid").fetchone()[0]
        mark_seen(c, "Dr Y", account)
        c.commit()
        if getattr(request, "param", False):
            _fake_ingest(c, [one / "members.txt"], "r3")
            _fake_ingest(c, [two / "members.txt"], "r4")
            mark_seen(c, "Dr Z")           # as before db/110: a typed name, no account
            c.commit()
        release_archive.publish_archived(
            c, root=root, release_tag=TAG, published_by="op",
            private_key=kp.private_key, key_fingerprint=signing.fingerprint(kp.public_key))
        c.commit()
        record = c.execute(_SEEN).fetchall()
    return {"origin": origin, "target": target, "root": root, "seen": record,
            "export": archive.curated_export_path(root, TAG), "account": account}


def _restored(p):
    with psycopg.connect(p["target"]) as c:
        return c.execute(_SEEN).fetchall(), ingest_no_effect.unseen(c)


def test_a_replay_restores_who_saw_the_finding_and_when(seen):
    """Issue 405's "done when": the record is on the REBUILT finding."""
    report = _replay(seen)
    assert report.reproduced, (report.differences, report.warnings)
    restored, unseen = _restored(seen)
    assert len(restored) == 1 and restored == seen["seen"]
    assert (restored[0][4], restored[0][6]) == ("Dr Y", seen["account"])
    assert unseen == []


@pytest.mark.parametrize("seen", [True], indirect=True)
def test_two_findings_of_one_pair_each_keep_their_own_reviewer(seen):
    """The run is part of the match. Runs r2 and r4 read the same input file, so their
    checksums are equal too: only the run's place in the replay tells them apart."""
    by_run = ("SELECT r.upstream_release, s.seen_by, s.reviewer_uuid "
              "FROM drugref.ingest_no_effect_seen s "
              "JOIN drugref.ingest_no_effect_finding f USING (finding_id) "
              "JOIN drugref.ingest_run r USING (ingest_run_id) ORDER BY 1")
    report = _replay(seen)
    assert report.reproduced, (report.differences, report.warnings)
    with psycopg.connect(seen["target"]) as c:
        assert c.execute(by_run).fetchall() == [
            ("r2", "Dr Y", seen["account"]), ("r4", "Dr Z", None)]


def test_a_finding_the_replay_did_not_make_is_a_difference_and_keeps_its_record(seen):
    """E.g. a ruling written while the run was open. Who looked must not be lost."""
    y = str(ids.mint_moiety_uuid(Y))
    _edit(seen["export"],
          lambda b: b["ingest_no_effect_finding"][0].update(moiety_uuid=y))
    (line,) = _replay(seen).differences
    assert line.startswith(f'"no effect" finding {y} potassium high, seen by Dr Y')
    assert [str(r[1]) for r in _restored(seen)[0]] == [y]


def test_a_seen_record_whose_finding_is_not_exported_is_a_difference(seen):
    _edit(seen["export"], lambda b: b["ingest_no_effect_finding"].clear())
    (line,) = _replay(seen).differences
    assert "seen by Dr Y: the export lacks it or its run" in line
    assert _restored(seen)[0] == []


def test_a_finding_left_unseen_in_the_target_is_a_warning(seen):
    """The origin could only publish with every finding seen (#396). An export whose
    record of that is short must not replay as "reproduced"."""
    _edit(seen["export"], lambda b: b["ingest_no_effect_seen"].clear())
    report = _replay(seen)
    assert report.differences == [] and not report.reproduced
    (line,) = report.warnings
    assert line.startswith('1 "no effect" finding(s) are seen by nobody')
    assert len(_restored(seen)[1]) == 1


def test_the_export_carries_the_finding_and_the_record(seen):
    export = json.loads(seen["export"].read_text())
    (finding,), (record,) = (export["ingest_no_effect_finding"],
                             export["ingest_no_effect_seen"])
    assert record["finding_id"] == finding["finding_id"]
    assert (record["seen_by"], record["reviewer_uuid"]) == ("Dr Y", str(seen["account"]))
