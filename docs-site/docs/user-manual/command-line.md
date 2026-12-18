# Command-line guide

The `drugref` command is the operator's and curator's tool: it builds a database from
the upstream releases, answers questions about drugs and classes, records curated
judgements, signs them, and reconstructs what was known when a decision was made. The
[reviewer app](index.md) covers the same clinical review for people who prefer a
desktop screen; both write through the same database rules, so they cannot disagree.

This page is a map of the commands, not a full reference. Every command prints its
own options with `--help`, and that text is the reference.

!!! warning "Advisory reference data"
    Everything drugref answers is advisory. Machine-read label evidence is marked as
    such and is never a confirmed property. **An empty answer is never "safe"**: "no
    match", "not confirmed", "no reading" and "unplaced" all mean drugref does not
    know, not that there is nothing to know.

## Setting up

drugref needs Python 3.12 or newer, [uv](https://docs.astral.sh/uv/) and a PostgreSQL
18 database you control. From a clone of the repository:

```sh
uv sync
export DRUGREF_DSN='postgresql://localhost/drugref'
uv run drugref migrate
uv run drugref status
```

`--dsn` overrides `DRUGREF_DSN` for one command, and `--log-level` (or
`DRUGREF_LOG_LEVEL`) sets how much is logged. `migrate` applies every numbered file
under `db/` that is not yet applied, and refuses when an applied file has changed.

`status` prints the release the database answers from, which upstream release each
writer last loaded, and any ingest run that started and never finished.

## Building the data

Each upstream source has its own `ingest` subcommand. A rebuild of one source replaces
only that source's data; curated rows are never touched by an ingest.

| command | what it loads |
| --- | --- |
| `ingest chain --downloads DIR --unii-release … --medrt-release …` | several core sources in dependency order from one directory (UNII, ChEBI, MED-RT, MeSH, MeSH relations, PBS, GSRS, ONC list); name a release tag for each source to include |
| `ingest unii`, `chebi`, `medrt`, `mesh`, `mesh-relations`, `gsrs`, `onchigh`, `pbs` | the same sources one at a time, for a partial re-ingest |
| `ingest fda-cyp --page FILE` | FDA's CYP and transporter examples table, from a saved copy of its web page |
| `ingest drugcentral --dump FILE --release TAG` | DrugCentral's interaction pairs (the NDF-RT part only); run after UNII and ChEBI |
| `ingest spl --openfda DIR --dailymed PARTS… --unii-names FILE --release TAG` | the drugs and drug classes named in US prescription labels' drug-interaction sections |
| `ingest spl-lab` (same inputs as `spl`) | label statements about drug effects on laboratory values; machine-read and not confirmed |
| `ingest moiety-names`, `ingest mesh-synonyms` | searchable names: UNII official names (US spellings) and MeSH entry terms (British and Australian names); run after `ingest unii` |
| `ingest allergy-groups` | allergy groups from MeSH and the reviewed allow-list; run after the chain |

The `pbs` source is the Australian local tier and is licence-encumbered: it belongs on a
node that holds its own licence, never in a shared build.

### Keeping the inputs: the archive

Set `DRUGREF_ARCHIVE` to an absolute directory **before** the first ingest. Every ingest
then keeps a content-addressed copy of the files it read, so a release can later be
rebuilt and checked. Without it, publishing still works but warns that the release
cannot be reconstructed, and publishing **refuses** if any run in the database was
ingested before the archive was set. A production database is therefore built from
nothing with the archive set.

## Asking questions

| command | answers |
| --- | --- |
| `interactions MOIETY [--with OTHER]` | drugref's curated interaction grades for one drug, or for a pair (both directions) |
| `profile class CLASS` | what a drug class has: asserted properties, properties observed over most of its members, what labels say about the class, and where members differ |
| `profile drug MOIETY [--lens CLASS]` | one drug seen through its classes |
| `allergy check PRESCRIBED ALLERGEN` | would the prescribed drug trigger a recorded allergy, with the path that connects them |

Drugs and classes are named by their UUIDs. Every answer starts with the **release
line**: the release the database answers from, and whether it has changed since.

Exit codes carry meaning so scripts can act on them:

- `interactions` exits **3** when an answer is incomplete. The two cases are a
  **CHANGED SINCE REVIEW** banner (a reviewed grade no longer reaches a pair it once
  graded, usually because a drug left a class) and an orphaned ruling. Both repeat
  until a curator deals with them.
- `allergy check` exits **0** for no match, **4** for a match and **3** for
  **unplaced**. Unplaced means the drug is in no allergy group, so nothing was checked.
  A no-match is not "safe" for cross-reactivity: a penicillin allergy against cefalexin
  answers no-match today, because no cross-reactivity rule exists yet.

## Recording judgements

Curated rows are append-only: a correction adds a new row that supersedes the old one,
and every row names who reviewed it and against which release.

| command | records |
| --- | --- |
| `curate onchigh --reviewed-by … --reviewed-against …` | grades for the ONC high-priority interaction list |
| `profile rule --class/--moiety … --verdict …` | a ruling on a class or drug property |
| `policy record / withdraw / show` | whether a class's rule expands over its subclasses, its withdrawal, and its history |
| `curate acknowledge-departure RULING DRUG --grain … --rationale …` | that a reviewed grade no longer reaching a drug is clinically correct; this ends its CHANGED SINCE REVIEW banner |

An acknowledgement names a drug that **left**: the banner's hint names those drugs and
says how many pairs each closes. A drug that stayed is refused. Each drug that left
needs its own acknowledgement and reason. `--reviewed-against` names the release the
decision was checked against. Use the command line for an acknowledgement the reviewer
app refuses because one of the ruling's classes has no recorded release.

If two writers race for the same record, the one that loses prints a single line saying
nothing was written; run it again after checking what the other wrote.

## Signing

A signature is published beside a row, and never decides whether the row is read.

| command | does |
| --- | --- |
| `keys generate --out FILE` | creates an Ed25519 key pair on disk (private key mode 0600, public key beside it) |
| `keys register / revoke / list` | adds a public key to the trusted registry, changes its status by correction, lists live keys |
| `sign --target-kind KIND --target-id ID --key FILE [--dry-run]` | signs one curated row or departure acknowledgement; `--dry-run` prints the exact content that would be signed |
| `verify --target-kind KIND --target-id ID` or `verify --release TAG` | checks a signature's mathematics, not only its registry status |
| `publish --release-tag TAG --published-by … --key FILE` | lists the live curated overlay, signs it as a release with the institution's key, and (with the archive set) writes a release record and a curated export |

Most reviewers sign from the [reviewer app](index.md), whose private keys stay
encrypted on the device.

## Auditing a decision

| command | shows |
| --- | --- |
| `audit departures` | every open departure, plus orphaned rulings; exits 3 when there are any, so it can gate a post-ingest checklist |
| `audit class-ruling ID` | which drugs a class ruling reached when it was made, and which it reaches now |
| `audit lab-effects` | lab-effect rulings that contradict each other |
| `audit archive [--release TAG]` | re-checks a release's archived input files |
| `audit replay --release TAG` | rebuilds a release into an empty database from the archive and reports what did not reproduce |

See [Release tag as the decision-audit anchor](../decisions/release-tag-as-the-audit-anchor.md)
and [A reviewed grade never vanishes silently](../decisions/a-reviewed-grade-never-vanishes-silently.md)
for why these exist.
