# tests/test_lab_effect_reader_contract.py
"""Every reader of `curated_lab_effect` is listed here, with the verdicts it wants (#329).

THE HAZARD. Since db/096 a live drug row may be `withdrawn`, which states nothing. A
reader that takes "any live row" (`superseded_by IS NULL` and no verdict predicate)
would treat a withdrawn row as a ruling. In `lab_effect_open_label_statement` that
hides a label statement with nothing in its place: a clinician is told nothing where
a label said something. Before this file, only comments guarded it.

THE PIN. `READERS` below names every file that reads the table (`FROM` or `JOIN`), and
how many times. A new read anywhere in SQL, Python or Rust changes a count, this test
fails, and whoever added it has to come here and write down which verdicts the new
reader wants. That is the whole mechanism: it cannot judge the SQL, it can only make
the question unavoidable.

WHY A COUNT AND NOT "does the statement mention `verdict`". db/092 reads the table
into a CTE (`live AS (SELECT * ... WHERE superseded_by IS NULL)`) and names its
verdicts dozens of lines later, in each arm. No window around the `FROM` can tell that
apart from a reader that never names one.

Restated as a grep, like tests/test_overlay_contract.py: driving the expectation off
the code under test would pass whatever that code said.

NOT SEEN BY THIS PIN, and safe for a stated reason:
- Code that builds the table name from a variable: `overlay.supersede`, the export
  (`release_archive.py`), the replay (`replay_loader.py`), `releases.py` and
  `citation_audit.py`. All of them carry every row on purpose and decide nothing.
- Readers of the VIEWS built on the table (`lab_effect`, `lab_effect_coverage`,
  `lab_effect_open_label_statement`): the view named its verdicts for them.
- Test files (`*_tests.rs`): a test's read hides nothing from a clinician.
"""
import pathlib
import re

# Where SQL that reads the table can live: migrations, the Python package, and the
# reviewer service. `reviewer-domain` and `reviewer-app` hold no SQL.
ROOTS = (("db", "*.sql"), ("src/drugref", "*.py"), ("reviewer-service/src", "*.rs"))

# `FROM` or `JOIN`, then the table, schema-qualified or not. The gap may hold a line
# break, a Rust `\` continuation or a Python string boundary. `(?!\w)` keeps
# `curated_lab_effect_reach` (the reach snapshot, a different table) out.
_READ = re.compile(
    r"""(?:FROM|JOIN)[\s\\"']+(?:drugref\.)?curated_lab_effect(?!\w)""", re.IGNORECASE)

# file -> how many times it reads the table. EVERY READ IS DESCRIBED, in file order:
# either the verdicts it names, or why it takes every row on purpose.
READERS = {
    # The release-drift check: "was any ruling recorded after this release was built".
    # Every row on purpose (a withdrawal is a change too); it decides nothing clinical.
    "db/090_curated_lab_effect.sql": 1,
    # 1. `lab_effect_open_label_statement` rule 1 as first written. No verdict
    #    predicate, which was correct while a drug row could not be `withdrawn`.
    #    REPLACED by db/096 (below); this text is history, in an immutable migration.
    # 2. `lab_effect`'s `live` CTE: each arm names its verdict (3a/3b `holds`, the
    #    carve-out `does_not_hold`).
    # 3. `lab_effect_coverage`'s `live` CTE: `cannot_establish` and `does_not_hold`.
    "db/092_lab_effect_views.sql": 3,
    # Rule 1 again, now with `verdict <> 'withdrawn'`: the fix for the hazard above.
    "db/096_lab_effect_drug_withdrawn.sql": 1,
    # 1. `snapshot_lab_effect_reach`: one row by id, to copy its class's members.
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
    # 1. `own_rulings_by_member`: `verdict <> 'withdrawn'`.
    # 2. `reaching_rows`' carve-out: `does_not_hold`.
    # 3. `reaching_rows` itself: class rows that are `holds`.
    "reviewer-service/src/class_lab_effect_members.rs": 3,
    # The signing queue, class arm. Every live row on purpose: a withdrawal is signed
    # like any other revision, and the queue prints the verdict.
    "reviewer-service/src/class_lab_effect_signing.rs": 1,
    # `live_ruling`: the live row on the ruling's key, any verdict on purpose. The
    # caller reads the verdict (a withdrawn key has nothing to withdraw).
    "reviewer-service/src/lab_effect_rows.rs": 1,
    # 1. The signing queue, drug arm: every live row on purpose, as the class arm.
    # 2. `PAYLOAD_SELECT`: one row by id, to sign exactly what it says.
    "reviewer-service/src/lab_effect_signing.rs": 2,
    # `ruling_history`: every revision, superseded ones too, with its verdict shown.
    "reviewer-service/src/lab_effects.rs": 1,
}


def _reads(text: str) -> int:
    """How many times `text` reads the rulings table."""
    return len(_READ.findall(text))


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
    """The regex is the pin's eyes: check them on the spellings the three languages use."""
    assert _reads("SELECT 1 FROM drugref.curated_lab_effect x WHERE true") == 1
    assert _reads("JOIN   drugref.curated_lab_effect x ON true") == 1
    assert _reads("select * from curated_lab_effect") == 1   # lowercase, unqualified
    assert _reads('FROM \\\n         drugref.curated_lab_effect c') == 1  # Rust `\`
    assert _reads('"SELECT 1 FROM " "drugref.curated_lab_effect"') == 1   # Python
    # Not reads of THIS table: the reach snapshot, a write, and a signature target.
    assert _reads("FROM drugref.curated_lab_effect_reach") == 0
    assert _reads("INSERT INTO drugref.curated_lab_effect (verdict)") == 0
    assert _reads("target_kind = 'curated_lab_effect'") == 0
