"""`drugref profile` -- inspect class profiles and record property rulings.

No SQL here (it lives in class_profile_read / curation_property).
The renderers are pure.

COPY RULE: a missing property is "not confirmed", never "safe" or "does not apply";
the word "exception" appears only as "confirmed exception" (spec §5).
"""
# shortcut: UUIDs only on the command line, no name lookup — add one when a human operator uses it daily.  # noqa: E501
import sys
import uuid

import psycopg

from drugref import class_profile_read as cpr
from drugref import curation_property, db, interaction_rulings, migration_guard

# A page reads alerting_pair only once a class "no" reaches it, so without the guard a
# database short of db/109 fails on some pages and not on others.
_GUARD = {"relations": ("drugref.alerting_pair",), "migration": "109",
          "consequence": "drugref cannot say where a reviewer's \"no\" and the "
                         "prescribing alerts differ"}


def _prop(p: cpr.PropertyLine) -> str:
    # The note says where this page and the prescribing alerts differ (#204).
    return (f"{p.relationship} {p.object_kind} {p.object_name}"
            + (f" ({p.alert_note})" if p.alert_note else ""))


def _ruled_out_for(p) -> list[str]:
    """Reviewers' "no" answers on this class, or on one above it (#414)."""
    return [f"  ruled out for {cname} by a reviewer: {_prop(x)}"
            for cname, x in p.ruled_out_for]


def render_class_profile(p: cpr.ClassProfile) -> list[str]:
    out = [f"{p.class_name} [{p.source} {p.concept_type}] -- {len(p.members)} members: "
           f"{', '.join(p.members)}"]
    for cp in p.properties:
        out.append(f"  {_prop(cp.prop)}")
        if cp.is_asserted:
            out.append(f"    asserted ({', '.join(cp.asserted_by)})"
                       + (f" via {', '.join(cp.asserted_via)}"
                          if cp.asserted_via else ""))
        if cp.is_observed:
            # #206: the partner drug is left out of its own count; say so, or the
            # smaller number reads as a missing member.
            of = (f"the {cp.members} members other than {cp.prop.object_name}"
                  if cp.members < len(p.members) else f"{cp.members} members")
            out.append(f"    observed in {cp.carriers} of {of}")
        if cp.not_confirmed:
            out.append(f"    not confirmed for: {', '.join(cp.not_confirmed)}")
        if cp.confirmed_exceptions:
            out.append(f"    confirmed exception: {', '.join(cp.confirmed_exceptions)}")
    for drug, lines in p.peculiarities.items():
        out.append(f"  peculiar to {drug}: " + "; ".join(_prop(x) for x in lines))
    if p.subclass_only:
        out.append("  in subclasses only:")
        n_asserted = sum(cp.is_asserted for cp in p.properties)
        out.extend(_subclass_only_line(e, n_asserted) for e in p.subclass_only)
    if p.label_statements:
        # Kept apart from the properties above on purpose: a machine reading of label
        # prose is not a confirmed fact; a curator's does_not_hold is shown, not hidden.
        out.append("  What labels say about this class (machine-read, not confirmed):")
        for s in p.label_statements:
            out.extend(_label_lines(s))
    return out + _ruled_out_for(p)


def _label_lines(s: cpr.LabelStatement) -> list[str]:
    # §6.3: no_meaningful_interaction and not_read are listed but VISIBLY not an
    # interaction, so neither is printed in the "label: <level>" form a strength uses.
    if s.strongest_level == "not_read":
        line = (f"    {s.drug}'s label mentions the class; advice not read "
                f"({s.label_count} label(s))")
    elif s.strongest_level == "no_meaningful_interaction":
        line = (f"    {s.drug}'s label says no meaningful interaction "
                f"({s.level_labels} of {s.label_count} label(s))")
    else:
        line = (f"    {s.drug}'s label: {s.strongest_level} "
                f"({s.level_labels} of {s.label_count} label(s))")
    if s.mixed:
        line += "; mixed"
    if s.ambiguous:
        line += "; name also matches another class"
    if s.subject_in_class:
        line += "; its own class"
    if s.ruling:
        # Always an answer about a whole class, so it never touches an alert (#204).
        note = interaction_rulings.alert_note("class", s.ruling)
        line += f"; curator ruled: {s.ruling}" + (f" ({note})" if note else "")
    if s.strongest_level == "not_read":
        return [line]  # nothing was read, so there is no reading to cite
    cite = f"      cited: SPL set {s.cite_set_id} version {s.cite_version}"
    return [line, cite + (f': "{s.quote}"' if s.quote else "")]


def _subclass_only_line(e: cpr.SubclassOnlyDrug, n_asserted: int) -> str:
    """Spec §4: how many of the asserted properties above the drug inherits (observed
    ones never pass down), naming each one it does not: its confirmed exceptions and
    an interaction with itself."""
    line = f"    {e.name} (via {e.via})"
    if not n_asserted:
        return line
    if len(e.inherits) == n_asserted:
        line += ": inherits every asserted property above"
    else:
        line += (f": inherits {len(e.inherits)} of the {n_asserted} asserted "
                 "properties above")
    if e.confirmed_exceptions:
        line += "; confirmed exception: " + "; ".join(
            _prop(x) for x in e.confirmed_exceptions)
    # The reader drops at most one row beyond those: "interacts_with" this drug itself.
    if len(e.inherits) + len(e.confirmed_exceptions) < n_asserted:
        line += f"; not with itself: interacts_with moiety {e.name}"
    return line


def render_drug_profile(p: cpr.DrugProfile) -> list[str]:
    out = [f"{p.name} -- classes: {', '.join(n for _, n in p.class_tags) or '(none)'}"]
    for lens in p.lenses:
        out.append(f"  as a member of {lens.class_name}:")
        out.extend(f"    shared: {_prop(x)} ({st})" for x, st in lens.shared)
        out.extend(f"    not confirmed for this drug: {_prop(x)}"
                   for x in lens.not_confirmed)
        out.extend(f"    confirmed exception: {_prop(x)}"
                   for x in lens.confirmed_exceptions)
        out.extend(f"    peculiar: {_prop(x)}" for x in lens.peculiar)
    if p.own_properties:
        out.append("  own properties (no class tag):")
        out.extend(f"    {_prop(x)}" for x in p.own_properties)
    out.extend(f"  ruled out by a reviewer: {_prop(x)}" for x in p.ruled_out)
    return out + _ruled_out_for(p)


def _handle_class(conn, args) -> int:
    try:
        with migration_guard.guarded(conn, **_GUARD):
            p = cpr.class_profile(conn, args.class_uuid)
    except LookupError as exc:
        print(f"drugref: {exc}", file=sys.stderr)
        return 2
    print("\n".join(render_class_profile(p)))
    return 0


def _handle_drug(conn, args) -> int:
    try:
        with migration_guard.guarded(conn, **_GUARD):
            p = cpr.drug_profile(conn, args.moiety_uuid, args.lens or ())
    except (LookupError, ValueError) as exc:
        print(f"drugref: {exc}", file=sys.stderr)
        return 2
    print("\n".join(render_drug_profile(p)))
    return 0


def _handle_rule(conn, args) -> int:
    # Only a drug -> class ruling has a label reading behind it (#222). Its level is
    # required, never guessed: whoever leaves it out may not have seen it (#412).
    on_label = args.moiety and args.object_kind == "class"
    if on_label and not args.label_level:       # "" too: a script's unset variable
        print("drugref: a ruling on a drug and a class needs --label-level, the level "
              "the question showed (or none, if no label names the class)",
              file=sys.stderr)
        return 2
    # The question prints "adjust dose" for adjust_dose: accept what it showed.
    stated = (args.label_level or "none").replace(" ", "_")
    # The values came straight off the command line, so a refusal is an operator's typo
    # (an IntegrityError) or a lost race (a RaiseException, #379): no traceback, exit 2,
    # the cli_policy._write pattern (cli.main deliberately does not catch database
    # errors for every handler). The single-live guard is DEFERRED and may raise only at
    # COMMIT, so the commit is inside the try too.
    try:
        rid, written = curation_property.record_property_ruling(
            conn, subject_class_uuid=args.klass, subject_moiety_uuid=args.moiety,
            relationship=args.relationship, object_kind=args.object_kind,
            object_uuid=args.object, verdict=args.verdict, reviewed_by=args.reviewed_by,
            reviewed_against=args.reviewed_against, question_uuid=args.question,
            reviewed_level=None if stated == "none" else stated)
        reopened = curation_property.reopened_by(conn, rid) if on_label else None
        reads = (curation_property.label_level(conn, args.moiety, args.object)
                 if on_label else None) or "none"
        # What the answer does to the prescribing alerts (#204, db/108). A "holds" on
        # two drugs alerts from this COMMIT on, so the curator is told here.
        effect = ""
        if args.moiety and args.relationship == "interacts_with":
            fires = interaction_rulings.alert_notes(conn, [args.moiety]).get(
                (args.moiety, args.object)) == interaction_rulings.ALERT_STILL_FIRES
            effect = interaction_rulings.effect_on_alerts(
                args.object_kind, args.verdict, fires)
        conn.commit()  # the writer never commits; the CLI owns the transaction
    except ValueError as exc:
        conn.rollback()
        print(f"drugref: {exc}", file=sys.stderr)
        return 2
    except (psycopg.errors.IntegrityError, psycopg.errors.RaiseException) as exc:
        conn.rollback()  # never rely on COMMIT of an aborted transaction rolling back
        reason = db.refusal(exc)
        if isinstance(exc, psycopg.errors.ForeignKeyViolation):
            reason += f": {exc.diag.message_detail}"  # names the UUID that is unknown
        print(f"drugref: {reason}", file=sys.stderr)
        if isinstance(exc, psycopg.errors.CheckViolation):
            definition = db.constraint_definition(
                conn, exc.diag.table_name, exc.diag.constraint_name)
            print(f"drugref: that constraint is {definition}", file=sys.stderr)
        return 2
    print(f"ruling {rid} " + ("recorded" if written else "already live (unchanged)"))
    if reopened:
        # Nothing was written: this repeats the ruling made on the old level (#222).
        then, now = reopened
        print(f"drugref: note: its question stays open: the labels now read {now}, "
              f"stronger than when it was made ({then or 'nothing on record'}). To "
              "rule again, state the level you have now reviewed in --label-level",
              file=sys.stderr)
    elif not written and on_label and reads != stated:
        # No question comes back for a "holds", or for labels grown weaker.
        print(f"drugref: note: the labels now read {reads}, not {stated} as stated",
              file=sys.stderr)
    if args.klass and args.verdict == "does_not_hold":
        # db/062's class_asserted_property COMMENT: not a negation. Say so where the
        # curator is, or they will believe they refuted an observed property.
        print("drugref: note: a class does_not_hold only withdraws this class's own "
              "earlier holds; an observed property, or one asserted on an ancestor, "
              "still stands", file=sys.stderr)
    if effect:
        print(f"drugref: note: {effect}", file=sys.stderr)
    return 0


def register(commands) -> None:
    profile = commands.add_parser(
        "profile", help="class and drug-through-a-lens profiles")
    sub = profile.add_subparsers(dest="profile_command", required=True)
    c = sub.add_parser("class", help="profile of one class")
    c.add_argument("class_uuid", type=uuid.UUID)
    c.set_defaults(handler=_handle_class)
    d = sub.add_parser("drug", help="a drug seen through its class(es)")
    d.add_argument("moiety_uuid", type=uuid.UUID)
    d.add_argument("--lens", action="append", type=uuid.UUID, metavar="CLASS_UUID")
    d.set_defaults(handler=_handle_drug)
    r = sub.add_parser("rule", help="record a property ruling")
    who = r.add_mutually_exclusive_group(required=True)
    who.add_argument("--class", dest="klass", type=uuid.UUID)
    who.add_argument("--moiety", type=uuid.UUID)
    r.add_argument("--relationship", required=True)
    r.add_argument("--object-kind", required=True,
                   choices=("condition", "moiety", "class"))
    r.add_argument("--object", required=True, type=uuid.UUID)
    r.add_argument("--verdict", required=True)
    r.add_argument("--reviewed-by", required=True)
    r.add_argument("--reviewed-against", required=True)
    r.add_argument("--question", type=uuid.UUID)
    # Not `choices`: the levels are spl_advice_level's rows, and a wrong word is refused
    # by the comparison, which names the right one.
    r.add_argument("--label-level", metavar="LEVEL",
                   help="required for a drug and a class: what the labels said when "
                        "you reviewed it (e.g. monitor), or none if no label names "
                        "the class; refused if they read something else now")
    r.set_defaults(handler=_handle_rule)
