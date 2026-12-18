# Roadmap

drugref's **global tier** is built bottom-up — substance identity → chemistry → classes
→ interactions and other clinical knowledge — followed by the public API and the local
(country-specific) tier. It is an advisory reference-data service and never sits on
Cairn's signed inter-node wire core.

This is a reader-friendly summary, current to December 2026. The working roadmap, with
every measured figure, lives in the
[repository](https://github.com/cairn-ehr/drugref/blob/main/docs/ROADMAP.md).

## Built so far

### Identity and structure

- **Identity spine** — active-moiety registry with immortal UUIDs and append-only
  cross-reference claims, seeded from UNII / ChEBI / INN / RxNorm.
- **Searchable names** — a drug can be found by its display name, its UNII official
  names (US spellings such as *acetaminophen*, *rifampin*, *albuterol*) and MeSH entry
  terms (British and Australian names such as *adrenaline*, *lignocaine*, *frusemide*).
  Cairn's allergy search reads this list.
- **Classification** — a source-neutral drug-class registry with MED-RT (mechanism of
  action, physiologic effect, therapeutic class, and more), MeSH pharmacologic actions
  and FDA's CYP/transporter potency classes ("strong CYP3A inhibitors"), plus
  moiety↔class membership.
- **Composition tree** — which registered moieties a specific substance (a salt, a
  hydrate) is composed of, and which of them the release marks pharmacologically
  active, from the FDA/NCATS GSRS public data dump — see
  [GSRS relationship direction](../decisions/gsrs-relationship-direction.md).

### Candidate knowledge (advisory, never an alert on its own)

- **Interaction candidates from four sources** — MED-RT mechanism/effect
  contraindications expanded to drug–drug pairs at read time; the ONC high-priority list;
  DrugCentral's NDF-RT pairs with the VA's own severity band (see
  [the candidate tier carries an upstream severity](../decisions/upstream-severity-is-data.md));
  and the drugs and drug classes named in the
  drug-interaction section of every US prescription label (SPL), with a citation and a
  bounded quoted window (see [bundling a quoted window](../decisions/bundling-a-quoted-window.md)
  and [a label naming two drugs is evidence, not an assertion](../decisions/evidence-is-not-an-assertion.md)).
- **Drug–condition knowledge** — contraindications over a MeSH condition registry,
  expanded **down** the disease tree so a rule written against *Epilepsy* reaches a
  patient coded *Temporal Lobe Epilepsy*; and indications (`may_treat`, `may_prevent`,
  `may_diagnose`, `induces`) generalised **up** it at read time and never down — see
  [an indication does not expand down the disease tree](../decisions/indications-do-not-expand.md).
- **Class profiles** — what a drug class has (asserted, or observed over at least 75% of
  its direct members), each member's standing against it, what is peculiar to a member,
  and what labels say about the class. A member with nothing recorded is **not
  confirmed**, never "safe", and becomes a question on the worklist.
- **Allergy groups** — a MeSH-seeded penicillin group behind a reviewed allow-list, and
  an allergy check answering *match*, *no-match* or *unplaced* (not checked), with the
  path. Cross-reactivity (for example a cephalosporin in a penicillin allergy) is not
  modelled yet, so a no-match is never "safe" for it — see
  [an allergy group is an allow-listed root](../decisions/allergy-groups-allow-list.md).
- **Drug effects on laboratory values** — for a drug or class: which analyte moves, in
  which direction, and in which role (causes it, makes it more dangerous, defines
  monitoring, or interferes with the result). Read from US prescription labels with a
  strength grade and quoted evidence, keyed to drugref's own MeSH-derived analytes —
  see [lab effects are keyed to drugref's own analytes](../decisions/lab-effects-keyed-to-analytes.md).
  The first consumer is a laboratory-report triage tool in the Cairn family. The role is
  machine-read and unconfirmed until a curator rules.
- **Open-question registry** — every coverage gap is published as a queryable register
  that shrinks as coverage improves.

### Curated knowledge (the overlay)

- **The curated overlay** — an append-only correction mechanism (supersession, never
  overwrite) shared by every curated table: interaction rules at class and drug grain,
  drug–condition pairs, class properties, lab effects and class-expansion policy. Every
  row names its reviewer and the release it was reviewed against.
- **First curated content** — the ONC high-priority drug–drug interaction list
  (Phansalkar 2012), carrying severity, mechanism, management and evidence grading, and
  signed as it is written. Four of the list's fifteen entries shipped; the other eleven
  were withheld because their classes were therapeutic rather than mechanistic, and a
  class-level rule is only trustworthy when the class was defined by the mechanism the
  interaction runs on — see [the ONC high-priority floor](../decisions/the-onc-high-priority-floor.md).
- **Signing** — curator-held Ed25519 keys signing individual judgements, an
  institutional key signing a per-release content manifest that catches omission as well
  as alteration, a key registry with time-scoped and blanket revocation, and a
  published status that tells an unknown key from a revoked one. A signature is
  published as metadata and **never gates a read** — see
  [signing the curated overlay](../decisions/signing-the-curated-overlay.md).

### Decision audit

- **Release tag as the anchor** — every answer names the release the database answers
  from and whether it has changed since. With an archive configured, every ingest keeps
  its input files, a published release carries a release record and a curated export,
  and a release can be **replayed** into an empty database to show what did not
  reproduce — see [release tag as the decision-audit anchor](../decisions/release-tag-as-the-audit-anchor.md).
- **A reviewed grade never vanishes silently** — every pair a ruling ever graded is
  recorded. When a drug leaves a class and a reviewed grade stops reaching a pair, every
  answer says **CHANGED SINCE REVIEW** until a curator acknowledges the departure,
  drug by drug, with a reason and a signature — see
  [a reviewed grade never vanishes silently](../decisions/a-reviewed-grade-never-vanishes-silently.md).

### Tools

- **Clinical reviewer application** — a cross-platform Tauri/Svelte desktop app over an
  authenticated Rust service: the review queue, research notes and citation-only
  evidence, immutable interaction and condition revisions, lab-effect rulings for drugs
  and whole classes (including withdrawal), departed-grade acknowledgements,
  device-local signing keys with exact-payload sign-off, pending signatures, account
  administration and public-key trust. See the [reviewer manual](../user-manual/index.md).
- **Command-line interface** — `drugref` builds, queries, curates, signs and audits;
  see the [command-line guide](../user-manual/command-line.md).
- **Continuous integration** — every change runs the Python suite against PostgreSQL
  18, lint, the Rust service and desktop-core tests (including live database tests),
  the desktop app's TypeScript tests and a strict documentation build.

### Local tier proof

- **Australia (PBS)** — a minimal PBS product layer bridged to the global moiety spine
  by name, the only licence-clean join, proving the local-tier pattern of jurisdiction
  scoping and structural encumbrance quarantine. drugref ships the ingest code and
  schema only; each node supplies its own licensed data.

## In progress

- **Clinical reads awaiting the project owner** — the lab-effect reader's precision
  sample, the label class-mention reader's precision sample, and three class-profile spot
  checks (beta blockers, ACE inhibitors, SSRIs). Each is a gate before the figures are
  relied on.
- **Lab effects, step 4 remainder** — rulings on interferences nobody asked about (such
  as biotin), and a class-level "does not hold" with a preview naming every member it
  would give "no effect".
- **Design calls** — whether interaction rulings should reach the prescribing-alert
  path; how MED-RT's catch-all classes are treated; renaming moieties whose `INN` claim
  is not the INN; turning "non-X" label phrases into statements about the rest of a
  class.

## Next

- **Allergy cross-reactivity** — curated, cited groups at the R1 side-chain grain rather
  than a blanket penicillin–cephalosporin rule, and a clinical reviewer for the
  allergy allow-list.
- **Brand names to composition** — so a brand (for example *Augmentin*) finds the
  moieties it contains.
- **Pregnancy and lactation** — sources measured (MED-RT floor, LactMed, the Spanish and
  French product information); design waits on a clinician review of the extraction.
- **Clinical drugs** — moiety + strength + form, built on the composition tree.
- **Public HTTP API** — the co-equal-consumer interface; any EHR / pharmacy / app on the
  same footing.
- **Production build** — every source re-ingested on current releases with the archive
  set, and the outstanding licence confirmations resolved before anything is
  redistributed.
- **Local tier, continued** — pricing, restriction texts, TGA ARTG, and the same
  pattern in other jurisdictions.
