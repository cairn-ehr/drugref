"""db/105: every "no effect" an ingest creates is listed, and publishing waits (#396).

Owner ruling 2026-12-22 on issue 396 (option 3, made wider): after each ingest, list
every (drug, analyte, direction) that newly reads "no effect", and hold publishing
until a reviewer has seen the list. A ruling write shows its reviewer a preview; an
ingest writes no ruling, so nobody is shown anything.

DB-gated. The first three tests are the routes, one each:
  1. the issue's four steps: a drug leaves a class and rejoins it;
  2. the label tables are cleared and rebuilt without the reading that masked a drug;
  3. a class "holds" stops reaching a drug that left the class.
Routes 2 and 3 were found by reading the code (`db/103`), so each test first asserts
the route is real (the drug reads `ruled_no_effect` with no ruling written), then that
it is listed and that publishing is refused.
"""
import psycopg
import pytest

from drugref import (curation_lab_effect, db, ingest_no_effect, provenance, releases,
                     signing, spl_lab_evidence)
from tests import class_profile_world as w
from tests import lab_effect_world as lw

ROLES = ("causes", "more_dangerous", "monitoring", "interferes")
HIGH = ("potassium", "high")


@pytest.fixture
def world(conn):
    """One open-and-finished MED-RT run, drugA, and a key to sign a release with."""
    r = w.run(conn)
    _finish(conn, r)
    return conn, r, w.moiety(conn, r, "drugA"), signing.generate_keypair()


def _finish(conn, run) -> None:
    """Stamp the run finished and fire db/105's commit-time trigger now (the `conn`
    fixture never commits), then put it back to deferred."""
    provenance.finish_run(conn, run)
    conn.execute("SET CONSTRAINTS drugref.ingest_run_no_effect_findings IMMEDIATE")
    conn.execute("SET CONSTRAINTS drugref.ingest_run_no_effect_findings DEFERRED")


def _rule(conn, **kw):
    kw = dict(analyte_code="potassium", direction="high", role="causes",
              verdict="does_not_hold", reviewed_by="Dr X",
              reviewed_against="label") | kw
    return curation_lab_effect.record_lab_effect_ruling(conn, **kw)


def _state(conn, moiety):
    return conn.execute(
        "SELECT state FROM drugref.lab_effect_coverage WHERE moiety_uuid = %s "
        "AND analyte_code = 'potassium' AND direction = 'high'",
        (moiety,)).fetchone()[0]


def _publish(conn, kp, tag="v-396"):
    return releases.publish(conn, release_tag=tag, published_by="test",
                            private_key=kp.private_key,
                            key_fingerprint=signing.fingerprint(kp.public_key))


def _assert_held(conn, kp, moiety, run) -> None:
    """The drug is the one unseen finding, made by `run`, and publishing is refused."""
    found = ingest_no_effect.unseen(conn)
    assert [(f.moiety_uuid, f.analyte_code, f.direction, f.ingest_run_id)
            for f in found] == [(moiety, *HIGH, run)]
    with pytest.raises(ingest_no_effect.UnseenNoEffect) as refusal:
        _publish(conn, kp)
    assert refusal.value.findings == found


def test_a_drug_that_leaves_a_class_and_rejoins_is_listed(world):
    """Issue 396's four steps. B was on a MEMBER list once, never on a gains list."""
    conn, r, b, kp = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, b, p)
    for role in ROLES[:2]:                       # 1. the class rules out two roles
        _rule(conn, subject_class_uuid=p, role=role)
    leave = w.run(conn)                          # 2. an ingest drops B from P
    conn.execute("DELETE FROM drugref.class_membership WHERE moiety_uuid = %s", (b,))
    _finish(conn, leave)
    for role in ROLES[2:]:                       # 3. B's own rulings: the other two
        _rule(conn, subject_moiety_uuid=b, role=role)
    assert _state(conn, b) != "ruled_no_effect"  # two roles: nothing to preview
    rejoin = w.run(conn)                         # 4. a later ingest puts B back
    w.member(conn, rejoin, b, p)
    _finish(conn, rejoin)
    assert _state(conn, b) == "ruled_no_effect"  # the route: no ruling was written
    _assert_held(conn, kp, b, rejoin)


def test_a_label_rebuilt_without_the_masking_reading_is_listed(world):
    """Four roles ruled out under a label reading; the re-ingest drops the reading."""
    conn, r, a, kp = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    old = lw.lab_run(conn)
    lw.label(conn, old, "set-a", a)
    lw.section(conn, old, "set-a", "warnings", "k-a")
    lw.reading(conn, old, "k-a", "hyperkalemia")
    _finish(conn, old)
    for role in ROLES:                           # a class "no" never answers a reading
        _rule(conn, subject_class_uuid=p, role=role)
    assert _state(conn, a) == "stated"
    new = lw.lab_run(conn)                       # the re-ingest: clear, then rebuild
    spl_lab_evidence.clear_source_spl_lab(conn, "SPL_LAB")
    lw.label(conn, new, "set-a", a, version="2")
    lw.section(conn, new, "set-a", "warnings", "k-a2", version="2")
    _finish(conn, new)
    assert _state(conn, a) == "ruled_no_effect"  # the route: no ruling was written
    _assert_held(conn, kp, a, new)


def test_a_class_holds_that_stops_reaching_a_drug_is_listed(world):
    """A class "holds" follows current members: the drug leaves, the mask goes."""
    conn, r, a, kp = world
    h = w.klass(conn, r, "ClassH")
    w.member(conn, r, a, h)
    for role in ROLES:                           # the drug's own four "no", high
        _rule(conn, subject_moiety_uuid=a, role=role)
    # On another key (direction `unspecified`), so the drug's own "no" is no carve-out.
    _rule(conn, subject_class_uuid=h, direction="unspecified", verdict="holds")
    assert _state(conn, a) == "stated"
    leave = w.run(conn)
    conn.execute("DELETE FROM drugref.class_membership WHERE moiety_uuid = %s", (a,))
    _finish(conn, leave)
    assert _state(conn, a) == "ruled_no_effect"  # the route: no ruling was written
    _assert_held(conn, kp, a, leave)


# ---- what is, and is not, a finding ---------------------------------------------


def _own_no_effect(conn, moiety) -> None:
    """The drug's own "no" on all four roles: it reads "no effect" by a ruling."""
    for role in ROLES:
        _rule(conn, subject_moiety_uuid=moiety, role=role)


def _unseen(conn):
    return ingest_no_effect.unseen(conn)


def _an_ingest_unmasks(conn, r, a):
    """Route 3 as a helper: returns the run that made `a` read "no effect"."""
    h = w.klass(conn, r, "ClassH")
    w.member(conn, r, a, h)
    _own_no_effect(conn, a)
    _rule(conn, subject_class_uuid=h, direction="unspecified", verdict="holds")
    leave = w.run(conn)
    conn.execute("DELETE FROM drugref.class_membership WHERE moiety_uuid = %s", (a,))
    _finish(conn, leave)
    return leave


def test_a_no_effect_a_ruling_made_is_not_an_ingests_finding(world):
    """Its reviewer saw the ruling's preview. The next run records it as "before"."""
    conn, _r, a, kp = world
    _own_no_effect(conn, a)
    assert _state(conn, a) == "ruled_no_effect"
    _finish(conn, w.run(conn))
    assert _unseen(conn) == []
    _publish(conn, kp)                           # nothing holds it back


def test_a_run_with_no_before_record_lists_every_no_effect(world):
    """Fail closed: a run opened before db/105 (no "before" rows) has nothing to compare
    against, so every pair reading "no effect" when it finishes is its finding, even one
    a ruling made. Contrast the test above, where the before record exempts it."""
    conn, _r, a, _kp = world
    _own_no_effect(conn, a)
    # ALTER TABLE refuses while deferred trigger events are queued: fire them first.
    conn.execute("SET CONSTRAINTS ALL IMMEDIATE")
    conn.execute("ALTER TABLE drugref.ingest_run "
                 "DISABLE TRIGGER ingest_run_no_effect_before")
    run = w.run(conn)
    conn.execute("ALTER TABLE drugref.ingest_run "
                 "ENABLE TRIGGER ingest_run_no_effect_before")
    assert conn.execute("SELECT count(*) FROM drugref.ingest_no_effect_before "
                        "WHERE ingest_run_id = %s", (run,)).fetchone() == (0,)
    _finish(conn, run)
    assert [(f.moiety_uuid, f.ingest_run_id) for f in _unseen(conn)] == [(a, run)]


def test_the_findings_are_read_at_commit_not_at_finish_run(world):
    """The findings trigger is deferred: a change the run makes after `finish_run`, in
    the same transaction, still counts. An immediate trigger would read the drug still
    masked and list nothing."""
    conn, r, a, _kp = world
    h = w.klass(conn, r, "ClassH")
    w.member(conn, r, a, h)
    _own_no_effect(conn, a)
    _rule(conn, subject_class_uuid=h, direction="unspecified", verdict="holds")
    leave = w.run(conn)
    provenance.finish_run(conn, leave)           # stamped first ...
    conn.execute("DELETE FROM drugref.class_membership WHERE moiety_uuid = %s", (a,))
    conn.execute("SET CONSTRAINTS drugref.ingest_run_no_effect_findings IMMEDIATE")
    conn.execute("SET CONSTRAINTS drugref.ingest_run_no_effect_findings DEFERRED")
    assert [(f.moiety_uuid, f.ingest_run_id) for f in _unseen(conn)] == [(a, leave)]


def test_a_ruling_written_while_a_run_is_open_is_listed(world):
    """Not in that run's "before" record, so it is listed: a second look, not a miss."""
    conn, _r, a, _kp = world
    run = w.run(conn)
    _own_no_effect(conn, a)
    _finish(conn, run)
    assert [f.moiety_uuid for f in _unseen(conn)] == [a]


def test_a_finding_that_stopped_reading_no_effect_holds_nothing_back(world):
    """A later "holds" masks the drug: no "no effect" would be published for it. Taken
    back, the old finding is listed again."""
    conn, r, a, kp = world
    _an_ingest_unmasks(conn, r, a)
    _rule(conn, subject_moiety_uuid=a, direction="unspecified", verdict="holds")
    assert _state(conn, a) == "stated" and _unseen(conn) == []
    _publish(conn, kp, tag="v-masked")
    _rule(conn, subject_moiety_uuid=a, direction="unspecified", verdict="withdrawn")
    assert [f.moiety_uuid for f in _unseen(conn)] == [a]


# ---- a reviewer has seen the list -----------------------------------------------


def test_seeing_the_list_lets_the_release_out(world):
    conn, r, a, kp = world
    _an_ingest_unmasks(conn, r, a)
    found = ingest_no_effect.unseen(conn)
    seen = ingest_no_effect.acknowledge(
        conn, seen_by="Dr X", expected_digest=ingest_no_effect.digest(found))
    assert seen == found and ingest_no_effect.unseen(conn) == []
    assert conn.execute(
        "SELECT finding_id, seen_by FROM drugref.ingest_no_effect_seen"
    ).fetchall() == [(found[0].finding_id, "Dr X")]
    assert _state(conn, a) == "ruled_no_effect"  # seeing changes no answer
    _publish(conn, kp)


def test_nobody_can_vouch_for_a_list_that_changed(world):
    """The digest names the list the reviewer saw; a second ingest changes the list."""
    conn, r, a, _kp = world
    _an_ingest_unmasks(conn, r, a)
    shown = ingest_no_effect.digest(ingest_no_effect.unseen(conn))
    b = w.moiety(conn, r, "drugB")
    run = w.run(conn)
    _own_no_effect(conn, b)
    _finish(conn, run)
    with pytest.raises(ingest_no_effect.ListChanged):
        ingest_no_effect.acknowledge(conn, seen_by="Dr X", expected_digest=shown)
    assert conn.execute(
        "SELECT count(*) FROM drugref.ingest_no_effect_seen").fetchone() == (0,)
    assert len(ingest_no_effect.unseen(conn)) == 2


def test_a_blank_reviewer_is_refused(world):
    conn, r, a, _kp = world
    _an_ingest_unmasks(conn, r, a)
    shown = ingest_no_effect.digest(ingest_no_effect.unseen(conn))
    with pytest.raises(ValueError):
        ingest_no_effect.acknowledge(conn, seen_by="  ", expected_digest=shown)


def test_the_digest_names_the_set_not_its_order(world):
    conn, r, a, _kp = world
    _an_ingest_unmasks(conn, r, a)
    b = w.moiety(conn, r, "drugB")
    run = w.run(conn)
    _own_no_effect(conn, b)
    _finish(conn, run)
    found = ingest_no_effect.unseen(conn)
    assert len(found) == 2
    assert ingest_no_effect.digest(found) == ingest_no_effect.digest(found[::-1])
    assert ingest_no_effect.digest(found) != ingest_no_effect.digest(found[:1])
    assert ingest_no_effect.digest([]) != ingest_no_effect.digest(found[:1])


def _before_runs(conn):
    """The runs that still hold a "before" record."""
    return [row[0] for row in conn.execute(
        "SELECT DISTINCT ingest_run_id FROM drugref.ingest_no_effect_before "
        "ORDER BY ingest_run_id")]


def test_a_finished_run_drops_its_own_before_record(world):
    """Issue 408: only the run's own finish reads its record, so it goes with it. A run
    still open keeps its record: without it, every pair would become its finding."""
    conn, _r, a, _kp = world
    _own_no_effect(conn, a)
    first, still_open = w.run(conn), w.run(conn)
    assert _before_runs(conn) == [first, still_open]
    _finish(conn, first)
    assert _before_runs(conn) == [still_open]
    _finish(conn, still_open)
    assert _before_runs(conn) == [] and _unseen(conn) == []


def test_a_pair_seen_as_one_runs_finding_is_listed_again_by_an_overlapping_run(world):
    """Two overlapping runs, one pair (issue 408): B's finding is seen, then A, opened
    before B, finishes. A lists the pair again as its own: a second look, not a miss."""
    conn, r, a, _kp = world
    run_a = w.run(conn)
    _an_ingest_unmasks(conn, r, a)               # run B opens, unmasks, finishes
    ingest_no_effect.acknowledge(
        conn, seen_by="Dr X", expected_digest=ingest_no_effect.digest(_unseen(conn)))
    assert _unseen(conn) == []
    _finish(conn, run_a)
    assert [(f.moiety_uuid, f.ingest_run_id) for f in _unseen(conn)] == [(a, run_a)]


def _db_106() -> str:
    return (db.migration_dir() / "106_no_effect_before_pruned.sql").read_text()


def test_the_migration_drops_the_records_of_runs_already_finished(world):
    """A database that ran ingests at db/105 holds finished runs' records: db/106 drops
    them, and leaves the record of a run that is open while it is applied."""
    conn, finished, a, _kp = world
    _own_no_effect(conn, a)
    still_open = w.run(conn)
    conn.execute("INSERT INTO drugref.ingest_no_effect_before "
                 "VALUES (%s, %s, 'potassium', 'high')", (finished, a))
    # DDL refuses while deferred trigger events are queued: fire them first.
    conn.execute("SET CONSTRAINTS ALL IMMEDIATE")
    # Back to db/105's guard, which refuses DELETE: the migration must lift it first.
    conn.execute("DROP TRIGGER ingest_no_effect_before_no_update "
                 "ON drugref.ingest_no_effect_before")
    conn.execute("CREATE TRIGGER ingest_no_effect_before_insert_only "
                 "BEFORE UPDATE OR DELETE ON drugref.ingest_no_effect_before "
                 "FOR EACH ROW EXECUTE FUNCTION drugref.forbid_any_rewrite()")
    conn.execute(_db_106())
    assert _before_runs(conn) == [still_open]


def test_the_migration_waits_for_a_run_that_is_being_stamped_finished(conn, _migrated):
    """A finish not yet committed is invisible to the migration's DELETE, and would then
    commit through db/105's function: its record would stay for good. So the migration
    locks ingest_run first. An UPDATE of no rows takes the same table lock as a stamp."""
    conn.execute("UPDATE drugref.ingest_run SET finished_at = finished_at WHERE false")
    with psycopg.connect(_migrated) as migrating:
        migrating.execute("SET LOCAL lock_timeout = '300ms'")
        with pytest.raises(psycopg.errors.LockNotAvailable):
            migrating.execute(_db_106())
        migrating.rollback()


@pytest.mark.parametrize("table, column, verb", [
    ("ingest_no_effect_before", "direction", "UPDATE"),   # DELETE: allowed since db/106
    ("ingest_no_effect_finding", "direction", "UPDATE"),
    ("ingest_no_effect_finding", "direction", "DELETE"),
    ("ingest_no_effect_seen", "seen_by", "UPDATE"),
    ("ingest_no_effect_seen", "seen_by", "DELETE")])
def test_the_records_refuse_a_rewrite(world, table, column, verb):
    conn, r, a, _kp = world
    _an_ingest_unmasks(conn, r, a)
    w.run(conn)                                  # left open: a "before" row exists
    found = ingest_no_effect.unseen(conn)
    ingest_no_effect.acknowledge(
        conn, seen_by="Dr X", expected_digest=ingest_no_effect.digest(found))
    assert conn.execute(f"SELECT count(*) FROM drugref.{table}").fetchone()[0] >= 1
    rewrite = (f"DELETE FROM drugref.{table}" if verb == "DELETE"
               else f"UPDATE drugref.{table} SET {column} = {column}")
    with pytest.raises(psycopg.errors.RaiseException, match="insert-only"):
        with conn.transaction():
            conn.execute(rewrite)
