# tests/test_lab_effect_reader_contract.py
"""Every reader of `curated_lab_effect` is listed here, with the verdicts it wants (#329).

THE HAZARD. Since db/096 a live drug row may be `withdrawn`, which states nothing. A
reader that takes "any live row" (`superseded_by IS NULL` and no verdict predicate)
would treat a withdrawn row as a ruling. In `lab_effect_open_label_statement` that
hides a label statement with nothing in its place: a clinician is told nothing where
a label said something. Before this file, only comments guarded it.

THE PIN. `READERS` below names every file that reads the table, and how many times. A
read is one of the two spellings in `_READS`: the table after `FROM`, `JOIN` or a
comma; a call of `live_ruling`. (A third, uses of the Rust fragment `PAYLOAD_SELECT`,
went when #299 option 2 made it `PAYLOAD_COLUMNS`, a column list each user follows with
its own spelled-out `FROM`, which the first spelling counts.) A new read in the scanned
files changes a count, this test fails, and whoever added it has to come here and write
down which verdicts the new reader wants. That is the whole mechanism: it cannot judge
the SQL, it can only make the question unavoidable.

WHY A COUNT AND NOT "does the statement mention `verdict`". db/092 reads the table
into a CTE (`live AS (SELECT * ... WHERE superseded_by IS NULL)`) and names its
verdicts up to 40 lines later, in each arm. No window around the `FROM` can tell that
apart from a reader that never names one. And the one reader that was wrong (db/092
rule 1) did mention `verdict`.

Restated as a grep, like tests/test_overlay_contract.py: driving the expectation off
the code under test would pass whatever that code said.

NOT SEEN BY THIS PIN, and safe for a stated reason:
- Code that builds the table name from a variable: `overlay.supersede`, the export
  (`release_archive.py`), the replay (`replay_loader.py`), `releases.py`,
  `citation_audit.py`, `signatures.py`, `release_verification.py` and the generic
  append-only triggers of db/020 and db/023 (`TG_TABLE_NAME`). All of them carry or
  check rows of every curated table alike and decide nothing clinical.
- Readers of the VIEWS built on the table (`lab_effect`, `lab_effect_coverage`,
  `lab_effect_open_label_statement`, `current_release`): the view named its verdicts
  (or, for `current_release`, takes every row on purpose) for them.
- Test files (`tests/`, `*_tests.rs`): a test's read hides nothing from a clinician.

NOT SEEN, AND NOT SAFE. Nothing below exists today; each would need this file widened:
- A read swapped for another in one file, or a verdict predicate dropped from a
  listed reader: the count does not move. Behaviour tests are the guard there.
- A shared fragment that ENDS at the table name (as `PAYLOAD_SELECT` did), or a
  second helper like `live_ruling`: its definition is counted once, its uses are not
  until its name is added to `_READS`.
- Other spellings: `USING` (in `DELETE` or `MERGE`), a quoted identifier, a table
  name split across string literals, an unqualified name after a comma.

COUNTED THOUGH NOT A READ (it errs loud, never silent): `DELETE FROM` the table, and
prose such as "rows read from curated_lab_effect" without backticks.
"""
import pathlib
import re

# Where SQL that reads the table can live: migrations, the Python package, the
# operator scripts in `tools/` (none reads the table today), and the reviewer service.
# `reviewer-domain` and `reviewer-app` hold no SQL.
ROOTS = (("db", "*.sql"), ("src/drugref", "*.py"), ("tools", "*.py"),
         ("tools", "*.sql"), ("reviewer-service/src", "*.rs"))

# The two spellings of a read.
_READS = (
    # `FROM` or `JOIN` (or `FROM ONLY`), then the table, schema-qualified or not; or a
    # comma join, which must be schema-qualified (a bare `, 'curated_lab_effect'` is a
    # list of table NAMES, as in db/090). The gap may hold a line break, a Rust `\`
    # continuation or a Python string boundary. `(?!\w)` keeps
    # `curated_lab_effect_reach` (the reach snapshot, a different table) out.
    # `curated_lab_effect_payload` (db/104) IS a read: the same rows, plus the digest
    # of each one's member snapshot.
    re.compile(
        r"""(?:(?:FROM|JOIN)[\s\\"']+(?:ONLY\s+)?(?:drugref\.)?|,[\s\\"']+drugref\.)"""
        r"""curated_lab_effect(?:_payload)?(?!\w)""", re.IGNORECASE),
    # A call of the Rust helper `live_ruling`, which returns the live row of ANY
    # verdict. `(?<!fn )` leaves its definition out: that one is counted as a `FROM`.
    re.compile(r"(?<!fn )live_ruling\("),
)

# file -> how many times it reads the table. EVERY READ IS DESCRIBED, in file order:
# the verdicts it names, or why it takes every row on purpose, or that it takes one
# row by id.
READERS = {
    # The release-drift check: "was any ruling recorded after this release was built".
    # Every row on purpose (a withdrawal is a change too); it decides nothing clinical.
    "db/090_curated_lab_effect.sql": 1,
    # 1. `lab_effect_open_label_statement` rule 1 as first written. Its only verdict
    #    term is `verdict = 'holds' OR role = role_read OR role_read = 'not_read'`, so
    #    ANY verdict in the read role answers the reading. That was correct while a
    #    drug row could not be `withdrawn`. REPLACED by db/096 (below); this text is
    #    history, in an immutable migration.
    # 2. `lab_effect`'s `live` CTE: each arm names its verdict (3a/3b/3c `holds`; 3c's
    #    carve-out `does_not_hold` or `holds`).
    # 3. `lab_effect_coverage`'s `live` CTE: `cannot_establish` and `does_not_hold`.
    "db/092_lab_effect_views.sql": 3,
    # Rule 1 again, now with `verdict <> 'withdrawn'`: the fix for the hazard above.
    "db/096_lab_effect_drug_withdrawn.sql": 1,
    # The snapshot cover (#321). The third view, `lab_effect_role_ruled_out`, reads
    # the first two, not the table.
    # 1. `lab_effect_class_no_cover`: live class rows, `does_not_hold` only.
    # 2. `lab_effect_role_ruled_out_by_ruling`: live rows, `does_not_hold` with no
    #    co-medication only.
    # 3. `lab_effect_coverage` (replaced): its `cannot_establish` arm, that verdict only.
    "db/103_lab_effect_class_no_cover.sql": 3,
    # `curated_lab_effect_payload`, the signing target (#394): every row on purpose,
    # live or superseded, any verdict. It decides nothing clinical: it is the ruling
    # row plus the digest of its member snapshot, read one row by id to sign or verify.
    "db/104_lab_effect_reach_signed.sql": 1,
    # 1. `snapshot_reach`: one row by id, to copy its class's members.
    # 2. `record_lab_effect_ruling`: the live row on the ruling's key, ANY verdict on
    #    purpose. It reads the verdict and refuses to withdraw a withdrawn key.
    "src/drugref/curation_lab_effect.py": 2,
    # The conflict audit: `does_not_hold` only.
    "src/drugref/lab_effect_audit.py": 1,
    # "Does any ruling cite this question" (the guard on deleting a question). Every
    # row on purpose: a withdrawn or superseded ruling still cites it.
    "src/drugref/questions.py": 1,
    # The replay's reach comparison: one row by id.
    "src/drugref/replay_loader.py": 1,
    # Signed class rulings to sign again before a publish (#402): live, not `withdrawn`.
    "src/drugref/unproven_members.py": 1,
    # 1. `own_rulings_by_member`: `verdict <> 'withdrawn'`.
    # 2. `reaching_rows`' carve-out: `does_not_hold`.
    # 3. `reaching_rows`' first arm: class rows that are `holds`.
    # 4. `reaching_rows`' second arm (#321): one row by id per `lab_effect_class_no_cover`
    #    row marked covered, to name the class "no" (that view keeps `does_not_hold` only).
    "reviewer-service/src/class_lab_effect_members.rs": 4,
    # 1. The signing queue, class arm. Every live class row on purpose: a withdrawal
    #    is signed like any other revision, and the queue prints the verdict.
    # 2. `class_lab_effect_fields`: one row by id and subject class, to sign what it says.
    "reviewer-service/src/class_lab_effect_signing.rs": 2,
    # 1. The class search: a class with no member is listed only while a live ruling of
    #    its own stands, `verdict <> 'withdrawn'` (#322).
    # 2. `standing_ruling_analyte`: the analyte a class with no reading opens on, same verdicts.
    "reviewer-service/src/class_lab_effects.rs": 2,
    # The class write's `live_ruling` call. It compares the row's id with the one the
    # form was loaded with, and `refuse_empty_withdrawal` reads its verdict.
    "reviewer-service/src/class_lab_effect_write.rs": 1,
    # `live_ruling` itself: the live row on the ruling's key, any verdict on purpose.
    # Each caller is counted in its own file.
    "reviewer-service/src/lab_effect_rows.rs": 1,
    # 1. The signing queue, drug arm: every live drug row that has a worklist
    #    question, any verdict on purpose, as the class arm.
    # 2. `lab_effect_fields`: one row by id and subject drug, to sign what it says.
    "reviewer-service/src/lab_effect_signing.rs": 2,
    # `ruling_history`: every revision, superseded ones too, with its verdict shown.
    "reviewer-service/src/lab_effects.rs": 1,
    # The drug write's `live_ruling` call, as the class write's (moved here from
    # `lab_effects.rs` with the write, #321).
    "reviewer-service/src/lab_effect_write.rs": 1,
    # The signature check (#299): rows by id (those with a registry-unobjected
    # signature), drug and class, live and superseded, ANY verdict on purpose: it asks
    # only "does a signature verify over this content", and a withdrawal is signed too.
    "reviewer-service/src/signing/verification.rs": 1,
}


def _reads(text: str) -> int:
    """How many times `text` reads the rulings table, in any spelling of `_READS`."""
    return sum(len(spelling.findall(text)) for spelling in _READS)


def test_every_reader_of_the_rulings_table_is_listed_with_its_verdicts():
    """A new read fails here until it is added to READERS with the verdicts it wants.

    If you are here because you added one: a live row can be `withdrawn` (db/096). If
    your reader decides anything from "a live row exists", it must say which verdicts
    count. Then describe it above and bump the count.
    """
    found = {}
    for root, pattern in ROOTS:
        for path in sorted(pathlib.Path(root).rglob(pattern)):
            if path.name.endswith("_tests.rs"):
                continue
            count = _reads(path.read_text())
            if count:
                found[path.as_posix()] = count
    assert found == READERS


def test_the_pin_sees_each_spelling_of_a_read_and_not_the_reach_table():
    """`_READS` is the pin's eyes: check them on the spellings the three languages use."""
    assert _reads("SELECT 1 FROM drugref.curated_lab_effect x WHERE true") == 1
    assert _reads("JOIN   drugref.curated_lab_effect x ON true") == 1
    assert _reads("select * from curated_lab_effect") == 1   # lowercase, unqualified
    assert _reads('FROM \\\n         drugref.curated_lab_effect c') == 1  # Rust `\`
    assert _reads('"SELECT 1 FROM " "drugref.curated_lab_effect"') == 1   # Python
    assert _reads("SELECT 1 FROM ONLY drugref.curated_lab_effect") == 1
    assert _reads("FROM drugref.curated_lab_effect_payload c") == 1       # db/104's view
    assert _reads("FROM drugref.curated_lab_effect_reach r") == 0
    # A comma join, on one line and across a Rust line break.
    assert _reads("FROM drugref.lab_analyte la, drugref.curated_lab_effect x") == 1
    assert _reads('FROM drugref.lab_analyte la, \\\n  drugref.curated_lab_effect x') == 1
    # A column fragment is no read; the `FROM` its user spells out is. The live-row
    # helper: each USE is a read, not the `fn`.
    assert _reads('"SELECT {PAYLOAD_COLUMNS} FROM drugref.curated_lab_effect c"') == 1
    assert _reads("let live = live_ruling(&mut transaction, subject).await?;") == 1
    assert _reads("pub(crate) async fn live_ruling(") == 0
    # Not reads of THIS table: the reach snapshot, a write, and a signature target.
    assert _reads("FROM drugref.curated_lab_effect_reach") == 0
    assert _reads("INSERT INTO drugref.curated_lab_effect (verdict)") == 0
    assert _reads("target_kind = 'curated_lab_effect'") == 0
    assert _reads("IN ('curated_ddi_pair', 'curated_lab_effect')") == 0  # table names
