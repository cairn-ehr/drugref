"""db/093 + spl_lab: which drug a lab-ingest label is about (#294 step 3).

The resolution vocabulary is db/051's five subject routes plus `combination`: a
label resolving to more than one moiety is KEPT (countable) with no moiety, because
a combination product's effect cannot be attributed to one ingredient.
"""
import psycopg
import pytest

from drugref.ingest import spl_dailymed, spl_lab, spl_subject
from tests import lab_effect_world as lw

KNOWN = {"U1": "m-1", "U2": "m-2"}


def test_the_vocabulary_is_the_routes_plus_combination():
    assert spl_lab.RESOLUTIONS == (*spl_subject.SUBJECT_ROUTES, "combination")


def test_the_python_vocabulary_is_the_catalogs(conn):
    """The second home, read from the live CHECK (test_spl_schema's pattern)."""
    check = conn.execute(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint "
        "WHERE conname = 'spl_lab_label_subject_resolution'").fetchone()[0]
    assert sorted(v for v in spl_lab.RESOLUTIONS if f"'{v}'" in check) == sorted(
        spl_lab.RESOLUTIONS)
    assert check.count("'") == 2 * len(spl_lab.RESOLUTIONS)


@pytest.mark.parametrize("uniis, dailymed, expected", [
    (("U1",), None, ("openfda_unii", "m-1")),
    (("U1", "U2"), None, ("combination", None)),
    ((), None, ("absent_from_dailymed", None)),
    (("U9",), None, ("absent_from_dailymed", None)),
    ((), spl_dailymed.SubjectUniis(set_id="s", moiety_uniis=("U2",), substance_uniis=()),
     ("dailymed_active_moiety", "m-2")),
    ((), spl_dailymed.SubjectUniis(set_id="s", moiety_uniis=("U1", "U2"),
                               substance_uniis=()),
     ("combination", None)),
])
def test_resolve(uniis, dailymed, expected):
    assert spl_lab.resolve(uniis, dailymed, KNOWN) == expected


@pytest.mark.parametrize("moiety, resolution", [
    (None, "openfda_unii"),       # resolved with no moiety
    (True, "combination"),        # a moiety on a combination
    (None, "moiety"),             # outside the vocabulary
])
def test_the_subject_checks_refuse(conn, moiety, resolution):
    from tests import class_profile_world as w
    run = lw.lab_run(conn)
    conn.execute("INSERT INTO drugref.spl_lab_label (ingest_run, source, set_id, "
                 "version) VALUES (%s, 'SPL_LAB', 's', '1')", (run,))
    uuid = w.moiety(conn, w.run(conn), "x") if moiety else None
    with pytest.raises(psycopg.errors.CheckViolation):
        conn.execute("INSERT INTO drugref.spl_lab_label_subject (ingest_run, source, "
                     "set_id, version, moiety_uuid, resolution) "
                     "VALUES (%s, 'SPL_LAB', 's', '1', %s, %s)", (run, uuid, resolution))


def test_a_label_has_one_subject_row(conn):
    run = lw.lab_run(conn)
    lw.label(conn, run, "s", None)
    with pytest.raises(psycopg.errors.UniqueViolation):
        conn.execute("INSERT INTO drugref.spl_lab_label_subject (ingest_run, source, "
                     "set_id, version, moiety_uuid, resolution) "
                     "VALUES (%s, 'SPL_LAB', 's', '1', NULL, 'combination')", (run,))


def test_effective_time_keeps_the_upstream_text_even_when_it_is_no_date(conn):
    """openFDA ships malformed stamps (measured: "2009103009", ten digits). db/091
    typed the column `date` and the first real ingest aborted at the COPY; db/051
    keeps the raw text for the DDI ingest, and db/093 does the same here."""
    run = lw.lab_run(conn)
    conn.execute("INSERT INTO drugref.spl_lab_label (ingest_run, source, set_id, "
                 "version, effective_time) VALUES (%s, 'SPL_LAB', 's', '1', "
                 "'2009103009')", (run,))
    assert conn.execute("SELECT effective_time FROM drugref.spl_lab_label").fetchone() == (
        "2009103009",)
