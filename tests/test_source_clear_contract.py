# tests/test_source_clear_contract.py
"""The per-source clear is what makes "rebuildable projection" true (#43).

Eight writers dropped a source's rows with eight copies of one DELETE, differing only
in the table list. That duplication has already produced a real defect once: the
final slice-5b review found `ingest_unresolved_ci_object` missing from a test's
assertions, and removing a table from one of those tuples is a ONE-TOKEN edit with
no local signal that anything is wrong -- the ingest still succeeds, and a gap view
that sums across runs then multiplies its curator-facing counts on every re-ingest
(405 -> 810 -> 1,215) with nothing failing.

So the SQL now lives once, in db.clear_source_tables, and each writer declares only
WHICH tables it owns. This module pins both halves:

* the shared helper -- per-source scoping, and that it deletes in the ORDER given
  (load-bearing: local_product_moiety references local_product, so a parent-first
  order is refused by the foreign key);
* every writer's declared table tuple, restated here INDEPENDENTLY rather than
  imported. Driving the expectation off the constant would pass whatever the
  constant said; restating it is what makes a DROPPED table fail, which is the
  defect above. (Same reasoning as test_medrt_parser's REDISTRIBUTABLE_NAMESPACES.)

The rows themselves are still proved to disappear by each writer's own tests --
test_schema_classes, test_interactions, test_conditions_writer, test_indications_writer,
test_local_writer, test_gap_views. This module is about the contract those tests cannot see.
"""
import pathlib
import re

import psycopg
import pytest

from drugref import (
    classes, composition, conditions, db, indications, interactions, local,
    spl_evidence, spl_lab_evidence,
)
from drugref.ingest import (allergy_group_run, fda_cyp_run, mesh_synonym_run,
                            moiety_name_run, onchigh_run)
from drugref.ingest.pbs import PbsItem

# A local product and a bridge row on it: the real FK pair the ORDER tests need.
ITEM = PbsItem(source_code="10001J_14023", pbs_code="10001J", brand_name="Xifaxan",
               drug_name="Rifaximin", form_strength="Tablet 550 mg",
               program_code="GE", benefit_type_code="A")

# What each writer owns, restated. A table added to a writer without being added
# here fails; a table dropped from a writer fails too. Both directions matter.
EXPECTED_TABLES = {
    "classes.CLASS_EDGE_TABLES": (
        classes.CLASS_EDGE_TABLES, ("class_membership", "class_parent")),
    "classes.UNMATCHED_INGREDIENT_TABLES": (
        classes.UNMATCHED_INGREDIENT_TABLES, ("ingest_unmatched_ingredient",)),
    "composition.COMPOSITION_TABLES": (
        composition.COMPOSITION_TABLES, ("substance_composition",)),
    "conditions.CONDITION_EDGE_TABLES": (
        conditions.CONDITION_EDGE_TABLES, ("condition_parent",)),
    "indications.INDICATION_TABLES": (
        indications.INDICATION_TABLES,
        ("moiety_condition_indication", "moiety_induced_condition")),
    "interactions.CONTRAINDICATION_TABLES": (
        interactions.CONTRAINDICATION_TABLES, ("class_contraindication",)),
    # Task 10 (db/032, design spec section 14): the class-subject grain's own
    # candidate table, cleared by a SEPARATE function
    # (clear_source_class_pair_contraindications) from the moiety-grain one
    # above -- two relations, because a class-subject rule and a
    # moiety-subject rule are different kinds of statement (db/032's own
    # preamble), so dropping either table from its writer's tuple must fail
    # loudly here rather than letting a rebuild quietly stop covering it.
    "interactions.CLASS_PAIR_CONTRAINDICATION_TABLES": (
        interactions.CLASS_PAIR_CONTRAINDICATION_TABLES,
        ("class_pair_contraindication",)),
    # Task 8 (db/049, issue 101): DrugCentral's candidate-tier projection, ONE
    # table because -- unlike db/031's ONC endpoints -- the unresolvable rows
    # live in the assertion table itself rather than a separate worklist.
    "interactions.DRUGCENTRAL_TABLES": (
        interactions.DRUGCENTRAL_TABLES, ("drugcentral_ddi_assertion",)),
    # Slice 5c.3 (db/051): FIVE tables, and unlike every other entry here the
    # ORDER is load-bearing rather than incidental. spl_wording_quote,
    # spl_entity_occurrence and spl_label all reference spl_wording, and
    # spl_label_subject references spl_label -- so a parent-first order is
    # refused by the foreign key, exactly as local.LOCAL_PRODUCT_TABLES' is.
    # Restated here independently, so dropping one from the writer fails.
    "spl_evidence.SPL_TABLES": (
        spl_evidence.SPL_TABLES,
        ("spl_wording_quote", "spl_entity_occurrence", "spl_class_occurrence",
         "spl_label_subject", "spl_label", "spl_wording")),
    # #294 step 3 (db/091): the lab ingest's OWN source, SPL_LAB, cleared children
    # first: the occurrence and label section reference the wording, the subject and
    # label section reference the label.
    "spl_lab_evidence.LAB_TABLES": (
        spl_lab_evidence.LAB_TABLES,
        ("spl_lab_wording_quote", "spl_lab_effect_occurrence", "spl_lab_label_section",
         "spl_lab_label_subject", "spl_lab_label", "spl_lab_wording")),
    "interactions.MESH_CONTRAINDICATION_TABLES": (
        interactions.MESH_CONTRAINDICATION_TABLES,
        ("moiety_condition_contraindication", "moiety_contraindication",
         "ingest_unresolved_ci_object")),
    "local.LOCAL_PRODUCT_TABLES": (
        local.LOCAL_PRODUCT_TABLES,
        ("local_product_moiety", "local_unmatched_ingredient", "local_product")),
    # Slice 5c.2, gap kind fifteen: onchigh_run's OWN worklist, distinct from
    # interactions.CONTRAINDICATION_TABLES above (which it also clears, for
    # class_contraindication -- ONCHIGH is a second source sharing that table,
    # not a second table). Added when the ONCHIGH write half (Task 5) first
    # gave this contract a fifteenth writer to restate -- see that task's
    # commit message for why this entry, and not a silent gap, is the correct
    # outcome of adding one.
    "onchigh_run.UNRESOLVED_ENDPOINT_TABLES": (
        onchigh_run.UNRESOLVED_ENDPOINT_TABLES, ("ingest_unresolved_onc_endpoint",)),
    # Issue 149: missing here from slice 5c.2g until the call-site scan below
    # made an unregistered writer a failure. fda_cyp_assertion holds members and
    # withheld tuples alike. With an emptied tuple every superseded run's rows
    # would stay: gap_fda_cyp_unadjudicated (db/043) groups across runs, so a
    # tuple FDA dropped would keep its open question forever, and the shrink
    # guard's stored count would grow until it refused a healthy ingest.
    "fda_cyp_run.FDA_CYP_TABLES": (
        fda_cyp_run.FDA_CYP_TABLES, ("fda_cyp_assertion",)),
    # Allergy groups (db/067): children first -- allergy_group_member references
    # allergy_group; allergy_mesh_placement stands alone.
    "allergy_group_run.ALLERGY_TABLES": (
        allergy_group_run.ALLERGY_TABLES,
        ("allergy_group_member", "allergy_group", "allergy_mesh_placement")),
    # Moiety names (db/070, #231): source 'UNII', so this tuple is the ONLY thing
    # keeping a names rebuild from touching unii_run's rows.
    "moiety_name_run.MOIETY_NAME_TABLES": (
        moiety_name_run.MOIETY_NAME_TABLES, ("moiety_official_name",)),
    # MeSH synonyms (db/071, #231): source 'MeSH', shared with mesh_run, so this
    # tuple is what keeps a synonyms rebuild off its rows.
    "mesh_synonym_run.MESH_SYNONYM_TABLES": (
        mesh_synonym_run.MESH_SYNONYM_TABLES, ("moiety_mesh_synonym",)),
}


@pytest.mark.parametrize("name", sorted(EXPECTED_TABLES))
def test_the_declared_table_tuple_is_what_it_should_be(name):
    declared, expected = EXPECTED_TABLES[name]
    assert declared == expected


# Every `db.clear_source_tables(<conn>, NAME, ...)` call site under src/drugref, as
# "module.NAME" -- the same key shape EXPECTED_TABLES uses. A call in any other
# shape (module-qualified constant, literal tuple, keyword arguments) is counted
# as unreadable rather than skipped, so it fails instead of passing unseen.
_PACKAGE = pathlib.Path(__file__).resolve().parent.parent / "src" / "drugref"
_ANY_CALL = re.compile(r"(?<!def )\bclear_source_tables\(")
_CLEAR_CALL = re.compile(r"(?<!def )\bclear_source_tables\(\s*\w+,\s*([A-Z][A-Z0-9_]*)\s*,")


def _scan(text: str) -> tuple[list[str], int]:
    """(the constant names `text` passes as tables, how many calls it could not read)."""
    names = _CLEAR_CALL.findall(text)
    return names, len(_ANY_CALL.findall(text)) - len(names)


def _clear_call_sites() -> tuple[set[str], list[str]]:
    """("module.NAME" for every readable call, the files holding an unreadable one)."""
    sites, unreadable = set(), []
    for path in _PACKAGE.rglob("*.py"):
        names, missed = _scan(path.read_text())
        sites |= {f"{path.stem}.{name}" for name in names}
        if missed:
            unreadable.append(str(path.relative_to(_PACKAGE)))
    return sites, unreadable


def test_the_scan_counts_every_call_it_cannot_read():
    """A call the regex cannot read must be COUNTED, not skipped: otherwise a
    fourteenth writer spelled any other way lands as unregistered as FDA-CYP did."""
    text = ("db.clear_source_tables(cur, V2_TABLES, source)\n"
            "db.clear_source_tables(conn, mod.X_TABLES, s)\n"
            "db.clear_source_tables(conn, ('t',), s)\n"
            "db.clear_source_tables(conn, tables=X_TABLES, source=s)\n"
            "db.clear_source_tables(conn=conn, tables=X_TABLES, source=s)\n"
            "def clear_source_tables(conn: psycopg.Connection,\n")
    assert _scan(text) == (["V2_TABLES"], 4)


def test_every_clear_call_site_is_registered_here():
    """Issue 149: registration in EXPECTED_TABLES was manual, and FDA-CYP's
    writer landed without it -- so a table dropped from its tuple was caught by
    nothing. This scan makes the omission itself fail."""
    sites, unreadable = _clear_call_sites()
    assert sites, "the scan found no call sites: the regex no longer matches"
    assert unreadable == [], (
        "a clear_source_tables call not in the `(conn, MODULE_CONSTANT, ...)` "
        "shape: pass a module-level tuple constant and register it above")
    assert sites - EXPECTED_TABLES.keys() == set()


def test_the_reason_vocabulary_is_what_it_should_be():
    """Restated independently, like every writer's table tuple above. A fourth value
    was added by #47; EXACTLY ONE WRITER PER (source, reason) is what makes them safe,
    so a value appearing here without a writer -- or a writer sharing one -- is the
    defect this pins."""
    assert classes.REASONS == ("classification", "contraindication", "indication",
                               "contraindication_class")


def test_the_mesh_contraindication_clear_still_covers_the_worklist():
    """Called out on its own because it is the entry that WAS lost once.

    ingest_unresolved_ci_object is not a contraindication relation, so it reads as
    the odd one out in that tuple -- and it is exactly the one whose omission is
    invisible: the two relations rebuild correctly, the ingest succeeds, and only
    gap_unresolved_ci_object's rule counts creep upward release after release.
    """
    assert "ingest_unresolved_ci_object" in interactions.MESH_CONTRAINDICATION_TABLES


def test_the_local_clear_lists_children_before_parents():
    """Order is part of local's tuple, not an accident of how it was written:
    local_product_moiety and local_unmatched_ingredient both reference
    local_product, so a parent-first list is refused by the foreign key."""
    tables = local.LOCAL_PRODUCT_TABLES
    assert tables.index("local_product") == len(tables) - 1


def test_the_spl_clear_lists_children_before_parents():
    """db/051's five tables form TWO levels, and both orderings are enforced.

    spl_wording_quote, spl_entity_occurrence and spl_label all reference
    spl_wording; spl_label_subject references spl_label. This asserts the ORDER
    the writer declares; `test_every_spl_foreign_key_points_LATER_in_the_clear
    _order` below is the one that checks it against the LIVE CATALOG, which is
    what catches a foreign key added by a later migration. The docstring here
    used to claim the catalog check as its own.
    """
    tables = spl_evidence.SPL_TABLES
    assert tables.index("spl_wording") == len(tables) - 1
    assert tables.index("spl_label_subject") < tables.index("spl_label")


@pytest.mark.usefixtures("conn")
def test_every_spl_foreign_key_points_LATER_in_the_clear_order(conn):
    """The catalog's own answer to the question the tuple above encodes."""
    position = {table: index for index, table in enumerate(spl_evidence.SPL_TABLES)}
    edges = conn.execute(
        "SELECT c.conrelid::regclass::text, c.confrelid::regclass::text "
        "  FROM pg_constraint c "
        " WHERE c.contype = 'f' "
        "   AND c.conrelid::regclass::text LIKE 'drugref.spl%' "
        "   AND c.confrelid::regclass::text LIKE 'drugref.spl%'").fetchall()
    assert edges, "no SPL foreign keys found -- this test would pass vacuously"
    for child, parent in edges:
        child_table = child.split(".")[-1]
        parent_table = parent.split(".")[-1]
        if parent_table == "spl_advice_level":
            continue  # db/066's static vocabulary table: never cleared, so never ordered
        if child_table.startswith("spl_lab_"):
            # db/091's SPL_LAB tables are ANOTHER SOURCE with their own clear order.
            lab = {t: i for i, t in enumerate(spl_lab_evidence.LAB_TABLES)}
            assert lab[child_table] < lab[parent_table], (child, parent)
            continue
        assert position[child_table] < position[parent_table], (child, parent)


# ---- the shared helper -------------------------------------------------------


def _a_product_and_its_bridge_row(conn, ingest_run_id, moiety_uuid):
    """One local_product with one local_product_moiety hanging off it.

    drugref's own tables, not a temp pair: this FK is the reason the order matters
    at all, so testing the contract against a stand-in would prove the stand-in.
    """
    product_uuid = local.upsert_product(conn, ITEM, ingest_run_id)
    local.add_product_moiety(conn, product_uuid, moiety_uuid, "rifaximin",
                             "exact", ingest_run_id)


def test_clear_source_tables_deletes_in_the_order_given(conn, ingest_run_id, a_moiety):
    """Children first succeeds. If the helper reordered the tables -- sorted them,
    or took a set -- the local rebuild would break on a live database and nowhere
    else, because no other writer's tuple has an FK inside it."""
    _a_product_and_its_bridge_row(conn, ingest_run_id, a_moiety)

    db.clear_source_tables(conn, ("local_product_moiety", "local_product"), "PBS")
    for table in ("local_product", "local_product_moiety"):
        assert conn.execute(f"SELECT count(*) FROM drugref.{table}").fetchone()[0] == 0


def test_clear_source_tables_refuses_a_parent_first_order(conn, ingest_run_id, a_moiety):
    """The other half of the same fact: the order is not cosmetic."""
    _a_product_and_its_bridge_row(conn, ingest_run_id, a_moiety)

    with pytest.raises(psycopg.errors.ForeignKeyViolation):
        db.clear_source_tables(conn, ("local_product", "local_product_moiety"), "PBS")


def test_clear_source_tables_can_narrow_to_one_writers_rows(conn, ingest_run_id):
    """#39. Two orchestrators write ingest_unmatched_ingredient under source 'MED-RT'
    -- medrt_run the ingredients MED-RT CLASSIFIES that no moiety carries, mesh_rel_run
    the SUBJECTS of a contraindication that no moiety carries. Neither set contains
    the other, so a source-scoped clear let whichever ran last delete the other's
    rows and be unable to re-add them.

    `match` narrows the same one DELETE to the writer's own bucket. It is a Mapping
    rather than a second positional string so the call site says WHICH column it is
    narrowing on -- the reason a bare extra argument would not.
    """
    medrt = conn.execute(
        "INSERT INTO drugref.ingest_run "
        "(source, upstream_release, source_checksum, writer) "
        "VALUES ('MED-RT', 'r1', 'test', 'medrt_run') RETURNING ingest_run_id"
    ).fetchone()[0]
    for reason in ("classification", "contraindication"):
        conn.execute("INSERT INTO drugref.ingest_unmatched_ingredient "
                     "(ingest_run, rxcui, name, reason) VALUES (%s, '5640', 'x', %s)",
                     (medrt, reason))

    db.clear_source_tables(conn, ("ingest_unmatched_ingredient",), "MED-RT",
                           match={"reason": "classification"})

    assert conn.execute(
        "SELECT reason FROM drugref.ingest_unmatched_ingredient").fetchall() == \
        [("contraindication",)]


def test_an_unnarrowed_clear_still_takes_everything(conn, ingest_run_id):
    """The narrowing is OPT-IN: seven of the eight writers own their whole table for a
    source and must keep clearing it wholesale. Pinned so the default cannot drift
    into "clears nothing unless asked", which fails silently -- the projection simply
    grows a little on every ingest."""
    medrt = conn.execute(
        "INSERT INTO drugref.ingest_run "
        "(source, upstream_release, source_checksum, writer) "
        "VALUES ('MED-RT', 'r1', 'test', 'medrt_run') RETURNING ingest_run_id"
    ).fetchone()[0]
    for reason in ("classification", "contraindication"):
        conn.execute("INSERT INTO drugref.ingest_unmatched_ingredient "
                     "(ingest_run, rxcui, name, reason) VALUES (%s, '5640', 'x', %s)",
                     (medrt, reason))

    db.clear_source_tables(conn, ("ingest_unmatched_ingredient",), "MED-RT")

    assert conn.execute("SELECT count(*) FROM "
                        "drugref.ingest_unmatched_ingredient").fetchone()[0] == 0


def test_clear_source_tables_scopes_the_delete_to_one_source(conn, ingest_run_id):
    """THE PROPERTY THE WHOLE REBUILDABLE-PROJECTION MODEL RESTS ON: a MED-RT
    re-ingest must not remove another feed's rows. Eight independent restatements of
    this DELETE were eight chances for one of them to quietly stop being per-source.

    `ingest_run_id` is a PBS run (see conftest); the second run below is MED-RT, so
    clearing MED-RT must leave the PBS product standing.
    """
    local.upsert_product(conn, ITEM, ingest_run_id)
    medrt = conn.execute(
        "INSERT INTO drugref.ingest_run "
        "(source, upstream_release, source_checksum, writer) "
        "VALUES ('MED-RT', 'r1', 'test', 'medrt_run') RETURNING ingest_run_id"
    ).fetchone()[0]

    db.clear_source_tables(conn, ("local_product",), "MED-RT")
    assert conn.execute(
        "SELECT ingest_run FROM drugref.local_product").fetchall() == [(ingest_run_id,)]
    assert medrt                     # the run exists; it simply owns no product rows
