# drugref — lab-effect review and signing in the reviewer app (#294 step 4)

**Date:** 2026-11-29 · **Status:** design · **Issue:** #294 (step 4 of 4) · **Builds on:**
[lab-effects design](2026-11-27-drugref-lab-effects-design.md) §6.5, §12, §13 (the model, the review unit and
the rules for what a ruling answers), [quote windows](2026-11-29-drugref-lab-quote-windows-results.md) (the
stored label spans), and the reviewer rounds listed in ROADMAP § "Slice 6r" (queue, working records, curated
revisions, detached signing).

## 1. Intent

ReportTriage reads `lab_effect` to rank incoming lab reports. Today every row it reads is machine-read and
unconfirmed. This round lets a clinician, in the existing reviewer app, work the lab-effect worklist
(`gap_unconfirmed_label_lab_effect`, one item per drug and analyte), see the label statements behind each item
with their quoted spans, record rulings in `curated_lab_effect`, and sign each ruling, exactly as interaction rules
and condition contradictions are worked today.

**A ruling takes effect when it is saved, not when it is signed.** `db/092` follows the repo's standing rule that
a signature never gates a read: any live `holds` makes its `lab_effect` row `confirmed = true`, and any live
ruling closes the readings it answers, the moment the transaction commits. The signature records who vouched
for the row; it does not release it. The GUI therefore says so on the preview step ("this ruling is read by
consumers as soon as you submit it; signing comes after").

## 2. Goals, non-goals, anti-goals

**Goals.**
- A third queue kind, **lab effect**, one row per (drug, analyte) open in the worklist, listed, searched,
  filtered and counted with the other two.
- A lab-effect working panel: the open label readings with their quotes, the live rulings and their history,
  and a form that records one ruling at a time.
- Rulings written by the authenticated Rust service into `curated_lab_effect` with the same discipline as the
  Python writer (`curation_lab_effect.record_lab_effect_ruling`): append, then supersede the live row on the same
  natural key; idempotent on an unchanged ruling; the worklist question cited.
- Each ruling signed under `curated_lab_effect/v1` through the existing pending-signatures list and detached
  signing flow, verifiable by `drugref verify`.
- Annotations and evidence references attach to the item through the existing working-record path, unchanged.

**Non-goals (this round; owner ruling 2026-11-29, "worklist only").**
- **Class-subject rulings.** No class picker; the Rust service never writes a class ruling, so it does not need
  the `curated_lab_effect_reach` snapshot or the "class reaches no drug" refusal yet. Both stay required before
  any later round lets Rust write a class ruling (the Python writer's rules are the specification).
- **Unasked special rulings** (a ruling no worklist question asked for, e.g. biotin interference). Every GUI
  ruling cites the pair's worklist question. The open spec question (§12: may a ruling hide readings only when it
  cites the pair's question?) therefore does not arise from the GUI and stays open for the owner.
- A free co-medication search (see §5.3).
- Any change to the interaction or condition decision paths, their wire contracts or their screens.
- Any migration, unless the builder finds the schema cannot express something here (none is expected).

**Anti-goals (a failure even if it works).**
- **A ruling hiding a label reading it did not answer.** The service must never compute "what is answered"
  itself; the database view `lab_effect_open_label_statement` is the single definition (§13 of the model design)
  and the GUI only displays it.
- **The GUI presenting "no open readings" or "no rulings" as "no effect".** "Not confirmed" is not "safe"; the
  panel says machine-read readings are unconfirmed.
- **A Rust payload differing from Python's** for `curated_lab_effect/v1`: a signature the GUI makes that
  `drugref verify` rejects.
- **Silently losing a concurrent ruling** (two reviewers on the same key).

## 3. Constraints

- Production boundary unchanged: Tauri client → authenticated Rust review service → PostgreSQL. No database
  credential in the client.
- `curated_lab_effect`'s vocabularies (direction, role, verdict, onset and method rules, the one-co-medication
  CHECK) live in `db/090`'s CHECKs. The Rust domain validates shape for good error messages, but the database
  is the authority; a CHECK violation maps to a 400, not a 500.
- The frozen gap key is `LABEFFECT:<moiety_uuid>:<analyte_code>`; questions are registered by the Python gap
  refresh, and the service resolves them exactly as `decision_targets::resolve_question` does today (an
  unregistered item is a 404, as now).
- `reviewed_against` is derived by the service from the candidate provenance, never from the client: the
  distinct `upstream_release` of the `SPL_LAB` ingest runs behind the pair's readings (the `reviewed_against`
  pattern in `decision_targets.rs`).
- File size cap (~500 lines). `reviewer-service/src/signing.rs` is already 1,225 lines and `decisions.rs` 624:
  lab-effect code goes in its own modules, and those two files must not grow by more than the dispatch lines.
- AGPL-3.0; no new dependency is expected.

## 4. Approaches considered

- **A. Lab-effect modules beside the existing ones (chosen, 2026-11-29).** As the graded-pair departures did:
  their own domain types, service module, routes and GUI component, plus a third queue kind and a third arm in
  the signing dispatch. Each ruling is its own revision with its own stale-write guard and signature.
  *Trade-off:* some code parallels the existing decision path instead of sharing it; the signed-off paths stay
  untouched.
- **B. Generalise the existing decision form to all three kinds.** Less duplication, but rewrites the interaction
  and condition wire contracts that the GUI, the signing re-derivation and their tests depend on. Rejected:
  regression risk without clinical gain.
- **C. One batch submission per (drug, analyte).** One "done" action, but the stale-write guard and signing
  would have to work over sets of rows, which neither does, and partial progress on a pair with many readings
  could not be saved. Rejected.

## 5. Design

### 5.1 Queue

`ReviewKind::LabEffect` (wire string `lab_effect`). `REVIEW_QUEUE_SQL` gains a third CTE over
`gap_unconfirmed_label_lab_effect`, joined to `substance_moiety` (subject name) and `lab_analyte` (object
name), with:
- `subject_uuid` = moiety, `object_uuid`: the queue item type expects a UUID object; the analyte is a text
  code, so the builder chooses how the item carries it (an `object_code` field or a nullable object UUID); the
  target key carries it either way.
- `relationships` = the distinct roles read among the pair's open statements (so the existing relationship filter
  works); `candidate_sources` = `{SPL_LAB}`; `upstream_releases` from the readings' ingest runs.
- `impact_count` = `label_count` (distinct labels), and the existing sort applies. `section_rank` is shown on the
  item (the strongest section), since it is how the worklist ranks.

### 5.2 The working panel (read)

A new authenticated read, `GET /v1/lab-effect-record?target_key=…`, returns for the pair:
- **Open readings**: one row per `lab_effect_open_label_statement` row (direction, role read, co-medication kind
  and name, `open_directions`, strongest section, label count).
- **Evidence**: the `lab_effect_label_evidence` rows for the pair (set id, version, section, term, rule fired,
  `quote_text` with the span offsets), bounded (the builder picks the bound; a pair can have hundreds of
  occurrences) and grouped under their reading. `not_an_effect` occurrences are included but visually
  secondary.
- **Rulings**: every `curated_lab_effect` row whose subject is the moiety and analyte is the pair's, live and
  superseded, with signature status (`curated_signature_status`), grouped by natural key.
- The question UUID and `reviewed_against` the next ruling would carry.

The panel shows, at the top, the line "Machine-read label statements, not confirmed. No reading is not the same
as no effect." The existing annotation and evidence-reference panel attaches to the same target key.

### 5.3 The ruling form (write)

`POST /v1/lab-effect-rulings` with: `target_key`, `direction` (`high` / `low` / `unspecified`), `role` (the four),
`co_medication` (none, or one moiety or class), `verdict` (`holds` / `does_not_hold` / `cannot_establish`),
optional `onset_min_days` / `onset_max_days`, optional `method` (only with `interferes`), and
`expected_revision_id` (the live id on that natural key the form was loaded with, or null for a new key).

The form is prefilled from a reading when the reviewer clicks "rule on this reading" (direction, role,
co-medication), and every field stays editable, because the machine's role or direction may be the error (a
`holds` in another role answers a misread reading, §13.1). **Co-medication choices: "none" plus the
co-medications named by the pair's readings** (moiety or class); *my call*, because the worklist only asks about
what labels said, and a free search is a separate feature. The subject is always the pair's moiety and the
analyte always the pair's analyte: neither is a form field.

The service, in one transaction:
1. Takes the existing target lock on the target key (`lock_target`), resolves the question (404 if none).
2. Reads the live row on the natural key; if its id differs from `expected_revision_id`, 409 ("changed since this
   form was loaded"), as today.
3. If the live row carries the same verdict, onset, method, question, reviewer and `reviewed_against`
   (the Python writer's `_COMPARED`), writes nothing and returns the record (idempotent, as Python).
4. Otherwise INSERTs (`source = 'DRUGREF'`, `reviewed_by` = the authenticated reviewer's stable identity, as the
   existing decisions use) and points the old live row's `superseded_by` at the new id.
5. Returns the refreshed record (§5.2), so the panel shows which readings the ruling answered and whether the
   item is still open.

Before submitting, the GUI shows a two-step preview of the exact row (as `ClinicalDecision.svelte` does), with
the "read as soon as you submit" line from §1. **The preview does not predict which readings the ruling will
answer** (*my call*): that would need either a second copy of the answering rule in TypeScript or a
write-and-roll-back dry run, and the anti-goal forbids the first. The record returned after commit (step 5)
shows what the view now says is answered and what is still open.

**`reviewed_by`** is what the existing decision paths store (`authenticated.reviewer.full_name`,
`reviewer-service/src/lib.rs`), *my call* for consistency with the interaction and condition history. Known
consequence, shared with those paths: after a reviewer is renamed, re-submitting an unchanged ruling writes a
new row that needs signing again.

**`reviewed_against` when the pair has no readings left** (a re-ingest dropped the labels; the question survives
because rulings cite it): fall back to the live row's `reviewed_against` on the same natural key, else 409, as
`decisions::create` does with `predecessor_release` (*my call*). So an existing ruling stays revisable and a new
key on a pair with no readings is refused; the pair has also left the queue by then.

**Database errors.** `AppError::from(sqlx::Error)` maps every database error to a 500 today; the lab-effect
write path maps a CHECK violation (SQLSTATE 23514) and the one-co-medication CHECK to a 400 with the
constraint's name. This is new code, scoped to the lab-effect module.

### 5.4 Signing

`signing.rs`'s `challenge_at` dispatch gains a `LabEffect` arm that calls a new module building the
`curated_lab_effect/v1` fields in the frozen order of `signing_contexts.CURATED_LAB_EFFECT_V1` (nulls, UUID,
integer and timestamp rendering exactly as the existing curated kinds render them). The challenge refuses a
`revision_id` that is not live, not a moiety ruling, or not on the target key's moiety and analyte. The
`pending()` union gains a third arm over `curated_lab_effect` (live, moiety-subject, with a question, no
unobjected signature); its decision column reads e.g. `holds · causes · high`, and its object name is the
analyte name. Signatures register through the existing path with `target_kind = 'curated_lab_effect'`. `submit()` today
returns `decisions::load`'s record, which is the wrong shape for a lab effect, so it branches on the kind and
returns the lab-effect record. The `pending()` union's lab-effect arm, and the lab-effect field builder, live
outside `signing.rs` (§3's growth rule); `queue.rs` (463 lines) is split so its third CTE does not take it over
the cap.

**A cross-language check is required**: `tests/fixtures/signing_vectors.json` already holds a
`curated_lab_effect/v1` vector from Python; the Rust field builder must reproduce its canonical bytes, and a
second vector covers a null-heavy row (no co-medication, no onset, no method) if the existing one is not.

### 5.5 Tests (TDD)

Domain unit tests (request validation: method only with `interferes`, onset min ≤ max, the target key parse);
live service tests that seed their own SPL_LAB fixture rows and question (the self-contained pattern of #282):
queue row appears and disappears as readings are answered, the misread-role case (a `holds` in another role
closes a reading), a ruling that does not answer a reading leaves it open (a `does_not_hold` on a different role),
the 409 race, idempotence, the CHECK-to-400 mapping, pending signatures and a full sign round trip, and the
cross-language payload check. GUI: the component's display logic in testable `lib/*.ts` pure functions, as the
existing components do.

## 6. Left to the builder

Module and file names; the queue item's analyte carrier (§5.1); the evidence bound and grouping; the route
shapes beyond what §5.2–§5.3 fix; how the GUI lays the panel out within the existing master-detail frame; and
whether the live tests need a migrated database beyond what the Rust live tests use today (they must run against
a database at `db/094`).
