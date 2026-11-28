# src/drugref/ingest/spl_lab.py
"""Read openFDA labels for the lab-effect ingest (#294 step 3). PURE: no database.

The DDI ingest (`spl.read_corpus`) reads ONE section per label. This one reads
every section a lab-effect statement can sit in (`SECTIONS`, the grade table
`lab_effect_section`), keeps one digest per (label, section), and de-duplicates
the wordings across labels and sections -- the same text in two places is one
wording, read once.

WHICH LABELS (*a decision of this step*, recorded in the design's step-3 notes):

* **Prescription labels, and labels with no `openfda` block.** An OTC label
  (`HUMAN OTC DRUG`) is skipped and counted (`not_prescription`): its "Warnings"
  are consumer advice ("stop use if bleeding"), and the source evaluation measured
  only prescription labels. An UNKEYED label (no block; most of the corpus) is
  kept, because openFDA simply has not keyed it: the DailyMed Human Rx release
  resolves its subject or files it `absent_from_dailymed`, so an unkeyed OTC
  label never reaches a drug either way.
* A label with none of the ranked sections is counted (`no_section`).

WHO A LABEL IS ABOUT (`resolve`): the DDI ingest's subject rule
(`spl_subject.resolve_subject`) unchanged, except that a label resolving to MORE
THAN ONE moiety is `combination` with no moiety: a combination product's
"hyperkalemia" cannot be attributed to one ingredient (db/093).
"""
from __future__ import annotations

import collections
import pathlib
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from types import MappingProxyType

from drugref.ingest import spl, spl_dailymed, spl_subject
from drugref.ingest.counts import refuse_negative_counts

SOURCE = "SPL_LAB"
WRITER = "spl_lab_run"

#: The openFDA fields read, STRONGEST FIRST. db/089's `lab_effect_section` is the
#: second home (it holds the rank the views grade by); pinned by
#: `test_the_sections_are_the_grade_table`.
SECTIONS = (
    "boxed_warning", "warnings_and_cautions", "warnings", "precautions",
    "drug_and_or_laboratory_test_interactions", "laboratory_tests",
    "drug_interactions", "adverse_reactions", "adverse_reactions_table")

PRESCRIPTION = "HUMAN PRESCRIPTION DRUG"
COMBINATION = "combination"
#: db/093's `spl_lab_label_subject_resolution` CHECK is the second home.
RESOLUTIONS = (*spl_subject.SUBJECT_ROUTES, COMBINATION)
SKIP_REASONS = ("not_prescription", "no_section")


def wording_key(text: str) -> str:
    """A wording's identity: the DDI ingest's digest of the normalised text."""
    return spl.section_key(text)


@dataclass(frozen=True, kw_only=True)
class LabLabel:
    """One kept label, without prose: its identity and, per ranked section it
    carries, the digest of that section's wording."""

    set_id: str
    version: str | None
    effective_time: str | None
    uniis: tuple[str, ...]
    sections: tuple[tuple[str, str], ...]   # (section, text_key), rank order


@dataclass(frozen=True, kw_only=True)
class LabCorpus:
    """One pass over openFDA, forced to add up (`spl.Corpus`'s discipline)."""

    records: int
    labels: tuple[LabLabel, ...]
    #: text_key -> the NORMALISED text, one copy per distinct wording.
    wordings: Mapping[str, str]
    #: skip reason -> how many records it covers.
    skipped: Mapping[str, int]

    def __post_init__(self) -> None:
        object.__setattr__(self, "labels", tuple(self.labels))
        object.__setattr__(self, "wordings", MappingProxyType(dict(self.wordings)))
        object.__setattr__(self, "skipped", MappingProxyType(dict(self.skipped)))
        refuse_negative_counts(self)
        if unknown := set(self.skipped) - set(SKIP_REASONS):
            raise ValueError(f"skip reasons {sorted(unknown)} are not {SKIP_REASONS}")
        if len(self.labels) + sum(self.skipped.values()) != self.records:
            raise ValueError(
                f"{len(self.labels)} labels + {sum(self.skipped.values())} skipped "
                f"!= {self.records} records: every record is kept or counted once")
        for label in self.labels:
            for _, key in label.sections:
                if key not in self.wordings:
                    raise ValueError(
                        f"label {label.set_id} carries a wording ({key}) the corpus "
                        "does not hold: one of the two passes dropped it")


def _is_prescription_or_unkeyed(record: Mapping) -> bool:
    openfda = record.get("openfda") or {}
    return not openfda or PRESCRIPTION in (openfda.get("product_type") or [])


def read_corpus(partitions: Sequence[str | pathlib.Path]) -> LabCorpus:
    """Read every partition once. Refuses nothing (see `check_something_was_read`)."""
    labels: list[LabLabel] = []
    wordings: dict[str, str] = {}
    skipped: collections.Counter[str] = collections.Counter()
    records = 0
    for partition in partitions:
        for record in spl.iter_partition_records(partition):
            records += 1
            if not _is_prescription_or_unkeyed(record):
                skipped["not_prescription"] += 1
                continue
            sections, identity = [], None
            for field in SECTIONS:
                section = spl.extract_section(record, field_name=field)
                if section is None:
                    continue
                identity = section
                key = section.text_key
                wordings.setdefault(key, section.normalised_text)
                sections.append((field, key))
            if identity is None:
                skipped["no_section"] += 1
                continue
            labels.append(LabLabel(
                set_id=identity.set_id, version=identity.version,
                effective_time=identity.effective_time, uniis=identity.uniis,
                sections=tuple(sections)))
    return LabCorpus(records=records, labels=tuple(labels), wordings=wordings,
                     skipped=dict(skipped))


def check_something_was_read(corpus: LabCorpus) -> None:
    """Refuse a corpus with no kept label BEFORE the run opens and clears anything
    (`spl.check_something_was_read`'s rule: a wrong path must not empty the
    projection)."""
    if not corpus.labels:
        raise ValueError(
            f"SPL_LAB: no label carries a ranked section across {corpus.records:,} "
            f"record(s) (skipped: {dict(corpus.skipped)}). Refusing to clear the "
            "existing projection and rebuild it empty -- check the --openfda path.")


def resolve(
    uniis: Sequence[str], dailymed: spl_dailymed.SubjectUniis | None,
    known_uniis: Mapping[str, str],
) -> tuple[str, str | None]:
    """`(resolution, moiety_uuid or None)` for one label: the DDI subject rule, with
    a multi-moiety result filed as `combination` and attributed to no drug."""
    subject = spl_subject.resolve_subject(
        openfda_uniis=uniis, dailymed=dailymed, known_uniis=known_uniis)
    if len(subject.moiety_uuids) > 1:
        return COMBINATION, None
    return subject.route, (subject.moiety_uuids[0] if subject.moiety_uuids else None)
