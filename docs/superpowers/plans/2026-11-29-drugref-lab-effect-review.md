# Lab-effect review and signing (#294 step 4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reviewers work the lab-effect worklist in the reviewer app: see each (drug, analyte) item's open label
readings with their quotes, record `curated_lab_effect` rulings one at a time, and sign each ruling.

**Architecture:** A third `ReviewKind` (`lab_effect`) flows through the existing queue, working-record and
signing paths; lab-effect reads and writes get their own domain module, service modules, routes, Tauri commands
and Svelte panel (spec approach A). The database stays the only definition of which readings a ruling answers
(`lab_effect_open_label_statement`); the service only reads it back.

**Tech Stack:** Rust (axum, sqlx, serde) in `reviewer-domain/`, `reviewer-service/`, `reviewer-app/src-tauri/`;
Svelte 5 + TypeScript in `reviewer-app/src/`; PostgreSQL schema at `db/094` (no migration).

**Spec:** [`docs/superpowers/specs/2026-11-29-drugref-lab-effect-review-design.md`](../specs/2026-11-29-drugref-lab-effect-review-design.md)
(read it with [the model design](../specs/2026-11-27-drugref-lab-effects-design.md) §6.5, §12, §13).

## Global Constraints

- **Worklist only:** every ruling the service writes has `subject_moiety_uuid` = the target key's moiety,
  `subject_class_uuid` NULL, and `question_uuid` = the pair's `unconfirmed_label_lab_effect` question. No class
  subject, no unasked ruling.
- Target key is the frozen gap key `LABEFFECT:<moiety_uuid>:<analyte_code>`; `gap_kind` is
  `unconfirmed_label_lab_effect`.
- Natural key: (`subject_kind`, `subject_uuid`, `analyte_code`, `direction`, `role`, `co_medication_kind`,
  `co_medication_uuid`). Compared for idempotence (Python `_COMPARED`): `verdict`, `onset_min_days`,
  `onset_max_days`, `method`, `question_uuid`, `reviewed_by`, `reviewed_against`.
- Vocabularies (db/090 CHECKs): direction `high`/`low`/`unspecified`; role `causes`/`more_dangerous`/
  `monitoring`/`interferes`; verdict `holds`/`does_not_hold`/`cannot_establish`; `method` only with
  `interferes`; onsets ≥ 0 and min ≤ max; `source = 'DRUGREF'`.
- `reviewed_by` = `authenticated.reviewer.full_name` (as `create_review_decision`). `reviewed_against` is
  derived by the service, never sent by the client.
- Signing context `curated_lab_effect/v1`, target kind `curated_lab_effect`, field order exactly
  `signing_contexts.CURATED_LAB_EFFECT_V1` (22 names, ending `signer_key_fingerprint`, `signed_at`).
- GUI copy, verbatim: panel banner "Machine-read label statements, not confirmed. No reading is not the same as
  no effect." Preview line "This ruling is read by consumers as soon as you submit it; signing comes after."
- File cap ~500 lines. `signing.rs` (1,225) and `decisions.rs` (624) may grow only by dispatch lines; `queue.rs`
  (463) must be split before its third CTE lands.
- No new dependency (crate or npm). AGPL-3.0.
- No migration. No `ruff format`. Hand style in Rust follows `cargo fmt`.

## Review Focus

1. **A pair with hundreds of label occurrences** (common drugs): the record read stays bounded and the panel
   stays usable → Task 3 pins `EVIDENCE_LIMIT` and a test seeds more than the bound.
2. **Two reviewers on the same key at once**: the second submit is a 409, never a silent overwrite → Task 3's
   race test.
3. **A ruling that answers nothing** (e.g. `does_not_hold` in a role no reading has): the reading stays open and
   the item stays in the queue → Task 3 test `ruling_in_other_role_does_not_close_reading`.
4. **Several pending lab-effect signatures on one pair**: the pending list keys rows by (kind, revisionId), not
   target key, so selecting one signs that one → Task 6 step on `PendingSignatures.svelte`.
5. **A CHECK the domain validation misses** (e.g. a future CHECK): it reaches the reviewer as a 400 naming the
   constraint, not a 500 → Task 3 test drops domain validation by calling the store function directly.

---

### Task 1: Domain types and the third review kind

**Files:**
- Create: `reviewer-domain/src/lab_effects.rs`
- Modify: `reviewer-domain/src/lib.rs` (`ReviewKind`, `ReviewQueueItem`, `ReviewQueueSummary`, re-exports),
  `reviewer-domain/src/records.rs:182-201` (`validated_target_key`), `reviewer-domain/src/signing.rs`
  (field list + `canonical_payload` arm + `SignedRevisionRecord`)
- Modify (exhaustive-match arms only): `reviewer-service/src/decision_targets.rs`,
  `reviewer-service/src/decisions.rs`, `reviewer-service/src/queue.rs` (`parse_kind`),
  `reviewer-service/src/signing.rs` (`challenge_at` falls to its existing `_ =>` arm for now),
  `reviewer-app/src-tauri/src/signing.rs:463-466`

**Interfaces — Produces:**
- `ReviewKind::LabEffect`, wire `"lab_effect"`.
- `ReviewQueueItem.object_uuid: Option<Uuid>` (None for lab effects) and new `object_code: Option<String>`
  (the analyte code for lab effects, None otherwise). `ReviewQueueSummary.lab_effects: i64`.
- In `lab_effects.rs` (all `#[serde(rename_all = "camelCase")]`, enums `snake_case`):
  - `enum LabEffectDirection { High, Low, Unspecified }`, `enum LabEffectRole { Causes, MoreDangerous,
    Monitoring, Interferes }`, `enum LabEffectVerdict { Holds, DoesNotHold, CannotEstablish }`, each with
    `as_str()` and `parse(&str) -> Option<Self>`.
  - `enum CoMedication { None, Moiety { uuid: Uuid }, Class { uuid: Uuid } }` (serde tag `kind`).
  - `struct LabEffectTarget { moiety_uuid: Uuid, analyte_code: String }` with
    `fn parse_target_key(key: &str) -> Result<LabEffectTarget, ValidationError>` (accepts exactly
    `LABEFFECT:<uuid>:<code>`, code non-empty, `[a-z0-9_]+`).
  - `struct CreateLabEffectRulingRequest { target_key, direction, role, co_medication, verdict,
    onset_min_days: Option<i32>, onset_max_days: Option<i32>, method: Option<String>,
    expected_revision_id: Option<i64> }` with `fn validate(self) -> Result<Self, ValidationError>`
    (trims `method`, empty → None).
  - Read-side wire types for Task 3: `LabEffectReading { direction, role_read: String, co_medication,
    co_medication_name: Option<String>, open_directions: Vec<String>, section_rank: i32, label_count: i64 }`,
    `LabEffectEvidence { set_id, version, section, term_id, role_read, role_rule: Option<String>, direction,
    co_medication, quote_text: Option<String>, span_start_in_quote: Option<i32>, span_length: i32 }`,
    `LabEffectRuling { revision_id, direction, role, co_medication, co_medication_name, verdict,
    onset_min_days, onset_max_days, method, reviewed_by, reviewed_against, reviewed_at: String,
    superseded_by: Option<i64>, signature_status: SignatureStatus }`,
    `LabEffectRecord { target_key, moiety_uuid, subject_name, analyte_code, analyte_name, question_uuid,
    next_reviewed_against: Option<String>, open_readings: Vec<LabEffectReading>,
    evidence: Vec<LabEffectEvidence>, evidence_truncated: bool, rulings: Vec<LabEffectRuling> }`.
- In `signing.rs`: `pub const CURATED_LAB_EFFECT_V1_FIELDS: [&str; 22]` and
  `#[serde(untagged)] pub enum SignedRevisionRecord { Decision(ReviewDecisionRecord),
  LabEffect(LabEffectRecord) }`.
- Service: `ReviewTarget::LabEffect { moiety_uuid: Uuid, analyte_code: String }`; `gap_kind(LabEffect)` =
  `"unconfirmed_label_lab_effect"`. Every `decisions.rs` arm for it returns
  `AppError::bad_request("lab effects are ruled through /v1/lab-effect-rulings")`.

- [ ] **Step 1: Write the failing domain tests** in `lab_effects.rs` / `signing.rs` test modules:
  - `parse_target_key("LABEFFECT:3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25:potassium")` → moiety and `"potassium"`;
    rejects `"LABEFFECT:not-a-uuid:potassium"`, `"LABEFFECT:<uuid>:"`, `"MOIETY:<uuid>/CONDITION:<uuid>"`.
  - `validate()` refuses `method: Some("immunoassay")` with role `causes`; refuses onset min 10 / max 3 and a
    negative onset; accepts min = max; turns `method: Some("  ")` into None.
  - `validated_target_key(ReviewKind::LabEffect, " LABEFFECT:<uuid>:inr ")` returns the trimmed key.
  - `CURATED_LAB_EFFECT_V1_FIELDS` equals the `fields` names of the `curated_lab_effect/v1` case in
    `tests/fixtures/signing_vectors.json`, in order.
  - serde: `ReviewKind::LabEffect` ↔ `"lab_effect"`; `CoMedication::Moiety{..}` ↔
    `{"kind":"moiety","uuid":"…"}`.
  - Tauri `signing.rs` tests: `validate_challenge_binding` accepts a `LabEffect` query against a
    `curated_lab_effect` challenge and refuses it against a `curated_interaction` one.
- [ ] **Step 2:** `cd reviewer-domain && cargo test` → FAIL (types missing).
- [ ] **Step 3: Implement** the types above; add the `canonical_payload` arm
  `("curated_lab_effect", "curated_lab_effect/v1") => CURATED_LAB_EFFECT_V1_FIELDS.as_slice()`; add the
  exhaustive arms listed under Files so all three crates compile. `App.svelte`'s Object UUID line is left for
  Task 6.
- [ ] **Step 4:** `cargo test` and `cargo clippy --all-targets -- -D warnings` pass in `reviewer-domain/`,
  `reviewer-service/` and `reviewer-app/src-tauri/` (`cargo fmt --check` in each).
- [ ] **Step 5: Commit** `feat(reviewer): lab_effect review kind and wire types (#294 step 4)`.

### Task 2: The lab-effect queue rows

**Files:**
- Create: `reviewer-service/src/queue_sql.rs` (the `REVIEW_QUEUE_SQL` constant, moved verbatim, then extended)
- Modify: `reviewer-service/src/queue.rs`, `reviewer-service/src/live_queue_seed.rs` (or a new test-only
  `live_lab_seed.rs` if the seed file would pass ~500 lines)

**Interfaces — Consumes:** Task 1's `ReviewKind::LabEffect`, `object_code`, `ReviewQueueSummary.lab_effects`.
**Produces:** `pub(crate) async fn seed_lab_effect_pair(pool: &PgPool, analyte_code: &str) -> LabSeed` in the
seed module, returning `LabSeed { run_id: i64, moiety_uuid: Uuid, co_medication_uuid: Uuid, question_uuid:
Uuid, target_key: String }`: one SPL_LAB run, one moiety with one label whose sections give (a) a `causes` /
`high` reading with no co-medication, (b) a `not_read` reading, (c) a `more_dangerous` reading naming the
co-medication moiety, plus the registered open question. Copy the inserts from `tests/lab_effect_world.py`
(`lab_run`, `label`, `section`, `reading`) and the question insert pattern of `decisions.rs:481-491`.

- [ ] **Step 1: Move `REVIEW_QUEUE_SQL` verbatim** into `queue_sql.rs`; `cargo test` and the existing live queue
  test still pass (`queue.rs` now well under the cap).
- [ ] **Step 2: Write the failing live test** `live_lab_effect_queue_rows` (`#[ignore]`, env
  `DRUGREF_REVIEW_TEST_DATABASE_URL`): after `seed_lab_effect_pair(&pool, "potassium")`, a query with
  `kind: Some(ReviewKind::LabEffect)` and `search: Some(<seeded drug name>)` returns exactly one item with
  `target_key == seed.target_key`, `object_uuid == None`, `object_code == Some("potassium")`,
  `candidate_sources == ["SPL_LAB"]`, `relationships` ⊇ `["causes", "more_dangerous", "not_read"]`,
  `impact_count == 1` (one label); and `page.summary.lab_effects` equals
  `SELECT count(*) FROM drugref.gap_unconfirmed_label_lab_effect`. Unit test: `parse_kind("lab_effect")`.
- [ ] **Step 3:** Run against a scratch database (see "Live test database" below) → FAIL.
- [ ] **Step 4: Implement** a `lab_effect_items` CTE: `gap_unconfirmed_label_lab_effect g` joined to
  `substance_moiety` and `lab_analyte` (`display_name` as `object_name`); `object_uuid` NULL::uuid plus a new
  `object_code` column (add `NULL::text AS object_code` to the other two CTEs); `relationships` =
  `array_agg(DISTINCT role_read)` from `lab_effect_open_label_statement` for the pair;
  `candidate_sources = ARRAY['SPL_LAB']`; `upstream_releases` from the readings' `ingest_run`s;
  `impact_count = g.label_count`. Add it to `base`; add `lab_effects` to `metadata`; the search text includes
  `object_name`. `build_item`'s lab arm: id `lab-effect-<moiety>-<code>`, target key
  `LABEFFECT:<moiety>:<code>`, question "Do {subject}'s labels state an effect on {analyte}, and in which
  role?", provenance "Machine-read from {impact_count} openFDA label(s); not confirmed."
- [ ] **Step 5:** Live test and the existing live queue test pass; clippy/fmt clean.
- [ ] **Step 6: Commit** `feat(reviewer): lab-effect worklist rows in the review queue (#294 step 4)`.

### Task 3: The lab-effect record read and ruling write

**Files:**
- Create: `reviewer-service/src/lab_effects.rs` (handlers' logic: load, create), `reviewer-service/src/lab_effect_sql.rs`
  (SQL constants, if `lab_effects.rs` would pass ~500 lines)
- Modify: `reviewer-service/src/lib.rs` (two routes and handlers), `reviewer-service/src/error.rs` (only if a
  constructor for a named-constraint 400 is missing)

**Interfaces — Consumes:** Task 1 types and `ReviewTarget::LabEffect`; `decision_targets::{lock_target,
resolve_question, read_target}`; Task 2's `seed_lab_effect_pair`.
**Produces:**
- `pub async fn load(pool: &PgPool, target_key: &str) -> Result<LabEffectRecord, AppError>`
- `pub async fn create(pool: &PgPool, input: &CreateLabEffectRulingRequest, reviewed_by: &str) ->
  Result<LabEffectRecord, AppError>`
- `pub(crate) async fn load_in(connection: &mut PgConnection, target_key: &str) -> Result<LabEffectRecord,
  AppError>` (Task 4's `submit` reuses it)
- `pub(crate) async fn insert_ruling(transaction, target: &LabEffectTarget, input, question_uuid, reviewed_by,
  reviewed_against) -> Result<i64, AppError>` (no domain validation inside; maps SQLSTATE `23514`, a CHECK
  violation, to `AppError::bad_request("<constraint name>: …")`; every other database error stays a 500)
- Routes: `GET /v1/lab-effect-record?targetKey=…` → `LabEffectRecord`; `POST /v1/lab-effect-rulings` →
  `201 LabEffectRecord`.
- `pub const EVIDENCE_LIMIT: i64 = 200;` (*builder's call per spec §6; 200 chosen so a common drug's panel
  stays readable*). Evidence ordered by `section_rank`, then `set_id`, `char_start`; `evidence_truncated` true
  when more exist. `span_start_in_quote = char_start - quote_start`, `span_length = char_end - char_start`.

`create` follows spec §5.3 steps 1–5 exactly. `reviewed_against`: `string_agg(DISTINCT upstream_release, ' / '
ORDER BY upstream_release)` over the `ingest_run`s of the pair's `lab_effect_label_evidence` rows; if NULL, the
live row's `reviewed_against` on the same natural key; if none, `AppError::conflict("this pair has no label
readings left; only an existing ruling can be revised")`. Supersede with `UPDATE … SET superseded_by = $new
WHERE curated_lab_effect_id = $old AND superseded_by IS NULL` (the `decisions.rs` pattern; the deferred guard
in db/090 checks single-live at commit).

- [ ] **Step 1: Write the failing live tests** (`#[ignore]`, each seeding its own pair with a distinct analyte so
  reruns are safe):
  - `live_lab_record_lists_readings_and_quotes`: `load` returns 3 open readings, `rulings` empty,
    `question_uuid == seed.question_uuid`, `next_reviewed_against == Some(<seeded upstream_release>)`, and
    the evidence row for the `causes` reading has the seeded `quote_text`.
  - `live_holds_in_other_role_closes_misread_reading`: `create` a `holds` / `more_dangerous` / `high` / no
    co-medication; the `causes` reading and the `not_read` reading leave `open_readings` (§13.1: `holds` in
    any role); the co-medication reading stays; `rulings.len() == 1` with `signature_status` `unsigned`.
  - `ruling_in_other_role_does_not_close_reading`: a `does_not_hold` / `interferes` / `high` leaves the
    `causes` reading open, and the queue still lists the pair.
  - `live_lab_ruling_is_idempotent`: the same request twice (second with `expected_revision_id` = first id)
    returns the same live id and no new row.
  - `live_lab_ruling_race_is_a_conflict`: a second create on the same key with `expected_revision_id: None`
    after the first committed → 409 "changed since this form was loaded".
  - `live_lab_check_violation_is_a_bad_request`: `insert_ruling` called directly with `method:
    Some("x")` and role `causes` → `AppError` with status 400 whose message names
    `curated_lab_effect_method_needs_interference`.
  - `live_lab_evidence_is_bounded`: a seed with `EVIDENCE_LIMIT + 5` occurrences → `evidence.len() ==
    EVIDENCE_LIMIT`, `evidence_truncated`.
  - `live_lab_ruling_without_readings_is_refused`: delete the seeded occurrences (test transaction scope or a
    fresh seed whose readings are cleared), then a new key → 409; revising an existing ruling still succeeds.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3: Implement** `lab_effects.rs` and the two routes (handlers authenticate with
  `authenticate_headers`, validate the request, pass `authenticated.reviewer.full_name`).
- [ ] **Step 4:** All live tests above and the existing ones pass; clippy/fmt clean; `wc -l` every touched file.
- [ ] **Step 5: Commit** `feat(reviewer): lab-effect record and ruling endpoints (#294 step 4)`.

### Task 4: Signing lab-effect rulings

**Files:**
- Create: `reviewer-service/src/lab_effect_signing.rs`
- Modify: `reviewer-service/src/signing.rs` (one `challenge_at` arm, one `pending()` call-through, `submit()`
  return), `reviewer-service/src/signing_routes.rs` / `lib.rs` (submit response type)

**Interfaces — Consumes:** Task 1 `CURATED_LAB_EFFECT_V1_FIELDS`, `SignedRevisionRecord`; Task 3 `load_in`;
`signing::{named_fields, format_timestamp}`.
**Produces:**
- `struct LabEffectPayloadRow` (all 20 table fields of the payload, typed as the columns are) and
  `pub(crate) fn lab_effect_payload_fields(row: &LabEffectPayloadRow, fingerprint: &str, signed_at: &str) ->
  Vec<CanonicalField>` — pure: UUIDs `to_string()`, integers decimal `to_string()`, `reviewed_at` via
  `format_timestamp`, NULL → `None`.
- `pub(crate) async fn lab_effect_fields(connection, revision_id: i64, target: &LabEffectTarget, fingerprint,
  signed_at) -> Result<Vec<CanonicalField>, AppError>`: reads the row `WHERE curated_lab_effect_id = $1 AND
  subject_moiety_uuid = $2 AND analyte_code = $3 AND superseded_by IS NULL`, else
  `AppError::conflict("only the current lab-effect ruling may be signed")`.
- `pub(crate) const PENDING_LAB_EFFECT_SQL: &str` — the third `pending()` arm: live `curated_lab_effect` rows
  with `subject_kind = 'moiety'` and a question, no unobjected signature; `kind 'lab_effect'`, `gap_key`,
  `subject_name` (moiety), `object_name` (analyte `display_name`), `decision` =
  `verdict || ' · ' || role || ' · ' || direction`. `pending()` UNION ALLs it (one line in `signing.rs`).
- `submit()` returns `SignedRevisionRecord`: `LabEffect(load_in(…))` for `ReviewKind::LabEffect`, else
  `Decision(decisions::load(…))` as today.

- [ ] **Step 1: Write the failing tests:**
  - unit `lab_effect_challenge_reproduces_the_published_vector`: build `LabEffectPayloadRow` from the
    `curated_lab_effect/v1` case in `tests/fixtures/signing_vectors.json` (pattern:
    `ack_signing.rs:362-…`), wrap the fields in a `ReviewSignatureChallenge`, assert `canonical_payload()`
    bytes == the case's `payload`.
  - unit `null_heavy_lab_effect_renders_nulls_as_n`: a row with no co-medication, onset or method renders
    those fields as `None` and the co-medication kind/uuid as `"none"` / nil UUID strings.
  - live `live_lab_effect_signing_round_trip` (pattern: `live_detached_signing_round_trip`): seed a pair, create
    a ruling, it appears in `pending()` with `decision == "holds · causes · high"`, prepare + sign with the
    vector's test key, `submit` returns `SignedRevisionRecord::LabEffect` whose ruling has signature status
    `signed`, and it leaves `pending()`. A superseded revision id → 409.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3: Implement** as above. If the second-case unit test shows the existing vector does not cover
  NULL co-medication, add a second `curated_lab_effect/v1` case to `tests/fixtures/signing_vectors.json` by
  running the Python generator the file's `note` names (never hand-write a payload), and assert against it.
- [ ] **Step 4:** All tests pass, including `uv run pytest tests/ -k signing_vector` if a vector was added;
  `signing.rs` grew only by dispatch lines (`git diff --stat`).
- [ ] **Step 5: Commit** `feat(reviewer): sign lab-effect rulings under curated_lab_effect/v1 (#294 step 4)`.

### Task 5: Native (Tauri) commands

**Files:**
- Create: `reviewer-app/src-tauri/src/lab_effects.rs`
- Modify: `reviewer-app/src-tauri/src/lib.rs` (register), `reviewer-app/src-tauri/src/signing.rs`
  (`complete_review_signature` returns `SignedRevisionRecord`)

**Interfaces — Produces:** commands `load_lab_effect_record(targetKey: String) -> LabEffectRecord` (GET with
query `targetKey`) and `create_lab_effect_ruling(input: CreateLabEffectRulingRequest) -> LabEffectRecord`,
written as `departures.rs` is (`send_json`, bearer auth). `complete_review_signature` → `SignedRevisionRecord`.

These are thin forwarders with no logic of their own (as `departures.rs`, which has no tests); the binding
test lives in Task 1, and the GUI exercises them in Task 6.

- [ ] **Step 1: Implement** the module and registrations.
- [ ] **Step 2:** `cd reviewer-app/src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings
  && cargo test` pass.
- [ ] **Step 3: Commit** `feat(reviewer-app): native lab-effect commands (#294 step 4)`.

### Task 6: The GUI panel

**Files:**
- Create: `reviewer-app/src/LabEffectReview.svelte`, `reviewer-app/src/lib/labEffects.ts`
- Modify: `reviewer-app/src/lib/types.ts`, `reviewer-app/src/App.svelte` (~398 and ~400),
  `reviewer-app/src/ReviewSigning.svelte`, `reviewer-app/src/ClinicalDecision.svelte`,
  `reviewer-app/src/PendingSignatures.svelte`, `reviewer-app/src/lib/presentation.ts` (`reviewKindLabel`),
  `reviewer-app/src/lib/signing.ts` (return type), `reviewer-app/src/lib/demo-workspace.json` (one lab item)

**Interfaces — Consumes:** Task 5 commands; Task 1 wire shapes (camelCase).
**Produces:**
- `types.ts`: TS mirrors of every Task 1 type; `ReviewKind` gains `"lab_effect"`; `ReviewQueueItem.objectUuid:
  string | null`, `objectCode: string | null`; `SignedRevisionRecord = ReviewDecisionRecord |
  LabEffectRecord`.
- `labEffects.ts`: `loadLabEffectRecord(targetKey)`, `createLabEffectRuling(input)` (native via `invoke`, browser
  preview data otherwise, as `departures.ts`), and pure helpers `rulingFormFromReading(reading:
  LabEffectReading): LabEffectRulingForm` (a form state whose `role` and `verdict` may be `null`; prefills
  direction — `unspecified` stays `unspecified` — role and co-medication; a `not_read` reading leaves `role`
  null, so the reviewer must choose it: no default that could record "causes" by accident; submit stays
  disabled until role and verdict are set), `formToRequest(form, targetKey, expectedRevisionId):
  CreateLabEffectRulingRequest | null`,
  `coMedicationChoices(record): {label, value: CoMedication}[]` ("none" first, then each distinct
  co-medication named by `openReadings` and `evidence`), `liveRevisionFor(record, key)` (the
  `expectedRevisionId` for a form's natural key), `quoteParts(evidence): {before, span, after} | null`.
- `ReviewSigning.svelte` props become `{ item: ReviewRecordQuery; revision: { revisionId: number;
  signatureStatus: SignatureStatus } | null; onSigned: (record: SignedRevisionRecord) => void }`, and
  `SIGNED_FIELD_LABELS` gains the lab-effect field names. `ClinicalDecision` passes its current revision and
  narrows the result with `"history" in record`.
- `PendingSignatures`: rows and selection key on `${kind}-${revisionId}`; a `lab_effect` row loads
  `loadLabEffectRecord` and passes the ruling with that `revisionId`.
- `App.svelte`: `selectedItem.kind === "lab_effect"` renders `<LabEffectReview item={selectedItem}
  onRecorded={decisionRecorded} />` instead of `ClinicalDecision`; the Object line shows `objectCode` when
  `objectUuid` is null; the impact caption reads "label(s) carry this statement".
- `LabEffectReview.svelte`: the banner (Global Constraints copy); open readings, each with "Rule on this
  reading"; evidence grouped under its reading, quote with the span highlighted, `not_an_effect` muted, a
  "showing first 200" note when truncated; rulings grouped by natural key with history and a per-ruling
  `ReviewSigning`; the form (direction, role, co-medication select from `coMedicationChoices`, verdict, onset
  min/max, method shown only for `interferes`), a two-step preview with the preview line, then submit. After
  submit, replace the record with the response and call `onRecorded()` so the queue refreshes.

- [ ] **Step 1:** `cd reviewer-app && npm run check` passes before changes (baseline).
- [ ] **Step 2: Implement** types and `labEffects.ts` first; `npm run check` → errors only where callers must
  change (`objectUuid` nullability, `ReviewSigning` props). Fix each.
- [ ] **Step 3: Implement** the panel and wiring.
- [ ] **Step 4:** `npm run check` and `npm run build` pass; `npm audit` reports 0 advisories; in browser
  preview mode (`npm run dev`) the demo lab item opens, the form prefills from a reading, method appears only
  for `interferes`, and preview → submit moves the reading out of "open" (preview data).
- [ ] **Step 5: Commit** `feat(reviewer-app): lab-effect review panel and signing (#294 step 4)`.

### Task 7: Docs, full gates, PR

**Files:** `reviewer-service/README.md` (live test commands), `docs/PROJECT-NOTES.md` (§ "Drug effects on
laboratory values": a step-4 entry; the trap that Rust still writes no class ruling and so no reach snapshot),
`docs/ROADMAP.md` (#294 step 4 ✅), `docs/HANDOVER.md` (within its header's bound), `docs-site/` reviewer manual
page for the new panel.

- [ ] **Step 1:** Full gates: `uv run pytest` (with `DRUGREF_TEST_DSN`) unchanged count unless Task 4 added a
  vector test (then update the figure in PROJECT-NOTES § "How to run / test", which the suite checks);
  `ruff check .`; in all three crates `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, and `cargo test -- --ignored` on the live test database; `npm run check && npm run build`.
- [ ] **Step 2:** Update the docs; `mkdocs build --strict` for `docs-site/` if the manual changed.
- [ ] **Step 3: Commit**, push, open the PR to `main` referencing #294 (do not close it: the class-ruling and
  special-ruling rounds remain).

## Live test database

`drugref_test` is at `db/078`; the live tests need `db/094`. Per run:
`createdb -h localhost -p 5532 -U postgres -T drugref_test drugref_review294_scratch`, migrate with
`uv run python -c "import psycopg; from drugref import db; c = psycopg.connect('host=localhost port=5532
dbname=drugref_review294_scratch user=postgres'); db.apply_migrations(c); c.commit()"`, run with
`DRUGREF_REVIEW_TEST_DATABASE_URL=postgresql://postgres@localhost:5532/drugref_review294_scratch`, and
`dropdb` it at the end of the round. Never point the live tests at a lab database.
