"""Gap kind 19: a class property that is not confirmed for one member (db/061), and
gap kind 20: a machine-read label statement about a (drug, class) pair (db/066).

A VOCABULARY, NOT A WRITER (see gap_sources_registry.py). The gap_key format is
FROZEN: question_uuid is uuid5(gap_kind, gap_key), immortal and externally cited.
"""

# Correlated subqueries must name the outer row; the caller gives the view no alias,
# so qualify with the view name itself.
_V = "drugref.gap_unconfirmed_class_property"
_L = "drugref.gap_unconfirmed_label_class_statement"

CLASS_PROFILE_GAP_SOURCES = {
    "unconfirmed_class_property": {
        "view": "gap_unconfirmed_class_property",
        # One question per (member, property): a fact about the DRUG, not the class.
        "key_sql": (
            "'CLASSPROP:' || moiety_uuid || ':' || relationship || ':' || "
            "object_kind || ':' || object_uuid"),
        # Never suggests the drug is safe: "not confirmed" is absence of a record.
        "text_sql": (
            "'Does ' || (SELECT display_name FROM drugref.substance_moiety "
            "WHERE moiety_uuid = " + _V + ".moiety_uuid) || ' have the property ' || "
            "relationship || ' ' || COALESCE("
            "(SELECT name FROM drugref.condition "
            "WHERE condition_uuid = " + _V + ".object_uuid), "
            "(SELECT display_name FROM drugref.substance_moiety "
            "WHERE moiety_uuid = " + _V + ".object_uuid), "
            "(SELECT class_name FROM drugref.substance_class "
            "WHERE class_uuid = " + _V + ".object_uuid)) || "
            "'? It is not confirmed for this drug, though it is common in ' || "
            "(SELECT string_agg(class_name, ', ' "
            "ORDER BY class_name) FROM drugref.substance_class "
            "WHERE class_uuid = ANY(" + _V + ".raising_classes)) || "
            "'. Answer: holds, does not hold, or cannot be established. ' || "
            # #204, db/108: only a "holds" on two named drugs reaches an alert.
            "CASE WHEN relationship = 'interacts_with' AND object_kind = 'moiety' "
            "THEN 'Answering \"holds\" raises a prescribing alert marked \"severity "
            "not graded\"; \"does not hold\" removes no alert.' "
            "ELSE 'Answering does not change prescribing alerts.' END"),
    },
    # Gap kind 20. The view lists only machine-read STRENGTH levels no curator has ruled
    # on, or ruled "does not hold" / "cannot be established" on when the labels read
    # weaker or no strength was on record (db/107, #222). A `holds` ruling on (drug,
    # interacts_with, class) is the only way the reading becomes a class property --
    # nothing machine-read promotes itself.
    "unconfirmed_label_class_statement": {
        "view": "gap_unconfirmed_label_class_statement",
        # One question per (drug, class) pair, the same pair a ruling is keyed on.
        "key_sql": "'SPLCLASS:' || moiety_uuid || ':' || class_uuid",
        # #217, design §6.4: strongest level first (1 = contraindicated, 4 = monitor).
        # The view admits only strength levels, so the rank is never NULL here.
        "rank_sql": (
            "(SELECT strength_rank FROM drugref.spl_advice_level "
            "WHERE level = " + _L + ".strongest_level)"),
        # Says "machine-read, not confirmed" and never that the drug is safe.
        "text_sql": (
            "'Does ' || (SELECT display_name FROM drugref.substance_moiety "
            "WHERE moiety_uuid = " + _L + ".moiety_uuid) || ' interact with ' || "
            "(SELECT class_name FROM drugref.substance_class "
            "WHERE class_uuid = " + _L + ".class_uuid) || '? ' || "
            "strongest_level_labels || ' of ' || label_count || ' label(s) for ' || "
            "(SELECT display_name FROM drugref.substance_moiety "
            "WHERE moiety_uuid = " + _L + ".moiety_uuid) || ' say ' || "
            "replace(strongest_level, '_', ' ') || "
            "' (machine-read, not confirmed). ' || "
            # #222: why a question a curator already answered is back.
            "CASE WHEN ruled_verdict IS NULL THEN '' ELSE "
            "'A reviewer ruled \"' || CASE ruled_verdict WHEN 'does_not_hold' "
            "THEN 'does not hold' ELSE 'cannot be established' END || "
            "'\" when ' || CASE WHEN EXISTS ("
            "SELECT 1 FROM drugref.spl_advice_level l "
            "WHERE l.level = label_level_at_ruling AND l.strength_rank IS NOT NULL) "
            "THEN 'the labels read ' || replace(label_level_at_ruling, '_', ' ') "
            "ELSE 'no label advice strength was on record' END || "
            "'; they now read stronger, and that ruling stands until you rule again. ' "
            "END || '"
            "Answer: holds, does not hold, or cannot be established. "
            # Still true after db/108: an answer about a whole class alerts nobody.
            "Answering does not change prescribing alerts.'"),
    },
}
