# Architecture

drugref is an **advisory, fit-for-purpose** service: ingest and normalisation are
written in plain Python (fast iteration over brittle upstream feeds), but **data
integrity is enforced in the database, not in application code** — constraints,
triggers, and (later) row-level security. The substrate is Python 3.12 + `uv`,
`psycopg` v3, and PostgreSQL ≥ 18.

## Two orthogonal structures

drugref models medicines as two independent graphs that a moiety sits in at once:

```text
Composition tree — is made of, downward

Active moiety ──> Specific substance ──> Clinical drug ──> Product
                  salt/ester/hydrate     strength + form    local tier

Classification DAG — is a kind of

Class ──> Class
  ^
  └──── an active moiety can be a member of many classes
```

1. **Composition tree** (*is-made-of*): active moiety → specific substance → clinical
   drug → product. Product is the local tier.
2. **Classification DAG** (*is-a-kind-of*): `class ⊂ class`; a moiety belongs to many
   classes across several axes (chemical / mechanism / therapeutic) — many-to-many, a
   link, never a parent foreign key.

Curated knowledge attaches to nodes in **either** structure and **inherits along the
edges** (down the tree, up through a moiety's classes) — curate once, apply widely.

## The hybrid store

Two kinds of data with opposite update semantics live side by side:

- **Rebuildable projections** — everything ingested from a public feed. Drop-and-rebuild
  per source, version-pinned, provenance-tagged via `ingest_run`. A new upstream release
  cleanly replaces its own projection.
- **An append-only, signed overlay** — curated knowledge (the durable value-add, e.g.
  interaction severity and management). Never overwritten; corrections supersede.
  Signatures are **detached**, in their own insert-only table rather than a column, so a
  row can be signed at any time — including long after it was written — and can carry
  more than one signature when a second reviewer counter-signs.

See the decision records on the [hybrid store](../decisions/hybrid-store.md) and
[signing the curated overlay](../decisions/signing-the-curated-overlay.md).

## Three standings of a fact

Every statement drugref serves carries one of three standings, and no read path lets
one pass for another:

| standing | example | where it comes from |
| --- | --- | --- |
| **Candidate** | a MED-RT class contraindication expanded to a drug pair; a DrugCentral pair with the VA's severity band | an ingested source's own assertion, kept as the source made it |
| **Label evidence** | "this label names warfarin in its interaction section"; "this label says the drug raises potassium" | machine-read from US prescription labels, with a citation and a bounded quote; never an assertion |
| **Curated** | a graded interaction rule; a lab-effect ruling | a named reviewer's judgement, append-only, against a stated release, and signable |

Questions nobody has answered yet are published as gaps in an open-question register,
which is what the review queue reads. **Absence is never reported as safety**: a member
with nothing recorded is *not confirmed*, a drug in no allergy group is *unplaced*, and
a label read that found nothing is *unavailable context*, never "no effect".

## Lab effects

Drug effects on laboratory values key to drugref's **own analytes** (potassium, INR,
creatinine, …), each derived from a MeSH descriptor, and a direction. LOINC codes never
enter drugref's tables; a consumer maps the analytes to its own LOINC-coded results. A
statement's role (causes, more dangerous, monitoring, interferes) is machine-read and
unconfirmed until a curator rules, and a curator's ruling replaces only the readings it
actually reviewed. See [lab effects are keyed to drugref's own
analytes](../decisions/lab-effects-keyed-to-analytes.md).

## Decision audit

drugref is decision support, so it must be able to say what was known when a decision
was made:

- **The release tag is the anchor.** A view names the release the database answers from
  and whether it has drifted since; command-line answers print it first.
- **Inputs are archived.** With `DRUGREF_ARCHIVE` set, every ingest keeps its input
  files content-addressed; publishing a release writes a release record and a curated
  export (reviewer accounts' public profiles and keys included, never credentials), and
  a release can be replayed into an empty database to show what did not reproduce.
- **Reach is ledgered.** Every pair a ruling ever graded is recorded by deferred database
  triggers, whichever program wrote the ruling. A pair that stops being graded is a
  *departure* and is flagged on every answer until a curator acknowledges it.

See [release tag as the decision-audit anchor](../decisions/release-tag-as-the-audit-anchor.md)
and [a reviewed grade never vanishes silently](../decisions/a-reviewed-grade-never-vanishes-silently.md).

## The clinical-review boundary

The reviewer is a desktop client, not a database administration tool. Privileged
operations cross four explicit boundaries:

```text
Svelte WebView
    │ typed Tauri commands
    ▼
Rust desktop core ───── local encryption ─────> Stronghold private key
    │ HTTPS + bearer session
    ▼
Rust reviewer service
    │ authorised transactions; public keys and detached signatures only
    ▼
PostgreSQL
```

- **Svelte** renders typed queue, history and confirmation data. It never receives a
  bearer token, database credential, private key or raw canonical signing bytes.
- **The Tauri core** owns sessions, device-local Stronghold keys, canonical payload
  construction and local Ed25519 signing.
- **The reviewer service** authenticates and authorises requests, independently
  rebuilds every submitted signing payload and owns the append-then-supersede
  transactions.
- **PostgreSQL** enforces append-only account, clinical revision, key-status and
  signature history. Ingested candidates remain distinct from curated judgements.

Clinical rules that both the command line and the reviewer service apply — what an
acknowledgement closes, which drug left a class, that only one ruling per key is live —
are written once, as PostgreSQL functions and constraints, so the two callers cannot
disagree. The service also verifies, not merely looks up, every signature it reports as
valid.

Authentication and clinical attestation are deliberately separate. A valid session
authorises an action now; a detached signature proves that an enrolled private key
attested to exact content. Neither substitutes for the other.

See the [reviewer manual](../user-manual/index.md) for the human workflow and the
[reviewer foundation design](https://github.com/cairn-ehr/drugref/blob/main/docs/superpowers/specs/2026-08-17-drugref-reviewer-gui-foundation-design.md)
for the full threat-boundary derivation.

## Immortal identity & append-only claims

Every active moiety has its own **immortal `moiety_uuid`** — a `UUIDv5` derived
deterministically from its UNII and pinned forever. External identifiers attach as
**append-only claims**; corrections *supersede* rather than overwrite. Two decision
records cover this: [immortal moiety identity](../decisions/immortal-moiety-identity.md)
and [append-only claims](../decisions/append-only-claims.md).

## Classification & membership

Drug classes come from **MED-RT** (mechanism of action, physiologic effect, therapeutic
class, and more), **MeSH pharmacologic actions** and **FDA's CYP/transporter table**
(potency classes such as "strong CYP3A inhibitors"), in a single source-neutral class
registry. A moiety joins a class through identifier claims drugref already holds
(`RXNORM_IN` for MED-RT; UNII / CAS for MeSH; the display or UNII official name for
FDA's table). Class edges are **rebuildable
projections**, deliberately outside the append-only floor.

## Where the parts live

Ingest parsers are **pure and streaming** (no database access); orchestrators
(`ingest/*_run.py`) own the transaction and are the only feed writers.

| path | what is there |
| --- | --- |
| `src/drugref/ingest/` | one parser and one orchestrator per upstream source |
| `src/drugref/` | the read paths, curated writers, signing, release and audit code, and the `drugref` command line (`cli*.py`) |
| `db/` | ordered migrations: the schema and every database-enforced invariant |
| `reviewer-domain/` | the typed Rust API shared by the service and the desktop core |
| `reviewer-service/` | the authenticated Axum/SQLx review service |
| `reviewer-app/` | the Tauri 2 + Svelte desktop application |
| `tools/` | measurement probes whose output the dated results records quote |

For the full derivation of any slice, see the design specs in the
[repository](https://github.com/cairn-ehr/drugref/tree/main/docs/superpowers/specs).
