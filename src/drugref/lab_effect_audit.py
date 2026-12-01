"""Audit of lab-effect rulings that contradict each other across directions (#302).

A direction is `high`, `low` or `unspecified`, and `unspecified` covers both. The
read view's carve-out (db/092 rule 3) lets a drug's own `does_not_hold` remove it
from a `holds` ruling only when the two rulings name the SAME direction. So these
pairs both stay live and disagree, and nothing else reports them:

    class  holds          causes potassium  unspecified   (reaches the member)
    member does_not_hold  causes potassium  high

The view still answers "high: yes" for that member. That errs toward showing more,
which is the safe direction, so the view is left alone; this module makes the
disagreement visible so a curator can settle it (only a `does_not_hold` in the
`holds` ruling's own direction takes the drug out of it; or revise one of the two).

This module only REPORTS, like citation_audit. The conflict is read off the
`lab_effect` view itself, so it is by construction "the view says yes where a ruling
says no" and cannot drift from the view's carve-out rule.
"""
import psycopg
from psycopg.rows import dict_row

# One row per (curated row the view lists for a drug, that drug's own live "no" on the
# same analyte, role and co-medication whose direction covers the listed one).
_SQL = """
SELECT le.subject_uuid            AS moiety_uuid,
       le.subject_name            AS moiety_name,
       le.analyte_code,
       le.role,
       le.query_direction,
       le.curated_lab_effect_id   AS holds_id,
       le.direction               AS holds_direction,
       le.reached_via_class_uuid  AS via_class_uuid,
       (SELECT sc.class_name FROM drugref.substance_class sc
        WHERE  sc.class_uuid = le.reached_via_class_uuid) AS via_class_name,
       x.curated_lab_effect_id    AS does_not_hold_id,
       x.direction                AS does_not_hold_direction
FROM   drugref.lab_effect le
JOIN   drugref.curated_lab_effect x
       ON  x.superseded_by IS NULL
       AND x.verdict = 'does_not_hold'
       AND x.subject_kind = 'moiety'
       AND x.subject_uuid = le.subject_uuid
       AND x.analyte_code = le.analyte_code
       AND x.role = le.role
       AND x.co_medication_kind = le.co_medication_kind
       AND x.co_medication_uuid = le.co_medication_uuid
       AND x.direction IN (le.query_direction, 'unspecified')
WHERE  le.basis = 'curated' AND le.subject_kind = 'moiety'
ORDER  BY le.subject_name, le.subject_uuid, le.analyte_code, le.role,
          le.query_direction, le.curated_lab_effect_id
"""


def direction_conflicts(conn: psycopg.Connection) -> list[dict]:
    """Every drug the read view lists under a direction its own ruling denies.

    Each dict names the drug, the (analyte, role, query_direction) asked, the `holds`
    ruling that answers yes (`via_class_uuid` / `via_class_name` are None when it is
    the drug's own ruling) and the drug's own `does_not_hold` ruling that answers no.
    Needs db/092 (the `lab_effect` view). Reads only.
    """
    with conn.cursor(row_factory=dict_row) as cur:
        return cur.execute(_SQL).fetchall()
