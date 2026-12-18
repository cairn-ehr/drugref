# drugref.org — an open drug-information commons

drugref.org is a public-good drug-information service: a registry of active drug
**moieties**, each with an **immortal identity** and transparent, append-only links
to the world's open drug vocabularies. Any EHR, pharmacy system, prescribing tool,
or research pipeline can consume it on equal footing — free software, free data,
reproducible from source.

!!! info "Status — under active development"
    Built: the global moiety spine with searchable names; classification (MED-RT, MeSH,
    FDA CYP potency classes); the GSRS composition tree; candidate interaction
    knowledge from four open sources, including every US prescription label's
    interaction section; drug–condition contraindications and indications; class profiles; allergy groups; drug effects on laboratory
    values; the append-only, signed curated overlay; a decision audit that can replay a
    release; and a desktop clinical-review application. The general public API and
    release packaging are still to come, and several clinical reads by the project owner
    are pending. Follow progress [on GitHub](https://github.com/cairn-ehr/drugref).

## Why it exists

Reliable drug reference data — what a substance *is*, how it is classified, what it
interacts with — sits behind proprietary licences in most of the world. That locks
safe-prescribing support to whoever can pay, and locks health-IT projects into
vendors. drugref takes the opposite stance: the **identity and knowledge layer of
medicines is a commons**, built entirely from public-domain and openly licensed
sources, and published under licences that keep it open for everyone, forever.

## What it provides

- **Immortal substance identity** — every active moiety gets a stable UUID that never
  changes and is never reused, minted deterministically so independent installations
  agree without coordination.
- **Cross-vocabulary claims** — append-only, auditable links from each moiety to UNII,
  InChIKey, CAS, ChEBI, RxNorm and more. Corrections supersede; they never overwrite
  history.
- **Classification** — a source-neutral drug-class registry populated from MED-RT
  (mechanism of action, physiologic effect, therapeutic class), MeSH pharmacologic
  actions and FDA's CYP/transporter potency classes.
- **Searchable names** — a drug is found by its US, British and Australian names alike
  (*acetaminophen* and *paracetamol*, *lignocaine* and *lidocaine*).
- **Interaction evidence** — candidate drug–drug pairs from MED-RT class rules, the ONC
  high-priority list, DrugCentral's NDF-RT pairs, and the drugs and classes named in US
  prescription labels, each with its source and citation; the advisory foundation for
  interaction checking, clearly tiered by evidence.
- **Drug–condition knowledge** — contraindications expanded *down* the disease tree
  (a rule on *Epilepsy* reaches a patient coded *Temporal Lobe Epilepsy*) and
  indications generalised *up* it, both over a MeSH-keyed condition registry.
- **Composition tree** — which registered moieties a specific substance (a salt, a
  hydrate) is composed of, from the FDA/NCATS GSRS public data dump.
- **Class profiles** — what a drug class has, how each member stands against it, and
  what labels say about the class.
- **Allergy groups** — whether a prescribed drug falls in the same allergy group as a
  recorded allergen, with the path; "unplaced" says plainly when nothing was checked.
- **Drug effects on laboratory values** — which analyte a drug moves, in which
  direction and role (causes, makes more dangerous, monitoring, interferes with the
  assay), with quoted label evidence and curator rulings.
- **Human clinical review** — an authenticated desktop app for annotations,
  citation-only evidence, append-only clinical revisions and lab-effect rulings,
  complete-payload sign-off, pending counter-signatures, account administration and
  public-key trust. Private signing keys remain encrypted on the reviewer's device.
- **Decision audit** — every answer names the release it came from; a release can be
  rebuilt from its archived inputs, and a reviewed grade that stops reaching a drug is
  flagged until a curator acknowledges it.

## Two tiers

drugref is built in two tiers: the **global tier** (jurisdiction-independent substance
identity, chemistry, classes, interactions — being built first, in this repository)
and a later **local tier** for country-specific packaging, product, and subsidy data.

## How to read these docs

- [Architecture](architecture/index.md) — how drugref is built.
- [Design decisions](decisions/index.md) — why it is built that way (the decisions that
  currently stand).
- [Principles](principles/index.md) — the invariants everything else follows from.
- [Data sources & licensing](sources/index.md) — where the data comes from and the
  licence rules that govern it.
- [Roadmap](roadmap/index.md) — what is done and what is next.
- [Reviewer manual](user-manual/index.md) — how clinical review, signing and
  administration work in the desktop app.
- [Command-line guide](user-manual/command-line.md) — building, querying, curating,
  signing and auditing from a terminal.
- [Developer guide](developer/index.md) — how the codebase is divided and how to run
  its main checks.
