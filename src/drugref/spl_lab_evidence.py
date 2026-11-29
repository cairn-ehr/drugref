# src/drugref/spl_lab_evidence.py
"""The writers for db/091's SPL_LAB tables, and their per-source clear (#294).

The SOLE writer of the lab-effect label readings. Nothing here reads a label or
decides a role -- `ingest/spl_lab*.py` are the pure readers and
`ingest/spl_lab_run.py` owns the transaction. COPY, not INSERT, for
`spl_evidence`'s two reasons: volume, and a key collision is a DEFECT that must
abort the run rather than be absorbed.

Row types are keyword-only and their field order IS the column order
(`spl_evidence._copy` derives the column list from the dataclass), so a
transposed pair of same-typed columns is unrepresentable.
"""
from __future__ import annotations

from collections.abc import Iterable
from dataclasses import dataclass

import psycopg

from drugref import analyze, db, spl_evidence

#: WHAT THIS SOURCE OWNS, CHILDREN FIRST (db.clear_source_tables deletes front to
#: back). The quote, the occurrence and the label section reference the wording;
#: the subject and the label section reference the label. Registered in
#: tests/test_source_clear_contract.py's EXPECTED_TABLES.
LAB_TABLES = (
    "spl_lab_wording_quote",
    "spl_lab_effect_occurrence",
    "spl_lab_label_section",
    "spl_lab_label_subject",
    "spl_lab_label",
    "spl_lab_wording",
)


@dataclass(frozen=True, kw_only=True)
class LabelRow:
    set_id: str
    version: str | None
    effective_time: str | None


@dataclass(frozen=True, kw_only=True)
class SubjectRow:
    set_id: str
    version: str | None
    moiety_uuid: str | None
    resolution: str


@dataclass(frozen=True, kw_only=True)
class WordingRow:
    text_key: str
    char_count: int


@dataclass(frozen=True, kw_only=True)
class SectionRow:
    set_id: str
    version: str | None
    section: str
    text_key: str


@dataclass(frozen=True, kw_only=True)
class OccurrenceRow:
    text_key: str
    char_start: int
    char_end: int
    term_id: str
    direction_read: str
    role_read: str
    role_rule: str | None
    co_medication_moiety_uuid: str | None
    co_medication_class_uuid: str | None
    scope: str
    scope_start: int
    scope_end: int


#: The ONE pairing of row type and table (spl_evidence's rule).
_TABLE_FOR_ROW = {
    LabelRow: "spl_lab_label",
    SubjectRow: "spl_lab_label_subject",
    WordingRow: "spl_lab_wording",
    SectionRow: "spl_lab_label_section",
    OccurrenceRow: "spl_lab_effect_occurrence",
    # db/094's quote table has db/051's columns, so it reuses that row type and its
    # cut-by-construction (`QuoteRow.from_window`).
    spl_evidence.QuoteRow: "spl_lab_wording_quote",
}


def clear_source_spl_lab(conn: psycopg.Connection, source: str) -> None:
    """Drop every SPL_LAB row of `source`, children first: a withdrawn label, a
    revised wording or a reading a tuned rule no longer makes must DISAPPEAR."""
    db.clear_source_tables(conn, LAB_TABLES, source)


def write(conn: psycopg.Connection, row_type: type, rows: Iterable, *,
          ingest_run_id: int, source: str) -> int:
    """COPY `rows` (all of `row_type`) into its table. Returns how many landed."""
    return spl_evidence._copy(conn, row_type, rows, ingest_run_id=ingest_run_id,
                              source=source, table=_TABLE_FOR_ROW[row_type])


def analyze_table(conn: psycopg.Connection, table: str) -> None:
    """ANALYZE one just-loaded table of this source, BEFORE loading what references
    it (issue 160: a foreign-key plan is pinned at first use, so an unanalysed
    parent makes the child COPY pay a bad plan). Refuses a table it does not own."""
    if table not in LAB_TABLES:
        raise ValueError(f"{table!r} is not an SPL_LAB table: {LAB_TABLES}")
    analyze.analyze_tables(conn, (table,))


def stored_counts(conn: psycopg.Connection, run_id: int) -> dict[str, int]:
    """Rows per table for this run, read back from the database (the reconcile)."""
    return {table: conn.execute(
        f"SELECT count(*) FROM drugref.{table} WHERE ingest_run = %s",  # noqa: S608
        (run_id,)).fetchone()[0] for table in LAB_TABLES}
