"""Compare an SPL_LAB ingest with ReportTriage's test set (#294 step 3).

**Measurement code, not an ingest.** For every (effect, drug) in the source
evaluation's test set (`tools.lab_effect_survey.TEST_SET`), read what the READ VIEW
`lab_effect` now states for that drug: which roles, with which co-medication, from
which strongest section. The row the test set expects is reproduced when the
expected role appears; it is CONTRADICTED when the drug has statements for the
analyte and direction but none in that role; MISSING when there are none at all.
A drug the registry does not name is reported as such (never as "missing").

Usage: ``uv run python -m tools.lab_effect_testset --dsn DSN``
"""
from __future__ import annotations

import argparse
import json
import sys

from drugref import db, server_messages
from tools.lab_effect_survey import TEST_SET

#: survey effect name -> (analyte_code, direction) in db/089's vocabulary.
EFFECT_KEY = {
    "potassium high": ("potassium", "high"), "potassium low": ("potassium", "low"),
    "sodium low": ("sodium", "low"), "creatinine high": ("creatinine", "high"),
    "bleeding": ("haemoglobin", "low"), "INR high": ("inr", "high"),
    "neutrophils low": ("neutrophils", "low"), "platelets low": ("platelets", "low"),
}
#: survey role wording -> the roles that count as reproducing it.
ROLE_KEY = {
    "causes": {"causes"}, "more dangerous": {"more_dangerous"},
    "causes (with warfarin)": {"causes"},
    "more dangerous / monitoring": {"more_dangerous", "monitoring"},
}


def moieties_named(conn, name: str) -> list[tuple[str, str]]:
    """(moiety_uuid, name) for an exact name, else every display name starting with
    it (the survey's prefix rule: 'heparin' finds 'heparin sodium')."""
    rows = conn.execute(
        "SELECT DISTINCT moiety_uuid::text, name FROM drugref.moiety_name "
        "WHERE lower(name) = %s", (name,)).fetchall()
    return rows or conn.execute(
        "SELECT moiety_uuid::text, display_name FROM drugref.substance_moiety "
        "WHERE lower(display_name) LIKE %s ORDER BY 2", (name + "%",)).fetchall()


def compare(conn) -> list[dict]:
    out = []
    for effect, role, drugs in TEST_SET:
        analyte, direction = EFFECT_KEY[effect]
        for drug in drugs:
            found = moieties_named(conn, drug)
            rows = conn.execute(
                "SELECT le.role, le.co_medication_kind, coalesce(cm.display_name, "
                "cc.class_name), le.strongest_section, le.label_count "
                "FROM drugref.lab_effect le "
                "LEFT JOIN drugref.substance_moiety cm "
                "  ON le.co_medication_kind = 'moiety' "
                " AND cm.moiety_uuid = le.co_medication_uuid "
                "LEFT JOIN drugref.substance_class cc "
                "  ON le.co_medication_kind = 'class' "
                " AND cc.class_uuid = le.co_medication_uuid "
                "WHERE le.subject_kind = 'moiety' AND le.subject_uuid::text = ANY(%s) "
                "  AND le.analyte_code = %s AND le.query_direction = %s "
                "ORDER BY le.section_rank, le.role",
                ([u for u, _ in found], analyte, direction)).fetchall()
            roles = {r[0] for r in rows}
            verdict = ("not_in_registry" if not found else "missing" if not rows
                       else "reproduced" if roles & ROLE_KEY[role] else "contradicted")
            out.append({"effect": effect, "expected_role": role, "drug": drug,
                        "matched": [n for _, n in found], "verdict": verdict,
                        "statements": [
                            {"role": r, "co_medication": c if k != "none" else None,
                             "strongest_section": s, "labels": n}
                            for r, k, c, s, n in rows]})
    return out


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--dsn", required=True)
    args = parser.parse_args(argv)
    with db.connect(args.dsn) as conn:
        result = compare(conn)
    tally: dict[str, int] = {}
    for row in result:
        tally[row["verdict"]] = tally.get(row["verdict"], 0) + 1
    print(json.dumps({"tally": tally, "rows": result}, indent=1, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    server_messages.configure_logging()
    sys.exit(main(sys.argv[1:]))
