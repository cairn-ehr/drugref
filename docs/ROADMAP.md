# ROADMAP — drugref

> **Disposable working scaffolding, not a source of truth.** The canonical *what/why* is the design spec(s)
> under [`docs/superpowers/specs/`](superpowers/specs/) (and future ADRs). This file only orders the build.
> If it disagrees with the canonical docs, the canonical docs win.
>
> **Under no line bound since #63**, and appended to per slice rather than recompressed: a bound that forces
> a compression pass trades a readable history for a line count. Session state is
> [`HANDOVER.md`](HANDOVER.md); the stable notes are [`PROJECT-NOTES.md`](PROJECT-NOTES.md).

**Scope:** the **global tier** of drugref.org (jurisdiction-independent substance identity → chemistry → classes →
interactions), built bottom-up, followed by the consumer API and the local (country-specific) tier. drugref is an **advisory
reference-data service** — it never sits on Cairn's signed inter-node wire core.

## Cross-cutting (applies to every slice)

- **TDD** — failing test first, then code.
- **Licensing is non-negotiable** — all code AGPL-3.0; every dependency AND every bundled reference-data source must be
  AGPL-3.0-compatible, **checked before adding/bundling**. Encumbered sources (ATC, SNOMED/AMT, ICD-10-AM, eTG, AMH,
  commercial DrugBank…) attach only as **node-local, separately-licensed plug-ins**, never bundled.
- **Advisory tier, integrity in the DB** — ingest/normalization is fit-for-purpose Python (fast iteration on brittle feeds),
  but append-only/identity integrity is enforced **in PostgreSQL** (constraints/triggers/RLS), not app code. Postgres (≥ 18)
  is the integration substrate.
- **Hybrid store** — ingested feeds are **rebuildable projections** (drop-and-rebuild, version-pinned, `ingest_run`
  provenance); curated knowledge is an **append-only, signed overlay** (the moat) — signing shipped in `5c.4`
  (`db/030`), at two layers, with signatures **detached** rather than a column; see § Slice 5c.
- **Own immortal UUIDs, never key on a name** (principle 2); external IDs attach as **append-only claims**; cross-source
  identity is reconciled by **linking, never re-keying**.

## The data model in the large (two orthogonal structures)

1. **Composition tree** (*is-made-of*, downward): **active moiety → specific substance (salt/ester/hydrate) → clinical drug
   (moiety/salt + strength + form) → product (brand/pack)**. Product is the *local* tier.
2. **Classification DAG** (*is-a-kind-of*, orthogonal): `class ⊂ class ⊂ …`; `moiety ∈ many classes` on multiple axes
   (chemical / mechanism / therapeutic) — **many-to-many**, a link, never a parent FK.

The curated overlay attaches to nodes in **either** structure and **inherits along the edges** (down the tree, up through a
moiety's classes) — curate once, apply widely. This is the biggest curation-economy lever.

## Slices

### Slice 1 — Active-moiety identity spine ✅ DONE (gate corrected, see below)
Schema `drugref` (3 tables: `ingest_run`, `substance_moiety`, `identity_claim`) + append-only row-level floor; Python ingest;
moiety registry with immortal `UUIDv5`-on-UNII (pinned) + append-only cross-ref claims; membership gate + closed legacy
allow-list; international seeding (UNII backbone / INN display / ChEBI cross-refs / RxNorm demoted to a claim / closed
USAN↔INN crosswalk); ChEBI enrichment by InChIKey. 30 tests. Detail: the slice-1 spec + plan. **Corrected by the
identity-spine fix round** (below): the parser read a `PT` column the real release does not have, and the `has-INN` gate
turned out to rest on a false premise about `INN_ID`.

### Slice 2a — MED-RT classification DAG + membership ✅ DONE
Class registry (`substance_class`, own UUIDv5-on-NUI) + subclass DAG (`class_parent`) + many-to-many `class_membership`,
seeded from **MED-RT** (licence-verified: VA federal work, public domain, UMLS restriction level 0). Six ingested axes — MoA /
PE / TC / PK / **EPC** / APC; `HC` (alphabetical navigation bins) and `EXT` excluded. Membership joins to moieties via the
`RXNORM_IN` claims slice 1 already records; EPC membership is hierarchical (`Parent Of` from EPC to ingredient), normalised to
`has_EPC`. Class edges are **rebuildable projections**, deliberately outside slice 1's append-only floor. Against the full
2026.07.06 release: 3,634 classes, 3,961 DAG edges (440 multi-parent), 27,540 memberships over 6,012 ingredients. 102 tests.
Detail: the slice-2a design spec.

### Slice 2a.1 — Source-neutral class registry ✅ DONE
The enabling refactor for 2b, extracted because the 2a registry was built around a single authority. `db/003`:
`medrt_nui`/`medrt_code` → `source_code`/`published_code`, a NOT NULL `source` column, uniqueness moved from global to **per
(source, source_code)**, and `PA`/`has_PA` added to the axis CHECKs. `ids.mint_class_uuid(source, code)` replaces the NUI-only
form. **MED-RT class UUIDs are unchanged**, pinned by frozen literals — the derivation is the join key of both edge tables, so
a drift would orphan every edge on the next rebuild with no error anywhere. 116 tests.

### Slice 2b — MeSH Pharmacological Actions ✅ DONE
The second classification axis, on the **same three tables** as MED-RT (2a.1's `db/003` already added `PA`/`has_PA`/`MeSH`;
**no schema change**). `ingest/mesh.py` — a pure, streaming (`iterparse`) parser of the three MeSH files (pa/desc/supp) → 568
PA class descriptors, a **multi-parent DAG from tree-number nesting** (both-endpoints-PA scoping, like MED-RT), and
memberships carrying set-valued `RegistryNumber` keys. `ingest/mesh_run.py` — orchestrator + the **two-key membership
bridge**: UNII-primary → CAS-fallback, resolving a member's keys against slice-1 `identity_claim` rows (`scheme='UNII'`, else
`'CAS'`) — **no new external source**. Unmatched members counted, split no-key vs key-not-in-registry (never dropped).
`ClassConcept` moved to `classes.py` (source-neutral) + a generic `moieties_by_scheme` join primitive. 167 tests. Detail: the
slice-2b design spec.

The measurement that shaped it **refuted the doc-research**: MeSH **Descriptors DO carry UNIIs** in `RegistryNumber` (aspirin
D001241 = UNII `R16CO5Y76E`, not "CAS only"), and a record may carry several, so key extraction is set-valued. **Re-measured
post-#26: 10,506 member substances**, **72.8% carrying an identity key** — the figure this file used to call "73% joinable",
which it is not — while only **40.6% reach a gated-in moiety** (both shortfalls counted): the moiety gate is the binding
constraint, as for MED-RT. `RelatedRegistryNumber` CAS is **not** a bridge key here (tension B — deferred precision pass).
MeSH licence verified AGPL-compatible (attribution + no-endorsement + version-currency; no NC/ND), attributed in `NOTICE`;
**ATC stays excluded** (NC + no-derivatives). Follow-ups: that precision pass, and MED-RT's own `has_SC` — 3,632 assertions,
mostly (3,384) into MeSH structural classes and so unblocked by the bridge, but **248 target MED-RT itself** and never needed
it.

### Slice 3 — Composition tree: specific substances (salts/esters/hydrates) ✅ DONE
Spec: [slice-3 composition tree](superpowers/specs/2026-08-05-drugref-slice-3-composition-tree-design.md).
**Rule-6 gate cleared first: GSRS data is CC0 1.0, software Apache-2.0** — both AGPL-3.0-compatible, and CC0 imposes no
attribution or share-alike at all. `NOTICE` gains a bundled-source entry. The one caveat is the dedication's *"unless
otherwise noted"* clause, which re-confirms before production alongside #6/#25.

**The sentence this line used to hold was wrong in three ways, and the release said so.** It read: "Add the salt level
below the moiety, keyed on UNII with `parent_moiety_uuid` from **GSRS active-moiety relationships**; salt↔base
strength-equivalence data."

1. **`ACTIVE MOIETY` is the ION level, not the composition edge.** 33,647 edges, **71% self-references**; every magnesium
   form (including drugref's own moiety) points at `MAGNESIUM CATION`. As an equivalence join it merges **levomefolate
   magnesium** with magnesium sulfate — 35 substances share that cation, 27 of them drugref moieties — which is the
   discredited-sulfonamide shape already withheld once. The real edge is **`SALT/SOLVATE↔PARENT` (15,199)** +
   **`SOLVATE↔ANHYDROUS` (1,635)**; `ACTIVE MOIETY` survives only as a **discriminator inside** a composition.
2. **`parent_moiety_uuid` cannot hold it**: **1,089 salts (7.7%) have >1 parent base**, 800 within the registry.
   `ZINC GLYCINATE CITRATE` = zinc + glycine + citric acid. The relation is many-to-many by nature.
3. **Salt↔base strength equivalence is not in this source.** `BASIS OF STRENGTH` is **409 edges** of *assay* spec
   (`99–101 WEIGHT PERCENT`), not conversion factors; molecular weight covers 5.4% of records, and deriving a dose
   factor from it would have a projection compute a clinical quantity. **Deferred to 5c.**

**The direction convention is inverted from the naive reading** — for type `A->B` on record X pointing at Y, X plays B —
the same erratum shape as MED-RT's `Parent Of`. Naively, one salt had 124 parents; correctly, the busiest *parents* are
Maleic Acid (124 salts), Tartaric Acid (123), citric acid (117). Confirmed twice (mirror agreement 15,039; every solvate
has exactly 1 anhydrous).

Shape: **composition edges over ONE registry**, no second identity — `substance_composition (substance_unii TEXT,
component_moiety uuid, relation, is_active_component)`, a rebuildable `GSRS`-keyed projection (`db/028`). Code:
`ingest/gsrs.py` (pure streaming parser), `composition.py` (single writer), `ingest/gsrs_run.py` (orchestrator), and a
`gsrs` chain step. Read path propagates the **active component only**, so Maleic Acid's 124 salts stay unlinked.
Deliberately NOT wired into `ddi_candidate_pair` (a low-single-digit-millisecond hot
path, most recently measured at 2.876 ms in the policy-surface round, `db/027`).

**Measured end to end** — UNII 26Feb2026 → MED-RT 2026.07.06 → MeSH 2026 → GSRS 2026-02-26, on 2026-08-05, 137 s:

| quantity | measured |
|---|---:|
| `substance_composition` rows | **8,671** (7,962 salt + 709 solvate) |
| composites | **7,377** (4,425 are not moieties) |
| component moieties | **4,433** — 22.8% of the registry gain ≥1 child (4,092 via a salt edge) |
| `is_active_component` TRUE / FALSE / NULL | **5,011 / 992 / 2,668** |
| gap kind 12 (`gap_unruled_composition_activity`) | **2,245** composites |
| `ddi_candidate_pair` (must not move) | **21,664** ✅ unmoved |
| `substance_moiety` (must not move) | **19,438** ✅ unmoved |
| `open_question` | **21,079** = 18,834 pre-slice + 2,245 new |
| test suite | **894 passed** |

`is_active_component` has **no DEFAULT and NULL means UNRULED**. The design predicted 5,029 / 1,001 / 2,641 and 2,226
gap-12 composites; the **row set matched exactly** and only the split moved, because the prediction scripts resolved
activity through a global `unii → active moieties` map while the orchestrator only accepts a ruling from the composite's
own record. The 27 edges GSRS stores solely on the component's record are the whole difference. **The measured figures
are the published ones** — see the [decision record](https://docs.drugref.org/decisions/gsrs-relationship-direction/).

**It does not resolve issue 33 or issue 30, and the annotations below saying it does are withdrawn.** Issue 33's own
proposed fix is refuted: **nothing in GSRS points at `DE08037SAB`** (0 inbound references across 173,080 records). A
composition hop recovers **94 of 706** unmatched MeSH UNII keys and **68 of 1,977** CAS keys; the magnesium flagship is
not among them. Issue 30's yield is unmeasured here — the verification DB carries no PBS release — and is an
implementation-step measurement.

### Slice 4 — Clinical drugs (moiety/salt + strength + form)
The prescribable generic level (**RxNorm SCD** as the skeleton). Composition-tree leaf before product/local.

### Slice 5 — The interaction & contraindication layer
Two halves, per the hybrid store: **ingested rebuildable projections** (5a, 5b, 5b.2) seeded from public-domain
regulatory-derived content, then the **append-only, SIGNED curated overlay** (5c) — signing shipped in `5c.4`
(`db/030`); see the [signing the curated overlay](https://docs.drugref.org/decisions/signing-the-curated-overlay/)
decision record, and [curating a drug–condition pair](https://docs.drugref.org/decisions/curating-a-drug-condition-pair/)
§3 for why the overlay's first content-bearing slice shipped empty to make that ordering possible.
The projections give a defensible safety layer *fast*, from sources drugref already holds; the overlay is the durable
value-add built on top. Sequenced by licence-cleanliness, not by coverage.

#### Slice 5a — MED-RT mechanism/effect contraindications ✅ DONE
The smallest first cut: MED-RT **`CI_MoA`/`CI_PE`** ("contraindicated mechanism/physiological-effect of a **co-administered
ingredient**") = ~739 **class-level drug–drug** rules *in the MED-RT terminology* — **635** survive the moiety gate and
reach `class_contraindication`; see the 5c.1 section below before quoting either — mined from the **MED-RT file slice 2a
already parses** — **no new
source, no new join, no new UUID minting** (both endpoints — RxNorm subject, MoA/PE class object — are already ingested). New
table `class_contraindication` (`db/004`), a rebuildable projection like `class_membership`; concrete drug pairs **expand at
read time** over the existing class DAG (`ddi_candidate_pair` view — since Plan B that expansion descends the DAG, see below).
**Candidate tier only** — MED-RT does not track label updates, so rows carry provenance and feed review; nothing here
auto-alerts. Design: [slice-5a spec](superpowers/specs/2026-07-25-drugref-slice-5a-medrt-contraindication-design.md).

#### Slice 5b — MeSH-keyed contraindications ✅ DONE
The MeSH-endpoint MED-RT content, unlocked by ingesting **MeSH disease/chemical descriptors** (same NLM licence already
cleared in 2b — **no new source**). The 5b design round **split the work in two**: **5b** is the contraindication half —
`CI_with` (drug→condition) + `CI_ChemClass`'s moiety arm (drug↔drug) — over a new MeSH **condition** registry; **5b.2** is the
indication half (`may_treat`/`may_prevent`/`may_diagnose`/`induces`), which reuses that registry — and, as it turned out,
**widens** it, since one closure is taken over both halves' objects. Spec:
[slice-5b](superpowers/specs/2026-07-28-drugref-slice-5b-mesh-contraindication-design.md). `db/013`–`db/016`; merged as PR
#44. **Measured yield against the real releases** — **the measurement corrected the spec in five places; the measured figures
are the true ones**:

| | measured | spec had predicted |
|---|---:|---:|
| `condition` (registry) | **5,203** (5,190 descriptors + 13 SCRs) | 5,190 — descriptors only |
| `condition_parent` | **7,157** (1,690 multi-parent) | 7,157 ✓ |
| `moiety_condition_contraindication` | **9,471** over 2,900 moieties / 641 conditions | 9,482 / 667 |
| `moiety_contraindication` (exact pairs) | **1,442** | 1,443 |
| unresolved `CI_ChemClass` objects / their rules | **103** / **405** | 108 / 405 |
| `condition_contraindication_expanded` | **191,728**, of which 9,471 direct | — |

Three of the five are one cause: the spec counted MeSH **ConceptUIs** while drugref keys on the **record**, and several
concepts resolve to one record (`mesh_concepts.py` exists to keep them apart). The other two: the registry also holds 13
**supplementary records**, which carry no tree numbers and so never enter the closure; and exactly one **self-pair**
(tranylcypromine), which `db/014` forbids because a drug is not contraindicated with itself. The **103-vs-108** correction is
published as an erratum in the docs-site *Design decisions* section — the specs are immutable, so that living record is where
it lives.

Clinically confirmed: a rule on **Epilepsy** now reaches a patient coded *Temporal Lobe*, *Complex Partial*, *Frontal Lobe*…
(14 direct rows → 378 over 27 conditions, ~10 ms per lookup); and **pregnancy + lactation carry 615 rows**, which is why the
table is `moiety_condition_contraindication` and not `drug_disease_*` — `CI_with`'s object is a *patient state*, and a
disease-shaped table would have filed the release's most consequential contraindication axis as a category error.

**Deferred, deliberately — `CI_ChemClass`'s class arm** (405 assertions over 103 objects): **withheld, not dropped.**
Expanding it over MeSH's *structural* chemical tree makes a rule on Sulfonamides reach bendroflumethiazide and bosentan — the
discredited sulfa cross-reactivity inference — and only 8.3% of those objects have any `has_SC` member, so that route cannot
fill the gap either. Published instead as `gap_unresolved_ci_object` + a fifth `gap_kind`, one row per object with its rule
count, for a curator to rule on.

Those 103 are **two kinds of thing, and `object_kind` (`db/014`) keeps them apart.** Failing to bridge an object to a moiety
is not evidence that the object is a class: a MeSH record carrying **no registry key** (Alkalies, Organic Chemicals) names no
substance and is the sulfonamide case, while one carrying a real **UNII or CAS** names a substance drugref's gated registry
does not hold. Reading the first fact off the second asked a curator whether a contraindication naming *Pimozide* — a leaf
drug descriptor — should expand over the drugs below it. Both kinds stay on the worklist. **Also not done here:** MED-RT's
`has_SC` (3,632 assertions, **248 targeting MED-RT itself**) and the `RelatedRegistryNumber` precision pass.

**Two of the three things this slice was told not to forget were honoured; the third was retracted.**
`condition_ci_axis.expands_descendants` is declared per predicate **with no DEFAULT** (`db/014`), so MeSH's differently-shaped
tree cannot inherit a recall-safe guess. `mesh_run` still owes `unresolved_expansion_policy('MeSH')` — **not yet needed**,
since no MeSH-keyed row can exist in `class_expansion_policy` until the class arm lands. And **the source-blind walk: 5b does
NOT end it.** 5b registers no MeSH chemical class in `substance_class`, so the hazard stays **latent** until `has_SC` or the
class arm lands.

Follow-up filed: [#39](https://github.com/cairn-ehr/drugref/issues/39) — `ingest_unmatched_ingredient` rebuilt per `source`
while two orchestrators write under `MED-RT`. **Closed by the interaction debt round below.**

#### Post-5b debt round ✅ DONE
The five follow-ups 5b's review filed, cleared before 5b.2 reuses the same code paths, plus the two issues the tracker had
closed while the code still carried them. `db/017`; **536 tests**. [#40](https://github.com/cairn-ehr/drugref/issues/40) one
gz-aware MeSH reader (`mesh.iter_records`), which also fixed a regeneration command that found nothing against a real release
· [#17](https://github.com/cairn-ehr/drugref/issues/17) the last silent refusal counted ·
[#42](https://github.com/cairn-ehr/drugref/issues/42) the descriptor-wins tie-break pinned — **measured: 0 of MeSH's
ConceptUIs appear in both desc and supp, so the release cannot exercise that branch and the guard is against a future
partition change** · [#41](https://github.com/cairn-ehr/drugref/issues/41) the CI object's namespace taken from the data in
BOTH the view and `questions.py`, preserving every existing `question_uuid` and **canonicalised in both** ·
[#43](https://github.com/cairn-ehr/drugref/issues/43) one `checksum(*paths)`, one `db.clear_source_tables`, six declared table
tuples each restated independently by test (**seven** since indications joined). **Re-verified end-to-end**: every 5b figure
reproduced exactly, and the `object_kind` split is newly recorded as **96 CHEMICAL_CLASS (386 rules) + 7
UNREGISTERED_SUBSTANCE (19 rules)**.

#### Interaction debt round ✅ DONE
The three interaction-model follow-ups, cleared before 5b.2 reused these code paths. `db/018`; 568 tests. Each was **measured
against the real releases before it was touched, and two of the three issue texts proved stale** — a number in an issue is a
claim about a release, not about the code.

[#39](https://github.com/cairn-ehr/drugref/issues/39) — `ingest_unmatched_ingredient` gains a `reason` discriminator
(`classification` | `contraindication`, NOT NULL, **no DEFAULT**, in the PK), so each of the two orchestrators writing under
source `MED-RT` clears exactly what it re-derives. `db.clear_source_tables` grew an opt-in `match=` narrowing rather than a
seventh copy of the DELETE. Measured **2,137 + 826** rows; the `DISTINCT ON (rxcui)` gap view unchanged at 2,140. Both of
slice 5b's documented caveats are gone.

[#31](https://github.com/cairn-ehr/drugref/issues/31) — `gap_dead_by_expansion_policy`, a **sixth gap kind**: a
contraindication whose object class is *denied* expansion, holds no direct *partner* on the rule's axis, and *does* have one
below, so the rule reaches nobody. Measuring it found a **second, unreported cause**: `gap_unpopulated_contraindication`
counted the rule's own subject as a member although `ddi_candidate_pair` excludes it, so `acetohydroxamic acid` →
`Urease Inhibitors [MoA]` was dead and silent — **12 → 13 classes, 38 → 39 dead rules**. **The round's own review
then found the same defect in the NEW view** (the reach measure was stated twice, only one
copy learning the exclusion); now one view, **`ci_rule_partner_reach`**, with the two gap views as complementary filters on
one column. Re-measured ([#50](https://github.com/cairn-ehr/drugref/issues/50)): still **ONE class**, but **299 drugs held
back, not 300** (the rule's own subject *clomiphene* is filed under it). Everything else held: 2,140 unmatched, 21,664 pairs.

[#45](https://github.com/cairn-ehr/drugref/issues/45) — `contraindications_for_condition(uuid)` walks **UP** from the
patient's condition instead of down from all 641 roots: **0.7–0.9 ms against 9–10 ms**, ~13×. A materialised view was rejected
(a REFRESH in every writer, a new way to be silently stale). The view stays for whole-set access and `WHERE is_direct`;
**equivalence is pinned by test and checked on the real release** — 200 conditions, 4,935 rows, zero difference. Residue
filed: [#47](https://github.com/cairn-ehr/drugref/issues/47) (`medrt_run` counted its own unmatched CI subjects without
persisting them — **closed by the ingest-operability round below**) and [#48](https://github.com/cairn-ehr/drugref/issues/48)
(a non-expanding predicate with no direct member is equally dead, needs its own view; unreachable until a **class-side**
predicate stops expanding). [#50](https://github.com/cairn-ehr/drugref/issues/50), the post-review re-measurement, is
**closed**.

#### Slice 5b.2 — MeSH-keyed indications ✅ DONE — merged as PR #54
The other half of the MeSH-endpoint content: **`may_treat`/`may_prevent`/`may_diagnose`** plus **`induces`** — a
public-domain, drugref-owned drug–disease indication dataset (the MeDIC alternative it holds outright). **No new source.**
Spec: [slice-5b.2](superpowers/specs/2026-07-30-drugref-slice-5b2-mesh-indication-design.md). `db/019`; **622 tests**. Reuses
5b's machinery entirely — registry, ConceptUI→record resolution, closure, candidate-tier posture — with **no new mechanism**.
One orchestrator (`ingest/mesh_rel_run.py`) owns **both** halves, since `condition_parent` edges are derived by both closures
and cannot be split by a discriminator. **Measured end-to-end — the measurement corrected the spec again, in three related
places**:

| | measured | spec §10 had predicted |
|---|---:|---:|
| `moiety_condition_indication` | **14,674** over 3,632 moieties / 1,305 conditions | ≤ 18,125 |
| — by predicate | may_treat **12,662** · may_prevent **1,888** · may_diagnose **124** | — |
| `moiety_induced_condition` | **154** over 108 moieties / 49 conditions | ≤ 170 |
| `condition` (registry) / `condition_parent` | **5,963** / **8,507** | 5,963 / 8,507 ✓ |
| registered `scr_class` | **29 × `3`, 5 × `1`** | 29 / 5 ✓ |
| `gap_condition_without_indication` | **97** (80 C/F-tree + 17 rare-disease SCRs) | 66 |
| `condition_subtree` (CI roots) | **11,512 → 11,605** | 12,311 → 12,415 |
| `condition_contraindication_expanded` | **191,728 → 192,161** (+0.226%) | ≈192,500 (+0.39%) |
| **the direct 5b rows — must not move** | **9,471 · 1,442 · 103/405 · 21,664** | unchanged ✓ |

`indications_for_condition` was checked against `condition_indication_reach` for **every** registry condition — **5,963
checked, 276,343 rows, zero disagreements**, the same pin #45 established for the contraindication pair.

**The three corrections share one cause: the spec measured before the moiety gate.** 1,426 indication subject RxCUIs carry no
moiety, and `condition_subtree` walks the **641** roots that *stored* rules name, not the **677** the release references —
both right about different populations, as 5b's concept-vs-record grain was. Standing correction:
`decisions/indications-do-not-expand.md`.

**Why this is not a contraindication with the sign flipped.** A contraindication expands **down** the condition DAG (Temporal
Lobe Epilepsy is epilepsy). An indication must not: the same walk would distribute a therapeutic claim over subclasses, and
one `may_treat` on *Neoplasms* would manufacture 708 claims MED-RT never made. So **nothing derived is stored**;
`indications_for_condition` walks **UP**, labelling every derived row `is_direct = false` — a **weaker** claim, not a wider
one, and not decoration: **3,719 of 5,963 registry conditions have no direct indication but an ancestor with one**. `induces`
gets its **own table**, no axis row: a shared table plus a forgotten filter reads "carbamazepine treats agranulocytosis".

**Registry widening moves 5b's expanded figures upward — a completion.** One closure spans every MeSH-keyed object, so second
tree numbers only the indication half registers add DAG edges: 10 of 641 contraindication roots grew, none shrank, root set
byte-identical, every direct figure unchanged. **Expect this whenever the registry widens.**

**Two widenings survive the upward walk; 5b.2 COUNTS rather than resolves them.** **168 (drug, condition) pairs** are asserted
as both indication and contraindication — carvedilol/*Heart Failure*, alteplase/*Stroke* — real distinctions (chronic HFrEF vs
acute decompensation) the MeSH grain cannot carry. And **422 of 18,314 assertions** name a subordinate concept, so the row
sits on a BROADER record than MED-RT named: `may_treat` "Seizures, Focal" for eslicarbazepine lands on *Seizures*, which it
aggravates when generalised — **release-grain, above the moiety gate**, not a row count. Both are `MeshRelSummary` fields in
`COMMENT ON`, pinned by tests, each with a follow-up: [#51](https://github.com/cairn-ehr/drugref/issues/51) (how a consumer is
told), [#52](https://github.com/cairn-ehr/drugref/issues/52) (store `concept_ui`, making the row figure queryable).

**Residue filed by the merge review:** [#55](https://github.com/cairn-ehr/drugref/issues/55) — the read path offers
generalisations through an `is_direct` boolean rather than structure, the mitigation `db/019` rejected for `induces`.
**Deferred to 5c by decision**, already revisiting #51/#52. #53 is **closed by the round below**.

#### The #53 population-label round ✅ DONE — merged as PR #56
The three residuals 5b.2's final review filed rather than fixed, plus the six its own review round then found. **No migration
and no production logic change** — docstrings, one published page, and one fixture that could not tell two grains apart. **623
tests**; all three fixtures byte-reproducible from the real releases.

Each claim was **re-measured against the real releases before it was touched**, and all three held. Two were prose: `550 of
13,463` → **`550 of 13,458`**, and `this slice's 1,053` → **the 2,198 codes one run resolves** (1,053 CI + 1,528 IND, 383
named by both). Newly measured: the 81 concepts collapse onto **79** records, and **the indication half has no resolution
gap** (1,528/1,528), which is what makes 4.09% and 2.30% comparable.

**The third was a test claiming to pin a grain its fixture could not distinguish.** The collision counter reports **pairs**;
the test said a drift to **rows** would fail there, and it would not — one overlapping row and one overlapping pair cannot
tell them apart, so removing the production query's `SELECT DISTINCT` left the suite green (verified by mutation). Fixed by
**strengthening the fixture rather than weakening the claim**: **mannitol**, the only subject in the release asserting
`may_treat` *and* `may_prevent` *and* `CI_with` against one object (*Anuria*). The fixture now holds **2 pairs across 3
rows**; the extractor's cap exempts exactly these overlap assertions, scoped to the therapeutic predicates by `is_cap_exempt`
since `Synonym Of` shares their endpoint shape. That the fixture grew is *not* a spec-10 violation, because "the direct rows
must not move" is about **widening the closure** and mannitol is a new **subject**. **Also not done here:** the 193
class-subject indications (filed against #8), `has_SC`, and any read path that ranks or prefers among indications — MED-RT
asserts no line of therapy, no evidence strength and no ordering, and inventing one is slice 5c's curated work rather than a
projection's.

#### Slice 5c — The curated overlay (the moat)
Append-only, **signed** overlay (5c.4, `db/030`) adding **severity + mechanism + management + evidence grading** — the dimensions the
projections lack — **referencing** the 5a/5b candidate rows. **Plan C has already built the overlay MECHANISM** (surrogate key
+ deferred single-live + one-way supersession, generalised over 15 tables by `db/100`), so 5c inherits a working
correction shape rather than inventing one, and owns #51, #52, #55 and now **#67**.
The **"moat" is quality-control — who may assert — not access or leverage**: data ships paywall-free under copyleft.
Institutionally owned, never a volunteer wiki.

**"Signable, not signed" was true through 5c.1 and is no longer: `5c.4` shipped the signing subsystem** — key
registry with two kinds of revocation, a canonical payload format, per-row curator signatures, per-release
institutional manifests, one verification path over both, and the operator CLI. **The overlay is signed at two
layers, and a signature never gates a read.** Published record: [signing the curated
overlay](https://docs.drugref.org/decisions/signing-the-curated-overlay/).

**The old irreversibility argument does not survive the shape 5c.4 chose, and the correction matters for
sequencing.** 5c.1 reasoned that a signature would be a *column*, so — the floor refusing `UPDATE` — a row
committed before signing existed could never be signed. `5c.4` made signatures **detached**, in their own
insert-only table, which **dissolves that constraint**: a detached signature can be written at any time,
including years after the row. See the callout below for what remains of the sequencing rule.

**The five subsystems ROADMAP used to bundle here, now sequenced** — the design round of 2026-08-06 split them, because
one spec covering all five is one nobody can review and one branch nobody can measure:

> **⇒ EXECUTION ORDER IS NOT THE NUMBERING. 5c.1 ✅ → `5c.4` ✅ (signing) → then 5c.2 / 5c.3 in either order.**
> They are numbered by subject and listed below in that numbering, which is **not** the order they were built in.
>
> **THE REASON FOR THIS ORDER CHANGED, AND A LATER ROUND REORDERING THINGS MUST KNOW THAT.** 5c.1 recorded the
> constraint as *hard and irreversible* — a row committed before signing existed could never be signed, because
> the append-only floor refuses `UPDATE`. **That argument assumed a signature COLUMN, and `5c.4` did not build
> one.** Signatures are detached rows in `assertion_signature`, so any row can be signed at any later time, and
> the irreversibility is gone. Running `5c.4` first turned out to be **good order, not a trap**: curators do not
> accumulate a backlog of unsigned judgements waiting on a tool, and 5c.2's ONC floor is exactly the content
> whose provenance most wants attesting. **A future round with a reason to reorder the remaining slices may** —
> it is weighing convenience against convenience now, not stepping on a one-way door. **No spec exists for
> 5c.2 or 5c.3** — each opens with its own brainstorm/design round.

##### 5c.1 — the assertion shape ✅ DONE — merged as PR [#77](https://github.com/cairn-ehr/drugref/pull/77) (2026-08-06)
Spec: [slice-5c.1 curated
overlay](superpowers/specs/2026-08-06-drugref-slice-5c1-curated-overlay-design.md); plan:
[2026-08-06](plans/2026-08-06-slice-5c1-curated-overlay.md); published record: [curating a drug–condition
pair](https://docs.drugref.org/decisions/curating-a-drug-condition-pair/). `db/029`, no new PL/pgSQL: `curated_interaction`
keyed on the class **RULE** (635 curatable statements after the moiety gate — not the ~739 raw MED-RT terminology-level
count this section used to quote, which was never `class_contraindication`'s own measured row count — inheriting to
21,664 pairs, since `ddi_candidate_pair` is a view and a pair has no stable identity) and `curated_condition` keyed on the
**pair** — deliberately *without* `relationship`, because the same (drug, condition) carries both an indication and a
contraindication in **168** cases and keying on the predicate would write one judgement twice and let the copies
disagree. Two inner-joined read views, two gap views, one operator check (`curated_target_unresolved`). **Shipped
empty**, as planned; curation is 5c.2's job, not this slice's.

**Measured on a fresh `drugref_5c1`, built from the real releases** (UNII 26Feb2026 → MED-RT 2026.07.06 → MeSH 2026 →
MeSH-relations 2026.07.06 → GSRS 2026-02-26, 2026-08-06, chain wall-clock **127.5 s**): every count that must not move
held exactly — `ddi_candidate_pair` **21,664** · `substance_moiety` **19,438** ·
`condition_contraindication_expanded` **192,161**. New: `gap_uncurated_condition_contradiction` **168** (an exact
match to issue #51's own figure) · `gap_uncurated_interaction_rule` **595** (635 rules minus 40 that reach no pair,
already covered by the two pre-existing "class has no members" gap views) · `curated_target_unresolved` /
`curated_ddi_pair` / `curated_condition_ruling` all **0**, correct with nothing curated. `open_question` grew from
21,079 to **21,842** — exactly 168 + 595, nothing else moved. **936 tests at this measurement** (the two review
rounds below then added seven). `EXPLAIN ANALYZE` on all five new/touched views: four run in single-digit
milliseconds or under; `gap_uncurated_interaction_rule` costs **≈2.7 s**,
confirmed (three controls, not reasoned) to be inherited whole from `ddi_candidate_pair`'s own unfiltered-scan cost —
not db/024's duplicated-walk shape — and filed as
[#75](https://github.com/cairn-ehr/drugref/issues/75) rather than fixed here, since the fix belongs inside a prior
slice's hot-path view. Full account: PROJECT-NOTES.md § "Slice 5c.1".

**Two review rounds then edited `db/029` twice more** — the final whole-branch review (a hardcoded `relationship`
CHECK where `db/006` had already replaced that CHECK with an FK into `ci_axis`; the stale `~739`, including inside a
`COMMENT ON TABLE`; and two mutations of the natural key that all 936 tests survived) and the PR review (an untested
clause of the five-table retention guard; `pair_count` as `count(*)` over a join that omits `source`; two unindexed
`question_uuid` foreign keys). Suite **936 → 940 → 943**. Each is described in PROJECT-NOTES § "Slice 5c.1"; none
changes a count above.

**Re-measured post-merge on 2026-08-08** (`drugref_5c1m`, chain 144 s against 127.5 s — uncontrolled, filed as
[#81](https://github.com/cairn-ehr/drugref/issues/81)), because the figures above were taken before those edits and
the merged file had never been run end to end: **every count and every ingest summary reproduces exactly**, and all
four fixes above are confirmed in the live catalog — `pair_count` by `pg_get_viewdef`, the only check that can
distinguish it, since the row counts are identical either way. The `EXPLAIN ANALYZE` timings were not re-run there.
`db/029` is merged and therefore frozen — corrections need a new `db/NNN`.

##### 5c.2 — the ONC high-priority DDI floor ✅ DONE — `db/031`–`db/034`, measured 2026-08-12
Spec: [slice-5c.2](superpowers/specs/2026-08-11-drugref-slice-5c2-onc-ddi-floor-design.md); plan:
[2026-08-11](plans/2026-08-11-slice-5c2-onc-ddi-floor.md); published record: [the ONC high-priority
floor](https://docs.drugref.org/decisions/the-onc-high-priority-floor/). Suite **1297 → 1395**, then **1409** after
the PR-review round. **drugref's first clinical content.** Full account and every measurement: PROJECT-NOTES §
"Slice 5c.2".

**The ONC list enters as a SECOND CANDIDATE SOURCE (`source = 'ONCHIGH'`), not as curator-originated content, and
`db/029` was not touched at all.** 5c.1 had already keyed `class_contraindication` on `(subject, object,
relationship, SOURCE)` and written into `curated_interaction`'s own comment that its key omits `source` *"however
many upstream authorities asserted it"* — the candidate tier was designed for multiple authorities and MED-RT was
merely the only one. `db/031` widens two CHECK vocabularies, adds the `CI_EPC → has_EPC` axis, and adds gap kind
fifteen with its recording table.

**Retrieving the list then refuted the grain the slice was built on**, and `db/032` added a **class-subject**
rule (`class_pair_contraindication` + `curated_class_interaction`, expanded on both sides) — two tables rather
than a polymorphic subject column, because the single-live guard compares by equality and `NULL = NULL` is not
true. `db/033` carries both grains in one `curated_ddi_pair` with a `rule_grain` column; **`db/034` recovered a
measured 3.6× hot-path regression** by giving the class grain its own subtree walk (1.50–1.68 ms empty,
2.87–3.28 ms populated, against 5c.4's 1.4 ms baseline).

**Four of fifteen entries shipped, and that is the clinical review gate working.** Only rules whose object class
is **mechanism-defined** were committed: `Cytochrome P450 3A4 Inhibitors [MoA]` genuinely *is* the population an
irinotecan exposure interaction runs over. Seven class×class entries were drafted and **withheld** because
therapeutic classes are taxonomy, not clinical populations — `Opioid Agonist [EPC]` conflates serotonergic with
opioid-action amplification and includes loperamide; `Central Nervous System Stimulant [EPC]` includes caffeine —
deferred to [#94](https://github.com/cairn-ehr/drugref/issues/94). Four more are unencodable
([#92](https://github.com/cairn-ehr/drugref/issues/92), [#93](https://github.com/cairn-ehr/drugref/issues/93)).
Measured: **8 ONCHIGH candidates, 213 pairs, 0 unresolved endpoints**, `gap_uncurated_interaction_rule` 593 → 591
(595 → 593 from a clean baseline — same net −2; PROJECT-NOTES § "The reference-database rebuild"),
and **MED-RT's `ddi_candidate_pair` 21,664 and `substance_moiety` 19,438 both unmoved.**

**The review round's one lesson, which shapes the next migration: the class grain got the WRITE path and none of
the moiety grain's DETECTORS.** Two defects were fixed here (the `unresolved_onc_endpoint` `gap_key` omitted
`endpoint_role`, folding a class self-pair's two independently-failing endpoints onto one immortal
`question_uuid`; and `register_from_gaps`' retention guard never learned `curated_class_interaction`, whose
cascade into an append-only table turns a closed gap into a permanently aborted ingest for every source). The
rest are filed as **[#96](https://github.com/cairn-ehr/drugref/issues/96)–[#99](https://github.com/cairn-ehr/drugref/issues/99)**
— no worklist gap kind, no cross-grain precedence, no place in a signed release, no expansion-policy review —
plus [#100](https://github.com/cairn-ehr/drugref/issues/100). **They should be taken as one `db/035`, not
piecemeal:** each alone reads as a reasonable follow-up, and together they are why a class rule can be ingested,
graded and reported successful while reaching zero patients.

**⇒ THE `spurious` DEFERRAL HAS MOVED OFF THIS SLICE, and a later round must not re-attach it here.** 5c.1 handed
5c.2 the question of how "drugref believes this upstream row is wrong" reaches a consumer. But `spurious` is a
**`curated_condition.ruling`**, and 5c.2 curates **`curated_interaction`** — the interaction half only. This slice
therefore *cannot* discharge it, and did not. **It belongs to the first slice that curates the 168 contradicted
drug–condition pairs** ([#51](https://github.com/cairn-ehr/drugref/issues/51)). See [curating a drug–condition
pair](https://docs.drugref.org/decisions/curating-a-drug-condition-pair/) for the full argument.

**Also worth re-reading against this slice:** [#73](https://github.com/cairn-ehr/drugref/issues/73) says two views
read every source at once. For `ddi_candidate_pair` that is now *wanted* — it is how both authorities reach one
consumer — so the issue's text should be re-read now that the behaviour is real rather than hypothetical.

##### 5c.2a — the class grain's detectors ✅ DONE — `db/035`, measured 2026-08-14
The migration the paragraph above asked for, taken as one. Closes
[#90](https://github.com/cairn-ehr/drugref/issues/90), [#96](https://github.com/cairn-ehr/drugref/issues/96),
[#97](https://github.com/cairn-ehr/drugref/issues/97), [#98](https://github.com/cairn-ehr/drugref/issues/98) and
[#99](https://github.com/cairn-ehr/drugref/issues/99). Suite **1409 → 1451**. Full account and every measurement:
PROJECT-NOTES § "The class-grain detector round".

**No new clinical content and no behaviour change on real data** — every count on the reference database is
byte-identical before and after (`ddi_candidate_pair` MED-RT 21,664 · `substance_moiety` 19,438 ·
`curated_ddi_pair` 255 · `gap_uncurated_interaction_rule` 593 · `curated_target_unresolved` 0), and all four new
class-grain objects read **0**, because #94 withheld the seven class×class entries and nothing else writes the
grain. **That is the point: the round adds detectors, and a detector's correct reading on today's data is zero.**

**Seven pieces, one shape.** `severity_kind` makes the four grades **ordered data** (five identical CHECK
constraints became five foreign keys — db/006's finding for the fifth time), because #97's answer has to be
writable in SQL and `ORDER BY severity` sorts `minor` above `moderate`. `class_pair_rule_reach` is
`ci_rule_partner_reach` one grain over, and a **product** rather than a count since a class×class rule expands on
both sides; `gap_uncurated_class_interaction_rule` (gap kind **sixteen**) is the grain's primary question, which it
shipped without. `gap_unreviewed_expansion_root` was **widened in place, not copied** — one class, one policy row,
one immortal `question_uuid`. `curated_target_unresolved` gained a third arm and one trailing column.
`curated_ddi_pair` gained `severity_rank` and a **stated precedence**; `curated_grain_disagreement` is the
worklist that keeps it honest. `curated_class_interaction` became a `signature_target_kind`.

**⇒ THE PRECEDENCE, decided this round and now the read path's contract:
`ORDER BY severity_rank, (rule_grain = 'moiety_rule') DESC` — most severe first, moiety grain breaking ties.**
Severity-first because under-warning is the harm direction on this path, as with every other choice here (a
signature never gates a read; a missing expansion policy expands). **It is an ORDER, not a filter** — both rows
still appear. What makes it defensible rather than merely loud is `curated_grain_disagreement`: over-warning has a
real cost (click-through fatigue is why prescribers stop reading alerts), so a broad class rule out-ranking a
curator's specific milder grade must be **finite work somebody reconciles**, not permanent noise.

**Hot path unmoved, measured interleaved against a `db/034` control to control for machine noise** (issue #81's
discipline): db/034 mean **1.626 ms**, db/035 mean **1.662 ms** over 12 alternating runs each — a 2% difference
inside the control's own 0.34 ms spread — and the moiety grain's recursive union is **byte-identical**
(`cost=14.94..3886.97 rows=37414`, actual 1235). The `severity_kind` join is two hash joins against a four-row
table. **`TEMPLATE drugref_db034` → `drugref migrate` was re-tested** and works; the reference database is now
**`drugref_db035`** (ledger 35 rows) with `drugref_db034` kept as the control.

**Three findings filed rather than fixed** — [#104](https://github.com/cairn-ehr/drugref/issues/104) **`curate`
leaves the question registry stale until the next ingest** (601 stored vs 593 derived on the reference database:
the 8 rules ONCHIGH curation answered still sit on the worklist, because `curate` is deliberately not a chain step
and only ingest re-derives — **pre-existing, verified identical on db/034**; **made visible 2026-11-21**:
`drugref status` reports stale and unregistered questions per kind) ·
[#105](https://github.com/cairn-ehr/drugref/issues/105) promote `curated_grain_disagreement` to a gap kind once
class-grain content ships (a `gap_key` is frozen forever and zero class-grain rows exist to choose its grain
against) · [#106](https://github.com/cairn-ehr/drugref/issues/106) two **moiety**-grain rules on different axes can
also grade one pair differently, which the cross-grain detector deliberately does not compare.

##### 5c.2b — the PR #107 review round ✅ DONE — `db/036`, `cli_status.py`, 2026-08-14
Five specialist reviewers over the round above. **The migration held; the Python that reads it did not.** Suite
**1451 → 1465**. Full account and every measurement: PROJECT-NOTES § "The PR #107 review round".

**⇒ THE SHIP-BLOCKER, reproduced on the `drugref_db034` control: `drugref status` crashed with a raw psycopg
traceback on every database that had not yet run `drugref migrate`.** `db/035` widened
`curated_target_unresolved` with `subject_class`, so a stale database fails with `UndefinedColumn` — a *sibling*
of `UndefinedTable`, not a subclass — and the guard written for exactly that moment did not fire. **The standing
rule this bought: a migration widening a view a guarded block reads must widen that block's exception tuple in
the same commit.** Exit 1 + traceback → exit 2 + one sentence.

**Three more of the same shape.** `drugref status` printed the literal `None` where every class-grain orphan's
subject belongs, so #90's detector said *that* a judgement was orphaned and never *which* — fixed with an
`UnresolvedTarget.subject` property, arm-label-free. The class-grain block had **no guard at all**, on reasoning
that did not follow (db/029 does not imply db/035). And **permuting a frozen signing field list passed all 249
signing tests** — the coverage test compares sets and the committed vectors never consult `FIELD_LISTS`, so a
reorder would have broken only signatures recorded *before* it, in production, as `BAD_SIGNATURE`. Now pinned,
and `curated_class_interaction/v1` has the vector case it shipped without.

**`cli.py` hit rule 4's 500-line cap and the answer was a module, not a diet** — shaving comments to fit sets
rule 4 against rule 3. Read → `curation.class_grain_counts`, voice → **`cli_status.py`** (the sixth `cli_*`
module). `cli.py` 483 → **450**.

**`db/036` is three `COMMENT ON` statements and no schema change**, because `db/035` is applied and immutable and
these ship in `pg_description` — what `\d+` prints. The frozen `gap_key` was documented as `AXIS:` where the
value is **`CI_AXIS:`**; `max_pair_count` claimed to be "exact about zero" when a one-member self-pair rule reads
1 and reaches 0; `curated_grain_disagreement` named one deliberate omission and has two. Reference database is
now **`drugref_db036`** (ledger 36), `drugref_db034` still kept as the control.

**Five findings filed rather than fixed** — [#108](https://github.com/cairn-ehr/drugref/issues/108) make
`max_pair_count` exact · [#109](https://github.com/cairn-ehr/drugref/issues/109) mirror-oriented rule pairs ·
[#110](https://github.com/cairn-ehr/drugref/issues/110) ship the #97 precedence as a view (nothing in `src/`
reads `severity_rank`) · [#111](https://github.com/cairn-ehr/drugref/issues/111) the status block's zeros need a
denominator · [#112](https://github.com/cairn-ehr/drugref/issues/112) measure the disagreement self-join before
class-grain content ships. **Four of the five are closed by the debt round below; 112 stays open by design.**

##### 5c.2c — the low-hanging-debt round ✅ DONE — `db/037`, `curated_read.py`, 2026-08-14
A sweep of all **51** open issues for work that is small, self-contained and needs no design decision. **Seven
FIXED** — 79, 87, 100, 108, 109, 110, 111 — **plus 19 and 106 answered by measurement**, so nine touched. (This
said "Eight cleared" over a list of nine numbers here, in PROJECT-NOTES, in HANDOVER and in the commit message
at once — a total beside the list it counts, disagreeing in four homes.) Suite **1465 → 1516** including the
review round below, `ruff` clean. Full account, every measurement and the list of what was deliberately NOT
taken: PROJECT-NOTES § "The low-hanging-debt round".

**`db/037` is three view corrections and one new view**, and **every published count is byte-identical between
`drugref_db036` and `drugref_db037`** — the class grain holds zero rows (#94 withheld its seven entries), which
is exactly what makes this the cheap moment to fix its arithmetic. **#108**: `max_pair_count` now subtracts a
published `shared_effective_member_count`, so reach is `|S|·|O| − |S ∩ O|` — the self-pair rule is the special
case, not the fix, and the *same wrong number* had the worklist queueing a rule no answer could change while
`status` hid it. **#109**: `curated_grain_disagreement` normalises orientation with `LEAST`/`GREATEST` (an
equi-join, where the obvious `OR` of two arm pairs is not) — these rows are directional per db/006 and the two
tiers come from different upstreams, so a moiety rule on `(a,b)` and a class rule on `(b,a)` were one clinical
pair nothing brought together. **#110**: the precedence is now a view, `curated_ddi_pair_effective`, with
**`NULLS FIRST`** — Postgres's default sorted an unrankable severity *below* `minor`, inverting the harm
direction in the one path db/035 called safe. **It is not a no-op today: 255 rows collapse to 213**, all 42
doubled pairs explained by `candidate_source` alone.

**`curated_read.py` is the seventh module split out to hold rule 4**, and it exists because a view with no
caller is half a feature — nothing in `src/` read `severity_rank`, so no test could regress the precedence.
**#79** closes the other way the same principle bites: `tests/` was blanket-exempt from E501, so it had no
column bound at all (**497** lines over 88 as of the review round — 415 when the carve-out was removed, and that
figure was stale on the day it shipped — against a ceiling that has been **119** at every measurement).
It is bounded at 120 in `tests/ruff.toml`, with `tests/test_lint_bounds.py` driving ruff at a path in each tree.
**#100** pins `ci_class_subtree`'s narrow definition from `pg_depend`, so a stray `db/033` replay fails the
suite rather than a latency graph. **#87** merges two registry queries into one `keys.for_verification`, making
`holder is None ⟺ UNKNOWN_KEY` true by construction. **#111** gives the class-grain status block a denominator.

**Reference database is now `drugref_db037`** (ledger 37); **`drugref_db036` is kept as `db/037`'s before/after
control** and `drugref_db034` stays as the pre-`db/035` one — two controls answering different questions.
**Issue 86's direction is DECIDED and deliberately not built**: add `signed_by_unknown_key` as a fourth
`signature_status` value, a published-vocabulary widening that is a round of its own.

##### 5c.2d — the PR #113 review round ✅ DONE — no new migration, 2026-08-15
Six review agents over 5c.2c's own diff. **Three silent defects, all mutation-verified**, and four findings
filed rather than fixed (114–117). Suite **1511 → 1516**, `ruff` clean. Full account: PROJECT-NOTES § "The PR
#113 review round".

**Two were wrong data reaching a consumer, and neither failed a test.** `GradedPair` was built by positional
splat from a hand-written SELECT — swapping `mechanism` and `management` left the WHOLE SUITE GREEN while
drugref labelled management advice as mechanism; one `_COLUMNS` list now generates the SELECT and binds by
keyword, making the swap **unrepresentable**. And `curated_ddi_pair_effective`'s determinism tail was missing
`via_subject_class`, so two class rules over one pair tied on every key and `DISTINCT ON` followed **heap
order** — which mechanism text a prescribing client read depended on physical row position, flippable by a
rebuild or dump/restore. **The third was the guard**: db/037 corrects `class_pair_rule_reach`'s arithmetic
without changing a name, so a db/035-or-036 database printed the OLD, OVERSTATED numbers with nothing raised.

**TWO TESTS PASSED FOR THE WRONG REASON**, which is the finding worth carrying forward: over-determined
fixtures whose docstrings claimed the opposite. Deleting `(rule_grain = 'moiety_rule') DESC` from db/037
outright left the suite green, because the fixture's sources ordered the same way the grain key did.

**`db/037` was EDITED rather than superseded** — it was *then* unmerged, and PROJECT-NOTES § repo facts records
that the ledger binds a *database*, not the repo. The reference DB was rebuilt from `TEMPLATE drugref_db036` and
every published count re-verified byte-identical; the pre-edit copy is kept as **`drugref_db037_pre_review`**.
**That window has closed: PR [#113](https://github.com/cairn-ehr/drugref/pull/113) merged on 2026-08-15
(`b449e7f`), so `db/037` is FROZEN with `db/029`–`db/036` and any correction to it needs a new `db/NNN`.**

##### 5c.2d — the db/038 round: PR #113's four filed issues, closed ✅ DONE
The four issues that review **filed rather than fixed** (114–117), taken together because three touch one read
path and the fourth needed the migration the first was already writing. **`db/038`**, one new command, one
rename. Suite **1516 → 1540**, `ruff` clean. Full account, every measurement, and the mutation evidence:
PROJECT-NOTES § "The db/038 round".

- **#116 — db/037 fixed the SORT and left the PAYLOAD.** `NULLS FIRST` is right (under-warning is the harm
  direction), but inside a `DISTINCT ON` it makes an unrankable severity **WIN** and DISCARDS the rankable
  competitor, so the client got `severity_rank = NULL` with no second row behind it — and every threshold form
  drops a NULL. Against a `minor` competitor that was an improvement; against `contraindicated` it means a
  numeric client sees **nothing**, which is why the existing test (competitor graded `minor`) could not see it.
  `db/038` § 1 publishes **`effective_rank = COALESCE(severity_rank, 0)`** and orders on it; `severity_rank`
  stays NULLABLE so the schema fault remains visible. **§ 2 gives that fault a detector and a `drugref status`
  block**, because a mitigation that hides its own trigger is how issues 74 and 76 happened.
- **#115 — `total` → `rules_total`.** It denominates `ungraded` and `dead` only; **`disagreements` counts
  PAIRS**, and `ClassGrainCounts(rules_total=7, …, disagreements=2263)` is the expected shape once class-grain
  content ships. All three invariants are now asserted, not described. **Cost: `curation.py` 500 → 523 lines**,
  measured onto [#89](https://github.com/cairn-ehr/drugref/issues/89) with the seam named rather than split
  inside a correctness diff (db/030's precedent).
- **#117 — BOTH options.** `db/038` § 3 re-issues the `COMMENT ON` with **seven** (db/027's precedent, one word
  changed); db/035's plain `--` prose cannot be corrected by anything, so that half is a standing rule in
  PROJECT-NOTES.
- **#114 — `drugref interactions <moiety> [--with <other>]`**, in a new `cli_interactions.py`. The issue said
  option 1 "would actually test the design" and it did: **one** lookup can only answer the SUBJECT direction
  (so the command says so, since an empty list otherwise reads as "these do not interact"), while the pair form
  does **two**, visibly, as `effective_grades_for`'s contract requires. Verified on the real ONC atazanavir/PPI
  entry, both ways round.

**⇒ `db/038` IS CONTENT-NEUTRAL AND THAT IS MEASURED, not assumed.** On `drugref_db038` (from `TEMPLATE
drugref_db037` + `drugref migrate`, the **fifth** round running for that workflow) every published count is
byte-identical to db037 — `ddi_candidate_pair` 21,877 · `curated_ddi_pair` 255 · `curated_ddi_pair_effective`
213 · `open_question` 21,848 · `gap_unpopulated_contraindication` 13 · `condition_contraindication_expanded`
192,161 · `class_expansion_policy` 14 · `loaded_release` 6 — **and the new column equals its source on all 255
live rows** while `curated_unrankable_severity` is empty, which is what makes the claim checkable rather than
merely stated.

**⇒ TWO THINGS THIS ROUND FOUND THAT NOBODY FILED.** Issue 114 was **already closed** when the round started —
`ed1ab5e`'s own *"Filed rather than fixed: #114"* sentence closed it, the **fifth** occurrence of that pattern
and the **second** with the identical template that closed #61, in a repo that documents the trap and its
mechanism in full. Reopened, fixed, and lodged as
[#118](https://github.com/cairn-ehr/drugref/issues/118) for a mechanical guard. And
`test_the_callers_own_order_by_puts_an_unrankable_severity_first` — added by the PR #113 review — was
**over-determined**: the unrankable partner sat on the smaller uuid, so deleting the rank key from the caller's
`ORDER BY` left it green. Swapped, and the mutation now makes it red.

##### 5c.2e — the PR #119 review round ✅ DONE — `db/038` edited in place, 2026-08-15

Five review agents plus hand verification against the live catalog. **Suite 1540 → 1564**, `ruff` clean, every
published count re-verified byte-identical after the edits. Full account: PROJECT-NOTES § "The PR #119 review
round". `db/038` was still unmerged, so the SQL fixes went into the file and `drugref_db038` was rebuilt.

- **⇒ THE HEADLINE — `db/038` § 3 SILENTLY REVERTED `db/036`.** `COMMENT ON` overwrites rather than merges, and
  **three** migrations state a comment over `gap_uncurated_class_interaction_rule`. § 3 rebuilt from db/035's
  text while the live text was **db/036's**, restoring the wrong `AXIS:` gap_key spelling db/036 existed to fix.
  `question_uuid = uuid5(gap_kind, gap_key)` and the key is frozen and externally citable, so a consumer
  reconstructing it from `\d+` computes a uuid matching nothing **with no error**. **The round's own
  verification could not see it** — it grepped only the word being changed. Two new standing rules in
  PROJECT-NOTES; `tests/test_class_grain_comment.py` pins the whole comment.
- **A SECOND STALE COMMENT:** `CREATE OR REPLACE VIEW` **preserves** comments, so db/037's
  `COMMENT ON VIEW curated_ddi_pair` still prescribed `ORDER BY severity_rank NULLS FIRST` — the first thing
  `\d+` prints, naming the column § 1 exists to retire. Re-issued.
- **SIX MUTATIONS THAT SURVIVED THE WHOLE SUITE NOW FAIL.** The **moiety arm** of the new detector was entirely
  unexercised (whole arm, `applies`, `superseded_by`) — the grain carrying all 255 curated pairs — and the
  moiety half's `COALESCE` was unpinned, so reverting it reintroduced #116 where all the data lives. The
  `COALESCE` pin is now grain-agnostic (`effective_rank IS NULL` must be 0 across the view).
- **THE DETECTOR WAS KEYED ON THE CAUSE, NOT THE CONDITION.** `sk.severity IS NULL` tests whether the join
  missed; the harm comes from a NULL **rank**. Dropping `severity_kind`'s `NOT NULL` gave full harm, zero
  detection and an affirmative `none`. Now `sk.severity_rank IS NULL`, which strictly widens.
- **`rank 0` WAS A PROMISE, NOW A CHECK.** `CHECK (severity_rank >= 1)` reserves the sentinel; a future level at
  rank 0 would otherwise be indistinguishable from the fault, and silently so.
- **`severity_rank` HAD NO PYTHON READER.** The CLI printed a schema fault as a bland `rank 0`; it now banners
  `** UNRANKABLE ... **` and names `drugref status`. `GradedPair` gained a `__post_init__` enforcing
  `effective_rank = COALESCE(severity_rank, 0)`, and `cli_interactions` joined the project-wide no-embedded-SQL
  guard it had shipped exempt from.
- **FOUR FINDINGS FILED RATHER THAN BODGED**, each needing a design call:
  [#120](https://github.com/cairn-ehr/drugref/issues/120) (unknown `moiety_uuid` reads as an ungraded drug —
  **the one with a harm direction**), [#121](https://github.com/cairn-ehr/drugref/issues/121) (orphaned grade
  reads as "no curated grade"), [#122](https://github.com/cairn-ehr/drugref/issues/122) (guards assert one cause
  and `__cause__` is dropped), [#123](https://github.com/cairn-ehr/drugref/issues/123) (detector sweeps 2 of 5
  FK tables; line now labelled `(DDI grain)`).

##### 5c.2f — the guard round ✅ DONE — issues 118, 120, 122, 2026-08-15

**No migration at all**, the first such round since 5c.1: `db/038` merged with PR
[#119](https://github.com/cairn-ehr/drugref/pull/119) and is FROZEN, and all three defects were fixable in
Python. **Suite 1564 → 1644 across the round and its own review**, `ruff` clean, **thirteen mutations run
against the fixed branches and all thirteen fail**. Three new modules (`commit_lint.py`, `registry_read.py`,
`migration_guard.py`) and one shipped git hook. Full account: PROJECT-NOTES § "The guard round" and § "The
guard round's own review".

- **⇒ THE HEADLINE — THE COMMIT GUARD FOUND A SIXTH ISSUE ON ITS FIRST RUN.** Issue 118 was filed against five
  commits that closed an issue nobody meant to close; running the finished check over the whole history
  flagged 14 and turned up **#108**, closed by `293758c`'s *"Filed rather than fixed: #108 …"* one round
  BEFORE #114, with #109–#112 in the same sentence left open. **Every document in this repo said five.** The
  failure is silent by construction, so every hand count undercounted — and the count was the evidence the
  prose rule was failing. **The split was ALSO miscounted**: 10 accidental and 4 deliberate, not 6/8, because
  four commits re-closed a known issue by QUOTING the offending sentence while documenting the rule. Six
  ISSUES, ten COMMITS.
- **⇒ AND THE ROUND'S OWN REVIEW FOUND TWO OF THE THREE GUARDS BROKEN.** The hook's `python3` fallback aborted
  **every** commit (a PEP 604 annotation evaluated at import time, under the 3.9 the OS ships), and the hook
  was blind to `git commit -m`, where git keeps `#` lines rather than stripping them. A third finding is the
  sharper one: `test_a_database_predating_db038_is_told_to_migrate` **asserted the inverse of its own name**,
  green, because the guard's own rollback restored the view the test had dropped and `match="drugref migrate"`
  is a substring of all four messages. Details: PROJECT-NOTES § "The guard round's own review".
- **THE HOOK SHIPS AS `.githooks/commit-msg` + a pure `drugref.commit_lint`**, installed with
  `git config core.hooksPath .githooks`, escape `--no-verify`. The proposed `Closes-intentionally:` trailer is
  **deliberately not shipped**: that spelling would not close anything on GitHub, so it would have been a
  second vocabulary whose name states the opposite of its effect. **Its unclosed half was
  [#124](https://github.com/cairn-ehr/drugref/issues/124): GitHub also parses PR DESCRIPTIONS, which no commit
  hook can see. Done and measured 2026-12-17** (the #124 entry below).
- **#120 — AN ABSENCE ABOUT THE OVERLAY WAS PRINTED AS AN ANSWER ABOUT A DRUG.** A uuid naming nothing rendered
  identically to an ungraded drug, exit 0, and the pair form asserted "no curated grade for this pair in either
  direction" about a pair that might not exist. Now a read of the IDENTITY SPINE (`registry_read`, a module of
  its own — `curated_read` is scoped to the overlay and that scope is the whole reason the view cannot answer),
  a banner naming each unknown uuid, **no grade block at all**, and **exit 2**. Existence is checked BEFORE the
  self-pair branch, pinned by a test. **The old test asserted the DEFECT as the contract** and was replaced.
- **#122 — A GUARD MAY NOT ASSERT A CAUSE IT HAS NOT CONFIRMED, AND PROBING THE RELATION IS NOT ENOUGH.** The
  worst case is self-referential: dropping `severity_kind` takes `curated_unrankable_severity` with it, so the
  detector written to REPORT that fault told the operator to run a migration the ledger says already ran — a
  no-op, forever. **The LEDGER is the only discriminator**: absent + applied means DROPPED. Four states, one
  pure wording function, `exc.diag.message_primary` carried in every branch (`cli.main` renders only the outer
  message, so `__cause__` reached nobody). `db.missing_relations` **rolls back first** or the probe raises
  `InFailedSqlTransaction` from inside the guard. **A FIFTH guard now covers the clinician path**, which alone
  had none.

##### 5c.2g — FDA-CYP potency classes ✅ DONE — `db/039`–`db/043`, measured 2026-08-17
Spec: [slice-5c.2g FDA-CYP classes](superpowers/specs/2026-08-16-drugref-slice-5c2g-fda-cyp-classes-design.md).
**A prerequisite for 5c.3, taken before it**, on the FDA spike's own instruction: *"Land `FDA-CYP` before SPL
mining; SPL already proved it needs potency-specific classes, and mining first would either drop the band or
build a temporary vocabulary."* The spike's preferred order puts DrugCentral's DDI slice first, but that is a
sequencing preference between two independent slices, **not a dependency** — FDA-CYP blocks 5c.3 and
DrugCentral does not block FDA-CYP. Source decision, rule-6 determination and reproduction manifest: [FDA
interaction and toxicity source
spike](superpowers/specs/2026-08-16-drugref-fda-interaction-and-toxicity-source-spike.md) § 3.

**What landed.** **65 PK classes** (`source = 'FDA-CYP'`, `concept_type = 'PK'`, deterministic `source_code`
such as `cyp:3a:inhibitor:strong`, `published_code` **NULL** because FDA publishes none), `has_PK` membership,
and `fda_cyp_assertion` — a rebuildable projection holding **every** parsed tuple **including the ones
deliberately not promoted**. **Five migrations, and four of them exist because something asserted a property
it had not confirmed**: `db/039` (the three-place source vocabulary, the projection, the gap view, the
seventeenth question kind), `db/040` (the gap view's grain), `db/041` (the allowlist that left a silent hole),
`db/042` (**the curator questions quoted footnote markers as part of FDA's substance names — the slice's own
headline defect, reproduced in its own output**; see below), `db/043` (**the closed pathway vocabulary existed
only in Python, and db/042's own view left its grain finer than the `gap_key` built from it, so two printed
forms of one name could silently share one immortal `question_uuid`**). Both vocabularies it uses — `PK` and `has_PK` — already existed since
`db/003`, which is the whole argument for projecting FDA's roles as classes rather than inventing a mechanism.

- **⇒ IT CREATES NO DDI PAIR, AND THAT IS A REFUSAL RATHER THAN A DEFERRAL.** FDA calls its table an optional,
  non-exhaustive interpretive guide and excludes other mechanisms. Joining its columns — 20 strong CYP3A
  inhibitors × 40 sensitive CYP3A substrates — would manufacture ~800 pairs **no source asserts**, carrying
  drugref's own provenance. A pair still needs an SPL assertion or a curated clinical source. Verified as an
  invariance, not asserted: `ddi_candidate_pair` and every `curated_*` count are read before and after on one
  database and must be equal.
- **⇒ TWO OF FDA'S FOOTNOTES NEGATE THE ROW THEY SIT ON, and that finding shaped the whole slice.** Bupropion's
  row asserts `2B6 sensitive substrate` while footnote 2 says *"Bupropion itself is not a sensitive
  substrate"*; rolapitant's asserts P-gp/BCRP inhibition while footnote 17 denies it for the IV route. So
  dropping a qualifier is not lossy simplification — for those rows it makes drugref **assert the opposite of
  its cited source**. A footnoted cell therefore writes **no membership**: it lands in the projection with the
  footnote text and raises a question. **Deciding whether a footnote negates is a clinical reading**, and the
  invariant is the spike's: *ingest preserves evidence; curation creates clinical judgement.*
- **⇒ THE FOOTNOTE TEXT IS PARSED FROM THE PAGE, NOT TRANSCRIBED.** The first implementation hardcoded FDA's
  prose as a Python dict. `checksum` and `dateModified` exist to make a source change loud, and that one
  column escaped both: a reworded footnote would re-ingest **green** while storing the old wording in the
  column whose entire purpose is carrying FDA's words.
- **⇒ THE GAP VIEW'S FIRST GRAIN WAS WRONG IN THE FINER DIRECTION (`db/040`).** It grouped every disposition on
  `(substance, column, pathway)`, so *"which drugref moiety is FDA's rifampin?"* was asked **eight times**, once
  per cell mentioning rifampin — **71 immortal `question_uuid`s where 55 belong**. Only `withheld_qualified` is
  genuinely per-cell (each footnoted cell is its own adjudication); the other three are per-substance. The view
  is now a `UNION ALL` of two grains, and the `COALESCE` in the key was chosen so **every `withheld_qualified`
  UUID stayed byte-identical** — proven by computing both key sets and diffing them, not argued. Issue 41's
  standing rule, in the direction it is usually not caught.
- **⇒ AND `db/040` THEN LEFT ITS OWN SILENT HOLE (`db/041`).** Splitting the view required a `WHERE` per half,
  and those clauses became an **allowlist** of the four known dispositions — so a future fifth or sixth value
  would be **dropped from the worklist entirely**, never reaching the question `CASE`, while `questions.py`'s
  comment claimed it "aborts the ingest loudly". A gate that does not fire, with a comment saying it does
  (issues 74/66/76, plus 122). The subject half now reads `NOT IN ('member','withheld_qualified')`, so an
  unknown disposition reaches the `CASE`, matches no `WHEN`, yields `NULL` and trips `question_text`'s
  `NOT NULL`. Pinned by a test that was verified failing first.
- **Name resolution is exact, case-insensitive, and never fuzzy: 224 of 244.** The 20-name residue is **five
  different jobs** and none is auto-bridged — 9 combination regimens, 3 non-drug entities, 3 enantiomers, 3
  apparent synonyms, 1 apparent metabolite, 1 group term. **Ambiguity is unresolved, never "pick the first"**,
  pinned by a test even though nothing is ambiguous today.
- **The stored `disposition` has FIVE values, not nine, and that is the standing rule at work.** Only
  `combination_regimen` and `non_drug_entity` name a category, because only those two are **asserted by FDA**
  (the regimen string it wrote; its own pinned five-substance sentence). Calling `R-venlafaxine` an
  "enantiomer of a held racemate" would be a chemical relationship inferred from a **string prefix** — issue
  122's manufactured-cause defect. The other four collapse to `unresolved_substance`.
- **Filed, not built:** [#128](https://github.com/cairn-ehr/drugref/issues/128) stereoisomer assertions against
  a held racemate — pharmacology with a literature behind it, scoped to every source since DrugCentral will
  meet it too; [#129](https://github.com/cairn-ehr/drugref/issues/129) `registry_near_name` ships NULL, because
  a near-name heuristic with no measured output is the pattern this slice spent five corrections catching;
  [#130](https://github.com/cairn-ehr/drugref/issues/130) `cli.py` at exactly 500/500 against its own hard cap (resolved by PR #131's `cli_fda_cyp.py`; issue CLOSED 2026-11-07).
- **⇒ SEVEN OF THE SPEC'S OWN FIGURES WERE WRONG AND IMPLEMENTATION FOUND EVERY ONE** — the last two
  found by the FINAL review, after the count had been written down as five.** Full account:
  PROJECT-NOTES § "Slice 5c.2g". They share one shape — **something asserted a property it had not
  confirmed** — which is the same defect the slice exists to prevent FDA's table from inflicting on drugref.

- **Release identity is the page's own `dateModified`** — `2026-05-29T14:00`, in JSON-LD and two meta tags —
  **not fetch time.** The source spike said the page carries no release identifier; it carries one. Fetch time
  records when drugref looked, `dateModified` records when FDA changed the content, and only the second
  distinguishes a re-fetch of unchanged material from a revision. A page without it **fails and names the
  field** rather than substituting fetch time. `--release` on the CLI is a CHECK, not an override: supply it
  and it must match the page or the ingest fails naming both values, **before `provenance.open_run`**, so a
  wrong `--release` leaves no history behind.

> **This entry's own six planning bullets were deleted when it went to DONE, and one of them said the page
> publishes no release identifier — the opposite of what shipped, sitting under a ✅.** They were written
> before the round and left in place beneath the account of what it did. **A planning bullet that survives
> its own slice becomes a claim**, and this file has now made that mistake once; the account above is the one
> home for what 5c.2g does.

##### 5c.3 — SPL/DailyMed mining ✅ DONE (2026-08-31) — `db/051` + `db/052`, measured, reviewed, skips censused
`ONSIDES`-*method*, MIT precedent — a full ingest slice of its own. **The brainstorm, the source measurement,
the subject-recovery measurement, the design spec AND the ingest are all done.**
[What it produced](superpowers/specs/2026-08-27-drugref-slice-5c3-spl-ddi-ingest-results.md); full account:
PROJECT-NOTES § "Slice 5c.3 — the SPL ddi ingest". **Read the numbers there, not here.**

**⇒ THE IMPLEMENTATION ROUND ✅ DONE (2026-08-27) — `db/051`, five tables, two views, one gap view.**
`drugref ingest spl --openfda <dir> --dailymed <parts...>` reads 19.3 GB in **2 min 09 s** (12.5 minutes
until issue 160 was fixed on 2026-09-01; the run itself now REPORTS that, see issue 159) and publishes
**29,952 distinct candidate pairs, 26,598 (88.8%) novel** — clearing the design's `>= 29,258` / `>= 25,960`
floor, with the census reproducing exactly and the three counts that had no licence to move unmoved. Four
findings the next round inherits:

- **The design's `unresolved` bucket said 14,680 and it is 92.** It had filed 14,455 labels the probe never read
  into a bucket defined by having been read. The recovery register is **99.7% a RELEASE gap** (30,386 labels
  absent from the current DailyMed release) and **0.3% a registry gap** — so a future recovery route should
  target a fuller corpus, not registry coverage.
- **Deferring the class half MOVED the drug × drug yield**, by +193 pairs on the openFDA arm: longest-match-wins
  had class names consuming 11,169 moiety spans. Re-adding classes reproduces the design's 20,554 exactly.
  **A round that re-adds them must expect the drug × drug yield to fall and must not read that as a regression.**
  **⇒ That round — SPL class-mention extraction, the old class half (#102, #155, word order) — is DONE
  (2026-11-08), see the next bullet.**
- **SPL class-mention extraction ✅ DONE (2026-11-08) — `db/066`.** The old class half: the class pass re-adds
  class names to the matcher (MeSH PA, MED-RT EPC/MoA/PE/TC, FDA-CYP PK), stores each class mention
  (`spl_class_occurrence`) with a machine-read **advice level** (`contraindicated` / `avoid` / `adjust_dose` /
  `monitor` / `no_meaningful_interaction`, else `not_read`), and publishes labelling drug × class statements
  (`spl_class_statement`, `gap_unconfirmed_label_class_statement`). Still evidence, never an assertion, never on
  the alert path: [the decision record](../docs-site/docs/decisions/evidence-is-not-an-assertion.md). Why it
  moved: the owner, 2026-11-08 — lightening clinicians' memory needs the label's advice, not only its mention.
  [Design](superpowers/specs/2026-11-08-drugref-spl-class-mentions-design.md) (immutable; later rulings revised
  some of its calls, so for what actually shipped read) the
  [results record](superpowers/specs/2026-11-08-drugref-spl-class-mentions-results.md) — **every figure lives
  there, none here** (shipped measurement: SPL run 17 on `drugref_classmentions`; drug × drug pairs unchanged at
  29,952 / 26,598). PROJECT-NOTES § "The SPL class-mentions round".
  **Withheld, by the owner's 90% gate:** sentence-scope `avoid` and `monitor` (they ship only from
  row / heading blocks); `no_meaningful_interaction` ships **empty** (only closed templates may read it).
  **Next:** the owner's clinical read of the precision sample; ~~#213~~ (**done 2026-11-10**: UNII official names
  are drug-pass keys, pairs 29,952 → 30,624; PROJECT-NOTES § "The US-label-spellings round"),
  #214 (**advanced 2026-11-15**: PE axis, Electrolyte, Ophthalmic Solutions, `non-`; filed #245, #246; two items
  left; PROJECT-NOTES § "The class-hygiene round"), #215 (class-pass
  drop counts are not stored per run). Class mentions now FEED class profiles ("What labels say about this class").
- **The end-to-end fixture could not see a wrong quote budget** until a wording where the budget BINDS was added
  — db/050's vacuous-guard finding, recurring inside the round that quotes db/050 about it.
- Two performance findings filed rather than fixed: [#159](https://github.com/cairn-ehr/drugref/issues/159)
  (`finished_at − started_at` is not a duration, for any feed) and
  [#160](https://github.com/cairn-ehr/drugref/issues/160) (the subject `COPY`).

**⇒ THE REVIEW ROUND ✅ DONE (2026-08-29) — `db/052`, comments only.** Full account: PROJECT-NOTES §
"Slice 5c.3's review round". The bullet above about the quote-budget fixture **was the round's own headline,
and the review found that same vacuity in five further places** — the worst being the guard enforcing the
licensing determination the headline is about: the budget had three homes and the test named for pinning it
was the third, so mutating `db/051`'s trigger to `ceil(0.35 * ...)` left every test in that file green.
`spl_checks.reconcile` could be deleted without failing a test; `scan_release` had none at all; the ~50-second
scan ran inside an open snapshot pinning `xmin` database-wide for the whole run. All fixed, 53 tests added. `db/052` corrects the
route census `db/051` had shipped into the **database catalog** from the design round rather than the
measurement — its `unresolved` comment read 14,680 where the answer is 92. Five findings needing a real-release
run were filed instead: **#162–#166**.

**⇒ THE READER-SKIP CENSUS ✅ DONE (2026-08-31) — issue #162, no migration.**
[Measurement record](superpowers/specs/2026-08-31-drugref-spl-reader-skip-census.md); full account:
PROJECT-NOTES § "The reader-skip census round". **Read the numbers there, not here.** One 163.6 s pass over all
54,813 documents settled both open questions at once. The two counters the review round shipped **unmeasured
into a guard that aborts the ingest** are ZERO, so `main` does not refuse — and that was already derivable from
two published numbers nobody had compared (54,813 documents read against 54,813 outer members). **#162's own
suggested fix would have aborted the ingest on its own corpus**: the release carries `COLR` ten times, so
folding case 3 into `total_dropped` refuses the release it was measured against. The guard is therefore keyed
on the condition that HARMS — an unknown classCode carrying a UNII — and all ten `COLR` ingredients carry no
`<code>` element at all. Cases 1 and 2 measured zero at outcome AND at cause and are now drops.
`spl_release.py` was split out of `spl_dailymed.py` (rule 4: 491 lines, +100 needed) by a verbatim move with
the suite green before any counter was added.

**⇒ AND ITS OWN REVIEW FOUND SIX DEFECTS, ALL IN THE CODE THE CENSUS COULD NOT CHECK** — spec §6a. The
classCode vocabulary drifted into two homes inside one commit, so the census would have called `COLR` unruled
after the ingest ruled on it; the census disagreed with the shipped reader on `<versionNumber/>`; and three
shapes lost a label with every counter clean (`LookupError` from an unknown `encoding=`, a corrupt member zip,
and membership decided by a `.zip` suffix). Deferred: **#168–#171**.

⇒ *The lesson this slice keeps re-teaching, now five rounds deep: a guard is not a guard until something has
watched it refuse — and a counter nobody REPORTS is a silent skip with extra steps. `skipped_not_a_member_zip`
was documented as "counted and reported" for a whole slice and was reported nowhere.*

⇒ *And the new one: **a census retires a risk about the CORPUS; only a test retires one about the READER.**
Four of the six defects are conditions the 2026-08-21 release simply does not contain, so no amount of reading
it could have found them — and every counter in the reader's fixture was seeded with exactly 1, so two could be
swapped and all 2402 tests still passed.*

**⇒ THE COPY-COST ROUND ✅ DONE (2026-09-01) — issue #160, no migration, the ingest 12m51s → 2m09s.**
[Measurement record](superpowers/specs/2026-09-01-drugref-spl-copy-fk-plan.md); full account: PROJECT-NOTES
§ "The COPY-cost round". **Read the numbers there, not here.** The round opened by re-running the ingest end to
end, which the census round owed because its verification predated its own review's fixes: **every published
figure reproduced exactly.** That run also carried issue 160's control — 73,867 subject rows took **630 s**
while 1,297,944 occurrence rows took **35 s** in the same transaction — which kills row volume and `COPY`
itself as causes. A stack sample of the backend put **100% of samples in the foreign-key check**: with the
parent freshly `COPY`d and never analysed, the good and the catastrophic plan cost an identical `8.44`, and the
tie landed on `spl_label_by_wording`, matching all 68,550 parent rows once per child row. Two `ANALYZE`s
costing 112 ms bought **365×**. **None of the three causes the issue named was right**, and the foreign key had
been ruled out a round earlier by a docstring whose measurement was real and whose stated reason was invented.

⇒ *The rule: **analyse a bulk-loaded table before loading anything that references it** — the plan is chosen at
first use, inside the load, so the `ANALYZE` at the end of a run arrives after the `COPY` has already paid for
it. Censused: of all 138 foreign keys in the schema, exactly one parent offers a loose plan, and it is this one.
The guard says `reltuples > 0`, never `>= 0`: 0.0 means "analysed while still empty", which pins the same wrong
plan.*

⇒ *And its meta-rule: **a refutation is a measurement plus an explanation, and only the explanation gets quoted
forward.** Where a cost sits in one statement, sample the process before designing an experiment about it.*

**⇒ ITS REVIEW ROUND ✅ DONE (2026-09-01) — no code defect, four false sentences.** The fix was correct,
complete and correctly ordered. But the round's own docstring invented a second mechanism ("the plan is CACHED
for the rest of the session") **one paragraph after retracting the first** — measured false: after an `ANALYZE`,
the same session and transaction re-plans, 4,874 ms → 15.7 ms. The guard admitted `reltuples = 0.0`, the exact
state it forbade, and two mutants lived under it. The coverage list said "every" over three of four foreign
keys and one of its three watches was inert. Filed: **#174** (`ANALYZE` skipped with a WARNING psycopg
discards). `spl_evidence.py` breached rule 4 at **512/500**, as #172 predicted.
⇒ ***A round is most likely to commit the failure it is currently naming.***

**⇒ THE INGEST-DURATION ROUND ✅ DONE (2026-09-02) — issue #159, `db/053`, no projection changed.**
[Measurement record](superpowers/specs/2026-09-02-drugref-ingest-run-duration.md); full account: PROJECT-NOTES
§ "The ingest-duration round". **Read the numbers there, not here.** `ingest_run.finished_at − started_at`
measured the gap between two `transaction_timestamp()`s — the time an orchestrator spent NOT touching the
database — so eight of nine feeds reported 1.3–24 ms and the ninth reported how long it takes to parse 750 MB
of MeSH. Both stamps are clock readings now, and `open_run` backdates `started_at` to the orchestrator's first
line by sending the server an ELAPSED INTERVAL rather than a client timestamp, so the window covers the parse,
scan and checksum done before any run row exists. Verified on a `drugref_dur159` built from nothing, all nine
feeds: the recorded durations account for **97.0–99.7%** of each command's wall clock, `spl_run` going
**0.0026 s → 135.86 s**. `drugref status` prints the runtime, and **refuses** to print one for a row written
before `db/053` — subtracting two transaction stamps still yields a number, and a number is what an operator
believes.

The branch was then **reviewed and corrected in place**, which found three shipped defects: `drugref status`
crashed mid-output on a ledger-less database; db/053's `started_at` comment refuted itself in nine words
(*"every one of the nine … and the one that reported anything else"*) while all four documents said *eight of
nine*; and `format_run_duration` printed `1m60s` for 0.83 % of runs over a minute. The `start_clock()`-placement
contract was a grep that matched a comment and could not kill its own worst mutant, and is now an `ast` check
over all eleven entry points. Deferred as **[#176](https://github.com/cairn-ehr/drugref/issues/176)**: the
watershed dates rows by **time** when the question is **which code wrote them**, so an older client on a
migrated database publishes a confident `0.0s` for a two-second run.

⇒ *The rule: **`now()` is not a clock** — it is `transaction_timestamp()`, so two of them in one transaction
are equal by definition and two across a commit boundary measure the boundary. And: **a number in a filed issue
is a measurement with no owner.** #159's headline figure was rewritten by the COPY-cost round five days after
it was filed; the issue, the suite and that round's own review all read past it — then this round's own first
pass carried a borrowed `2 min 09 s` into an immutable migration, which is the same fault one level down. And:
**a grep derives text, not structure**; **two roundings of one quantity is one rule kept in two places.***

**⇒ THE NOTICE-CHANNEL ROUND ✅ DONE (2026-09-02) — issues #174 and #172, no migration.**
[Measurement record](superpowers/specs/2026-09-02-drugref-analyze-notice-channel.md); full account:
PROJECT-NOTES § "The notice-channel round". **Read the numbers there, not here.** PostgreSQL does not raise
when the calling role may not analyse a table it names: it emits a WARNING, **skips the table**, and returns
the `ANALYZE` command tag — and psycopg discards notices unless a handler is installed, which nothing in this
repo had ever done. So under an admin-migrates/app-ingests role split every `ANALYZE` the COPY-cost round added
silently did nothing, issue 160's **630 s** came back, **and the ingest still reported success**, because every
check downstream counts rows and the row counts are identical. `db.connect` now installs a notice handler
(`server_messages.py`, all eight protocol severities mapped once, reading the NON-LOCALISED severity), and
`analyze.analyze_tables` refuses unless the server actually did the work — on the collected WARNING, on
`pg_class.reltuples` still reading `-1`, **and** on `pg_stat_all_tables.analyze_count` not having moved: three
checks that are not one check three times, since only the WARNING carries a diagnosis, only `reltuples` needs
neither a message nor a counter, and only the counter sees a re-ingest with no message. Verified at full scale
on both sides of
the split on a `drugref_notice174` built from nothing: the owner run reproduced every published SPL figure in
131.77 s, the split-role re-ingest **refused at 81.76 s with exit 2** leaving the projection untouched — with
`spl_wording.reltuples` at 27,406, so only the WARNING could have fired — and `GRANT MAINTAIN`, the remedy the
message names, made the identical command complete.

**#172 closed on the way past**, at the seam it named: `Registry`/`load_registry` — a READ path inside the SOLE
WRITER of the SPL projection — moved to `registry_read.py`, `spl_evidence.py` **518 → 428** by the move, **430**
after the review round corrected two docstrings. The cap test the
issue asked for became a **sweep**: `500` had lived in two test files that between them guarded three modules of
76, which is how 518 happened with a green suite; `tests/test_module_size_cap.py` now owns the number
once and checks every module under `src/drugref`, with the seven already over it as a **checked ledger**
(a second test fails if a listed module comes back under the cap, **and** if one grows past its recorded size)
— [#177](https://github.com/cairn-ehr/drugref/issues/177).

⇒ *The rule: **a comment in one module is not a channel.** `drugcentral_run.py` had written this exact
mechanism down — "psycopg discards notices unless a handler is installed, so the ingest reported success having
silently lost its atomicity" — and one round later the same discard cost the SPL ingest its whole performance
fix. A correct diagnosis with no mechanism attached does not protect the next round. And: **a guard must not
depend on how its connection was opened** — the ANALYZE collector installs its own handler rather than trusting
`db.connect`'s, or it would fire on the CLI path and nowhere else, which is issues 74/66/76 inside the fix for
174. And, from the review of that very branch: **a check that can be switched off from outside drugref is not a
check.** `client_min_messages` above `warning` silences the collected WARNING, `reltuples` is blind on every run
after the first, so the two-check guard was a no-op on every database past its first ingest — issue 174 inside
the fix for issue 174, closed by a third check on a counter no setting of that kind reaches, and by refusing
outright when nothing at all can witness the work ([#179](https://github.com/cairn-ehr/drugref/issues/179) is
the tools half of the same channel).*

**⇒ THE SUITE-COUNT GATE ROUND ✅ DONE (2026-09-02) — issue #146, no migration.**
Full account: PROJECT-NOTES § "The suite-count gate round". **Read the number there, not here** — this line
deliberately carries none, because restating it is five of the nine occurrences of it going stale. The suite
count in PROJECT-NOTES § "How to run / test" calls itself THE ONE HOME FOR THIS NUMBER, had been rewritten
three times to stop itself drifting, and drifted after each rewrite — nine times, twice into a commit message,
once on the branch whose own diff added the sentence saying a commit message is not a home.
`tests/test_suite_count.py` now reads that line and compares it with what `pytest` collected, so the round that
changes the suite fails the suite it changed. Three things make it more than a comparison: the count is the
**pre-deselection** total (CI runs `-m "not livepage"`, so a selected-item count would differ between CI and a
local run and this line could only ever have matched one of them); a **narrowed** run skips, and a negative
control pins that the bare command line, CI's, and all four spellings of `tests` are *not* narrowed, because a
too-eager detector would make this a permanent skip — issues 74/66/76 again; and the ledger of narrowing pytest
options **refuses a name it does not recognise** rather than defaulting it to "not in use", with a second test
holding its **values** against the installed pytest's own defaults.

**The review of this branch closed four holes in the gate itself** (+5 tests, no migration). The first draft's
negative control built its options **from** the ledger, so the option half was a tautology that could never
fire; behind it sat two real over-detections (`./tests` and absolute path arguments, and `--sw`, which
deselects rather than narrowing) that would each have turned a genuine drift into a skip, plus an unguarded
neutral **value** — `"ignore": []` where pytest parks `None` disables the gate everywhere and was observed
doing so with every sibling test green. The two `conftest.py` hooks that produce the number had no test at all
and now have two `pytester` ones, which in turn required resetting the module-level deselection counter at the
start of each collection.

**Found on the way past and fixed**: **two** tests asserted a global precondition (no moieties registered) that
neither established, and had passed since issue 120 only because other modules `TRUNCATE` and both files sort
after some of them — `test_registry_read.py`'s emptiness test and
`test_cli_interactions.py::test_an_empty_registry_is_not_blamed_on_the_operators_typing`, the second found by
this branch's own review after the first was fixed. Reproduce with
`uv run pytest tests/test_cli.py tests/test_registry_read.py` and
`uv run pytest tests/test_cli.py tests/test_cli_interactions.py`; the first confirmed pre-existing on unmodified
`main`. The fix is one shared `conftest.py` fixture that TRUNCATEs **inside the test's transaction**, which the
`conn` fixture then rolls back, so no other module's committed state is disturbed — and whose teardown checks
`pg_xact_status()` of its own wipe rather than asserting that in prose.

⇒ *The rule: **prose that has failed nine times is not going to work on the tenth.** Every rewrite of that
comment was a correct diagnosis with no mechanism attached — which is the notice-channel round's lesson
("a comment in one module is not a channel") applied to a document instead of to a module. And: **a test that
asserts a precondition it did not establish passes for a reason it does not state**, which the suite cannot
distinguish from passing for the right one.*

**⇒ THE WATERSHED ROUND ✅ DONE (2026-09-03) — issue #176, `db/054`, no projection changed.**
Full account: PROJECT-NOTES § "The watershed round". **Read the numbers there, not here.** `db/053` changed what
`ingest_run`'s two stamps MEAN and left a reader nothing to tell the two meanings apart except a clock:
`format_run_duration` compared `started_at` against **when db/053 was applied on that database**. That asks
**when** a row was written; the question is **which code** wrote it, and nothing on the row recorded that — so
an older client against a migrated database cleared both the CHECK and the watershed and published a
two-second run as `0.0s`, which is issue #159's own failure mode one round after it was fixed, and a correctly
**backdated** new row (`open_run` dates a run from the orchestrator's first line, before the run row exists)
was refused although both its stamps were right. `db/054` adds `duration_measured boolean NOT NULL DEFAULT
false`, set by `provenance.finish_run` and nothing else — **in the same UPDATE that writes `finished_at`**,
because the flag's claim is about BOTH stamps and `DEFAULT false` governs only INSERTs, so a flag set at INSERT
let a crashed run finished by hand publish a runtime it never measured (found in review). The refusal stopped
naming a migration (`pre-db/053` → `unmeasured`) and `db.migration_applied_at` went with its only caller. **No
row was backfilled** — the inference the column removes would have become a stored fact indistinguishable from
a measured one, and every writer's next ingest records a real duration instead. The loaded-release block
**degrades rather than aborting** on an unmigrated database: it is the FIRST of `status`' six blocks, so the
guard that replaced a traceback with a sentence was still costing the other five until review caught it.
Reproduced verbatim from the issue before and after, end-to-end on a database built from nothing.

⇒ *The rule: **a timestamp cannot answer a question about code provenance** — make the row say what it is. And
its corollary, which is why no backfill: **a wrong answer that is COMPUTED can be corrected by the next round;
written into a column it becomes a fact nobody can tell from a measured one.** And, found on the way past:
`migration_guard.py`'s docstring hand-listed "ALL FIVE CALLERS" and there were already six — **the hand-listed
tally, in the module whose subject is diagnoses that assert what they have not confirmed**, replaced by a
`grep` that cannot go stale, exactly as `db/053` did to `db/025`'s view comment. And: **a reading identical on
both versions is not evidence** — the script written to prove the three re-issued catalog comments verbatim
reported all three unchanged, because it scanned to the first `;` and `db/053`'s comment contains one inside
its string literal.*

**⇒ THE TOOLS-CHANNEL ROUND ✅ DONE (2026-10-23) — issue #179, no migration.**
Full account: PROJECT-NOTES § "The tools-channel round". Three `tools/` scripts opened a bare
`psycopg.connect` (no notice handler) and no tool configured logging (INFO-level NOTICEs dropped). They now
connect through `db.connect`, every tool entry point calls the new `server_messages.configure_logging` —
also `cli.main`'s, so the log format has one home — and a source scan fails on either regression.

**⇒ THE MEASURED-FLOOR ROUND ✅ DONE (2026-10-29) — issue #182, `db/055` + `db/056`.**
Full account: PROJECT-NOTES § "The measured-floor round". `db/054`'s no-backfill rule for `duration_measured`
was prose only; a trigger floor now refuses an INSERT claiming a measurement, a written `finished_at` returning
to NULL (`db/056`, closing the two-statement backfill the PR #184 review found), a `false → true` flip anywhere
but the UPDATE writing the run's first `finished_at` (`finish_run`), and any change to the flag or either stamp
once true.

**⇒ THE SPL FOLLOW-UPS ROUND ✅ DONE (2026-10-29) — issues #163, #165, #166, #168, #171, no migration.**
Full account: PROJECT-NOTES § "The SPL follow-ups round". The release walker refuses an oversized member before
decompressing it. The tools walk the shipped reader and read the shipped classCode set. The census emits each
part as it finishes. The frozen SPL types copy their mappings, and the matcher refuses a suppression term folding
onto a name. The openFDA arm counts absent vs blank records and labels keyed on a document id. `spl_match.py`'s
suppression half moved to `spl_suppress.py` (524 → 359 by the move, off #177's ledger). #164, #169, #170 stay open on their
own triggers; the PR's review added #186, #187, #188.

**⇒ THE questions.py SPLIT ✅ DONE (2026-10-30) — issue #151, the first module of #177, no migration.** Full
account: PROJECT-NOTES § "The questions.py split". The 18 `_GAP_SOURCES` specs moved verbatim into two
vocabulary modules split at slice 5c (`gap_sources_registry.py`, `gap_sources_interactions.py`). `questions.py`
merges them and is still the only writer; it went 797 → 230 and is off the ledger. #177 keeps five modules.

**⇒ THE fda_cyp.py SPLIT ✅ DONE (2026-10-30) — the second module of #177, no migration.** Full account:
PROJECT-NOTES § "The fda_cyp.py split". The cell grammar (`ROLE_COLUMNS`, the pathway vocabulary, marker
splitting, `parse_cell`) moved verbatim to `ingest/fda_cyp_cell.py`. The page/table half stayed. 707 → 395,
off the ledger. #177 keeps four modules: `fda_cyp_run.py` 622, `signing.py` 605, `curation.py` 555,
`release_verification.py` 540.

**⇒ THE fda_cyp_run.py SPLIT ✅ DONE (2026-10-30) — the third module of #177, no migration.** Full account:
PROJECT-NOTES § "The fda_cyp_run.py split". The pure per-tuple decisions (`_classify` and its vocabulary,
`_footnote_text`, `source_code`, `class_name`, `_fold_by_lower`) moved verbatim to
`ingest/fda_cyp_disposition.py`. The writer stayed. 622 → 407, off the ledger. #177 keeps three modules:
`signing.py` 605, `curation.py` 555, `release_verification.py` 540.

**⇒ THE signing.py AND release_verification.py SPLITS ✅ DONE (2026-10-30) — the fourth and fifth modules of
#177, no migration.** Full account: PROJECT-NOTES § "The signing.py and release_verification.py splits".
`signing.py`'s frozen context vocabulary (field lists, natural-key columns, `context_target_kind` and the two context predicates) moved
to `signing_contexts.py` (605 → 394). `release_verification.py`'s signature half moved to `release_signature.py`
(540 → 369). They had to go together because the renamed callers pushed the second file over its ratchet
ceiling. #177 keeps one module: `curation.py` 555.

**⇒ THE curation.py SPLIT ✅ DONE (2026-10-31) — the last module of #177, closes #89, no migration.**
Full account: PROJECT-NOTES § "The curation.py split". `curation.py` 555 → 413: the class-grain detector
counts (`ClassGrainCounts`, the three view names, `_rule_count_sql`, `class_grain_counts`) moved verbatim to
`class_grain_read.py` (162). **No module is over rule 4's cap any more**, so `tests/test_module_size_cap.py`'s
`OVER_CAP_TODAY` ledger is deleted and the sweep is strict.

**⇒ THE NEGATIVE-COUNT REFUSAL ✅ DONE (2026-11-05) — closes #187, no migration.** Full account: PROJECT-NOTES
§ "The negative-count refusal". `Corpus`, `SplSummary` and `ScanResult` refuse a negative count (fields and
mapping values) through one shared `ingest/counts.py`, so a −1 and a +1 can no longer satisfy a reconciliation.
The PR's review added #195: the same audit for the non-SPL summary types (e.g. `DrugCentralSummary`).

**⇒ THE SPL CENSUS AND Version ROUND ✅ DONE (2026-11-06) — closes #188 and #170, no migration.** Full
account: PROJECT-NOTES § "The SPL census and Version round". The skip census now keeps each part's class codes,
and rewrites `--json` after every part, so a crash keeps the evidence (#188). SPL's `<versionNumber>` is one
three-state `Version` in the new `ingest/spl_version.py`, read by one function that both the ingest and the
census call (#170). The spike's leftover version-0 tie-break bug is fixed too.

**⇒ THE NEGATIVE-COUNT AUDIT ✅ DONE (2026-11-06) — closes #195, no migration.** Full account: PROJECT-NOTES
§ "The negative-count audit". Every `__post_init__` in `src/` was read; only `DrugCentralSummary` and
`NextWordProfile` reconcile sums of counts, and both now refuse a negative one through `ingest/counts.py`.
The PR #197 review extended the guard to the four `tools/` types that reconcile sums, and made `Version`
treat a negative or non-ASCII-digit `<versionNumber>` as JUNK. Full account: PROJECT-NOTES § "The PR #197
review round".

**⇒ THE SPL RUN CENSUS ✅ DONE (2026-11-06) — closes #186, `db/057`.** Full account: PROJECT-NOTES § "The SPL
run census". #163's absent/blank/id-keyed counts, which must never refuse a run, are now stored once per run in
`spl_run_census`. It is history keyed by `ingest_run`, not cleared by the per-source rebuild, so the next release
can be compared with the last one. #186's second option (route id-keyed labels as `unresolved`) was NOT taken. **Follow-up #199 ✅ DONE
(same day):** `drugref status`'s seventh block prints the newest two censuses with ratios — PROJECT-NOTES § "The
SPL census reader".

**What this slice still does NOT answer**, exactly as the design spec §8 left it: the class grain (#155,
#102), the potency band, the word-order gap, and salt-grain resolution (#67).

Two candidate sources
were licence-checked during 5c.2 and measured on 2026-08-13 — full account: PROJECT-NOTES § "The 5c.3 source
evaluation". **Its missing potency vocabulary was 5c.2g's job, and it landed.**

**⇒ THE SOURCE MEASUREMENT ROUND ✅ DONE (2026-08-24) — no migration, no ingest.**
The suite total lives once in PROJECT-NOTES § "How to run / test"; it is not restated here
([#146](https://github.com/cairn-ehr/drugref/issues/146)).
[Measurement record](superpowers/specs/2026-08-24-drugref-slice-5c3-spl-mining-measurement.md); full account
and every figure: PROJECT-NOTES § "The 5c.3 SPL measurement round". **Read the numbers there, not here.**
Three brainstorm decisions scope the slice: it produces **both** drug × class rules and drug × drug exemplars,
kept separate with shared provenance; extraction is **deterministic entity recognition with NO relation
extraction**; and the corpus is measured in full, never sampled. Four findings the design round inherits:

- **The corpus changed.** openFDA's bulk labels carry the same section under an explicit **CC0 1.0**
  dedication at **1.73 GB** with `drug_interactions` **pre-split** and an `openfda.unii` bridge — against
  DailyMed's 18 GB, its LOINC splitting, and NLM's explicit *"cannot guarantee the copyright status"*. Both
  were taken, DailyMed as the cross-check.
- **Rule 6 is NOT settled and is [#154](https://github.com/cairn-ehr/drugref/issues/154)** — a posture call
  for the owner. Derived facts and citations are clear under either reading; **verbatim prose is not**, and
  the recommendation is to reference rather than bundle it.
- **The potency band is PAIR-scoped, not class-scoped, and affects a quarter of all wordings** — which
  retires two of [#102](https://github.com/cairn-ehr/drugref/issues/102)'s four options. FDA's own footnote 20
  names tizanidine while banding ciprofloxacin *moderate*, so the label and the table never disagreed.
- **The pair yield justifies the slice on its own**: **20,554** distinct candidate pairs, **18,107 (88.1%)
  novel** — nearly 3× the 7,501 at 91% that justified DrugCentral. That is the *suppression* variant, the one
  whose exclusions were each measured; the round's first pass published a range whose low end deleted
  `lithium`, the corpus's most-matched moiety. The class half is where every unsolved problem lives (#155).

**⇒ THE DESIGN ROUND ✅ DONE (2026-08-24) — the spec, on which the round above built.**
[Design spec](superpowers/specs/2026-08-24-drugref-slice-5c3-spl-ddi-ingest-design.md), resting on
[the subject-recovery measurement](superpowers/specs/2026-08-24-drugref-slice-5c3-subject-recovery-measurement.md).
Full account and every figure: PROJECT-NOTES § "The 5c.3 subject-recovery round and the design spec".
**Four owner decisions scope it**, and the design round that implements it should not re-open them:

- **[#154](https://github.com/cairn-ehr/drugref/issues/154) is ANSWERED — bundle a QUOTED WINDOW only**,
  neither reference-only nor the full prose. The rule is measured: ±60 chars around the first occurrence of
  each distinct moiety, in document order, capped at **25% of the section's characters** — 20.4% of a
  section stored on average. **A per-occurrence window would store 82.7% (sentence) or 89.0% (±120 chars)**,
  which is the section reassembled, so the cap is a schema constraint and not a convention.
- **Drug × drug only.** The class half is its own slice: 32.3% of class occurrences name an empty class,
  MED-RT's PK axis is 97.2% empty (#155), and cross-source class identity is unsolved.
- **Structural subject routes only** — `openfda.unii` plus DailyMed's `activeIngredient` block, with the
  subject taken as the **moiety where it resolves and the salt only where it does not** (one rule,
  `subject_uniis`). The rank-0 name heuristic from `spl_product_data_elements` reaches 99.9% of wordings and
  is **genuinely wrong 6.2%** of the time, so it does not ship; its 6,317-label overlap with route 2 is kept
  as a **calibration set** (its producer code is owed — #158).
- **The counterweight was quoted in the wrong unit and was UNDERSTATED**: 41,056 labels (60%) is 15,345
  wordings (**56.0%**), and 14,455 of those labels were redundant reprints. Recovery via DailyMed adds
  **8,704 pairs (+42.3%), 7,853 novel (90.2%)** — still bigger on its own than DrugCentral's whole slice.
  ⇒ **Total: at least 29,258 candidate pairs, 25,960 (88.7%) novel.** Every pair figure is a FLOOR: the probe
  never scanned the 14,455 redundant labels, whose subjects are their own, and 200 labels carrying a UNII
  drugref lacks were filed as keyed.
- **⇒ THE ROUND'S OWN DELTA WAS MEASURED WITH A LOOSER RULE THAN ITS BASELINE**, found in the review of its
  PR and corrected here: blending the salt UNII into the recovered subject set doubled a salt product's pairs
  and published **31,618** where the exclusive rule gives **29,258**. The subject rule and the pair rule each
  now live in exactly one function that both arms call.

**The evaluation moved one source and killed the other's data:**

- **OnSIDES's DATA is not a DDI source and must stop being listed as one.** Its schema has no second-drug
  column; the unit is one label × one MedDRA term. Across all **6,928,666** rows, **one** interaction-flavoured
  MedDRA term exists (`Interaction with alcohol`, 13 rows). Warnings and Precautions *is* parsed (1.2M rows) —
  the section 5c.2 hoped for — but what the model extracts from it is adverse effects, because that is what it
  was trained to extract. **The METHOD is still the precedent this slice is named for** (MIT, reusable: label
  fetch, LOINC section split, annotate/train/threshold, RxNorm bridge).
- **The material is SPL section `34073-7` DRUG INTERACTIONS, which OnSIDES does not read** — its US pipeline
  enumerates seven section codes and 34073-7 is not among them. Verified on a live DailyMed label: tizanidine's
  section 7 states drugref's own shipped ONC entry in 690 characters, **and qualifies it by potency band**
  (*strong* CYP1A2 inhibitors contraindicated, *moderate or weak* "avoid"). MED-RT's
  `Cytochrome P450 1A2 Inhibitors [MoA]` is one undifferentiated class, so **the design round must decide what
  the schema does with a potency band** — carry it, or drop it and accept over-warning. It cannot ignore it.
- **DrugCentral is a genuine candidate second source (`source = 'DRUGCENTRAL'`, the shape 5c.2 built for a
  second authority), and its rule-6 question is ANSWERED.** Measured: **7,621** pairs, **7,000 (91.9%) with both
  endpoints keyable against drugref's registry today** (**re-measured 2026-08-23: 6,991, 91.7%** — the round
  below), 6,973 moiety × moiety — the grain the moiety rule
  already handles. **Every row cites one of three references, and they were read rather than inferred from
  DrugCentral's own CC BY-SA: 7,571 come from the VHA's NDF-RT (US federal, clean, and MED-RT's predecessor);
  13 from Stockley's Drug Interactions (a copyrighted book) and 37 from Lexicomp (commercial) — both OUT.
  Bundle `ddi_ref_id = 2` only**, which costs nothing measurable because those same 50 rows are the ones whose
  class-named endpoints do not resolve anyway.
- **And it is not a restatement of what drugref already has: of 6,941 resolvable moiety pairs, drugref holds
  604 (8.7%) via MED-RT and 6,337 are NEW** — **re-measured 2026-08-23 as 7,501 / 635 / 6,866** once endpoints
  resolve on structure rather than on spelling. Same authority, different extraction — drugref reads MED-RT's
  class-level rules, DrugCentral carries NDF-RT's drug-level assertions. **That 91%-new figure is what justifies
  a slice.** Two costs stand: the only published dump is dated **2023-11-01** (a floor that does not refresh),
  and it does **not** close the QT gap ([issue 93](https://github.com/cairn-ehr/drugref/issues/93) — number
  written without a `#` here, per the standing hygiene rule, because it sits next to "close") — it names
  high- and moderate-risk `... QT Prolonging Agents` classes in 2 rows and defines them nowhere (`pharma_class`
  contains `QT` zero times). **The exact class strings were not recorded verbatim and the two files that quoted
  them disagreed on token order; re-read them off the dump before using either — PROJECT-NOTES § "The 5c.3
  source evaluation".** **⇒ Read and transcribed 2026-08-23: `High Risk QT Prolonging Agents` and
  `Moderate Risk QT Prolonging Agents` — and all three QT rows are `ddi_ref_id = 3`, so they already sit
  outside the half rule 6 permits.**
- **⇒ THIS EVALUATION IS NOW DISCHARGED: the ingest shipped as `db/049` on 2026-08-23**, after a re-measurement
  round rebuilt the figures above from the dump. Read them off "The DrugCentral ddi ingest" below rather than
  from this bullet — the cascade that resolves endpoints on structure rather than spelling moved the pair count
  from 6,941 to **7,501** and the new-pair count from 6,337 to **6,866**, and the two figures in this bullet
  that did not reproduce are corrected where they are quoted, not here.

**2026-08-16 source follow-up:** the
[FDA interaction and toxicity source spike](superpowers/specs/2026-08-16-drugref-fda-interaction-and-toxicity-source-spike.md)
found the potency source this design was missing. FDA's public-domain CYP/transporter
table defines strong/moderate/weak roles and should land as `FDA-CYP` PK classes
**before** SPL mining; it is classification membership, never a licence to manufacture
DDI pairs. The same spike clears DICTrank, DIRIL's narrow FDA-authored projection and
DILIrank for a later **non-firing toxicity evidence projection**, and rejects
DrugCentral `omop_relationship` for bundling because its live rows cannot distinguish
pre-2012 OMOP content from later label curation. This does not change the immediate
order: DrugCentral's clean `ddi_ref_id = 2` subset was the next cheap content slice, and **it shipped on
2026-08-23 as `db/049`** — see "The DrugCentral ddi ingest" below.

##### 5c.4 — signing ✅ DONE
Spec: [slice-5c.4 signing](superpowers/specs/2026-08-09-drugref-slice-5c4-signing-design.md); published record:
[signing the curated overlay](https://docs.drugref.org/decisions/signing-the-curated-overlay/). **`db/030`**: six
tables (`signing_key`, `signing_key_status_kind`, `assertion_signature`, `signature_target_kind`,
`release_manifest`, `release_manifest_entry`), `forbid_any_rewrite`, and a trailing `signature_status` column
appended to both 5c.1 read views by `CREATE OR REPLACE`. **Two layers**: curator-held Ed25519 keys signing one
row's canonical payload, and an institutional key signing a per-release **content manifest** that enumerates
every live curated assertion — so verification is bidirectional and catches **omission** (`dropped`) as well as
`added` and `altered`. **Revocation is data, not branches**: `rotated`/`retired` are time-scoped (prior
signatures survive), `compromised` is blanket. `cli.py` was split first (508 → 347 lines) into `cli.py` +
`cli_chain.py`, then `cli_signing.py` + `cli_signing_release.py`. Suite **969 → 1260 → 1297**, the last step being
the **five-reviewer round on PR [#84](https://github.com/cairn-ehr/drugref/pull/84)** (merged 2026-08-10), which found
four defects four earlier rounds had not — two of them *measured*: deleting the release layer's Ed25519 check outright
left the suite green, and `drugref keys revoke --status active` undid a `compromised` revocation. `db/030`'s payload
format and every committed vector came through it **unchanged**. Full account: PROJECT-NOTES § "Slice 5c.4", which
leads with that round. **`db/030` is MERGED and therefore FROZEN** — corrections need a new `db/NNN`. That wave also
pushed `signing.py` to 582 lines and `release_verification.py` to 532, breaching rule 4 and lodged as
[#89](https://github.com/cairn-ehr/drugref/issues/89) rather than split inside a security-fix diff.

**Measured on a fresh `drugref_5c4`** built from the same real releases (2026-08-10, chain wall-clock **132.96 s**,
per-leg breakdown recorded for [#81](https://github.com/cairn-ehr/drugref/issues/81)): **every count that must not
move held exactly** — `ddi_candidate_pair` **21,664** · `substance_moiety` **19,438** · `open_question` **21,842** ·
`gap_uncurated_interaction_rule` **595** · `gap_uncurated_condition_contradiction` **168**. This slice adds no
projection and no gap kind, so none of them had licence to move. The filtered `curated_ddi_pair` hot path runs at
**~1.4 ms** with the new signature join executing against a populated, signed overlay (~1.3 ms empty), against
5c.1's recorded 2.5 ms — no regression. Full account: PROJECT-NOTES § "Slice 5c.4".

**What it deliberately does not do**: close [issue 2](https://github.com/cairn-ehr/drugref/issues/2) (a superuser
can still drop the append-only triggers), gate any read on a signature, define an enrolment protocol or trust root
beyond "an operator registered it", or interpret N-of-M counter-signatures.

**Separately: #52** (a projection defect — the row carries no `concept_ui`), **#55** (a read-path split on the
projection tier), **#67** (salt↔base strength equivalence: a factor per `(salt, base)` pair, a different data shape
entirely, and blocked on there being an authoritative source at all).

##### 5c.5 — pregnancy & lactation populations 🔬 SPIKED, NOT DESIGNED (2026-08-16)
Recorded here one session late: PR [#127](https://github.com/cairn-ehr/drugref/pull/127) landed a measured
source spike ([design](superpowers/specs/2026-08-16-drugref-pregnancy-and-lactation-source-spike.md) ·
[results](superpowers/specs/2026-08-16-drugref-pregnancy-and-lactation-source-spike-results.md)) that updated
none of these three documents. Full account: PROJECT-NOTES § "Two further source spikes".

- **MED-RT is the candidate floor** and drugref already holds it: 549 direct pregnancy rules (`D011247`), 66
  lactation (`D007774`), plus five smaller trimester/ectopic conditions.
- **Three new sources measured and marked "design next", all NON-FIRING**: LactMed (1,940 evidence records,
  1,702 moieties resolved, **1,679 outside the MED-RT lactation floor** — so the floor is thin, and that is
  the case for the slice), AEMPS CIMA (20,422 authorised Spanish products, segmented SmPCs, change API), ANSM
  BDPM (15,857 French specialties, server-rendered RCP with stable 4.3/4.6 anchors).
- **"Design next" does NOT approve normalization or any write to `curated_condition`**, and **a clinician
  review is a gate that has not happened** — the results doc ships a 23-row worklist asking a human to verify
  extraction boundaries, product scope, and whether normalization would be unsafe.
- **The sources have unlike grains** (active-substance review vs Spanish product section vs French product
  section) **and must not be collapsed into one moiety recommendation.** The next round designs a rebuildable
  non-firing projection plus an open-question bridge; clinician-signed promotion stays separate.

**DDInter is removed from the source ladder, not deferred.** It is **CC BY-NC-SA** — non-commercial, therefore not
AGPL-3.0-compatible and not bundleable under rule 6. The old wording ("DDInter *if its licence confirms*") predated the
check; the check has been done and the answer is no. It may only ever attach as a node-local, separately-licensed
plug-in, like every other encumbered source.

### Class profiles ✅ BUILT AND MEASURED (2026-11-07) — `db/058`–`db/065`, on `drugref_profiles`
[Design](superpowers/specs/2026-11-07-drugref-class-profiles-design.md) ·
[Plan](superpowers/plans/2026-11-07-drugref-class-profiles.md) ·
[What it measured](superpowers/specs/2026-11-07-drugref-class-profiles-results.md); full account: PROJECT-NOTES
§ "The class-profiles round". **Read the numbers there, not here.**

What a drug class has (asserted, passed down; or observed over ≥ 75% of its direct members, never inherited),
each member's standing against it, what is peculiar to a member, and `drugref profile class|drug|rule`. A
member with nothing recorded is **not confirmed** — never "safe" — and becomes gap kind 19 on the worklist.

- **Measured, with two findings filed rather than tuned**:
  [#202](https://github.com/cairn-ehr/drugref/issues/202) (a single-class read costs the whole view) and
  [#203](https://github.com/cairn-ehr/drugref/issues/203) (the worklist's composition: one near-universal
  object dominates, MED-RT catch-all classes raise questions). The final review's `db/062` fixed a PK-ancestor
  leak in `class_property.asserted_by` and with it removed #202's dominant cost; **`db/065` (2026-11-08) fixed
  the structural point** — a one-class read now filters every member scan (51 ms, was 748 ms) — and added
  `class_subclass_only_property` ([#209](https://github.com/cairn-ehr/drugref/issues/209)), so what a
  subclass-only drug inherits is SQL, not only Python. Both CLOSED by PR #211.
- **Filed by the final review**: [#204](https://github.com/cairn-ehr/drugref/issues/204) — interaction
  rulings change the class-profile views but never the prescribing-alert path. **Built 2026-12-23
  (`db/108`).**
- **Filed by the pre-merge review** (which also added `db/063`: one orientation per drug pair, no
  self-pairs): [#206](https://github.com/cairn-ehr/drugref/issues/206) — the observed denominator counts an
  interaction partner that is itself a member; [#207](https://github.com/cairn-ehr/drugref/issues/207) — a
  ruling's `--question` is not checked against the ruling's own key (all curated writers). **Both FIXED by the
  follow-up round** (`db/064`'s eligible denominator; one shared question guard), which also shows what a
  subclass-only drug inherits on the parent's profile (spec §4) and adds a names check to the census.
  Rows written before that guard are audited by `tools.citation_census`
  ([#210](https://github.com/cairn-ehr/drugref/issues/210), report only; CLOSED by PR #212): 0 findings on `drugref_profiles`.
- **Still owed**: the clinician read of the three spot checks (beta blockers, ACE inhibitors, SSRIs) pasted
  in the results record §5.
- **Now fed (2026-11-08)** by SPL class-mention extraction (§ "5c.3 — SPL/DailyMed mining", its class half, `db/066`):
  a class profile gains "What labels say about this class" — machine-read label statements with their advice
  level, always marked as label evidence and never as a confirmed property. Condition class properties are still
  observed until a curator confirms them.

### Allergy groups ✅ BUILT AND MEASURED (2026-11-09) — `db/067`–`db/069`, on `drugref_allergy`
[Design](superpowers/specs/2026-11-08-drugref-allergy-groups-design.md) ·
[What it measured](superpowers/specs/2026-11-09-drugref-allergy-groups-results.md); full account: PROJECT-NOTES
§ "The allergy-groups round". **Read the numbers there, not here.**

A MeSH-seeded penicillin allergy group behind a reviewed allow-list, and `drugref.allergy_check(prescribed,
allergen)` (`match` / `no-match` / `unplaced`, with the path). Unblocks cairn-ehr's allergy slice. Cefalexin
(case c) answers `no-match`: a `no-match` is never "safe" for cross-reactivity.

- **Follow-ups**: (1) case (c) cross-reactivity at the **R1 side-chain** grain, as curated, cited groups rather
  than a blanket penicillin-cephalosporin rule; (2) **a reviewer for the allow-list**, so the `structural-seed`
  label can come off; (3) **MED-RT `has_SC` ingestion** (used only as a recall cross-check here), which first
  needs [#223](https://github.com/cairn-ehr/drugref/issues/223) (the registry lacks MED-RT's RxCUIs for
  ampicillin, amoxicillin, nafcillin sodium and Penicillin); (4) more groups (each needs an allow-list entry).
  Deferred minors of the round: [#224](https://github.com/cairn-ehr/drugref/issues/224).

### US label spellings (#213) ✅ BUILT AND MEASURED (2026-11-10) — no migration, on `drugref_usnames`
The SPL drug pass also matches each moiety by its UNII official names (*rifampin*, *acetaminophen*, *glyburide*,
*albuterol*), with a measured four-name exclusion list. Drug × drug pairs 29,952 → 30,624, novel 26,598 → 27,194;
the pair floors were restated. Decision record: `docs-site/docs/decisions/us-label-spellings.md`; figures and traps:
PROJECT-NOTES § "The US-label-spellings round". **Follow-ups**: [#226](https://github.com/cairn-ehr/drugref/issues/226) (FDA-CYP and onchigh resolve by
display name and may have the same INN/USAN gap; **done** 2026-11-14, below);
#216 (split `spl_run.py`, then at the cap; **done** by the SPL split, 2026-11-14).

### Searchable moiety names (#231, #230) ✅ BUILT AND MEASURED (2026-11-14) — `db/070`, on `drugref_names`
`drugref.moiety_name` (view: display names plus the stored UNII official names in `moiety_official_name`) is what
Cairn's allergy pick searches (cairn-ehr/cairn-ehr#1065). `drugref ingest moiety-names` stores 1,630 names, the same
set the SPL drug pass adopts as keys, so *acetaminophen*, *cefalexin*, *rifampin*, *glyburide* and *albuterol* now
find their moieties. #230 is fixed with it: a name of a UNII two moieties claim is dropped as ambiguous.
**BAN/AAN names ✅ BUILT AND MEASURED (2026-11-14) — `db/071`, on `drugref_synonyms`.** UNII carries *adrenaline*,
*lignocaine*, *frusemide*, *amoxycillin* only as noisy `cn` rows, so the owner chose MeSH preferred-concept entry
terms (public domain, already on disk), search-only, keeping every moiety a name points to (research: the #231
comment of that date). `drugref ingest mesh-synonyms` stores 18,692 terms in `moiety_mesh_synonym`, linked by each
preferred concept's own UNII; the view shows 10,700 new `mesh_synonym` names on 5,348 moieties, and none points at
two moieties. All four names above now find their moiety. Owner (2026-11-14): the ~1,800 long chemical names stay
unfiltered for now, and the 13 salt/base cross-matches (#67) stay. PROJECT-NOTES § "The moiety-names round" and §
"The MeSH-synonyms round".

### SPL split (#216, #218) ✅ DONE (2026-11-14) — no migration
Rule 4 for the three SPL modules at the cap: `spl_advice_scope.py`, `spl_rows.py` and `spl_census.py` split out
(verbatim moves), so `spl_run.py` has room for #228 / #229 / #215. The advice reader's scope is computed once per
wording (class-pass loop 237 s → 76 s on the 2026-08 corpus, readings identical), and #218's latent negation
mask is closed. PROJECT-NOTES § "The SPL split".

### SPL census widening (#215, #228, #229) ✅ DONE (2026-11-14) — `db/072`
The class-pass drop counts (#215) and the UNII official-name adoption counts (#229) were only printed; `db/072`
stores them per run in `spl_run_census` beside #163's (NULL = not measured), and `SplSummary` carries the adoption
counts. The run's `source_checksum` now also covers the UNII_Names file and the two shipped SPL lists (#228).
`drugref status` prints the new columns (**#235**, PR #237). PROJECT-NOTES § "The SPL census widening".

### Worklist priority rank (#217) ✅ DONE (2026-11-14) — `db/073`
`open_question.priority_rank` is derived from an optional per-kind `rank_sql`, and `question_worklist` sorts by it
within a kind, after the cheapest unchecked tier. Unconfirmed label class statements on the same tier now list
contraindicated first, monitor last (design §6.4). No surface lists the worklist yet; a GUI or CLI listing is
future work (no longer gated: #204 was built 2026-12-23). PROJECT-NOTES § "The worklist
priority rank".

### FDA-CYP official names (#226) ✅ DONE (2026-11-14) — no migration, on `drugref_fdacyp226`
FDA-CYP now resolves by display name **or** stored UNII official name, so *rifampin* and *glyburide* resolve (unresolved
16 cells / 8 substances → 6 / 6). onchigh resolves by UNII and needed nothing. The gate's USAN→INN crosswalk cannot use
official names (wrong direction); measuring UNII's `[INN]` rows instead found **625 moieties whose `INN` claim is not
the INN** (416 USAN spellings, the rest hydrate forms or radionuclide notation) — **#239**, owner design call.
PROJECT-NOTES § "The FDA-CYP official-names round".

### FDA-CYP pinned column headings and role-keyed questions (#134) ✅ DONE (2026-11-14) — `db/074`
The ten role-column headings are pinned beside `ROLE_COLUMNS` (`fda_cyp_cell.ROLE_COLUMN_HEADINGS`), and the parser
raises if one is reworded or out of place, so an FDA rewording or a heading/position mismatch stops the ingest. The
withheld-cell question key now carries a frozen per-role label (`ROLE_QUESTION_KEYS`), not FDA's printed heading, so
question identity survives an accepted rewording. The labels equal the 2026-05-29 headings, so no existing
question_uuid changed (measured: 55 of 55 identical). PROJECT-NOTES § "The FDA-CYP pinned-headings round".

### FDA-CYP ambiguous names and the resolution floor (#132, #135) ✅ DONE (2026-11-14) — `db/075`–`db/076`
A name two or more moieties share is now `ambiguous_substance`, stored with its claimants
(`candidate_moiety_uuids`), and its question says so instead of "no name matches" (question_uuid unchanged). A
re-ingest whose resolved share falls below half the stored run's share is refused before any run row exists, unless
`--allow-resolution-drop` is passed. Real page: 0 ambiguous names, 55 of 55 questions keep their UUIDs. `db/076`
enforces the claimant rule in the database. Follow-up #243 is done (next entry). PROJECT-NOTES § "The FDA-CYP
resolution round".

### FDA-CYP official-names guard (#243) ✅ DONE (2026-11-15) — no migration
An FDA-CYP ingest on a registry that has display names but no UNII official names (a database built without `ingest
moiety-names`) is refused before any run row; `--allow-resolution-drop` overrides it. This catches the first ingest,
which the #135 floor cannot. Real page: 393 → 383 of 419 resolved without official names. PROJECT-NOTES § "The FDA-CYP
official-names guard".

### SPL class hygiene (#214, first part) ✅ DONE (2026-11-15) — `db/077`
Four owner-ruled rules in the class pass: the MED-RT PE axis is not matched (bar `Antacid [PE]`), `Electrolyte [EPC]`
and `Ophthalmic Solutions` are named exclusions, and a class span after `non-` is dropped and counted (it names
the complement group). Run 19: spans 227,990 → 222,683, statements 14,135 → 13,875; drug × drug pairs
unchanged. Filed #245 (turn "non-X" into complement statements) and #246 (class words continuing into a
differently spelled longer class). PROJECT-NOTES § "The class-hygiene round".

### Class-exclusion census (#248, #249) ✅ DONE (2026-11-15) — `db/078`
The SPL ingest counts named class exclusions that match no class row, warns about them, and stores the count in
the census. A rename upstream can no longer silently re-admit false spans or drop antacid advice. A
`NOT VALID` CHECK keeps the class-pass census group whole for every new run and leaves the historical rows
standing. PROJECT-NOTES § "The class-exclusion census". Its group-CHECK tests were split into their own module
afterwards (#251), with the test count unchanged.

### Per-session test database (#153) ✅ DONE (2026-11-15) — no migration
Each pytest session now creates its own `<dbname>_pid<pid>_<token>` database beside the one `DRUGREF_TEST_DSN`
names, migrates it, and drops it at teardown. Before this, the suite dropped the shared schema, so two sessions at once
(parallel review agents, two terminals) failed in ways that looked like real bugs. Two full runs at once are now
green. PROJECT-NOTES § "How to run / test".

### Agent-debt round (#121, #123, part of #224) ✅ DONE (2026-11-15) — no migration
`drugref interactions` now says when a curated grade is missing from its list. Before this, a re-ingest that dropped
the candidate made a judged pair read "no curated grade". A catalogue test now holds #123's severity-sweep boundary.
PROJECT-NOTES § "The standing open-issue ledger".

### Class-orphan narrowing (#255) ✅ DONE (2026-11-16) — `db/079`
`drugref interactions` bannered a class-grain orphan for every drug. `db/079` moves the class rule's member
expansion into a view (`class_rule_member`) and seeds the class walk from the curated overlay too, so the banner
now fires only for drugs the rule concerns (or for everyone, when either side reaches nobody). PROJECT-NOTES § "The standing
open-issue ledger".

### Decision audit (#258) ✅ DONE (2026-11-16) — `db/080`, `db/081`, `db/082`
drugref can now show what information was available when a decision was made (owner ruling on #258). A clinical
decision is anchored on a **release tag**: the `current_release` view names the release the database answers from and
whether it has drifted since, and `drugref interactions` / `status` print that line first. With `DRUGREF_ARCHIVE` set,
every ingest keeps its input files (content-addressed) and `drugref release publish` writes a release record and a
curated export, refusing when any run's files are missing; `drugref audit archive` re-checks them. Each class ruling
records the drugs it reached when written (`db/080`), so the orphan banner warns a drug that left the class, and
`drugref audit class-ruling <id>` shows reach then vs now. PROJECT-NOTES § "The decision audit"; spec
[decision audit](superpowers/specs/2026-11-16-drugref-decision-audit-design.md); docs-site *Design decisions*,
"Release tag as the decision-audit anchor". **#259 built 2026-11-18:** `drugref audit replay --release TAG`
rebuilds a release into an empty database from the archive and reports what did not reproduce (ruling-time reach,
manifest digests); #272 (2026-11-20) put all 14 writers through it end to end. **#270 fixed 2026-11-22:** the
export and the replay carry the reviewer annotations and evidence references, the accounts and profiles behind
them, the public signing keys with their revocation history, and every signature (never credentials or sessions);
since 2026-11-20 a guard test fails on any new curated table the export omits unexplained. **#277 fixed
2026-11-22:** a row a migration seeded is compared with its exported copy (a mismatch is a difference, and so is a
seeded row or a named superseder the export lacks), and a supersession pointer that repoints fewer rows than asked
fails the replay. **#256 fixed 2026-11-23** (class grain): `drugref interactions` warns `CHANGED SINCE REVIEW`
when a class ruling graded an asked pair when made and no longer reaches it (a drug left a class, or a deny cut
a subclass). **#281 and #279 fixed 2026-11-25** (`db/083`; `db/084` refreshes per ruling key): every pair a ruling
key ever graded is recorded, both grains, and a departure banners until a curator acknowledges it
(`drugref curate acknowledge-departure`; `drugref audit departures` lists them). **#287 fixed 2026-11-26**
(`db/086`): the ledger's writers share one lock, so racing commits cannot lose an episode. **#289 fixed
2026-11-26**: `acknowledge` waits at most 30 s for that lock, then names who holds it. **#283 fixed 2026-11-26**
(`db/087`): reviewers acknowledge from the GUI too; the departure rules are SQL functions both callers share.
**#284 fixed 2026-11-26** (`db/088`): acknowledgements are signed by curators (CLI, or a GUI batch), and
`drugref audit departures` names unsigned ones; by owner ruling they are not part of a signed release. The
signature binds which episode of the pair it closes (`episode_ordinal`, PR #296 review), so it cannot be copied
onto a later departure of the same pair.
**#292 fixed 2026-12-18** (owner rulings): an acknowledgement closes only the pairs its drug left (`db/101`), and a
release derived for the GUI covers every class of the ruling or is refused (`db/102`).
**Open follow-ups:** #285 (policy
writes and ingest finishes still run the ~5 s full refresh; rulings are per key since db/084), #275 (the question
bookkeeping and accumulation tables, once they have a writer), #260 (diff-based membership tracking, only if archive
disk use grows), #263 (PBS in an archive, under #25: decide before archives are shared), #265 (drift ignores sources the
release never carried). #293, #295 and #298 done 2026-12-02. #261 and #262 fixed 2026-11-17; #266 (an empty snapshot
read `captured: none`; `db/082` marks every snapshotted ruling) and #268 (an unreadable archive file read "missing" on
Python 3.14) fixed 2026-11-17. Production must be built from nothing with the archive set.

### Drug effects on laboratory values (#294) 🧱 MODEL BUILT (2026-11-27), FIRST INGEST RUN (2026-11-28), READER TUNED, QUOTES (2026-11-29), REVIEW (2026-11-29)
Requested by ReportTriage (laboratory-report triage in the Cairn family): for a substance or class, which analyte
moves, in which direction and in which **role** (causes / makes more dangerous / monitoring protocol / **interferes
with the result**, the fourth added by owner ruling, consumer side ReportTriage#36). **Owner ruling 2026-11-27:**
record label statements with a strength grade and let the consumer filter; curated salience later. Four steps:
(1) source evaluation ✅ [record](superpowers/specs/2026-11-27-drugref-lab-effects-source-evaluation.md),
restated 2026-12-03 on the DailyMed-resolved population (#301, `lab_effect_survey --dsn`; the record's §3.1
addendum: 44,491 labels over 2,311 moieties, test set 67/68, the aspirin miss was the filter);
(2) the model, read view and coverage view ✅ (`db/089`–`db/092`;
[design](superpowers/specs/2026-11-27-drugref-lab-effects-design.md),
[plan](superpowers/plans/2026-11-27-drugref-lab-effects-model.md)): owner ruled 2026-11-27 that statements key to
drugref-owned **analytes** derived from MeSH (no LOINC codes in drugref tables) and a direction, not to MeSH
conditions (INR high has none; AKI misstates trimethoprim), that the role is machine-read and unconfirmed, and
that a curator table carries the exceptions; (3) first ingest from openFDA labels ✅ without quote windows
(owner-scoped; `db/093`, `drugref ingest spl-lab`;
[results](superpowers/specs/2026-11-28-drugref-lab-effects-ingest-results.md): 7,765 statements over 1,656 drugs,
test set 62/68 reproduced, precision sample scored); reader tuning ✅ 2026-11-29 (#304;
[results](superpowers/specs/2026-11-29-drugref-lab-reader-tuning-results.md): fresh sample effect 86%, role 90.9%,
co-medication 90%); quote windows ✅ 2026-11-29 (`db/094`, its own 25% budget trigger, none for a
`drug_interactions` wording; [results](superpowers/specs/2026-11-29-drugref-lab-quote-windows-results.md): 5.8% of
a quoted wording stored, 94.9% of statements cite a quoted span), **next:** the owner's clinical read of the tuned
sample and the builder's calls; (4) review and signing through the
existing reviewer: ✅ 2026-11-29 for the worklist and drug-subject rulings only (owner ruling; no migration;
[design](superpowers/specs/2026-11-29-drugref-lab-effect-review-design.md),
[plan](superpowers/plans/2026-11-29-drugref-lab-effect-review.md)): queue rows, a panel with readings, quoted
evidence and ruling history, one ruling at a time into `curated_lab_effect`, signing under `curated_lab_effect/v1`
(Rust payload byte-identical to the Python vectors); class-subject rulings ✅ 2026-12-01 (`db/095`, a `withdrawn`
verdict, class-only until `db/096`; [design](superpowers/specs/2026-11-30-drugref-lab-effect-class-rulings-design.md),
[plan](superpowers/plans/2026-11-30-drugref-lab-effect-class-rulings.md); PROJECT-NOTES § "Lab effects: class
rulings"): a "Class rulings" screen with the members' label evidence, class `holds` rulings and withdrawals written
with their reach snapshot and signed under `curated_lab_effect/v1`, and #311 (the drug panel lists class rulings
reaching the drug). **Still open in step 4:** unasked special rulings such as biotin interference, and **#321** (a class
`does_not_hold` from the GUI, with a preview naming the members it would give "no effect"; all three parts built
2026-12-20, awaiting the owner's review and merge, below). Sources: openFDA labels (main, all four roles), MED-RT
`CI_with`/PE (role-less seed), LiverTox and DILIrank later for liver tests (public domain). Blocked: MedDRA, so OnSIDES
and SIDER as data.
PROJECT-NOTES § "Drug effects on laboratory values".

### Debt round (#317, #319, part of #302) ✅ DONE (2026-12-01) — no migration
CI now runs the Rust checks and non-ignored tests of `reviewer-domain` and `reviewer-service` on a pinned toolchain,
so the Rust half of the signing-vector contract is checked on every PR. A router-level test holds every
authenticated reviewer-service route to a 401 without a token. Two #302 minors fixed: a `str` question id no longer
makes an unchanged ruling look new, and the miscited-question census covers lab-effect rulings. Left out and filed:
**#324** (live `#[ignore]` tests and `reviewer-app/src-tauri` in CI) and **#326** (the session check and the
handlers' validation, which need a live session to test). PROJECT-NOTES § "Debt round: Rust in CI, router
authentication, two #302 items".

### Debt round 2 (#297, #324 part 1, #326 item 1, more of #302) ✅ DONE (2026-12-01) — no migration
CI now also runs the live (`#[ignore]`) tests of `reviewer-service`, against an empty database migrated in the job.
#297, the race that was thought to block this, had been fixed by PR #316 and is closed. A live router test covers
which session tokens are accepted (unknown, expired, revoked, inactive reviewer: 401; a reviewer on an
administrator route: 403); removing any of those guards used to leave every test green. `drugref audit lab-effects`
lists lab-effect rulings that contradict each other across directions, and two class rulings reaching one drug
are pinned as two rows. **Left:** #324 part 2 (`reviewer-app/src-tauri` in CI); #326 item 2 (the handlers'
`.validate()` calls) was done in Debt round 3 below; #302's last item was built the same day (next entry).
PROJECT-NOTES § "Debt round 2".

### A drug lab-effect ruling can be withdrawn (#302 item 1) ✅ DONE (2026-12-01) — `db/096`, `db/097`
Owner ruling: mis-keyed rulings will happen once several clinicians rule, so a drug ruling is taken back with
`withdrawn`, as a class ruling is. A withdrawn drug ruling states nothing: the label readings it had answered are
listed again and return to the worklist, it carves the drug out of no class ruling, and it counts for no coverage
state. `db/096` widens the CHECK and makes `db/092` rule 1 skip a withdrawn row in one migration; the reviewer app
has "Withdraw this ruling" on each live drug ruling. The final check added `db/097` (a withdrawal carries no onset
or method), refused a second withdrawal on a withdrawn key, and made the app name a class ruling that still states
the effect for the drug. **#302 is closed.** #329 (pin that every reader of live moiety rulings names its verdicts)
was done the next day (next entry). PROJECT-NOTES § "A drug lab-effect ruling can be withdrawn".

### Debt round 3 (#329, #326 item 2, #293 item 1) ✅ DONE (2026-12-02) — no migration, tests only
Three test pins that needed no owner ruling. `tests/test_lab_effect_reader_contract.py` lists every file that reads
`curated_lab_effect` in SQL, Python or Rust, with the verdicts each reader wants; a new reader fails it until it is
added (a live row can be `withdrawn`, which states nothing). A live router test sends one invalid request to every route
that validates and expects the validation's own message; removing a handler's `.validate()` call used to leave every
test green. The class grain of the departures list has a live test with a leaver on each side. **#329, #326 and #293 are
done.** **Left of that group:** #324 part 2 (`reviewer-app/src-tauri` in CI). PROJECT-NOTES § "Debt round 3".

### The service `signing.rs` split (#298, #331) ✅ DONE (2026-12-02) — no migration, no behaviour change
`reviewer-service/src/signing.rs` (1,306 lines) is now four files under the ~500-line cap: `signing.rs` (queue,
challenge, submit), `signing_core.rs` (the helpers shared with acknowledgement signing, and their unit tests),
`signing_keys.rs` (key enrolment) and `live_signing.rs` (the live test). Function bodies moved unchanged and the test
count is the same. `decisions.rs` (650 lines; #331, filed in this round) lost its two live tests to
`live_decisions.rs` the same way, so no file in `reviewer-service/src` is over 500 lines. PROJECT-NOTES § "The
service `signing.rs` split".

### The native `signing.rs` split (#295) ✅ DONE (2026-12-02) — no behaviour change
`reviewer-app/src-tauri/src/signing.rs` (905 lines, the device-side key-custody code) is now `signing.rs` (the Tauri
commands), `signing/vault.rs` (the Stronghold vault and `sign_locally`) and `signing/tests.rs`. The vault is a private
child module, so no other module of the app gained access to it. Function bodies moved unchanged; the same 11 tests
pass. **Left then:** CI did not build this crate; #324 part 2 did that (2026-12-04, below). PROJECT-NOTES § "The
native `signing.rs` split".

### The GUI's unsigned-ack list verifies signatures (#299 option 1) ✅ DONE (2026-12-03) — `db/098`
The reviewer service now checks the Ed25519 mathematics of every registry-`signed` departure ack: one with no
signature that both verifies over its current content and is unobjected is listed as `bad_signature` (copied or
altered). `db/098` moved the registry's per-signature "unobjected" rule into `assertion_signature_registry`, which
`curated_signature_status` now aggregates, so the rule lives once. **Left:** the rulings' pending list (#299 option 2,
done the next day, below). PROJECT-NOTES § "The GUI's unsigned-ack list verifies signatures".

### The rulings' pending list and histories verify signatures (#299 option 2) ✅ DONE (2026-12-04) — no migration
The same check for curated rulings (interaction, condition, drug and class lab effect): a registry-`signed` revision
that no unobjected signature verifies is pending as **Re-sign** and reads "Signature does not verify" in its record
history, so the signing panel offers a new signature. The histories had to change too: they drive that panel. Closes
#299. PROJECT-NOTES § "The rulings' pending list and histories verify signatures".

### CI builds the desktop app's Rust crate (#324 part 2) ✅ DONE (2026-12-04) — no migration
A `reviewer-app` CI job runs fmt, clippy and the 11 tests of `reviewer-app/src-tauri` (the device-side signing
code), on Tauri's Linux libraries and with no npm build (a debug build never embeds the frontend). The toolchain pin
is now workflow-level, shared by both Rust jobs. Closes #324. PROJECT-NOTES § "CI builds the desktop app's Rust
crate".

### Lab effects: reader debt (#307, #308) ✅ DONE (2026-12-05) — no migration, no ingest run
The lab-effect reader names the rule behind every `not_read` (counted in the run summary, not stored), matches
terms one sentence at a time so none spans a sentence end, and no longer reads "patients with ... had <term>" as a
precondition. Also refuses "creatinine phosphokinase" as serum creatinine (found by the measurement). Measured on
the openFDA corpus with no database written: readings 503,425 → 502,242. The lab databases still hold the old
reader's runs. Its review filed #339 (an HTML entity's ";" then still ended a sentence for the DDI readers), #340
(outcome verbs outside the measured list) and #341 (no "decreased platelets" term form); all three are done in round 2
below. PROJECT-NOTES § "Lab effects: reader debt".

### Lab effects: reader debt round 2 (#339, #340, #341) ✅ DONE (2026-12-06) — no migration, no ingest run
The three issues that review filed, each measured on the corpus first. An HTML entity's ";" ends no sentence for any
reader (the DDI class pass does not move: its corpus holds no such entity). The outcome-verb list is measured and
gained `have`, `demonstrated`, `presented`, `sustained`, `are` and `may`: 15 claims about the drug came back into the
read view, and no true precondition moved. `platelet_count_decreased` has a direction-first form without "count"
(1,027 new mentions). Found by the measurement and fixed: a direction word must start at a word start ("following" and
"slowly" were read as "low", "TRISENOX" as "rise": 40 wrong readings). Readings on the openFDA corpus: 502,242 →
503,223, with no database written. Filed #342 (a counting phrase before "patients with" reads as a precondition, about
110 readings hidden), #344 (6 true readings found only through glued text are lost to the word-start rule) and #345
("platelet count falls below N" is not a term form). PROJECT-NOTES § "Lab effects: reader debt round 2".

### Lab effects: counted patients (#342) ✅ DONE (2026-12-06) — no migration, no ingest run
A count of patients with a term ("the percent of patients with hyperkalemia was 18.6% in the irbesartan group") is a
claim about the drug; the reader took "patients with" for a condition the patient brings and hid it. A counting noun
(number, percent, percentage, proportion) before "of patients with" is now a causal cue. Measured on the openFDA
corpus first: 229 readings came back into the read view (the issue estimated 110), 228 of them claims; 12 declined
readings now read `causes`. "N% of patients with pre-existing ..." stays a precondition. Readings stay at 503,223,
with no database written. PROJECT-NOTES § "Lab effects: counted patients".

### Lab effects: glued text (#344) ✅ DONE (2026-12-06) — no migration, no ingest run
The word-start rule lost 6 true readings whose direction word was glued to the word before. The glue is in openFDA's
own text ("RenalElevations of serum creatinine"), so normalisation cannot fix it. A capital right after a lower-case
letter now counts as a word start (case-sensitive, so "TRISENOX" still holds no "rise"). Measured on the openFDA
corpus first: 3 readings came back, none went, nothing else moved (503,223 → 503,226). The other 3 ("mayincrease",
"alkalinephosphataseincreased") carry no mark of a word start and stay a pinned loss. PROJECT-NOTES § "Lab effects:
glued text".

### Lab effects: "below" is not a direction word (#345) ✅ DECIDED (2026-12-06) — no migration, no ingest run
"platelet count falls below N" stays unread, by the owner's decision on a measurement. Adding "below" would bring 346
readings: 188 stopping rules ("discontinue fondaparinux if the platelet count falls below 100,000"), 69
contraindication thresholds, 86 observed effects. Every label with a new `causes` reading already reads
platelets-low another way (thrombocytopenia shares the analyte and direction), so no drug-level statement would
change. A test pins the decision. PROJECT-NOTES § "Lab effects: "below" is not a direction word".

### Lab effects: negation in another bracket (#304) ✅ DONE (2026-12-07) — no migration, no ingest run
The negation rule searched the whole sentence, so one bracketed hedge ("(not associated with NMS)", "(but not
necessarily causally)", "(causality not evaluated)") declined every lab term of a long adverse-reaction list. A
negation whose negation word sits inside a closed bracket that does not hold the term is now set aside; the rule can
only remove declines, never add one. Measured on the openFDA corpus first: 2,086 readings leave `negated` (10,922 →
8,836), 2,084 of them now read `causes`; all 69 distinct negation contexts were read, and each un-declined term is a
reported or observed effect of the drug. Readings stay at 503,226, with no database written. PROJECT-NOTES § "Lab
effects: negation in another bracket".

### Lab effects: a term negated by "non" (#304) ✅ DONE (2026-12-07) — no migration, no ingest run
"Non-Hemorrhagic Adverse Reactions" read as bleeding: `\b` took the hyphen for a word start, so a term matched
inside its own negation. The term finder now drops a match that "non" ("non-", "non ", "non -", "non- ") ends right
before. Measured on the openFDA corpus first: 607 readings go, none came in, none moved; every distinct context was
read and each is a non-mention (caption, event group, "non-neutropenic patients"). 538 of them read `causes`; only 2
wordings lose `bleeding` from the read view, both a cross-reference. Readings 503,226 → 502,619, with no database
written. Also measured and left for later rounds: "potentiates" as a cue (765 `no_rule`), "artificially" as an
interference cue (26; needs a negation guard). PROJECT-NOTES § "Lab effects: a term negated by "non"".

### Lab effects: potentiation is a causal cue (#304) ✅ DONE (2026-12-07) — no migration, no ingest run
"Simvastatin may potentiate the effect of coumarin anticoagulants and increase the INR" and "diuretics may potentiate
hypokalemia" (in a β-agonist's label) were declined: the reader had no cue for the verb. "potentiat…" is now a causal
cue, except in "potentiated by" (mecamylamine: "... by fever, hemorrhage", where the term potentiates the drug).
"artificially" right before the term is now assay interference (oritavancin "artificially prolong PT/INR"), refused
after a denial (dalbavancin "does not artificially"); "there is no reason to believe ..." declines (owner ruling). A
term that is the subject of an active "potentiate" is #352. Measured on the openFDA corpus
first; all 171 distinct "potentiat…" sentences were read: 746 readings `no_rule` → `causes.verb`, 6 INR readings →
`interferes`, nothing else moved role. Readings stay at
502,619, with no database written. PROJECT-NOTES § "Lab effects: potentiation is a causal cue".

### Lab effects: a term that potentiates (#352) ✅ DONE (2026-12-08) — no migration, no ingest run
"Hypokalemia may potentiate the effects of neuromuscular blocking agents" read `causes`: the term is the subject of
the verb, a condition the patient brings. An active "potentiate" after the term in its clause is no longer a causal
cue for it; any other cue in the sentence still counts. Measured on the openFDA corpus first: 0 readings move, so it
is a guard for future labels. Also measured and left: telavancin's INR (residual 5) states its assay artefact in the
previous sentence, out of a sentence-local reader's reach. Definition footnotes (residual 3): owner ruling, they are
not drug effects, and no pattern rule is written (telling a definition from a report needs at least an LLM); a
standing limit of the regex reader. PROJECT-NOTES § "Lab effects: a term that potentiates".

### Lab effects: a co-medication in a heading (#304 item 1) ✅ DONE (2026-12-08) — no migration, no ingest run
"Corticosteroids, ACTH: Intensified electrolyte depletion, particularly hypokalemia, may occur." names its partner in
a heading, with no cue, so no co-medication was read. When no cue names one, a short verb-free heading before the
sentence's first colon now does (at most 6 words outside brackets). The co-medication rules moved to
`spl_lab_comed.py`. Measured with the vocabulary first: 3,172 readings gain a co-medication, none changes, no role
moves; 47 of 50 sampled are right. An unbounded heading (11,703) was rejected: mostly adverse-reaction lead-ins naming
the label's own drug. Left on #304: vocabulary gaps (NSAIDs, ACE inhibitors, digitalis glycosides), long or verb-bearing headings,
partners in the previous sentence. PROJECT-NOTES § "Lab effects: a co-medication in a heading".

### Lab effects: class aliases (#304) ✅ DONE (2026-12-08) — `db/099`, SPL run 22 on `drugref_alias304`
Labels name classes by abbreviation ("NSAIDs", "ACE inhibitors", "ARBs", "SSRIs", "MAOIs", "PPIs") or a spelling no
stored name has ("angiotensin II receptor blockers", "digitalis glycosides"). A hand-kept table of 14 aliases now maps
each to the phrase it spells out, and the alias reaches every class that phrase matches whole (owner's call: the wide
table, shared by the SPL class pass and the lab reader; match form `alias`, `db/099`). It also fixes "serotonin
norepinephrine reuptake inhibitors" being read as the NRI class. The SPL class pass, measured on a real run: class rows
299,374 → 430,491 (the floor restated; the code before this round would have refused on the old one), statements
13,875 → 14,908, worklist 4,565 → 4,966, mention precision 50/50. The lab reader first needed the label's own CLASS
skipped as a co-medication, as its own drug already was ("patients on long-term NSAID treatment" on an NSAID label),
except "other" right before the class after a non-patient cue (widened by the PR #357 review). Harness: 3,219 readings gain a class, 6,544 change partner, 268 lose one; 49 of
50 sampled right, the miss then fixed. Filed **#356**: ACE inhibitors, MAOIs and PPIs reach three classes each, so the
lab reader skips them as ambiguous (owner decision). Filed **#358**: own classes come from any membership (MeSH
`has_PA`: "SSRIs" is never a partner on clomipramine's label); every skip is now counted per class on the SPL_LAB run
line, to rank before ruling. Left on #304: long or verb-bearing headings, partners in the
previous sentence. PROJECT-NOTES § "Lab effects: class aliases"; docs-site record "A drug class is matched by its
label abbreviation too".

### Lab effects: long headings (#304) ✅ DONE (2026-12-09) — no migration, no ingest run
Two heading forms the reader rejected as too long are partner headings: a glued section title ("7 DRUG INTERACTIONS
Drugs that Interfere with Hemostasis (e.g., warfarin, ...):") and a partner list ending in ", and other drugs known
to cause ..." (the sample's row 48, spironolactone). And "renin-angiotensin-aldosterone system inhibitors" no longer
reads the drug aldosterone. Harness: 156 readings gain a partner, 6 lose a wrong one, none change; every one read: the
39 on resolved-subject labels are right, the 28 wrong ones sit on combination labels, which state nothing. Partners
in the previous sentence (row 47) stay out of a sentence-local reader's reach. PROJECT-NOTES § "Lab effects: long
headings".

### Debt round 4 (#312, #320) ✅ DONE (2026-12-09) — no migration, no Python change
Two reviewer-side items that needed no owner ruling. The GUI-kind → worklist-question mapping (`gap_kind`) has one
copy instead of two. A ruling form no longer recognises a stale form, or a write whose outcome is unknown, by
matching message text: the service's error body carries `code: "stale_form"` on the five "changed since this
form/record was loaded" refusals, and the two ruling commands hand the GUI `{ message, code, unconfirmed }`, which both
ruling forms branch on. Another 409 ("no label readings left") is told apart by code, not by luck of wording. PROJECT-NOTES § "Debt round 4".

### Reviewer-app TypeScript tests (#318) ✅ DONE (2026-12-10) — no migration, no Python change
`vitest` (MIT; dev-only) runs 69 tests on the reviewer app's pure helpers: the code-point quote split, the
form prefill and wire request, the expected revision, and the after-submit outcome. A new CI job,
`reviewer-app-frontend`, runs them (`npm test`) after the type check (`npm run check`). Closes #318. PROJECT-NOTES § "Reviewer-app TypeScript tests".

### #322 reviewer-app minors ✅ DONE (2026-12-10) — no migration, no Python or Rust change
The reviewer-app items of the #322 epic. A ruling preview no longer offers a first ruling the service would refuse
(no label reading left); a class revision shows its own co-medication; the class screen's loads cannot overtake each
other or a write's reply, and nothing remounts the class form while its write is in flight (a drug panel's reload
waits for it); one shared helper each for wire labels, co-medication text and error text. vitest 69 → 92. The service, database and router-test items stay in
#322. PROJECT-NOTES § "#322 reviewer-app minors".

### #322 service minors ✅ DONE (2026-12-11) — no migration, no Python source change
The service items of the #322 epic. A ruling that loses a race to the Python CLI answers the stale-form 409 instead of
a 500, for all three ruling writes; an unknown class or analyte is a 404; a class that lost all its members stays in
the class search while a ruling of its own stands, so it can be withdrawn; the vocabulary macro has one spelling
source. Filed **#376** (two overlapping commits can still leave two live rulings). Left in #322: the class screen's
default analyte and one owner call. PROJECT-NOTES § "#322 service minors".

### Single-live across overlapping commits (#376) ✅ DONE (2026-12-15) — `db/100`
Two commits overlapping on one new key could leave two live rulings. The check now takes one advisory lock per table
before it counts, so the second commit waits, sees the first one's row and is refused. `question_state` uses the same
function now, and the migration refuses a database that already holds such a pair. PROJECT-NOTES § "Single-live across
overlapping commits".

### The class screen's default analyte (#322) ✅ DONE (2026-12-15) — no migration, no Python change
A class now opens on the analyte with label readings from the most members, instead of always `potassium` (which was
not the best-evidenced one for 1,724 of 2,108 classes). The service picks it in the one record read. Left in #322: one
owner call. PROJECT-NOTES § "The class screen's default analyte".

### A CLI write that loses a race (#379) ✅ DONE (2026-12-16) — no migration
`policy record|withdraw`, `curate onchigh` and `keys revoke` printed a traceback when another writer ruled on the same
key at the same moment. They now print one line and exit 2, as `keys register` did; `profile rule` did too, over two
lines. The line says nothing was written, and that running the command again may replace the other writer's row.
PROJECT-NOTES § "A CLI write that loses a race says so in one line".

### The reviewer app's `npm audit` advisories (#314) ✅ DONE (2026-12-16) — lockfile only
Three high advisories in the reviewer app's build tooling (none in what a reviewer runs) are cleared by three version
bumps in `package-lock.json`: `devalue`, `source-map-js`, `vite`. No package added or removed, licences unchanged.
PROJECT-NOTES § "The reviewer app's `npm audit` is clean again".

### PR descriptions are checked for accidental closes (#124) ✅ DONE (2026-12-17) — no migration
GitHub closes an issue from a PR description as it does from a commit message, and the commit hook cannot see one. A
new workflow fails a PR whose description puts a closing keyword next to an issue number, unless the close stands alone
on its own line (owner ruling). 33 of the 154 merged PRs would have failed; in six the sentence did not mean a close.
The owner still has to make the check required in branch protection. PROJECT-NOTES § "A PR description that closes an
issue by accident fails CI".

### A drug panel says when class rulings are unavailable (#322) ✅ DONE (2026-12-17) — no migration, no Python change
The last item of #322 (owner ruling). Against a service older than class rulings, the drug panel showed no "From a class
ruling" section, as if none reached the drug. The list is now optional on the wire, and when it is absent the panel says
"Class rulings unavailable". **#322 is finished.** PROJECT-NOTES § "A drug panel says when class rulings are
unavailable".

### Lab effects: three owner rulings (#356, #355, #360 item 2) ✅ DONE (2026-12-17) — no migration, SPL_LAB runs 23 and 24
The owner ruled on three co-medication rules of the lab-effect reader. "ACE inhibitors", "MAOIs" and "PPIs", each
stored on three axes and so never read, now read the MeSH class (three classes by name; the other 253 shared phrases
are **#385**). A heading that is only the term's analyte ("Potassium: Hyperkalemia occurred ...") names no partner. A
drug right before "system" ("Renin-angiotensin-aldosterone system:") is no partner. Measured with two real runs on
the same corpus: 1,447 of 502,619 co-medications move (ACE inhibitors 1,124, PPIs 308, 15 wrong analyte partners
gone; MAOIs and "system" none in this corpus). All 41 sentence families on labels with a subject were read: 721 of
723 readings right. 307 of the PPI readings sit on labels with no resolved subject, where the label's own class
cannot be known; they state nothing. Run 23 also ranked the own-class skips for **#358**: 23 of 5,460 come from
MeSH. PROJECT-NOTES § "Lab effects: three owner rulings".

### An acknowledgement closes only the pairs its drug left (#292 item 1) ✅ DONE (2026-12-17) — `db/101`
Owner ruling. `acknowledge_departure` closed every open departed pair that named the given drug, so acknowledging a
moiety ruling's own subject, which never leaves, silenced the whole departure. The drug must now have LEFT each pair
it closes (`departure_leavers`, asked per pair); a drug that stayed is refused, from the CLI, the HTTP API and the GUI
alike. The CLI hint's count and the GUI's "closes N pairs" follow the same SQL rule, and the Rust copy of that count
is deleted. Item 2 of #292 followed (`db/102`, below). PROJECT-NOTES § "An
acknowledgement closes only the pairs its drug left".

### Owner rulings: a release for every class, a list item's length, four shared class phrases (#292, #360, #385) ✅ DONE (2026-12-18) — `db/102`
The release recorded with a GUI acknowledgement covers every class of the ruling, or the acknowledgement is refused
naming the class (**#292 finished**). In a lab-reader heading ending in ", and other drugs", an item longer than 5 words
is a clause, not a partner (**#360 finished**; an item that is wholly a class name is exempt, **#389**, ruled the same day). #385 was
measured: 13 of its 253 shared phrases ever name a co-medication. Four are settled (calcineurin, reverse transcriptase
and calcium channel: MeSH; protease: MED-RT EPC, because MeSH's list holds the ACE inhibitors and gliptins); the rest
stay open. Found on the way and fixed: a drug inside a shared class name was read as the partner (calcium from "calcium
channel blockers"). #358 closed, rule kept; #311 and #301 closed as done. PROJECT-NOTES § "Two owner rulings" and § "Lab
effects: four more shared class phrases".

### SPL_LAB run 25, and a class name as a list item (#385, #389) ✅ DONE (2026-12-18) — no migration, SPL_LAB runs 25 and 26
Run 25 confirmed #385's round exactly: 194 co-medications move, nothing else; the `lab_effect` view gains 7 rows (9 more
with a co-medication) and the label worklist stays at 4,603. Owner's ruling on **#389**: a heading's list item that is
wholly a class name ("glucagon-like peptide-1 receptor agonists") is exempt from the 5-word item cap; run 26 shows it
moves no reading in this corpus. PROJECT-NOTES § "Lab effects: run 25, and a class name as a list item".

### The ruling form's wording and a hidden draft (#315) ✅ DONE (2026-12-19) — no migration, no Python or Rust change
The last four minors of step 4's final review, in the reviewer app: the preview no longer promises that an identical
ruling writes nothing (the service decides); "Reviewed against" says it is the release the panel last loaded; the
outcome lists no longer credit the ruling alone for readings a colleague may have closed; a form whose reading or
ruling is gone after a reload is closed with a notice instead of being hidden with its draft. vitest 93 → 97.
PROJECT-NOTES § "The ruling form's wording and a hidden draft".

### A class "does not hold" covers only its snapshot (#321 parts 1 to 3) ✅ MERGED (2026-12-20) — `db/103`
Owner rulings 2026-12-19: a class "no" reaches only the members previewed at the time of the ruling, never a drug that
joins later, and every class "no" preview says where the class stands
([design](superpowers/specs/2026-12-19-drugref-class-no-effect-design.md),
[plan](superpowers/plans/2026-12-19-drugref-class-no-effect.md)). **Part A (built):** `db/103` puts the cover rule in
one home (three new views; `lab_effect_coverage` replaced, plus `all_roles_ruled_out`), which also brings the largest
class's coverage read from 11.8 s to 0.9 s; the Python writer writes an identical class "no" again when the members
changed. Suite 4461 → 4477. PROJECT-NOTES § "A class "does not hold" covers only its snapshot". **Part B (built,
branch `feat/321-part-b-service`, stacked on part 1):** the Rust domain's preview types and `no_effect_changed`; the
service previews every drug and class ruling by a dry run that leaves nothing behind, refuses a write whose "no
effect" gains were not previewed (409 `no_effect_changed`), queues overlapping lab-effect writes behind one coverage
read, accepts a class `does_not_hold` and extends one to the current members; the class record lists the members a
class "no" does not cover, and a drug's class rulings include a class "no" only where it covers the drug; a class
`does_not_hold` signing vector. Python suite unchanged. PROJECT-NOTES § "The service previews and guards a class "does
not hold"". Pull requests 392 (part 1) and 393 (part 2). **Part C (built, branch `feat/321-part-c-app`, stacked on
part 2):** the reviewer app previews every drug and class ruling through the service's dry run (two native commands;
pure helpers in `noEffect.ts`; one shared block, `NoEffectPreview.svelte`): it names each drug that would be given "no
effect" at once or is masked, the ruling behind each role and the drugs whose labels were never read, and says where
the class stands; the class form records a `does_not_hold` behind a typed count of those drugs; a refused write
previews again with a notice; the class screen lists a class "no"'s joiners with **Extend to current members**.
Against an older service the check says it is unavailable and a class "no" cannot be recorded. vitest 97 → 219 (two of
them from the final review's fix wave); Python suite 4477 → 4480 (three CSS gate cases). PROJECT-NOTES § "Issue 321: a
class "does not hold" from the reviewer app". **All three pull requests merged 2026-12-20** (392, 393, 398; issue 321
closed). **What remains:** the owner's calls listed in PROJECT-NOTES § "Issue 321 across the round"; the manual walk of
the two screens (not walked by eye; checklists in the same section); and **issue 394** (the member snapshot was not
under the ruling's signature, though it decides who reads "no effect"; **ruled and built 2026-12-22**, below), **issue
395** (a write that unmasks a drug's "no effect" previews nothing for it; the screens say so since the final review;
owner decision), **issue 396** (a member that leaves a class and rejoins is covered again with no preview; owner
decision). **Issue 397 done 2026-12-20** (both writes read the record back after commit, off the table-wide lock;
PROJECT-NOTES § "Lab-effect writes read the record back after commit"). **Issue 321's deferred review minors done
2026-12-21** (the write/preview tail order has one home, `no_effect::settle`; four live tests added; the ruling forms no
longer say "will supersede" before the service has answered; PROJECT-NOTES § "Issue 321's small debts"). Three app items
are left for the owner's screen walk, as **issue 400** (screen-reader announcements, the typed-count box's place, a test
of the forms' state machine).

### A class ruling's signature covers its member list (#394) ✅ BUILT (2026-12-22) — `db/104`
Owner rulings 2026-12-22 on issues 394, 395 and 396 (PROJECT-NOTES § "Owner rulings on issues 394, 395 and 396"); one
pull request each, stacked on pull request 401. **Issue 394 (built):** `db/104` adds the view
`curated_lab_effect_payload` (the ruling row plus `reach_members_sha256`, the SHA-256 of its member snapshot) and
moves the kind to `curated_lab_effect/v2`, the repository's first payload version bump. Every class ruling, "holds"
and "does not hold" alike, signs the digest; an altered snapshot now fails the ruling's signature and release
verification; v1 signatures and releases still verify. The reviewer service issues challenges under v2 and checks a
signature under whichever version it was recorded with. Suite 4480 → 4491. Left for the owner: **issue 402** (a class
ruling signed before `db/104` is not offered for signing again; **done 2026-12-23**, publish refuses, § "Three owner
rulings of 2026-12-23" below). **Issue 395** (the preview lists unmasked drugs,
under the digest guard) and **issue 396** (list every "no effect" an ingest creates, and hold publishing until a
reviewer has seen it) follow.

### The preview lists the drugs a write unmasks (#395) ✅ BUILT (2026-12-22) — no migration
Owner ruling: option 3. A write that changes no role but takes away what masked a drug whose four roles were already
ruled out (a "holds" or "cannot be established" taken back or revised to "does not hold", the drug's own or a class
"holds"; or the last open label reading answered) now lists that drug in its preview as "unmasked", and the digest guard
covers that list: the write is refused when the list differs from the one previewed, and an unmasking write must carry a
digest. On the class form the unmasked drugs count toward the typed number. One live test per path; two mutation runs
proved the tests. Python suite unchanged; service live tests 101 → 109, vitest 224 → 236. PROJECT-NOTES § "The preview
lists the drugs a write unmasks".


### Every "no effect" an ingest creates is listed, and publishing waits (#396) ✅ BUILT (2026-12-22) — `db/105`
Owner ruling: option 3, made wider. Three routes by which an ingest makes a drug read "no effect" with no ruling written
were run as failing tests first (a drug rejoins a class; a label is rebuilt without the masking reading; a class "holds"
stops reaching a drug). `db/105` records who reads "no effect" when an ingest run opens and, when it finishes, makes
every pair that newly does a finding of that run. `drugref audit no-effect` lists the findings no reviewer has seen and
records a reviewer's "seen" against a digest of the list; `drugref publish` refuses while any is unseen and still reads
"no effect"; every `drugref ingest` says so in one line. The cover rule of `db/103` is unchanged. Suite 4491 → 4524.
Left for the owner: **issue 405** (the "seen" records are not in the release archive; **done 2026-12-23**, exported
and restored by a replay, § "Three owner rulings of 2026-12-23" below) and **issue 406** (the list was command-line
only and "seen" is not signed; **done 2026-12-27**, a screen in the reviewer app, below). **Issue 408 done 2026-12-23** (`db/106`: a run's "before" record is
deleted once its findings are written, so the table no longer only grows; suite 4524 → 4527). PROJECT-NOTES § "Every
"no effect" an ingest creates is listed, and publishing waits" and the section after it. This ends the three rulings of
2026-12-22.


### Three owner rulings of 2026-12-23 (#222, #402, #405) ✅ BUILT (2026-12-23) — `db/107`
**#222:** a "does not hold" or "cannot be established" on a label's class statement is asked again when a later release
reads stronger than when the ruling was made. **#402:** `drugref publish` refuses, and names the rulings, while a signed
class lab-effect ruling's member list is covered by no valid signature. **#405:** the release archive carries who had
seen each "no effect" an ingest created, and a replay restores it. Suite 4527 → 4557. Its final review's issues 412 and
413 were built on 2026-12-24 (below). PROJECT-NOTES § "Three owner rulings of 2026-12-23".

### Interaction rulings reach the prescribing alerts (#204) ✅ BUILT (2026-12-23) — `db/108`
A reviewer's "yes" on two named drugs raises an alert with no severity. A "no" never removes an alert; it is shown
beside it. An answer about a whole class changes no alert, and the help page says so (owner: option A "for now"). Suite
4557 → 4597. Its final review's issues 414 and 415 were built on 2026-12-24 (below).
**Possible later step (option C, not scheduled):** a reviewer confirms, seeing the member list, that a class "yes" is
meant for every member; needs a new field on the ruling and so a new signature version. PROJECT-NOTES § "Interaction
rulings reach the prescribing alerts".

### Four owner rulings of 2026-12-24 (#412, #413, #414, #415) ✅ BUILT (2026-12-24) — `db/109`
**#412:** a ruling on a drug and a class must state the label level the curator reviewed, and is refused if the labels
read something else now. **#413:** a question of any kind that comes back is open again, also when it had been answered
or withdrawn. **#414:** where a class "no" took an interaction off the help pages while its alerts still fire, the pages
say so. **#415:** every reviewer answer on the alert path shows whether it is signed; no alert depends on it. Suite 4597
→ 4662. PROJECT-NOTES § "Four owner rulings of 2026-12-24".

### Debt round 5 (#418) ✅ BUILT (2026-12-25) — no migration, no change under `src/`
Ten test modules left committed rows in the session database, so a file that ran after one of them could fail for no
reason of its own. One guard, `tests/module_isolation.py`, now empties after every module whatever it committed to a
table the migrations leave empty. The suite passes in the default order and with the files reversed. Suite 4662 → 4668.
PROJECT-NOTES § "Debt round 5".

### Debt round 6 (#417) ✅ BUILT (2026-12-25) — no migration
A question a person answered or withdrew now comes back when its gap does, also when a ruling closed the gap and the
next ingest's data reopened it, so that no ingest saw it closed. `questions.retire_closed` records the closure when the
question is put away and when the next ingest starts. Latent before: no command writes those states yet. Two cases
are still missed and need a hook where rulings are saved: issue 421. Suite 4668 → 4681. PROJECT-NOTES § "Debt round
6".


### The ingest "no effect" list is confirmed in the app (#406) ✅ BUILT (2026-12-27) — `db/110`
Owner ruling: "App screen with login". The reviewer app lists every "no effect" an ingest created that nobody has seen,
and the signed-in reviewer records there that they have read it. The record names the login's account, not a typed name;
it is not signed. `drugref audit no-effect` still prints the list and can no longer record anything, so publishing after
such an ingest needs the app. Suite 4681 → 4682. PROJECT-NOTES § "The ingest "no effect" list is confirmed in the app".


### Slice 6 — HTTP public API
The co-equal-consumer interface (any EHR/pharmacy/app; Cairn on the same footing). Deferred until there is data worth serving;
co-located Cairn reaches the schema directly meanwhile.

### Slice 6r — Human reviewer application ✅ INTERNAL GUI COMPLETE

The internal curation surface: inspect candidate assertions and gaps, attach evidence and Markdown annotations, record
append-only clinical revisions, and sign the exact row reviewed. Canonical design:
[reviewer GUI foundation](superpowers/specs/2026-08-17-drugref-reviewer-gui-foundation-design.md).

The 2026-08-17 foundation adds `reviewer-app/`: Tauri 2 + plain Svelte/TypeScript, a Rust IPC boundary, a login/profile
presentation and a searchable master-detail queue over one fixture shared by native and browser modes. The fixture uses
representative live gap-view rows and dated totals (**593** interaction rules, **168** condition contradictions, **255**
expanded curated DDI pairs); these are interface evidence, not constants. Rust rejects malformed fingerprints, incomplete
targets and duplicate stable target keys. All clinical-write, annotation and signing controls are visibly disabled. **No
migration and no database connection shipped.** Frontend audit: 0 advisories; the measured release macOS app bundle is
**8.3 MB** with an **8.0 MB** executable, before code signing or installer packaging.

The production boundary is Tauri client → authenticated Rust review service → PostgreSQL, never a shared database credential
inside the client. Private Ed25519 keys stay encrypted on the device; the service stores the public key in the existing
`signing_key` registry, independently re-derives signed payloads and writes through the existing append/supersede discipline.

The 2026-08-17 account round adds [`db/044`](superpowers/specs/2026-08-17-drugref-reviewer-user-management-design.md),
`reviewer-domain/` and `reviewer-service/`. The app blocks before workspace load when no administrator is registered,
creates the first administrator under a PostgreSQL advisory transaction lock, keeps bearer tokens in the native core,
and gives administrators a live list/create-user GUI. Accounts are stable; profile, password and key-enrolment corrections
are append-only; sessions store only token digests and insert-only revocations. The clinical queue is still explicitly
fixture-backed and read-only in that round.

The subsequent [live-queue round](superpowers/specs/2026-08-17-drugref-reviewer-live-queue-design.md) replaces the native
fixture command with authenticated `GET /v1/review-queue`: bounded pagination, literal search, database-derived kind/source/
relationship filters, stable natural-key targets and projection provenance from `ingest_run`. One materialised union of the
two gap views supplies page rows, current totals and filter vocabularies from one statement snapshot. The browser-only Vite
surface retains representative data solely for visual development and is never a native failure fallback. Clinical controls
remain disabled.

The [annotation/evidence round](superpowers/specs/2026-08-17-drugref-reviewer-annotations-design.md) adds `db/045` and an
authenticated working-record path. Immutable Markdown notes and citation-only DOI/PMID/PMCID/NCT/SPL/URL references are
attributed to stable reviewer identities and resolved through the open-question registry's canonical target key. They carry
no question state, evidence verdict, grade, clinical ruling or signature; closing a gap retains the cited question and its
research history. Administration still needs profile correction, disable/enable, password rotation and all-session
revocation.

The [curated-revision round](superpowers/specs/2026-08-18-drugref-reviewer-curated-revisions-design.md) exposes the existing
`curated_interaction` and `curated_condition` append-then-supersede model through authenticated service and Tauri boundaries.
The service owns question identity, reviewer attribution and release provenance; an expected live revision identifier plus a
transaction-scoped target lock refuses stale concurrent forms. The GUI provides kind-specific decision vocabularies, a
two-step immutable-row preview and complete revision history. New rows remain explicitly unsigned until the separate action.

The [detached-signing round](superpowers/specs/2026-08-18-drugref-reviewer-signing-design.md) keeps each Ed25519 private key in
an encrypted native Stronghold snapshot, enrols only the public key, previews the exact frozen canonical digest, and requires a
second explicit local unlock before the service independently rebuilds and verifies the signature. A database-derived pending
view resumes unsigned current revisions after the clinical queue refreshes or the app restarts. `db/046` changes no table
shape; it corrects the signing registry's catalog comment to state this authenticated enrolment trust root.

The [key-replacement follow-up](superpowers/specs/2026-08-18-drugref-reviewer-key-replacement-design.md) handles a lost
device-vault passphrase without weakening those boundaries. The service appends a time-scoped `rotated` correction and
withdrawn enrolment, then native code deletes only the fixed device files. Unused keys report zero preserved signatures;
used keys retain their earlier valid signatures. Hard deletion of the append-only registry remains forbidden.

The [account-administration round](superpowers/specs/2026-08-18-drugref-reviewer-account-administration-design.md) completes
the `db/044` account lifecycle without a migration: stale-write-guarded append-only profile corrections, disable/enable,
Argon2id password rotation and auditable all-session revocation. Administration transactions recheck authority under one
lock, refuse to disable or demote the last active administrator, and bind session creation to the credential revision that
was actually verified so a concurrent rotation cannot admit the predecessor password.

The [key-trust round](superpowers/specs/2026-08-19-drugref-reviewer-key-trust-design.md) adds administrator inspection and
append-only retirement/compromise over every public registry key. `db/047` floors only the status-rule vocabulary against
UPDATE/DELETE, closing issue #85 without freezing the deliberately mutable target-context catalog. Pending signatures now
means zero registry-unobjected signatures: compromise returns affected live revisions as explicit counter-sign tasks, one
independent unobjected signature resolves them, and clinical rows never disappear. Owned-device replacement remains the
narrow local cleanup path and preserves an administrator-recorded compromise label.

The [GUI finalization round](superpowers/specs/2026-08-20-drugref-reviewer-gui-finalization-design.md) adds `db/048` and
closes issue #86's compatibility gap. The published registry status now distinguishes unknown from revoked keys, the
shared
Rust and TypeScript contracts admit exactly four values, and the GUI renders readable objected-state warnings. `signed`
still wins when any independent signature is unobjected, and clinical rows remain served. The unused disabled Evidence
library navigation item is removed; evidence remains attached to each target's immutable working history.

The first post-key-trust documentation round replaces the public reviewer/developer placeholders with an operational reviewer
manual and component-aware developer guide, adds the native/service/PostgreSQL trust boundary to the architecture page,
updates the public roadmap and signing decision through `db/047`, and brings the repository/component READMEs and
drugref.org landing page up to the same state. The website continues to describe the general public HTTP API and release
packaging as future work; a working internal reviewer is not presented as a consumer API or downloadable release.

### The DrugCentral re-measurement ✅ DONE (2026-08-23) — no migration, no ingest
Results, regenerated by the tool rather than transcribed:
[drugcentral-ddi re-measurement](superpowers/specs/2026-08-23-drugref-drugcentral-ddi-remeasurement-results.md).
Full account: PROJECT-NOTES § "The DrugCentral re-measurement".

**The prerequisite [#101](https://github.com/cairn-ehr/drugref/issues/101) could not be designed without.** Every
figure on that issue rested on one unrepeated 2026-08-13 run over a 1.4 GB dump that was then deleted, and this
file had quoted several of them forward. The dump was re-fetched (SHA-256 recorded), the measurement now lives in
`tools/` as six modules with **94 tests**, and it re-runs in ~25 s from a cached extract.
(Suite total: PROJECT-NOTES § "How to run / test" is its one home.)

**The rule-6 determination reproduces exactly**, re-read from the `reference` table: `ddi_ref_id = 2` is the VHA's
NDF-RT (7,571 rows, clean); `1` is Stockley's (a copyrighted book) and `3` is Lexicomp (commercial), both out.
Licence re-confirmed at source as CC BY-SA 4.0. The staleness cost stands — `drugcentral.org/download` still
offers only 11/01/2023.

**The finding that changes the slice: resolve endpoints on STRUCTURE, not on spelling.** DrugCentral resolves its
own free text to a `struct_id` for 918 of 924 NDF-RT endpoint names, and `structures` carries an InChIKey and a
CAS number drugref already holds as `identity_claim` rows. A `display_name → inchikey → cas` cascade moves
resolution from 857/924 names to **914/924**, unresolvable rows from 598 to **37**, and **new pairs from 6,337 to
6,866** — with no hand-maintained synonym list, which is what #101 had budgeted for. **Seven published figures
were wrong** (the "8 MED-RT class names" is 4 MeSH ones; 102 → 106; 7,000 → 6,991; `MAOIs or RIMAs` is not an
ENDPOINT — **and that correction, as first published, said "not in the table" and is itself WRONG**: the string
sits on 10 `ddi.source_id` rows, all of them `ddi_ref_id = 1`, and the ingest round below is what caught it; the
QT strings; the QT rows all sit in the licence-excluded subset; the provenance split is 905/13/6, not 905/17/2),
all corrected in place.

**The branch's own code review then hardened the instrument**, and the finding there is the same one a layer
down: the parser refuses a malformed row loudly, and the TSV cache underneath it quietly undid that. A crashed
extract left a cache the next run measured; nothing tied the cache to the dump; a projection the dump no longer
declared was written blank; the registry lookups had no `ORDER BY` while **14 InChIKeys and 29 CAS numbers are
claimed by more than one moiety**; and the rule-6 verdict was hard-coded a second time in the renderer. All
fixed, results regenerated, and five figures this file had called re-derivable are now actually computed.
Full account: PROJECT-NOTES § "What the code review of this branch changed".

**⇒ THE INGEST ITSELF HAS SINCE SHIPPED — `db/049`, immediately below — AND THIS PARAGRAPH NAMED THE WRONG
CONSTRAINT WHILE IT STOOD.** Admitting `source = 'DRUGCENTRAL'` does need two CHECKs widened *and* an explicit
`ids._SOURCE_CANONICAL` entry in the same migration — the silent-rebuild failure mode `ids.py` warns about by
name — but the two are **`ingest_run_source` and `ingest_run_writer`**, not `class_contraindication_source`.
DrugCentral asserts unordered moiety pairs with a severity, which is neither a class rule nor a directional
moiety rule, so it writes no row into `class_contraindication`; `db/049` leaves that CHECK at
`('MED-RT','ONCHIGH')` and a test pins that it is untouched. PROJECT-NOTES § "The DrugCentral ddi ingest" carries
the correction in full.

### The DrugCentral ddi ingest ✅ DONE (2026-08-23) — `db/049` + `db/050`, measured on the real release
Design: [drugcentral-ddi-ingest](superpowers/specs/2026-08-23-drugref-drugcentral-ddi-ingest-design.md).
Measurement: [drugcentral-ddi-ingest-measurement](superpowers/specs/2026-08-23-drugref-drugcentral-ddi-ingest-measurement.md).
Full account and every figure: PROJECT-NOTES § "The DrugCentral ddi ingest" — **not restated here.**
Published decision: [the candidate tier carries an upstream
severity](https://docs.drugref.org/decisions/upstream-severity-is-data/).

**drugref's THIRD interaction candidate source, and the first that grades what it asserts.** `db/049` admits
`source = 'DRUGCENTRAL'`, seeds `ddi_source_severity` (the upstream band → drugref grade mapping, **as data**),
stores every bundleable row in `drugcentral_ddi_assertion`, collapses orientation in `drugcentral_ddi_pair`, and
adds `exact_ddi_pair` — **the read path exact drug–drug pairs have never had**, since `ddi_candidate_pair`
expands class rules only and nothing else read `moiety_contraindication` at all. Plus the **eighteenth** question
kind, `unresolved_ddi_endpoint`.

**Two measurements taken for the design changed it.** The `description` column carries **no clinical content** —
all 7,571 rows match `NAME1/NAME2 [VA Drug Interaction]` — so what this source adds over a bare pair list is one
severity band and nothing else, and the whole design budget went there. And **the source asserts an UNORDERED
pair**: 33 pairs are published in both orders, 4 of them with disagreeing severities, which is what rules out
widening the directional `moiety_contraindication` (storing it there would have fabricated an orientation on
7,534 rows).

**`ddi_candidate_pair` is deliberately untouched** — db/034 measured ~3.6× with the new grain EMPTY when that
view was widened to serve a second grain, and its columns are class-expansion-shaped. (Read db/034 before
reusing that as evidence: the cost came from widening `ci_class_subtree`'s RECURSIVE SEED, and db/034 KEPT the
arm it had. db/049's comment read as though a union arm had been measured and rejected; `db/050` records the
correction, db/049 being immutable.) `exact_ddi_pair` is additive: no existing query
changes, and the plan was measured byte-identical before and after. The costs, stated: the release is pinned to
**11/01/2023** with no successor offered, and a consumer wanting everything must now read two views.

**Rule 6 is enforced twice.** `BUNDLEABLE_REF_IDS = {2}` (VHA NDF-RT, a US federal work) has one home in the
code, *and* the orchestrator reads the dump's own `reference` row for every admitted id and **aborts** unless
its authors and title still match — because `2` is a surrogate key and a re-published dump is free to renumber
it. `NOTICE` carries the determination, including why the committed fixture's `source_id` field is not redacted
on the excluded rows.

**Filed rather than silently widened:** [#148](https://github.com/cairn-ehr/drugref/issues/148) — 635 of the
7,501 pairs are already reachable through MED-RT's class expansion and nothing compares them, which is
[#97](https://github.com/cairn-ehr/drugref/issues/97)/[#106](https://github.com/cairn-ehr/drugref/issues/106)'s
question one tier down; and [#149](https://github.com/cairn-ehr/drugref/issues/149), a pre-existing gap in the
per-source-clear contract test found while registering this round's own writer — **FIXED 2026-11-06**, with a call-site scan so the next unregistered writer fails.

**⇒ THEN `db/050`, the PR-150 review round.** Five specialist agents; 1 critical, 9 important, all applied.
**The critical one: a dump this code cannot read wiped the projection and exited 0** — renaming ONE column took
the fixture from 4 rows to 0 and blamed rule 6 for it in the summary line. Every guard passed vacuously,
because **every reconciliation in the slice proved the orchestrator self-consistent and none proved it
published anything** — the diagnosis that also explains the blank `upstream_key`, the blank endpoint and the
empty-registry case. `db/050` adds floor checks before `open_run`, the constraints db/049 stated in comments
and enforced nowhere (`upstream_key <> ''`, a `blank_endpoint` route, `ddi_source_severity.source`) and a
route-aware gap view, the question text having asserted one route's story about three under an immortal
`question_uuid`. In code: a disjoint `Outcome` enum, `first_wins` folding in the registry's own key space, the
REPEATABLE READ bump removed, and an autocommit refusal. Mutation testing found 17 survivors concentrated in the
orchestrator's tail; all killed. **Full account: PROJECT-NOTES § "The PR-150 review round".** Filed rather than
fixed: [#152](https://github.com/cairn-ehr/drugref/issues/152) (synthesise the fixture's excluded-reference rows
— a licensing-posture call) and [#153](https://github.com/cairn-ehr/drugref/issues/153) (concurrent pytest
sessions wipe each other's schema, pre-existing).

### Slice 7 — Cairn `inn_code` wiring (Tier-A consumer)
Fill the deliberately-nullable `inn_code` slot in Cairn's medication surface: autocomplete, coding a previously-uncoded
substance, DDI advisory — **overlay enrichment, never a wire change** on the Cairn side.

### Slice 8 — Local tier (Australia first)
Country-specific packaging/pricing. **Corrected claim (was: "PBS + TGA ARTG, both CC BY, redistributable" — refuted by a
live-source check, spec §1):** neither is confirmed open. The PBS Schedule/API data mart carries no CC BY statement and
`pbs.gov.au`'s copyright page reads all-rights-reserved (CC BY is verified only for PBS's separate *statistical* datasets on
data.gov.au); TGA ARTG's copyright page is explicitly non-commercial. ATC (WHO, NC+ND) and AMT/SNOMED CT-AU (NCTS-licensed)
were never candidates for bundling. The posture for all of them is the one **CLAUDE.md rule 6 already states**: drugref ships
**AGPL-3.0 ingest code and schema only**, never a release; a node operator supplies their own under whatever terms bind them.
Redistribution is blocked pending written confirmation — tracked for PBS as
[#25](https://github.com/cairn-ehr/drugref/issues/25).

**One stated exception, so the claim above stays literally true:** `tests/fixtures/pbs_items_subset.csv` commits ~a dozen real
PBS rows as a test input, extracted by `make_pbs_subset.py` so the suite runs against the real upstream shape instead of a
guess at it. Argued as fair-dealing scale, not a dataset; it is in scope for #25 and is the thing that has to go if #25 comes
back negative.

#### Slice 8a — PBS localisation: the local tier's first attachment ✅ DONE
A spike proving the local-tier pattern — name-only bridge, jurisdiction scoping, structural encumbrance quarantine — before
investing further. A minimal Australian PBS product layer (`local_product`, `local_product_moiety`,
`local_unmatched_ingredient` — `db/009`, a **rebuildable projection**, deliberately outside slice 1's append-only floor since
a de-listed PBS item must be able to disappear) bridged to the global moiety spine **by name alone**, the only licence-clean
join: PBS carries no UNII, CAS or InChIKey. Design: [slice-8a
spec](superpowers/specs/2026-07-25-drugref-slice-8a-pbs-localisation-design.md).

Measured against the real July-2026 release (14,840 items): the bridge sat at **85.5%** against a **92.4%** ceiling (all UNII
substance names), and slice 8a's reading — **the moiety gate, not the bridge, is the binding constraint**
([#26](https://github.com/cairn-ehr/drugref/issues/26)) — proved right: after the identity-spine fix round the bridge reaches
**13,719 = 92.4%, exactly that ceiling**, with unmatched components down 3,140 → 347. It took *two* fixes to show it, since
the gate change alone moved nothing until the bridge stopped indexing `INN` claims. The salt-strip heuristic (an admitted
slice-3 stand-in) is now **5 bridge rows, 0.03%** — reported as near-worthless rather than left to quietly imply otherwise
(rule 5); slice 3's GSRS salt relationships are the real fix. The residual is otherwise AU/INN-vs-USAN spelling divergence and
non-drugs the moiety gate correctly excludes. **347** tests after the PR-review fix round (2 findings deferred to #29 / #30).
No `NOTICE` change — the ingest path redistributes nothing; the test fixture noted above is the sole committed PBS data and is
tracked under #25.

Remaining slice-8 scope (not built): pricing (AEMP/DPMQ/premiums/fees), restriction texts/criteria, TGA ARTG, the composition
tree's salt/clinical-drug levels underneath the bridge, and the same shape applied to other jurisdictions.

## Cross-cutting hardening (not a single slice)

- **The review of PR [#78](https://github.com/cairn-ehr/drugref/pull/78) ✅ DONE** (2026-08-08, no migration) —
  twelve findings, every one in the state files themselves. **Two substantive**: the `~739`-in-`COMMENT ON TABLE`
  fix was the one 5c.1 fix no test killed (now `tests/test_curated_interaction_comment.py` plus its guard), and
  `pair_count` had been recorded "verified" on a reading that is **identical on the broken view** —
  `pg_get_viewdef`, run on both databases, is what actually settles it. The rest were prose defects with
  consequences a later session pays: the whole-branch review's findings existed only in a commit message, §5c's
  execution order was nowhere in ROADMAP, and the chain's uncontrolled 127.5 s → 144 s delta had been written off
  as a warm cache — now [#81](https://github.com/cairn-ehr/drugref/issues/81). Suite **956 → 958**, two new
  standing rules. Full account: PROJECT-NOTES § "Standing rules" and § "Slice 5c.1".
- **The gates-that-do-not-fire round ✅ DONE** (issues 74, 66, 76 — 2026-08-08, no migration). Three checks that
  existed and never fired. **74**: five of the seven single-live index tests passed a `UNIQUE` mutation that would
  forbid every correction the overlay exists to make — measured, not reasoned — and the weakest counted the index
  by name alone; all seven now go through one `assert_live_key_index` fixture, which itself gets a guard file
  mutating the real index inside the test transaction. **66**: there was no lint gate to weaken — no `[tool.ruff]`,
  `ruff` not a project dependency (a pyenv shim answered `uv run ruff`), and **no lint job in CI at all**. Now
  `line-length = 88` with `E`/`F`/`W`, `src/`'s 52 lines reflowed, ruff pinned, a CI `lint` job added, `ruff check .`
  confirmed safe at 0.18 s (because ruff honours `.gitignore` — **not** because of `extend-exclude`, which is
  belt-and-braces; the "used to hang on `downloads/`" claim does not reproduce) and `tests/`' **334** long lines
  carved out as [#79](https://github.com/cairn-ehr/drugref/issues/79). The issue's "~88 every file is written to"
  holds for `src/` only. **79 is CLOSED by the debt round (§ 5c.2c)**: the carve-out was a blanket exemption, so
  `tests/` had no bound at all and the exempted count reached **415**; it is now bounded at **120** in a nested
  `tests/ruff.toml`, which is the second of the two ways that issue offered to close. **76**: `curated_target_unresolved` shipped with no consumer — the second time (db/010's was
  the first) — now read by `curation.unresolved_targets` and printed as `drugref status`'s third block.
  **Its own review then found three gates THIS round added that also did not fire** — an orphan test whose empty
  result was over-determined, a CI step whose `tee` pipeline swallowed pytest's exit code, and a source-text grep
  that the round's own 88-column rule taught SQL to evade. All mutation-verified dead; the seven live-key tables are
  now derived from `pg_trigger.tgargs` rather than three hand-kept lists, and `conftest`'s CI hard-fail branch has a
  test for the first time. Suite **943 → 969**; orphan exit-code channel deferred to
  [#82](https://github.com/cairn-ehr/drugref/issues/82). **`cli.py` is now 508 lines, over the ~500 cap — split it
  before adding another handler.** Full account: PROJECT-NOTES § "The gates-that-do-not-fire round".
- **Identity-spine fix round ✅ DONE** (#27, #17, #26 — post-Plan-B). Made every other slice's coverage number real; every
  defect was invisible to the committed fixtures. `ingest/unii.py` read a **`PT` column the real UNII release does not have**
  (it is `Display Name`), so `row.get("PT") or ""` silently emptied all 168,046 labels — a production run would have
  completed "successfully" over an **entirely unlabelled registry** with a **dead allow-list** and a **dead USAN↔INN
  crosswalk**; `or ""` absorbing a structural mismatch, not a renamed column, is the lesson. Required columns are now
  **declared and checked**. The legacy allow-list
  moved to **UNII keys** (#17) after its flagship entry matched nothing. The membership gate (#26) became **`INN_ID | USAN_ID
  | (RXCUI & drug-like SUBSTANCE_TYPE)`** plus the allow-list — `INN_ID` is a sparse cross-reference, empty for amoxicillin,
  morphine and aspirin. **The asymmetry is the design**: uniform type-filtering would delete heparin, enoxaparin, protamine
  and 346 gene/cell therapies. **Strictly monotone**, pinned by a test; `db/011` records the admitting signal. A fourth defect
  surfaced only on measurement: the gate moved **no** downstream number until the PBS bridge stopped indexing `INN` claims
  (the new moieties have none) and indexed `display_name` instead. Measured: moieties **12,591 → 19,438**, PBS bridge **85.5%
  → 92.4%**, MED-RT classified moieties **2,066 → 3,875**, `ddi_candidate_pair` **6,402 → 21,664**. 412 tests. Residue: #33
  (**"closed by slice 3" WITHDRAWN** — the slice-3 design measured GSRS and refuted the issue's own proposed fix; see the
  slice-3 section above). Spec: [moiety gate redesign](superpowers/specs/2026-07-27-drugref-moiety-gate-redesign.md).
- **Foundation review ✅ DONE** (post-slice-5a, whole-codebase). `db/005` made the correction overlay one-way and re-assertable
  (partial unique index on LIVE claims; supersession set once, same-moiety, strictly forward — closes #4) and constrained
  `ingest_run.source`; `db/006` replaced the comment-enforced CHECK↔CASE coupling with a `ci_axis` table the vocabulary is an
  FK into, put `source` in the contraindication PK, renamed the pair view's columns to their roles and moved the clinical
  contract into `COMMENT ON`. `apply_migrations` gained a **checksum ledger** — migrations are immutable once applied.
  Parser/identity fixes: UNII rows with no identity key refused (they were merging unrelated drugs onto one immortal UUID),
  TSV read with `QUOTE_NONE`, ambiguous MED-RT published codes refused, claim values canonicalised, orchestrators roll back
  and log. **CI added** (PG18 service; the DB-gated majority now fails rather than skips). 220 tests. Remaining then: **#16
  (crashed-ingest visibility + CLI) and #17** — both since closed, #16 by the ingest-operability round below.
- **Open-question registry ✅ DONE** (Plan A of the additive-effect design). `db/007` adds `open_question` (a rebuildable
  projection keyed on a deterministic `question_uuid` external tooling can cite) plus three append-only curated tables —
  `question_state`, `question_source_check`, `question_evidence` — each with a surrogate PK and live-row-only
  uniqueness, per `db/005`. `db/008` adds the three gap views, the `ingest_unmatched_ingredient` table that makes the
  third possible (the ingest previously kept only the COUNT, discarding the RxCUIs), the `source_tier` cost ladder and
  `question_worklist`, ordering by cheapest-unchecked tier. **Four of the six orchestrators** (`run`, `medrt_run`,
  `mesh_run`, `mesh_rel_run`) rebuild the register last thing before commit; `chebi` and `pbs_run` never call it,
  benignly — no gap kind reads what those two write. Gaps are published, not hidden. **Watermark, not closure:**
  no-evidence-found leaves a question open; only `withdrawn` is terminal (until #413: a question that comes back is open
  again). **Populated is per axis:** the contraindication gap view joins `db/006`'s `ci_axis`, since a class populated
  on an axis the rule does not expand over still yields no pair. **A closed gap carrying curator work is retired, not
  deleted** (`open_question.is_current`): the curated tables cascade from `open_question` *and* refuse `DELETE`. **Seven
  gap kinds by 5b.2, eleven since Plan C** — measured against the real releases: unclassified_moiety 16,089 ·
  unmatched_ingredient 2,150 · uncurated_additive_effect 381 · unresolved_ci_object 103 · condition_without_indication
  97 · unpopulated_contraindication 13 · dead_by_expansion_policy 1 · the other four 0 — **18,834** in total, the figure
  restated below.
- **Descendant expansion ✅ DONE** (Plan B of the additive-effect design; the work #15 asked for). `db/010` makes
  `ddi_candidate_pair` descend the class DAG — **for a contraindication, fewer rows is the harm direction**, and direct-only
  hid 21.9% of `CI_MoA` and **85.2%** of `CI_PE` pairs because MED-RT files membership at the specific node while writing
  rules against the parent. New columns `member_class` and `is_direct`, so `WHERE is_direct` reproduces the old row set
  exactly and a consumer who forgets the filter errs toward recall. Bounded by **`class_expansion_policy`** — a deny-list held
  as data a pharmacist can read, seeded with the 14 CI object classes over the `>20 descendant classes` discovery heuristic
  (**all PE, not one MoA**): 11 denied as abstract organ-system buckets, 3 explicitly allowed. **The deny-list filters the
  rule's object class, never the walk** — `Decreased Coagulation Activity` is a descendant of a denied root and must still
  expand, which is how a rule reaches warfarin, apixaban and aspirin. Plus `ci_axis.expands_descendants` per predicate and
  `gap_unreviewed_expansion_root`, a fourth question kind, so the list cannot rot silently across releases. 384 tests. Residue
  filed as #31 — **closed by the interaction debt round** (`gap_dead_by_expansion_policy`).
- **Plan B review round ✅ DONE** (`db/012`, PR #38). The review of #32 found no defect in the expanded read path, and **five
  gaps between what `db/010`'s comments legislate and its DDL does**: the recursive walk becomes one view
  (**`ci_class_subtree`**) instead of three copies of itself; `gap_unreviewed_expansion_root` joins `ci_axis`, so it stops
  asking whether a class should expand when its predicates cannot; `expansion_policy_unresolved` gains a consumer in
  `medrt_run`, having shipped as a detector nothing read; `class_expansion_policy.source` gains the CHECK every other `source`
  column has; and two `COMMENT ON`s stop overclaiming — `expands_descendants` is a recall-safe *default*, not a gate, and the
  walk is **source-blind** (`class_parent` carries no `source`, so a transitive walk can cross vocabularies — **still latent
  after 5b**). Row set unchanged. 419 tests. Follow-ups: #36, #37 — #35 is closed by the expansion-policy history round below.
- **Plan C — the accumulation model ✅ DONE** (`db/020`–`db/024`; spec §4–§8 / §11 steps 6–7; plan:
  [plan-c](superpowers/plans/2026-08-01-plan-c-accumulation-model.md)). Gated by 5b, which had landed. The model the pairwise
  projection cannot express — **many drugs, one effect that adds up** — plus **groups**, the role-based exception where
  members play different parts and a count is meaningless. Five curated tables, two read views (spec §8's output contract),
  four gap views, **gap kinds 8–11**, `accumulation.py` — the single writer plus the two PURE rules a consumer applies.
  **Ships with an EMPTY curation set** (§11 step 7); curation is step 8. **No new source**, but drugref becomes an authority
  in its own registry (`source = 'DRUGREF'`, all three places extended together). **748 tests.**

**`db/023`–`db/024` are the review round on it**, five findings each measured rather than reasoned: the generic single-live
trigger was **unindexable and therefore quadratic** (2,000 rows 5,773 ms → **42 ms**, linear, via equality predicates +
partial `<table>_live_key` indexes); `gap_uncurated_threshold` cleared on promotions that regraded **nobody**, so it now gates
on unreviewed MEMBERS; `interaction_group_assertion` gained the `applies` ruling column `db/020` gave the other two
tables but not it, so a group can be **retired as a whole**; `interaction_group_member_moiety`'s deliberate
non-uniqueness is now stated, not merely true. Costliest:
`gap_ineffective_contribution` named `class_subtree` twice in a **correlated** subquery, re-running the 22,754-row closure
**per curated row** — **59 s** for 400 promotions, **465 ms** once `db/024` hoists the walk out. A synthetic probe missed it:
its fixture had no DAG edges. **Measure recursion against a real DAG or do not measure it.**

**Measured against the real releases**, whole chain 110 s, **every prior figure reproduced exactly** (19,438 ·
3,634/3,961/18,639 · 5,963/8,507 · 9,471 · 1,442 · 103 · 14,674/154 · 168/422 · the seven gap counts), `ddi_candidate_pair`
**unchanged at 21,664**, filtered lookup **3.1 ms** — the regression this slice most had to avoid. New: `class_subtree`
**22,754** · `gap_uncurated_additive_effect` **381** of 1,873 PE classes · the other three gap views and both read views **0**
· **18,834** questions, 11 kinds.

**Three things the design document was wrong about, each found by test or measurement.** (1) Spec §5.0's partial unique index
for single-live **cannot work** on a table whose corrections preserve the natural key, so the deferred constraint trigger
`db/007` invented for `question_state` is generalised — published as `decisions/correcting-a-curated-assertion.md`. (2)
**Nothing could be RETIRED**: supersession must point at a later row with the same key, so
`interaction_group_member.satisfies_role` and `additive_effect.accumulates` make §5.3's "superseding the last member of a role
removes the role" implementable at all. (3) Generalising `ci_class_subtree` instead of adding a second walk was measured and
**rejected**: identical rows, **5× slower**, because root-scoping is what makes it cheap. **Not done here, deliberately:** any
curation, any `DRUGREF`-minted class — §6 says mint only where the release says nothing. **#35 is closed** by the round below,
which moves `class_expansion_policy` onto this same append-only shape — the fifth table it now covers.
- **Ingest-operability round ✅ DONE** (#16, #47; `db/025`–`db/026`; spec:
  [ingest-operability](superpowers/specs/2026-08-02-drugref-ingest-operability-design.md)). A debt round: no new source, no
  clinical claim. Six orchestrators wrote `ingest_run` **inside the transaction that did the work**, so a crash rolled the
  provenance away and `finished_at`'s "started, never finished" state could never be observed; `pyproject.toml` had no
  `[project.scripts]`, so an ingest ran only from a test or a REPL. **`provenance.py`** is now the only writer of a run
  record, pinned by two contract tests that grep the tree: `open_run` commits in its own transaction — **the commit *is* the
  feature** — while `finish_run` deliberately does not, so an orchestrator takes two transactions on one connection.
  **`db/025`** adds `ingest_run.writer` (NOT NULL, no DEFAULT), since source `MED-RT` has **two** writers whose checksums
  legitimately differ (#39 one layer up), plus `loaded_release` (per `source, writer`) and `ingest_run_incomplete`, **which
  could only ever have been empty before this round**; historical rows carry `'unattributed'`. **A `drugref` console script**:
  `migrate`, `status`, one `ingest` subcommand per orchestrator, and `ingest chain`, which runs **the steps whose
  `--<source>-release` flag was given** in a fixed order, resolves inputs by documented globs (**zero matches and several
  matches are both errors**, resolved before any step runs). The order is a constant, but **only UNII-first is a data
  dependency** — every other feed joins to the `identity_claim` rows (or `display_name`) UNII registers; `medrt` before
  `mesh-relations` is convention only — the PR review round corrected both the comment claiming a read that does not
  happen and the test that had asserted the pair as a dependency. `chebi.py`, the orchestrator the foundation review
  missed, gained the try/rollback/logging the other five have. **788 tests.**

**Measuring #47 turned up two findings, both about `db/018`'s own justifications** for widening `gap_unmatched_ingredient`'s
tie-break, both false by the time #47 arrived. (1) "`classification` wins alphabetically" — but `class_contraindication`,
**the value the issue itself proposes**, sorts *before* it, so `db/026` ships **`contraindication_class`**. (2) "and by being
the bucket with a `name`" — measured on the real releases, **0 of 4,389 rows carry a name in any bucket** while **1,430 RxCUIs
sit in more than one**: live on real data and simply unobservable. The view now prefers a named row explicitly, pinned on
controlled input and verified by mutation since the release cannot exercise that branch.

**Measured end to end through the new chain** (fresh `drugref_ops`, **110.37 s**, no workarounds): the new
`contraindication_class` bucket **99** · `classification`/`contraindication`/`indication` **2,137/826/1,426** ·
`gap_unmatched_ingredient` **2,150**, `open_question` **18,834**, `ddi_candidate_pair` **21,664** — all unchanged ·
`loaded_release` **4 rows**, both MED-RT writers visible · `ingest_run_incomplete` **0**. **The plan text carried three
defects, each caught by an implementer measuring rather than reading** (the writer count, an error-message assertion
contradicting its own test, a chain glob naming `UNII_Names_*.txt`) — the final whole-branch review found the plan STILL
asserting all three, plus a wheel-installed `drugref migrate` applying nothing while printing "migrations applied", no `.sql`
shipped and `Path.glob` on a missing directory silent. **A plan is a claim about the code; correcting it only in the code
leaves it wrong.**
- **The expansion-policy history round ✅ DONE** (#35; `db/027`; spec: [expansion-policy
  history](superpowers/specs/2026-08-03-drugref-expansion-policy-history-design.md)). `class_expansion_policy` — the curator
  table that gates recall by deciding whether a class-level contraindication expands over the DAG — was the last curated table
  still edited in place: a revised deny/allow decision overwrote its own rationale, and a single `UPDATE` could remove
  thousands of candidate pairs with no audit row. It now sits on Plan C's append-only overlay floor, **the mechanism's fifth
  table**: surrogate `policy_id` identity PK (the natural key `(source, source_code)` deliberately stops being unique, since a
  correction preserves it), one-way `superseded_by`, both `db/020` trigger functions reused unchanged over a partial
  `class_expansion_policy_live_key` index. A third `decision` value, **`withdrawn`**, is new — supersession alone can never
  RETIRE a judgement, and absent means *unreviewed*, which expands **and** raises a question, so `withdrawn` cannot be folded
  into `allow`. All **four** readers (`ddi_candidate_pair`, `gap_unreviewed_expansion_root`, `gap_dead_by_expansion_policy`,
  `expansion_policy_unresolved`) now route through one view, `class_expansion_policy_current`. `interactions.py` gained
  `record_expansion_decision`, `withdraw_expansion_decision`, `NoLiveDecisionError`.

**Measured** on a fresh `drugref_policy`, built from the real releases, chain wall-clock **103.28 s**: `ddi_candidate_pair`
**21,664** — unchanged, the one figure that had to hold · `gap_dead_by_expansion_policy` **1** ·
`gap_unreviewed_expansion_root` **0** · `open_question` **18,834** · `class_expansion_policy` **14** rows, **14** binding ·
`expansion_policy_unresolved` **0**. Hot-path filtered `ddi_candidate_pair` lookup **2.876 ms** against the 3.1 ms this
project has recorded — same order, no regression. **810 tests** (788 at branch start).

Filed, deliberately not fixed in this round: [#59](https://github.com/cairn-ehr/drugref/issues/59) — the insert-then-supersede
rule lives in **three** places (`accumulation._supersede`, `questions.set_state` since `db/007`,
`interactions.record_expansion_decision`), so the "third owner" trigger has already fired; deferred because this round chose
not to widen its blast radius, not because nothing triggered it ·
[#60](https://github.com/cairn-ehr/drugref/issues/60) — `drugref ingest chain` cannot
run all four sources together, since `mesh` and `mesh-relations` share `desc*.gz`/`supp*.gz` but take different release tags
and `check_release_agreement` refuses; use the four `ingest <source>` subcommands in `STEPS` order meanwhile, as this round's
own measurement did · [#61](https://github.com/cairn-ehr/drugref/issues/61) — `DELETE` and re-keying are both refused now, so
an operator acting on `medrt_run`'s stale-decision warning has no supported surface; a `drugref policy` subcommand belongs
with 5c's curation tooling · [#63](https://github.com/cairn-ehr/drugref/issues/63) — this file and HANDOVER are rewritten
wholesale each round, so their git history answers nothing (raised by the #62 review).
- **The policy-surface debt round ✅ DONE** (#59, #60, #61, #63; spec: [policy-surface debt
  round](superpowers/specs/2026-08-05-drugref-policy-surface-debt-round-design.md)). The four follow-ups the
  expansion-policy history round filed against itself, cleared together: **no new SQL, no new ingest logic.**
  **#59** — the insert-then-supersede rule (`accumulation._supersede`, `questions.set_state`,
  `interactions.record_expansion_decision`) becomes one primitive, `overlay.supersede`, all three owners on it with
  the SQL semantically unchanged (verified natural-key-by-natural-key against `db/007`, `db/020`, `db/027`). **#60**
  — `IngestStep` gains `secondary`, the inputs a step *reads but does not date*; `check_release_agreement` skips
  them, so `mesh-relations` can read `desc*.gz`/`supp*.gz` without claiming a release for them, and the documented
  four-source `ingest chain` invocation stops refusing itself. **#61** — `drugref policy record|withdraw|show`, in a
  new `cli_policy.py` (extracted from `cli.py` to hold CLAUDE.md's ~500-line rule; `cli.py` 429, `cli_policy.py`
  137), gives an operator the surface `medrt_run`'s "re-key or withdraw" warning has named since db/027 but had
  nothing to point at; the CLI refuses `--decision withdrawn` (only `policy withdraw` may retract a decision — it
  alone carries `NoLiveDecisionError` and the retracted class's name forward), while the library function underneath
  still accepts the value on purpose. **#63** — the HANDOVER/PROJECT-NOTES split (Task 5) is this round's own
  documentation discipline, not new work here.

  **Measured on a fresh `drugref_policy_cli`, through the EXACT invocation #60 says is refused** — it ran (before
  this round it failed pre-flight with *"desc2026.gz is read by both mesh and mesh-relations, which were given
  different release tags"*): wall-clock **113.99 s** (94.78 s user + 2.57 s system, 85% CPU). Every published figure
  reproduced exactly, as it had to — this round changed no SQL and no ingest logic: `ddi_candidate_pair` **21,664** ·
  `open_question` **18,834** · `gap_dead_by_expansion_policy` **1** · `gap_unreviewed_expansion_root` **0** ·
  `expansion_policy_unresolved` **0** · `class_expansion_policy` **14** rows, **14** binding · `loaded_release` **4**
  · `ingest_run_incomplete` **0**. `drugref policy` exercised against that same database: `withdraw` on
  `N0000009020` moved `gap_unreviewed_expansion_root` from 0 to 1, and `policy show` reported the two-row history
  (the seeded `deny`, then the new `withdrawn`) with the live row marked. **844 tests** at the end of the branch
  (810 at branch start; 831 at this measurement, +4 whole-branch review, +9 PR-#64 review round),
  `ruff check src tests` and `mkdocs build --strict` clean.

  **The PR-#64 review round took back one thing this round had introduced.** `except psycopg.errors.CheckViolation`
  had been added to `cli.main`'s `try` — which wraps *every* handler, ingest included — so an ingest defect printed
  one context-free line and exited 2, this CLI's operator-error code. It moved to `cli_policy._write`, where the
  failing value demonstrably came off the command line, and got better there: the message now quotes
  `pg_get_constraintdef`, so an operator learns what the CHECK accepts by reading the CHECK rather than from a
  second copy in Python. Also fixed: `policy show` asserted flatly that an unruled class raises a question, 25 lines
  below the comment explaining why that does not always follow (and a test had pinned the false sentence); `show`
  accepted a blank half of the natural key and answered about a class that cannot exist; `medrt_run`'s remedy
  trailed off in `...` where all five flags are `required=True`; and the HANDOVER line bound was stated in three
  files, two of which disagreed while the file exceeded both. Line-length enforcement is
  [issue 66](https://github.com/cairn-ehr/drugref/issues/66) — `ruff` runs its default rule set, which omits `E501`.

  **This round also reopened [#61](https://github.com/cairn-ehr/drugref/issues/61)**, closed in error by
  `92baaea`'s own commit body — "Filed rather than fixed: #61 …" still puts the number directly after `fixed:`, and
  GitHub's linker matches on token adjacency, not on the sentence's meaning. Reopened after checking `build_parser`
  directly: nothing #61 asked for existed yet. **The fourth occurrence of the sweep-closed-but-unfixed pattern**
  (#31, #35, #40, #61), and the first where the author was deliberately writing prose to avoid it — restated as the
  standing rule in `docs/HANDOVER.md`: keep the number away from `close`/`fix`/`resolve` in any inflection.
- **Floor hardening** — close the `TRUNCATE` + table-owning-role bypass (row-level triggers don't cover them) via **RLS +
  privilege separation** — the full floor design §7 always envisioned (design §10 tension G). **Note the test-suite coupling**
  — **THE COUNT USED TO LIVE HERE AND WAS WRONG FOUR TIMES**: three, seven, nine, then **eleven while the real figure was
  twenty**, the last of them surviving a round that edited this very file and added a truncate to it. A number restated away
  from anything that checks it rots — which is issue 146 exactly, one file over — so the number is gone and the measurement
  is the instruction: **run `grep -l TRUNCATE tests/*.py` and read the answer off the suite.** What matters here is not the
  count but the shape: most of those files `TRUNCATE` the drugref tables in an autouse fixture because their orchestrators
  commit internally and so escape the `conn` fixture's rollback; `mesh_rel_fixtures.py` is a shared helper rather than a test
  module, holding the one truncate both MeSH-keyed test modules use; and `conftest.py`'s `an_uningested_registry` is the one
  that deliberately does **not** commit (issue 146's round). Those fixtures
  depend on precisely the bypass this item closes, so hardening the floor must land together with a replacement isolation
  strategy (a privileged test role, or per-test schemas) or the suite stops being able to reset itself.
- **Production ingest** — batch-commit large real feeds; the verify-before-production checklist (ChEBI/UNII/MED-RT licence
  deeds; grow the closed crosswalk + allow-list toward completeness). Note the moiety gate is the binding constraint on
  classification yield: MED-RT classifies 6,012 ingredients, so class coverage grows with the registry, not with more MED-RT
  parsing.
- **`EPC`-adjacent MED-RT content not yet used** — `EXT` concepts, and the class→class `has_*` assertions (an EPC declaring
  its own mechanism/effect) which would let class-level knowledge inherit along the DAG.
