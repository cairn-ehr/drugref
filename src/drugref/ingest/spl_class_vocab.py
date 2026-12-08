"""Pure helpers that turn a stored class name into the keys a label may use.

drugref stores a class as 'CYP1A2 strong inhibitor [FDA-CYP]' or 'Diuretics';
a label says 'strong CYP1A2 inhibitors' or 'diuretic'. This module derives the
spellings worth offering to the matcher, each tagged with HOW it was derived
(`FORM_*`) so a later reader can tell a stored-name hit from a rewritten one.
It also keeps `CLASS_ALIASES`, label abbreviations no stored name produces
("NSAIDs"), and `alias_entries`, which ties each to its classes. No DB, no I/O.
"""
from __future__ import annotations

import re
from collections.abc import Iterable

from drugref.ingest import spl_match
from drugref.ingest.spl_match import (  # noqa: F401  (re-exported)
    FORM_ALIAS, FORM_LABEL_ORDER, FORM_NUMBER, FORM_STORED, MATCH_FORMS, fold)

#: MED-RT and drugref tag a class with its axis ('... Inhibitors [MoA]'). That
#: tag never appears on a drug label, so it is stripped before matching.
_AXIS_TAG = re.compile(r"\s*\[[A-Za-z0-9-]+\]\s*$")

#: '<enzyme> <band> <role>' -- the only FDA-CYP shape labels reorder
#: (substrates and unbanded transporters have no 'strong X inhibitor' phrasing).
_CYP_BANDED = re.compile(r"^(\S+) (strong|moderate|weak) (inhibitor|inducer)$")


def strip_axis_tag(class_name: str) -> str:
    """'Calcium Channel Blocker [EPC]' -> 'Calcium Channel Blocker'."""
    return _AXIS_TAG.sub("", class_name).strip()


def number_variants(base: str) -> tuple[str, ...]:
    """The OTHER grammatical number only: 'Diuretics' -> ('Diuretic',),
    'Diuretic' -> ('Diuretics',). Deliberately mechanical (ends in 's' -> strip
    it, else add one); irregular plurals are not this function's job."""
    return (base[:-1] if base.endswith("s") else base + "s",)


def fda_cyp_label_orders(base: str) -> tuple[str, ...]:
    """Label word order for a banded FDA-CYP inhibitor/inducer, else `()`:
    'CYP1A2 strong inhibitor' -> ('strong CYP1A2 inhibitor', '... inhibitors')."""
    m = _CYP_BANDED.match(base)
    if not m:
        return ()
    enzyme, band, role = m.groups()
    return (f"{band} {enzyme} {role}", f"{band} {enzyme} {role}s")


#: Individually named classes never matched, as (source, concept_type, class_name).
#: Each entry carries its measured reason, so an addition is a visible, reviewed
#: edit and not a drift.
#: * 'Hormones' (MeSH PA), R19/P3: the twin of the excluded APC 'Hormone' (the same
#:   4,486 spans came back through it on run 11); it read 4/10 as a class mention,
#:   the false ones physiology ('antidiuretic hormone', 'plasma hormone levels') and
#:   every true one 'thyroid hormone', a narrower thing than the 138-member class.
#: * 'Electrolyte [EPC]', #214: an EMPTY class (its 110 run-17 statements reach no
#:   drug) whose 2,349 spans are physiology ('electrolyte depletion', 'fluid and
#:   electrolyte balance', 'monitor renal function and electrolytes').
#: * 'Ophthalmic Solutions' (MeSH PA), #214: a dosage form. Its 494 run-17 spans are
#:   product names ('timolol maleate ophthalmic solution'). Not generalised to MeSH's
#:   D26 tree: that branch also holds 'Contraceptives, Oral, Combined', a real class.
EXCLUDED_CLASSES: frozenset[tuple[str, str, str]] = frozenset({
    ("MeSH", "PA", "Hormones"),
    ("MED-RT", "EPC", "Electrolyte [EPC]"),
    ("MeSH", "PA", "Ophthalmic Solutions"),
})

#: The MED-RT PE (physiologic effect) classes still matched although the axis is not
#: (#214). 'Antacid [PE]': its spans all carry MeSH 'Antacids' too, but 3 of its 6
#: members (algeldrate, aluminum carbonate, aluminum hydroxide sulfate) are not
#: MeSH members, so excluding it would cost them their antacid advice.
KEPT_PE_CLASSES: frozenset[str] = frozenset({"Antacid [PE]"})


def unused_exclusions(rows: Iterable[tuple[str, str, str]]) -> tuple[str, ...]:
    """The class names in `EXCLUDED_CLASSES` and `KEPT_PE_CLASSES` that no
    `(source, concept_type, class_name)` row carries, sorted (#248).

    Both sets are keyed by exact name, so a release that renames one of these
    classes leaves its entry matching nothing, silently: a renamed 'Electrolyte
    [EPC]' brings back its false spans, a renamed 'Antacid [PE]' loses antacid
    advice for its non-MeSH members. The class floor cannot see a change that
    small, and an increase never trips it. The run counts and warns instead.

    A 0 means every name is CARRIED, not that every class is live: class rows are
    never deleted, so a concept a release retires and re-mints under a new id and
    name keeps its old-named row, and this stays silent while the new name matches.
    """
    named = EXCLUDED_CLASSES | {("MED-RT", "PE", name) for name in KEPT_PE_CLASSES}
    return tuple(sorted(entry[2] for entry in named - set(rows)))


def is_matchable(source: str, concept_type: str, class_name: str | None = None) -> bool:
    """False for MED-RT's PK, APC and PE axes (bar `KEPT_PE_CLASSES`), allergy
    groups ('AG'), and for a class in `EXCLUDED_CLASSES`.

    FDA-CYP is also 'PK' but is matched, hence the source check. PK is excluded
    because its names are ordinary English (#155). APC is excluded for the same
    reason, measured on the 2026-08 release: all 44 APC classes are empty by
    construction (no drug is filed under them), their names are generic words
    ('Enzyme' 15,587 occurrences, 'Hormone' 4,486) and each duplicates a MeSH
    pharmacologic-action name that IS matched. PE is excluded because its names
    are effects ('Decreased Blood Pressure', 'Neuromuscular Blockade'): on run 17
    its 1,888 spans not shared with another axis were all effect phrases, 149 of
    them read contraindicated (#214). `class_name` is optional so an axis-level
    caller can still ask about the axis alone (PE then reads False).
    """
    # Allergy groups are drugref's own structural seeds, not a vocabulary that label
    # text is written in, so label text is never matched against them.
    if concept_type == "AG":
        return False
    if (source, concept_type, class_name) in EXCLUDED_CLASSES:
        return False
    if source == "MED-RT" and concept_type == "PE":
        return class_name in KEPT_PE_CLASSES
    return not (source == "MED-RT" and concept_type in ("PK", "APC"))


def class_match_keys(class_name: str, source: str) -> tuple[tuple[str, str], ...]:
    """`(key, form)` pairs: stored form first, then number variants, then (FDA-CYP
    only) label orders. Deduplicated by `fold`, so the first derivation wins."""
    base = strip_axis_tag(class_name)
    if not base:  # a bare '[EPC]' would otherwise yield the one-letter key 's'
        return ()
    candidates = [(base, FORM_STORED)]
    candidates += [(v, FORM_NUMBER) for v in number_variants(base)]
    if source == "FDA-CYP":
        candidates += [(v, FORM_LABEL_ORDER) for v in fda_cyp_label_orders(base)]
    seen: dict[str, tuple[str, str]] = {}
    for key, form in candidates:
        if key and fold(key) not in seen:
            seen[fold(key)] = (key, form)
    return tuple(seen.values())


#: #304: label spellings the stored names never produce, as (alias, the phrase
#: it spells out). Both SINGULAR: `number_variants` adds the plural, as for a
#: stored name. An alias reaches EVERY class its spelled-out phrase matches
#: whole (`alias_entries`), so this table maps spellings to spellings and never
#: chooses a class: "MAOIs" is as ambiguous as "monoamine oxidase inhibitors"
#: (three classes). Counted in the 220,448 lab wordings of the 14 openFDA
#: partitions (2026-12-08, case-sensitive for the abbreviations; MATCHING is
#: not, as `fold` lower-cases every key and text): NSAID(s) 15,396, SSRI(s)
#: 11,984, MAOI(s) 10,155, ACE inhibitor(s) 8,699, SNRI(s) 8,470, ARB(s) 2,612,
#: digitalis glycoside(s) 2,117, angiotensin II receptor blocker/antagonist
#: 2,066, PPI(s) 1,727 (all proton pump inhibitor in a context sample), ACEI(s)
#: 72. Not counted: the three spelling variants of a counted phrase
#: ("non-steroidal", "angiotensin receptor blocker", the SNRI phrase without
#: "and").
#: Left out: "TCA" (also the TCA cycle and trichloroacetic acid) and a bare
#: "digitalis" (also the plant and "digitalis toxicity").
CLASS_ALIASES: tuple[tuple[str, str], ...] = (
    ("NSAID", "nonsteroidal anti-inflammatory drug"),
    ("non-steroidal anti-inflammatory drug", "nonsteroidal anti-inflammatory drug"),
    ("ACE inhibitor", "angiotensin converting enzyme inhibitor"),
    ("ACEI", "angiotensin converting enzyme inhibitor"),
    # MED-RT spells the class "Angiotensin 2"; labels write "II" or leave it out.
    ("ARB", "angiotensin 2 receptor blocker"),
    ("angiotensin II receptor blocker", "angiotensin 2 receptor blocker"),
    ("angiotensin receptor blocker", "angiotensin 2 receptor blocker"),
    ("angiotensin II receptor antagonist", "angiotensin 2 receptor antagonist"),
    # Digitalis glycosides (digoxin, digitoxin) are the cardiac glycosides labels mean.
    ("digitalis glycoside", "cardiac glycoside"),
    ("SSRI", "selective serotonin reuptake inhibitor"),
    ("SNRI", "serotonin and norepinephrine reuptake inhibitor"),
    # Without "and", only the tail "norepinephrine reuptake inhibitors" matched: the
    # NRI class, a wrong one. The alias is longer and starts earlier, so it wins.
    ("serotonin norepinephrine reuptake inhibitor",
     "serotonin and norepinephrine reuptake inhibitor"),
    ("MAOI", "monoamine oxidase inhibitor"),
    ("PPI", "proton pump inhibitor"),
)


def alias_entries(
    entries: Iterable[spl_match.Entry],
    aliases: Iterable[tuple[str, str]] = CLASS_ALIASES,
) -> tuple[list[spl_match.Entry], tuple[str, ...]]:
    """Class entries for each alias and its plural, and the aliases that reach none.

    An alias gets one entry per class whose key matches its spelled-out phrase
    WHOLE (one span from first to last character): a class matching only part of
    it ("norepinephrine reuptake inhibitor" inside the SNRI phrase) is not what
    the alias means. `entries` are the run's class entries, after the shadowed
    keys are dropped. An alias reaching no class (a release renamed it, or the
    source is not ingested) is returned by name so the run can warn.
    """
    vocab = spl_match.build_vocabulary(entries)
    out: list[spl_match.Entry] = []
    unmatched: list[str] = []
    for alias, expansion in aliases:
        whole = [m for m in spl_match.find_matches(expansion, vocab)
                 if m.char_start == 0 and m.char_end == len(expansion)]
        classes = spl_match.class_occurrences(whole)
        if not classes:
            unmatched.append(alias)
            continue
        out += [spl_match.Entry(kind=spl_match.KIND_CLASS, key=key,
                                display=c.display, class_uuid=c.class_uuid,
                                form=FORM_ALIAS)
                for key in (alias, *number_variants(alias)) for c in classes]
    return out, tuple(unmatched)
