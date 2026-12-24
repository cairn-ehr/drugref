"""Read side of class profiles: a thin Python reader over the class-profile views.

The SQL views (db/059-db/066; db/062, db/064 and db/065 replace class_property,
db/063 class_property_member) are the consumer contract -- a prescribing front end reads
them directly. This module only turns their rows into frozen dataclasses with NAMES
instead of UUIDs so the `drugref profile` command can print them. All SQL lives here,
except the read of what a ruling does to the alerts (`interaction_rulings`).

Every tuple is sorted so output and tests are stable: properties by name, then
relationship; label statements strongest level first (then the all-clear, then
not_read), then label count descending, then name.
"""
import uuid
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, replace

import psycopg

from drugref import interaction_rulings


@dataclass(frozen=True)
class PropertyLine:
    relationship: str
    object_kind: str          # 'condition' | 'moiety' | 'class'
    object_uuid: uuid.UUID
    object_name: str
    # Where this page and the prescribing alerts differ (#204): interaction_rulings'
    # words, "" where they agree.
    alert_note: str = ""


@dataclass(frozen=True)
class ClassProperty:
    prop: PropertyLine
    is_asserted: bool
    asserted_via: tuple[str, ...]      # class names (the class itself and/or ancestors)
    asserted_by: tuple[str, ...]       # sources
    is_observed: bool
    carriers: int
    members: int
    not_confirmed: tuple[str, ...]     # drug names
    confirmed_exceptions: tuple[str, ...]  # drug names, each with its alert note


@dataclass(frozen=True)
class SubclassOnlyDrug:
    """A drug reaching the class only through a subclass: not a member, not counted.

    Spec §4: the class's ASSERTED properties pass down to it (observed ones do not), so
    `inherits` lists them, less its confirmed exceptions and any interaction with
    itself. Only what is asserted on THIS class or its ancestors: what the `via` class
    asserts belongs to the via class's own profile. A drug in two subclasses appears
    once per `via` class. The subtraction is class_subclass_only_property's (db/065).
    """
    name: str
    via: str
    inherits: tuple[PropertyLine, ...]
    confirmed_exceptions: tuple[PropertyLine, ...]


@dataclass(frozen=True)
class LabelStatement:
    """What one drug's drug labels say about this class: a MACHINE-READ statement.

    Deliberately NOT a ClassProperty (owner decision, design 6.3): a phrase-matching
    reader's level stays in its own section until a curator confirms it. A
    `does_not_hold` ruling does not hide the row; it is shown beside it (`ruling`),
    because hiding it would erase that the labels do say something.
    """
    drug: str
    strongest_level: str     # contraindicated | avoid | adjust_dose | monitor | ...
    label_count: int
    mixed: bool              # ANY reading (any label/scope) had >1 strength level
    ambiguous: bool          # the class name also matches another class
    subject_in_class: bool   # the drug is itself a member (a label on its own class)
    ruling: str | None       # live curated verdict for drug -> interacts_with -> class
    # label_count spans every level; level_labels is how many say strongest_level.
    level_labels: int
    cite_set_id: str         # ONE citing label at the strongest level (design 6.3)
    cite_version: str
    quote: str | None        # its existing quote window over the span; None if none


@dataclass(frozen=True)
class ClassProfile:
    class_uuid: uuid.UUID
    class_name: str
    source: str
    concept_type: str
    members: tuple[str, ...]
    properties: tuple[ClassProperty, ...]
    peculiarities: Mapping[str, tuple[PropertyLine, ...]]
    subclass_only: tuple[SubclassOnlyDrug, ...]
    # Defaulted so a profile built without label evidence stays valid.
    label_statements: tuple[LabelStatement, ...] = ()
    # (class ruled on, interaction) a reviewer ruled out for this class, or for one
    # above it where an alert still fires that no line above shows (#414).
    ruled_out_for: tuple[tuple[str, PropertyLine], ...] = ()


@dataclass(frozen=True)
class DrugLens:
    """One drug through one class: the FOUR-WAY split in class_property_member's
    COMMENT. not_confirmed is rendered, never dropped: dropped, it reads as "does not
    apply"."""
    class_uuid: uuid.UUID
    class_name: str
    shared: tuple[tuple[PropertyLine, str], ...]  # standing: carries | inherits[ via X]
    peculiar: tuple[PropertyLine, ...]
    not_confirmed: tuple[PropertyLine, ...]
    confirmed_exceptions: tuple[PropertyLine, ...]


@dataclass(frozen=True)
class DrugProfile:
    moiety_uuid: uuid.UUID
    name: str
    class_tags: tuple[tuple[uuid.UUID, str], ...]
    lenses: tuple[DrugLens, ...]
    own_properties: tuple[PropertyLine, ...]  # filled only for a drug with no class tag
    # Interactions a reviewer ruled out that still alert and that no line above shows:
    # the "no" removed the property, so without this the page would be silent (#204).
    ruled_out: tuple[PropertyLine, ...] = ()
    # The same for a "no" on a drug and a class this drug is in: (class, interaction).
    ruled_out_for: tuple[tuple[str, PropertyLine], ...] = ()


def _names(conn: psycopg.Connection, uuids) -> dict[uuid.UUID, str]:
    """uuid -> display name over conditions, moieties and classes."""
    rows = conn.execute(
        "SELECT condition_uuid, name FROM drugref.condition "
        "WHERE condition_uuid = ANY(%(u)s) "
        "UNION ALL SELECT moiety_uuid, display_name FROM drugref.substance_moiety "
        "WHERE moiety_uuid = ANY(%(u)s) "
        "UNION ALL SELECT class_uuid, class_name FROM drugref.substance_class "
        "WHERE class_uuid = ANY(%(u)s)", {"u": list(set(uuids))}).fetchall()
    return dict(rows)


def _line(names, rel, kind, obj) -> PropertyLine:
    return PropertyLine(rel, kind, obj, names.get(obj, str(obj)))


def _asserted_note(rel, kind, asserted_by) -> str:
    """The note for a property ASSERTED on a class. DRUGREF asserts a class "interacts
    with drug X" only when X itself was ruled to interact with that class, and such an
    answer alerts for no member. The note stays when an upstream source states the same
    rule: that rule alerts only for members filed on its own axis."""
    if (rel, kind) == ("interacts_with", "moiety") and "DRUGREF" in asserted_by:
        return interaction_rulings.CLASS_YES
    return ""


def _ruled_out_for(no: interaction_rulings.ClassNo, note: str,
                   ) -> tuple[str, PropertyLine]:
    return no.class_name, PropertyLine("interacts_with", "moiety", no.drug_uuid,
                                       no.drug_name, note)


def _class_page_noes(conn, class_uuid, class_name, drugs, shown, said) -> list:
    """The class "no" lines for one class's page (#414).

    The page of the class RULED ON always says it, unless its label line does (`said`)
    and no alert fires. A page below it says so only where an alert fires that the page
    does not show: elsewhere it would only reassure. `shown` holds the (drug ruled on,
    drug on this page) pairs it does show, because an OBSERVED property covers only the
    members that carry it: one listed as "not confirmed" may still alert.
    """
    noes = interaction_rulings.class_noes(conn, [class_uuid])
    pairs = interaction_rulings.alerting(
        conn, {n.drug_uuid for n in noes}, drugs) if noes else set()
    out = []
    for no in noes:
        firing = {p for p in pairs if p[0] == no.drug_uuid}
        if (firing or no.drug_uuid not in said if no.class_uuid == class_uuid
                else firing - shown):
            out.append(_ruled_out_for(no, interaction_rulings.class_no_note(
                len(firing), class_name)))
    return out


def _sorted_lines(lines) -> tuple[PropertyLine, ...]:
    return tuple(sorted(lines, key=lambda p: (p.object_name, p.relationship)))


def class_profile(conn: psycopg.Connection, class_uuid: uuid.UUID) -> ClassProfile:
    head = conn.execute(
        "SELECT class_name, source, concept_type FROM drugref.substance_class "
        "WHERE class_uuid = %s", (class_uuid,)).fetchone()
    if head is None:
        raise LookupError(f"no class {class_uuid}")
    if head[1:] == ("MED-RT", "PK"):
        # Every view excludes these (#155); an empty profile would read as "no members".
        raise LookupError(f"{class_uuid} is a MED-RT PK class: not profiled (#155)")
    props = conn.execute(
        "SELECT relationship, object_kind, object_uuid, is_asserted, asserted_via, "
        "asserted_by, is_observed, carriers, members "
        "FROM drugref.class_property WHERE class_uuid = %s", (class_uuid,)).fetchall()
    standing = conn.execute(
        "SELECT relationship, object_kind, object_uuid, moiety_uuid, standing "
        "FROM drugref.class_property_member WHERE class_uuid = %s",
        (class_uuid,)).fetchall()
    pec = conn.execute(
        "SELECT moiety_uuid, relationship, object_kind, object_uuid "
        "FROM drugref.class_member_peculiarity WHERE class_uuid = %s",
        (class_uuid,)).fetchall()
    sub = conn.execute(
        "SELECT moiety_uuid, via_class_uuid FROM drugref.class_subclass_only_member "
        "WHERE class_uuid = %s", (class_uuid,)).fetchall()
    members = [r[0] for r in conn.execute(
        "SELECT moiety_uuid FROM drugref.class_profile_member WHERE class_uuid = %s",
        (class_uuid,))]
    # What each subclass-only drug inherits (db/065, #209): asserted only, less its
    # confirmed exceptions and any interaction with itself -- the subtraction is SQL's.
    inherited = conn.execute(
        "SELECT moiety_uuid, via_class_uuid, relationship, object_kind, object_uuid, "
        "standing FROM drugref.class_subclass_only_property WHERE class_uuid = %s",
        (class_uuid,)).fetchall() if sub else []

    ids = {p[2] for p in props} | {s[3] for s in standing} | {p[0] for p in pec} \
        | {p[3] for p in pec} | {s[0] for s in sub} | {s[1] for s in sub} | set(members)
    ids |= {c for p in props for c in p[4]}
    # Machine-read label statements (db/066): one row per drug, LEFT JOINed to the live
    # (superseded_by IS NULL) ruling. Ordered strongest first; the two levels that are
    # not a strength have a NULL rank and sort last, then most labels, then drug name
    # (names only exist in Python, so the final order is applied below).
    stmts = conn.execute(
        "SELECT st.subject_moiety, st.strongest_level, st.label_count, st.any_mixed, "
        "st.any_ambiguous, st.subject_in_class, r.verdict, al.strength_rank, "
        "(st.level_counts ->> st.strongest_level)::int, c.set_id, c.version, "
        "c.quote_text "
        "FROM drugref.spl_class_statement st "
        "JOIN drugref.spl_advice_level al ON al.level = st.strongest_level "
        "LEFT JOIN drugref.curated_property_ruling r "
        "  ON r.subject_kind = 'moiety' AND r.subject_uuid = st.subject_moiety "
        " AND r.relationship = 'interacts_with' AND r.object_kind = 'class' "
        " AND r.object_uuid = st.class_uuid AND r.superseded_by IS NULL "
        "JOIN LATERAL ( "     # citation: newest strongest-level label
        "  SELECT e.set_id, e.version, e.quote_text "
        "  FROM drugref.spl_class_statement_evidence e "
        "  WHERE e.subject_moiety = st.subject_moiety AND e.class_uuid = st.class_uuid "
        "    AND e.advice_level = st.strongest_level "
        "  ORDER BY e.effective_time DESC NULLS LAST, e.set_id, e.version, "
        "           e.char_start, e.quote_text NULLS LAST LIMIT 1) c ON true "
        "WHERE st.class_uuid = %s "
        "ORDER BY al.strength_rank NULLS LAST, st.label_count DESC",   # names: below
        (class_uuid,)).fetchall()
    ids |= {s[0] for s in stmts}
    names = _names(conn, ids)
    notes = interaction_rulings.alert_notes(
        conn, set(members) | {p[0] for p in pec} | {s[0] for s in sub})

    def noted(mo, rel, kind, obj) -> PropertyLine:
        return replace(_line(names, rel, kind, obj),
                       alert_note=notes.get((mo, obj), ""))

    by_prop: dict[tuple, dict[str, list[str]]] = {}
    for rel, kind, obj, mo, st in standing:
        note = notes.get((mo, obj)) if st == "confirmed_exception" else None
        by_prop.setdefault((rel, kind, obj), {}).setdefault(st, []).append(
            names[mo] + (f" ({note})" if note else ""))

    out = []
    for rel, kind, obj, asserted, via, by, observed, carriers, n in props:
        st = by_prop.get((rel, kind, obj), {})
        out.append(ClassProperty(
            replace(_line(names, rel, kind, obj),
                    alert_note=_asserted_note(rel, kind, by)), asserted,
            tuple(sorted(names[c] for c in via)), tuple(sorted(by)), observed,
            carriers, n, tuple(sorted(st.get("not_confirmed", ()))),
            tuple(sorted(st.get("confirmed_exception", ())))))
    out.sort(key=lambda c: (c.prop.object_name, c.prop.relationship))

    by_route: dict[tuple, dict[str, list[PropertyLine]]] = {}
    for mo, via, rel, kind, obj, st in inherited:
        by_route.setdefault((mo, via), {}).setdefault(st, []).append(
            noted(mo, rel, kind, obj))
    subclass_only = []
    for mo, via in sub:            # every route, including one that inherits nothing
        st = by_route.get((mo, via), {})
        subclass_only.append(SubclassOnlyDrug(
            names[mo], names[via], _sorted_lines(st.get("inherits", ())),
            _sorted_lines(st.get("confirmed_exception", ()))))
    subclass_only.sort(key=lambda e: (e.name, e.via))

    label_statements = tuple(sorted(
        # strength by rank; then no_meaningful_interaction; not_read last.
        ((rank is None, rank or 0, lvl == "not_read", -n, names[m],
          LabelStatement(names[m], lvl, n, mixed, amb, own, ruling, k, sid, ver, q))
         for m, lvl, n, mixed, amb, own, ruling, rank, k, sid, ver, q in stmts),
        key=lambda t: t[:5]))
    label_statements = tuple(t[5] for t in label_statements)

    pecs: dict[str, list[PropertyLine]] = {}
    for mo, rel, kind, obj in pec:
        pecs.setdefault(names[mo], []).append(noted(mo, rel, kind, obj))
    return ClassProfile(
        class_uuid, head[0], head[1], head[2], tuple(sorted(names[m] for m in members)),
        tuple(out), {k: _sorted_lines(v) for k, v in sorted(pecs.items())},
        tuple(subclass_only), label_statements,
        tuple(_class_page_noes(
            conn, class_uuid, head[0], set(members) | {s[0] for s in sub},
            {(s[2], s[3]) for s in standing if s[4] != "not_confirmed"}
            | {(p[3], p[0]) for p in pec} | {(i[4], i[0]) for i in inherited},
            {s[0] for s in stmts if s[6] == "does_not_hold"})))


def drug_profile(conn: psycopg.Connection, moiety_uuid: uuid.UUID,
                 lens_class_uuids: Sequence[uuid.UUID] = ()) -> DrugProfile:
    """The drug seen through each lens class; no lenses given means every class tag."""
    row = conn.execute("SELECT display_name FROM drugref.substance_moiety "
                       "WHERE moiety_uuid = %s", (moiety_uuid,)).fetchone()
    if row is None:
        raise LookupError(f"no moiety {moiety_uuid}")
    tags = conn.execute(
        "SELECT m.class_uuid, c.class_name FROM drugref.class_profile_member m "
        "JOIN drugref.substance_class c USING (class_uuid) WHERE m.moiety_uuid = %s "
        "ORDER BY c.class_name, m.class_uuid", (moiety_uuid,)).fetchall()
    tag_ids = {t[0] for t in tags}
    foreign = [u for u in lens_class_uuids if u not in tag_ids]
    if foreign:
        # A lens must be a profiled class the drug is a DIRECT member of; a parent class
        # it reaches only through a subclass, or a MED-RT PK class, is refused too.
        raise ValueError("not a profiled class this drug is a direct member of: "
                         f"{', '.join(map(str, foreign))}")
    chosen = [t for t in tags if not lens_class_uuids or t[0] in set(lens_class_uuids)]

    # ONE query per view for every lens at once, grouped below: one round trip per view,
    # and the part every class shares (member_property, class_subtree) is paid once.
    cus = [t[0] for t in chosen]
    standing_rows = conn.execute(
        "SELECT pm.class_uuid, pm.relationship, pm.object_kind, pm.object_uuid, "
        "pm.standing, cp.asserted_via, cp.asserted_by "
        "FROM drugref.class_property_member pm "
        "JOIN drugref.class_property cp USING (class_uuid, relationship, "
        "object_kind, object_uuid) "
        "WHERE pm.class_uuid = ANY(%s) AND pm.moiety_uuid = %s",
        (cus, moiety_uuid)).fetchall() if cus else []
    pec_rows = conn.execute(
        "SELECT class_uuid, relationship, object_kind, object_uuid "
        "FROM drugref.class_member_peculiarity "
        "WHERE class_uuid = ANY(%s) AND moiety_uuid = %s",
        (cus, moiety_uuid)).fetchall() if cus else []
    # No profiled class tag: nothing to see it through, so show what it has itself.
    own_rows = [] if tags else conn.execute(
        "SELECT relationship, object_kind, object_uuid FROM drugref.member_property "
        "WHERE moiety_uuid = %s", (moiety_uuid,)).fetchall()
    notes = interaction_rulings.alert_notes(conn, [moiety_uuid])
    # "Not confirmed" does not show an interaction, it says the opposite.
    stated = ({r[3] for r in standing_rows if r[4] != "not_confirmed"}
              | {r[3] for r in pec_rows} | {r[2] for r in own_rows})
    shown = stated | {r[3] for r in standing_rows}
    unsaid = {obj: note for (_m, obj), note in notes.items() if obj not in shown}
    hidden = {obj: "moiety" for obj, note in unsaid.items()
              if note == interaction_rulings.ALERT_STILL_FIRES}
    # This drug's own "no" on a class, where a drug of that class still alerts (#414).
    own_noes = [o for o, n in unsaid.items() if n == interaction_rulings.CLASS_NO]
    alerting_in = interaction_rulings.alerting_drugs_in(
        conn, moiety_uuid, own_noes) if own_noes else {}
    hidden |= dict.fromkeys(alerting_in, "class")
    # Another drug's "no" on a class THIS drug is in: said only where the two alert.
    noes = [n for n in interaction_rulings.class_noes(conn, tag_ids)
            if n.drug_uuid not in stated and n.drug_uuid not in hidden]
    firing = interaction_rulings.alerting(
        conn, [moiety_uuid], {n.drug_uuid for n in noes}) if noes else set()
    names = _names(conn, shown | {a for r in standing_rows for a in r[5]}
                   | set(hidden))

    for cu, n in alerting_in.items():
        notes[moiety_uuid, cu] = interaction_rulings.class_no_note(n, names[cu])

    def noted(rel, kind, obj) -> PropertyLine:
        return replace(_line(names, rel, kind, obj),
                       alert_note=notes.get((moiety_uuid, obj), ""))

    groups = {cu: {"shared": [], "peculiar": [], "not_confirmed": [],
                   "confirmed_exception": []} for cu in cus}
    for cu, rel, kind, obj, st, via, by in standing_rows:
        line = noted(rel, kind, obj)
        if st == "carries":                # its own record: never "via" anything
            groups[cu]["shared"].append((line, st))
        elif st == "inherits":
            line = replace(line, alert_note=_asserted_note(rel, kind, by))
            if cu not in via:              # asserted only on ancestors
                st = f"{st} via {', '.join(sorted(names[a] for a in via))}"
            groups[cu]["shared"].append((line, st))
        else:
            groups[cu][st].append(line)
    for cu, *prop in pec_rows:
        groups[cu]["peculiar"].append(noted(*prop))

    lenses = []
    for cu, cname in chosen:
        g = groups[cu]
        shared = sorted(g["shared"],
                        key=lambda s: (s[0].object_name, s[0].relationship))
        lenses.append(DrugLens(cu, cname, tuple(shared), _sorted_lines(g["peculiar"]),
                               _sorted_lines(g["not_confirmed"]),
                               _sorted_lines(g["confirmed_exception"])))
    return DrugProfile(moiety_uuid, row[0], tuple(tags), tuple(lenses),
                       _sorted_lines(noted(*r) for r in own_rows),
                       _sorted_lines(noted("interacts_with", kind, obj)
                                     for obj, kind in hidden.items()),
                       tuple(_ruled_out_for(n, interaction_rulings.ALERT_STILL_FIRES)
                             for n in noes if (moiety_uuid, n.drug_uuid) in firing))
