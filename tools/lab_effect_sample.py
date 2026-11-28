"""Draw the lab-effect precision sample from an SPL_LAB ingest (#294 step 3).

**Measurement code, not an ingest.** The design (spec 9) promised a hand precision
sample of n = 100, STRATIFIED BY SECTION GRADE, that scores the role and the
direction SEPARATELY from "is this a drug effect at all", because decision 5
accepted the role risk on the promise of measuring it.

The unit is one machine reading in one section: a distinct (section, wording,
offset, term) whose wording some RESOLVED label carries there (the evidence view).
Each of the nine sections gets an equal share (the remainder to the strongest);
within a section the draw is a seeded hash order, so the same ingest and seed
always draw the same sample. The sentence text is re-read from the openFDA
partitions (drugref stores no prose) and printed with the term in [[ ]].

Output: JSON lines, one per reading, with empty scoring fields for the hand read:
`is_effect` (does the sentence say THIS drug moves the analyte?),
`role_ok`, `direction_ok`, and `true_role` when the role is wrong.

Usage: ``uv run python -m tools.lab_effect_sample --dsn DSN --openfda DIR [--n 100]``
"""
from __future__ import annotations

import argparse
import json
import pathlib
import sys

from drugref import db, server_messages
from drugref.ingest import spl, spl_lab


def shares(n: int, strata: int) -> list[int]:
    """`n` split over `strata` as evenly as possible, the remainder to the first."""
    base, extra = divmod(n, strata)
    return [base + (1 if i < extra else 0) for i in range(strata)]


def draw(conn, n: int, seed: str) -> list[dict]:
    rows = []
    quota = shares(n, len(spl_lab.SECTIONS))
    for section, k in zip(spl_lab.SECTIONS, quota, strict=True):
        rows += [dict(zip(("section", "text_key", "char_start", "char_end", "term_id",
                           "direction", "role_read", "role_rule", "co_medication",
                           "scope_start", "scope_end", "subject", "set_id"), r))
                 for r in conn.execute(
            "WITH u AS (SELECT DISTINCT ON (ev.text_key, ev.char_start, ev.term_id) "
            "  ev.text_key, ev.char_start, ev.char_end, ev.term_id, ev.direction, "
            "  ev.role_read, ev.role_rule, coalesce(cm.display_name, cc.class_name), "
            "  o.scope_start, o.scope_end, m.display_name, ev.set_id "
            "  FROM drugref.lab_effect_label_evidence ev "
            "  JOIN drugref.spl_lab_effect_occurrence o USING (ingest_run, text_key, "
            "       char_start, term_id) "
            "  JOIN drugref.substance_moiety m ON m.moiety_uuid = ev.subject_moiety "
            "  LEFT JOIN drugref.substance_moiety cm "
            "       ON cm.moiety_uuid = o.co_medication_moiety_uuid "
            "  LEFT JOIN drugref.substance_class cc "
            "       ON cc.class_uuid = o.co_medication_class_uuid "
            "  WHERE ev.section = %s "
            "  ORDER BY ev.text_key, ev.char_start, ev.term_id, ev.set_id) "
            "SELECT %s, u.* FROM u "
            "ORDER BY md5(%s || text_key || char_start::text || term_id) LIMIT %s",
            (section, section, seed, k))]
    return rows


def marked(text: str, s0: int, s1: int, a: int, b: int, *, width: int = 600) -> str:
    """The scope `s0:s1` around the term `a:b`, the term in [[ ]], cut to `width`
    characters EACH SIDE OF THE TERM: a table scope can run to 130k characters, and
    a cut from the scope's start lost the term itself."""
    return (f"{text[max(s0, a - width):a]}[[{text[a:b]}]]"
            f"{text[b:min(s1, b + width)]}")


def attach_sentences(rows: list[dict], partitions) -> None:
    """Fill `sentence` for every row by re-reading the partitions once."""
    wanted = {r["text_key"] for r in rows}
    texts: dict[str, str] = {}
    for partition in partitions:
        for record in spl.iter_partition_records(partition):
            for field in spl_lab.SECTIONS:
                section = spl.extract_section(record, field_name=field)
                if section and section.text_key in wanted:
                    texts.setdefault(section.text_key, section.normalised_text)
        if len(texts) == len(wanted):
            break
    for r in rows:
        r["sentence"] = marked(texts.get(r["text_key"], ""), r["scope_start"],
                               r["scope_end"], r["char_start"], r["char_end"])


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--dsn", required=True)
    parser.add_argument("--openfda", required=True, type=pathlib.Path)
    parser.add_argument("--n", type=int, default=100)
    parser.add_argument("--seed", default="294")
    args = parser.parse_args(argv)
    with db.connect(args.dsn) as conn:
        rows = draw(conn, args.n, args.seed)
    attach_sentences(rows, sorted(args.openfda.glob("drug-label-*.json.zip")))
    for i, r in enumerate(rows, 1):
        print(json.dumps({"n": i, **r, "is_effect": None, "role_ok": None,
                          "direction_ok": None, "true_role": None},
                         ensure_ascii=False))
    return 0


if __name__ == "__main__":
    server_messages.configure_logging()
    sys.exit(main(sys.argv[1:]))
