# Design decisions

These records capture the design decisions that **currently stand** behind drugref —
what was chosen, and why.

They are shaped like ADRs (Architecture Decision Records) but are deliberately
**living, not immutable**:

- Each record describes a decision *as it stands today*.
- When a decision changes, its record is **revised in place** — not appended to.
- A decision that is **reversed is removed**, not kept as a tombstone.

There is therefore no "superseded by" chain and no status graveyard here. The full
history is never lost — it remains in the git log and in the dated design specs under
`docs/superpowers/specs/`. This section always reflects *current* truth.

## Record template

```text
# <Decision title>

**Status:** Active            (or "Under review")
**Last reviewed:** YYYY-MM-DD
**Applies to:** <slice / subsystem>
**Full derivation:** <link to the relevant design spec>

## Context      — the forces / the problem this decision answers
## Decision     — what stands today
## Consequences — trade-offs, what it enables, what it costs
## Related      — other decision records, principles, code
```

## Current decisions

- [Immortal moiety identity](immortal-moiety-identity.md) — every moiety gets its own
  UUID, never keyed on a name.
- [Append-only claims](append-only-claims.md) — corrections supersede; history is never
  overwritten.
- [The hybrid store](hybrid-store.md) — rebuildable projections beside an append-only,
  signed overlay.
- [Licensing is a blocker](licensing-is-a-blocker.md) — AGPL-compatible sources only,
  checked before adding.
- [A structural chemical tree is not a clinical class](withheld-chemical-class-contraindications.md)
  — why `CI_ChemClass`'s class arm is withheld as a curator question rather than expanded
  (carries the 103-vs-108 erratum to the slice-5b spec).
- [An indication does not expand down the disease tree](indications-do-not-expand.md)
  — why therapeutic rules are stored unexpanded and generalised *upward* at read time,
  labelled (carries the pre-gate erratum to the slice-5b.2 spec).
- [A curated correction needs a deferred check, not a unique index](correcting-a-curated-assertion.md)
  — how single-live is enforced on an append-only curated table, and why retirement needs
  an explicit value rather than a supersession (carries the §5.0 erratum to the
  additive-effect spec).
- [The expansion policy is append-only, and `withdrawn` is a decision](expansion-policy-is-append-only.md)
  — why the table that gates contraindication recall stopped being edited in place, and what a
  reader of it must do differently (carries the standing correction to `db/010`'s storage-tier prose).
- [GSRS relationship direction runs target → record](gsrs-relationship-direction.md)
  — the undocumented upstream convention that makes a naive read of the composition graph
  fully populated and entirely reversed, and why `ACTIVE MOIETY` is a discriminator rather
  than an edge (carries the activity-split erratum to the slice-3 spec).
- [Curating a drug–condition pair](curating-a-drug-condition-pair.md) — why the drug–drug
  overlay keys on the RULE while the drug–condition overlay keys on the PAIR without
  `relationship`, why a curated row references its candidate by natural key and never by
  foreign key, and why the tier's first content-bearing slice shipped empty (§3, now
  delivered by the record below).
- [Signing the curated overlay](signing-the-curated-overlay.md) — the two layers (curator
  non-repudiation and release integrity), why curator-held keys are the only ones that prove
  anything, why a compromised key invalidates blanket while a rotated one does not, why a
  signature is never an admission gate — and, plainly, what signing does **not** fix.
- [The ONC high-priority floor is facts, not text](the-onc-high-priority-floor.md) — why the
  ONC high-priority drug–drug interaction list clears rule 6 on the facts-are-not-copyrightable
  argument (Feist) rather than on its public-funding history alone, and the re-encoding
  discipline — no verbatim paper text, every `mechanism`/`management` string drugref's own —
  that keeps the argument true.
- [The candidate tier carries an upstream severity, and the mapping is data](upstream-severity-is-data.md)
  — why DrugCentral's severity band is stored verbatim beside drugref's derived grade rather than folded into
  it, why the band → grade mapping is a seeded table a node operator can `SELECT` and disagree with rather
  than four lines in a parser, and why `major` deliberately carries no row from a two-band authority.
- [A label naming two drugs is evidence, not an assertion](evidence-is-not-an-assertion.md) — SPL section
  34073-7 is prose, so drugref records which known drugs a label's interactions section *names*, with offsets,
  and never what the sentence *means*; why there is no severity and no direction on that tier at all; and why
  it is deliberately not an arm of `exact_ddi_pair`, since a read path that cannot tell "an authority asserts
  these interact" from "a label names both" makes the stronger claim unfalsifiable. Class mentions are the one
  place the line moved (2026-11-08): they carry a machine-read advice level, still evidence, never an assertion.
- [A bounded quoted window is bundled; the section is not](bundling-a-quoted-window.md) — the one source whose
  two publishers take opposite copyright positions on the same bytes, so clearance was decided per column;
  the measured reason a per-occurrence window is not a quote but the section reassembled (82.7% of it); and
  why the 25% budget is a deferred database trigger rather than a convention.
- [An allergy group is an allow-listed root, never a structural class](allergy-groups-allow-list.md) — why
  only a reviewed MeSH root is an allergy group (the sulfa trap), why every exclusion and include carries a
  reason, why the salt/ester fold covers every component, and why `no-match` is not "safe" for
  cross-reactivity (cefalexin answers `no-match`).
- [A drug is matched by its US label spelling too](us-label-spellings.md) — why UNII official names
  (*rifampin*, *acetaminophen*) are SPL match keys beside the registry's INN, why the registry name wins a
  clash, and the measured reason four official names (*glucose*, *retinal*, *pca*, *glycol*) are excluded.
- [A drug class is matched by its label abbreviation too](class-label-aliases.md) — why *NSAIDs*, *ARBs*
  and *SSRIs* reach the classes their spelled-out phrase matches, and never a class chosen by hand.
- [Release tag as the decision-audit anchor](release-tag-as-the-audit-anchor.md) — why a clinical decision is
  anchored on a release tag rather than a migration id, why reconstruction is by archived upstream files plus a
  per-ruling reach snapshot rather than in-database history, why a node's own local feeds are not drift, and the
  owner's diff-based fallback if archive disk use grows.
- [A reviewed grade never vanishes silently](a-reviewed-grade-never-vanishes-silently.md) — why drugref records every
  pair a ruling ever graded rather than comparing against a ruling-time snapshot, why the record is refreshed by
  deferred database triggers, why a departure warning ends only when a curator acknowledges it, and why a ruling
  that stops reaching a pair is flagged even when another ruling still grades it.
- [Lab effects are keyed to drugref's own analytes](lab-effects-keyed-to-analytes.md) — why a drug's effect on a
  laboratory value is stored against a MeSH-derived analyte and a direction rather than a MeSH condition or a LOINC
  code, why the role is machine-read but never defaulted, why a curator's ruling replaces only the label readings
  it actually reviewed while a class ruling never hides one, why a ruling on a class or a drug is taken back by a
  withdrawal that states nothing, and why only prescription labels are read and a combination product's label is
  attributed to no drug.
- [A class "does not hold" covers only the members it was previewed for](a-class-no-covers-its-snapshot.md) — why a
  class "no" covers only the members in its reach snapshot that are still members, so a drug that joins later is not
  covered until a reviewer extends the ruling; why every ruling preview is a dry run answered by the service rather
  than a prediction in the app; why "no effect" is said only when all four roles are ruled out, and a write that would
  rule them out for drugs its preview did not show is refused; and why every "no effect" an ingest creates is listed,
  with publishing held until a reviewer has seen the list.
- [A reviewer's "yes" raises an alert; a "no" never silences one](interaction-rulings-and-alerts.md) — why a confirmed
  interaction between two named drugs alerts without a severity, why a rejected one is shown beside its alert instead
  of removing it, and why an answer about a whole class changes no alert.
