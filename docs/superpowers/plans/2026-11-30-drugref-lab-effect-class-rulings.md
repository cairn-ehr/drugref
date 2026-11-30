# Class-subject lab-effect rulings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A reviewer searches any class, sees its members' lab-effect evidence for one analyte, records,
revises or withdraws a class `holds` ruling, and signs it; the drug panel lists the class rulings reaching its
drug (#311).

**Architecture:** One migration (`db/095`) adds a class-only `withdrawn` verdict. New Rust modules beside the
drug lab-effect ones (domain types, a read module, a write module, a signing module) under a new review kind
`class_lab_effect` with key `LABCLASS:<class uuid>:<analyte code>`; the drug path's helpers are generalised over
the subject, its wire strings unchanged. A new Svelte screen in the sidebar.

**Tech Stack:** PostgreSQL migrations + Python (psycopg, pytest); Rust (axum, sqlx, serde) in `reviewer-domain`,
`reviewer-service`, `reviewer-app/src-tauri`; Svelte 5 + TypeScript in `reviewer-app/src`.

**Spec:** `docs/superpowers/specs/2026-11-30-drugref-lab-effect-class-rulings-design.md` (read it first; this
plan cites its sections as §n).

## Global Constraints

- AGPL-3.0; **no new dependency** (Rust, npm or Python).
- Code files under ~500 lines. `reviewer-service/src/signing.rs` (1,268) and
  `reviewer-app/src-tauri/src/signing.rs` (861) grow by **dispatch lines only**; `reviewer-service/src/lib.rs`
  (462) and `reviewer-service/src/lab_effects.rs` (465) must stay ≤ 500: put new handlers and queries in the new
  modules. Check `wc -l` before and after every edit that grows a file.
- **The drug path's wire strings do not change** (`lab_effect`, `LABEFFECT:…`, every existing JSON field name).
  Additive fields only.
- `db/090`–`db/094` are applied and immutable; the only migration is `db/095`.
- **Never patch a lab database** (`drugref_quote294`, `drugref_lab304`, …). Read-only `EXPLAIN ANALYZE` on
  `drugref_quote294` is allowed. Rust live tests run on a scratch copy of `drugref_test` migrated to `db/095`
  (recipe in `reviewer-service/README.md`, renamed `drugref_review_class_scratch`).
- Python tests: `DRUGREF_TEST_DSN='host=localhost port=5532 dbname=drugref_test user=postgres' uv run pytest`.
  Rust: `cargo test` in each crate; live: `DRUGREF_REVIEW_TEST_DATABASE_URL=… cargo test -- --ignored
  --test-threads=1`. Frontend: `npm run check` and `npm run build` in `reviewer-app` (there is no TS test
  runner, #318: put display logic in pure `lib/*.ts` functions anyway).
- Copy fixed by the spec (use verbatim):
  - panel banner: `Machine-read label statements, not confirmed. No reading is not the same as no effect.`
  - holds preview: `This ruling is read by consumers as soon as you submit it, for every member listed; signing comes after.`
  - withdraw preview: `Every member loses this class-confirmed effect; members' own rulings and label readings are unchanged; nothing is marked 'no effect'.`
  - no-member refusal (400): `class <uuid> reaches no drug (lab_effect_class_member): rule on its members instead`
  - digest mismatch (409): `the class's members changed since this record was loaded; reload it`
  - no evidence (409): `no member has a label reading on this analyte; a new class ruling needs evidence`
  - stale revision (409): `ruling changed since this form was loaded; reload the record` (the drug path's text)
- The large-class confirmation threshold is **200 members** (strictly more than 200 requires typing the count),
  a named constant in one place, GUI only.

## Review Focus

- **An umbrella class** ("Cellular or Molecular Interactions [MoA]", 3,626 members on `drugref_quote294`): the
  class record must load. Task 3 measures the record's queries with `EXPLAIN ANALYZE` on that class and
  `potassium` and must be under 3 s total (the coverage view took 4.8 s for 84 members; do not use it).
- **Search text containing `%`, `_` or `\`**: must match literally, not as a wildcard. Task 3 tests `q = "%"`
  returns no class whose name lacks a `%`.
- **Withdraw, then re-assert `holds`** on the same key: a new row, a new reach snapshot, members confirmed
  again. Task 4 tests it.
- **A member reached through two paths** (direct member and subclass member): listed and counted once, in
  the record, the digest and the snapshot. Task 3's seed makes one such member.
- **Signing a withdrawal on a class that has since lost every member**: signing is never gated on membership.
  Task 5 tests it.

---

### Task 1: `db/095` — the class-only `withdrawn` verdict; Python writer; signing vectors

**Files:**
- Create: `db/095_lab_effect_withdrawn.sql`
- Modify: `src/drugref/curation_lab_effect.py` (the no-member refusal; module docstring)
- Modify: `tests/make_signing_vectors.py`, regenerate `tests/fixtures/signing_vectors.json`
- Test: `tests/test_curated_lab_effect.py`, `tests/test_lab_effect_read.py`, `tests/test_lab_effect_coverage.py`

**Interfaces:**
- Produces: verdict `withdrawn` accepted only when `subject_class_uuid IS NOT NULL`; two new vector cases named
  `a CLASS lab-effect holds ruling with a class co-medication and no question` and
  `a CLASS lab-effect withdrawal` (Task 5's Rust test reads every `curated_lab_effect/v1` case).

- [ ] **Step 1: Write the failing tests** (use the files' existing `world`, `_rule`, `_live`, `_reach` helpers)
  - `test_curated_lab_effect.py::test_a_class_ruling_may_be_withdrawn`: member `a` in `p`; `_rule(subject_class_uuid=p)` then `_rule(subject_class_uuid=p, verdict="withdrawn")` → second call returns `(new_id, True)`, first row superseded by it, `_reach(conn, new_id) == ([a], "at_ruling")`.
  - `test_a_moiety_ruling_may_not_be_withdrawn`: `_rule(subject_moiety_uuid=a, verdict="withdrawn")` raises `psycopg.errors.CheckViolation`.
  - `test_withdrawing_a_class_with_no_members_is_allowed`: member `a` in `p`, rule `holds` on `p`, then `conn.execute("DELETE FROM drugref.class_membership WHERE class_uuid = %s", (p,))` (membership is a rebuildable projection, so the test may delete it), then `_rule(subject_class_uuid=p, verdict="withdrawn")` succeeds and its reach is `([], "at_ruling")`.
  - `test_lab_effect_read.py::test_a_withdrawn_class_ruling_reaches_no_member`: class `holds` then `withdrawn` → no `lab_effect` row with `reached_via_class_uuid = p`.
  - `test_lab_effect_coverage.py::test_a_withdrawn_class_ruling_is_not_no_effect`: class `does_not_hold` in all four roles (Python writer), then each withdrawn → the member's state is not `ruled_no_effect`.
- [ ] **Step 2: Run them; expect the CHECK / ValueError failures**
  `uv run pytest tests/test_curated_lab_effect.py tests/test_lab_effect_read.py tests/test_lab_effect_coverage.py -k withdraw -v`
- [ ] **Step 3: Write `db/095_lab_effect_withdrawn.sql`**: a header comment saying why (spec §5.4: supersession
  alone cannot withdraw; class-only because a moiety `withdrawn` would answer readings under `db/092` rule 1;
  no view reads it). Idempotent: `ALTER TABLE drugref.curated_lab_effect DROP CONSTRAINT IF EXISTS …` then `ADD
  CONSTRAINT` for
  - `curated_lab_effect_verdict CHECK (verdict IN ('holds', 'does_not_hold', 'cannot_establish', 'withdrawn'))`
  - `curated_lab_effect_class_subject_verdict CHECK ((subject_class_uuid IS NOT NULL AND verdict IN ('holds', 'does_not_hold', 'withdrawn')) OR (subject_class_uuid IS NULL AND verdict <> 'withdrawn'))`
  - and `COMMENT ON TABLE drugref.curated_lab_effect` restated with "or WITHDRAWS a class ruling".
- [ ] **Step 4: In `record_lab_effect_ruling`, skip the "reaches no drug" refusal when `verdict == "withdrawn"`**;
  docstring says why (taking a ruling back is always allowed). Snapshot unchanged (every class row gets one).
- [ ] **Step 5: Run the Step 1 tests, then the whole suite; expect PASS**, plus `uv run ruff check .`.
- [ ] **Step 6: Add the two vector cases to `tests/make_signing_vectors.py`** after the two MOIETY lab cases:
  holds — subject class set, moiety NULL, analyte `potassium`, direction `high`, role `causes`, co-medication
  class set, `subject_kind = class`, `co_medication_kind = class`, verdict `holds`, no onset/method/question;
  withdrawal — same subject, co-medication none (nil UUID), verdict `withdrawn`. Regenerate:
  `uv run python -m tests.make_signing_vectors > tests/fixtures/signing_vectors.json`; `git diff` shows only the
  two added cases. Run `uv run pytest tests/test_signing_payload.py tests/test_signing_payload_coverage.py`.
- [ ] **Step 7: Commit** (`feat(db): class-only withdrawn verdict for lab-effect rulings (db/095, #294)`).

### Task 2: Domain types (`reviewer-domain`)

**Files:**
- Modify: `reviewer-domain/src/lab_effects.rs` (verdict `Withdrawn`; drug `validate()` refuses it)
- Create: `reviewer-domain/src/class_lab_effects.rs` (all class wire types and their unit tests)
- Modify: `reviewer-domain/src/lib.rs` (`ReviewKind::ClassLabEffect`, module export),
  `reviewer-domain/src/records.rs:194` and `reviewer-domain/src/decisions.rs:232` (new match arms),
  `reviewer-domain/src/lab_effect_signing.rs` (`SignedRevisionRecord::ClassLabEffect`)

**Interfaces (Produces; all `#[serde(rename_all = "camelCase")]`, enums snake_case):**
- `LabEffectVerdict::Withdrawn => "withdrawn"`.
- `ReviewKind::ClassLabEffect`, wire `class_lab_effect`; `validated_target_key` accepts only `LABCLASS:` keys for it.
- `pub const CLASS_LAB_EFFECT_KEY_PREFIX: &str = "LABCLASS:"`.
- `pub struct ClassLabEffectTarget { pub class_uuid: Uuid, pub analyte_code: String }` with
  `parse_target_key(&str) -> Result<Self, ValidationError>` (same rules as `LabEffectTarget::parse_target_key`:
  lowercase hyphenated UUID only, `[a-z0-9_]+` code) and `target_key(&self) -> String`.
- `pub struct ClassSearchQuery { pub q: String }`; `pub struct ClassSearchResult { class_uuid: Uuid, class_name: String, source: String, concept_type: Option<String>, member_count: i64 }`; `pub struct ClassSearchResponse { classes: Vec<ClassSearchResult>, truncated: bool }`.
- `pub struct ClassLabEffectRecordQuery { pub class_uuid: Uuid, pub analyte_code: String }`.
- `pub enum MemberState { HasReadings, LabelsReadNothingFound, NoLabelRead }` (`has_readings`, `labels_read_nothing_found`, `no_label_read`).
- `pub struct MemberReading { direction: LabEffectDirection, role_read: String, co_medication: CoMedication, label_count: i64, strongest_section: String }`.
- `pub struct MemberRuling { direction: LabEffectDirection, role: LabEffectRole, co_medication: CoMedication, verdict: LabEffectVerdict }` (a member's own live rulings).
- `pub struct ReachingClassRuling { revision_id: i64, class_uuid: Uuid, class_name: String, class_source: String, direction: LabEffectDirection, role: LabEffectRole, co_medication: CoMedication, co_medication_name: Option<String>, carved_out: bool }`.
- `pub struct ClassMemberEvidence { moiety_uuid: Uuid, display_name: String, state: MemberState, readings: Vec<MemberReading>, own_rulings: Vec<MemberRuling>, other_class_rulings: Vec<ReachingClassRuling>, drug_target_key: Option<String> }` (`drug_target_key` = the registered `LABEFFECT:` key when its question exists).
- `pub struct AnalyteChoice { analyte_code: String, analyte_name: String, members_with_readings: i64 }`.
- `pub struct ClassLabEffectRecord { target_key: String, class_uuid: Uuid, class_name: String, class_source: String, concept_type: Option<String>, analyte_code: String, analyte_name: String, analytes: Vec<AnalyteChoice>, member_count: i64, members: Vec<ClassMemberEvidence>, reach_digest: String, next_reviewed_against: Option<String>, rulings: Vec<LabEffectRuling> }` — `members` is **every** member (no cap; *plan call*: the summary needs all of them and 3,626 compact rows is a few hundred KB; the GUI pages the display).
- `pub struct CreateClassLabEffectRulingRequest { class_uuid: Uuid, analyte_code: String, direction, role, co_medication: CoMedication, verdict: LabEffectVerdict, onset_min_days: Option<i32>, onset_max_days: Option<i32>, method: Option<String>, expected_revision_id: Option<i64>, expected_reach_digest: Option<String> }` with `validate(self) -> Result<Self, ValidationError>`.
- `LabEffectRecord` gains `class_rulings: Vec<ReachingClassRuling>` (#311; additive, `#[serde(default)]`).
- `SignedRevisionRecord::ClassLabEffect(ClassLabEffectRecord)`.

- [ ] **Step 1: Write the failing unit tests** in `class_lab_effects.rs` and `lab_effects.rs`:
  `class_target_key_parses_only_the_canonical_shape` (same bad-key list as the drug test, with `LABCLASS:`);
  `class_request_accepts_only_holds_and_withdrawn` (`does_not_hold`, `cannot_establish` → Err);
  `withdrawal_needs_an_expected_revision_and_no_onset_or_method`; `holds_needs_an_expected_reach_digest`;
  `class_request_shares_the_drug_method_and_onset_rules` (method only with `interferes`, onset ordered,
  non-negative, prose bound); `drug_request_refuses_withdrawn`; `class_wire_spellings_are_stable`
  (`ReviewKind::ClassLabEffect` → `"class_lab_effect"`, `MemberState::LabelsReadNothingFound` →
  `"labels_read_nothing_found"`, `LabEffectVerdict::Withdrawn` → `"withdrawn"`);
  `lab_effect_record_without_class_rulings_still_parses` (old JSON without `classRulings` deserialises).
- [ ] **Step 2: `cargo test -p reviewer-domain`; expect compile failures / FAIL.**
- [ ] **Step 3: Implement the types above**; reuse `normalised_optional` and the drug validation by extracting
  the shared method/onset checks into one private `fn check_method_and_onset(role, &mut method, min, max)` in
  `lab_effects.rs` used by both requests.
- [ ] **Step 4: `cargo test -p reviewer-domain` PASS; `cargo build` of `reviewer-service` and
  `reviewer-app/src-tauri` now fails only on non-exhaustive matches** (fixed in Tasks 3–5; to keep this commit
  green, add the arms now returning `AppError::bad_request("class lab-effect keys are not supported here")` /
  equivalent, which later tasks replace).
- [ ] **Step 5: Commit** (`feat(reviewer-domain): class lab-effect wire types and the withdrawn verdict (#294)`).

### Task 3: Service — class search and class record (read)

**Files:**
- Modify: `reviewer-service/src/decision_targets.rs` (`ReviewTarget::ClassLabEffect { class_uuid, analyte_code }`; `parse_target`; `read_target_connection` checks `substance_class` existence instead of `open_question` for it; `gap_kind` returns `Option<&'static str>`, `None` for the class kind)
- Modify: `reviewer-service/src/records.rs:151` (`gap_kind` arm: class kind → 400 `class lab-effect rulings carry no worklist question`), `reviewer-service/src/queue.rs:170,209,243` (`class_lab_effect` is not a queue kind: 400 as a filter)
- Modify: `reviewer-service/src/lab_effects.rs` (make `co_medication`, `RulingRow` + its `TryFrom`, `co_key` `pub(crate)`)
- Create: `reviewer-service/src/class_lab_effects.rs` (search, record, member states, digest, route handlers)
- Create: `reviewer-service/src/live_class_seed.rs`, `reviewer-service/src/class_lab_effects_tests.rs`
- Modify: `reviewer-service/src/lib.rs` (module decls + two routes calling handlers in `class_lab_effects`)

**Interfaces:**
- Consumes: Task 2 types.
- Produces: `GET /v1/lab-effect-classes?q=` → `ClassSearchResponse` (`q` trimmed, ≥ 2 characters else 400;
  `CLASS_SEARCH_LIMIT = 50`, `truncated` when more matched; `ILIKE` with `%`/`_`/`\` escaped; only classes in
  `lab_effect_class_member`; ordered by `member_count` desc then name);
  `GET /v1/lab-effect-class-record?classUuid=&analyteCode=` → `ClassLabEffectRecord` (404 unknown class or
  analyte; a class with no members returns the record with `member_count = 0`);
  `pub(crate) async fn load_class_in(conn: &mut PgConnection, target: &ClassLabEffectTarget) -> Result<ClassLabEffectRecord, AppError>`;
  `pub(crate) async fn reach_digest(conn, class_uuid) -> Result<String, AppError>` =
  `SELECT md5(coalesce(string_agg(moiety_uuid::text, ',' ORDER BY moiety_uuid), '')) FROM drugref.lab_effect_class_member WHERE class_uuid = $1`;
  `pub(crate) async fn class_label_release(conn, &ClassLabEffectTarget) -> Result<Option<String>, AppError>`
  (the drug `label_release` aggregation over the class's members);
  `pub(crate) async fn reaching_class_rulings(conn, moiety_uuid, analyte_code) -> Result<Vec<ReachingClassRuling>, AppError>`
  (live class `holds` rulings whose class reaches the moiety; `carved_out` = the moiety's own live `does_not_hold` on the same direction/role/co-medication).
- `live_class_seed::seed_class(pool) -> ClassSeed { run_id, release, class_uuid, subclass_uuid, analyte_code: "potassium", reading_member, silent_member, unread_member, both_paths_member, … }`:
  one SPL_LAB run; class + subclass (`substance_class`, `class_parent`; membership rows in `class_membership`
  with relationship `has_EPC`, as `tests/class_profile_world.py` writes them); `reading_member` direct member with a `causes`/high
  hyperkalemia reading and a registered question; `silent_member` direct member with a label but no reading;
  `unread_member` with no label (subclass member only); `both_paths_member` direct member AND subclass member,
  with a label but no reading. Reuse `live_lab_seed` patterns (fresh UUIDs/names per call).

- [ ] **Step 1: Write the failing live tests** in `class_lab_effects_tests.rs`:
  `live_class_search_lists_classes_with_members_and_counts` (seed class found with `member_count == 4`; a
  member-less class with the same name prefix not listed); `live_class_search_escapes_wildcards` (`q = "%"`
  never returns a class whose name lacks `%`); `live_class_record_member_states` (states: reading_member
  `has_readings` with one `causes`/high reading and `drug_target_key` set; silent and both_paths
  `labels_read_nothing_found`; unread `no_label_read`; `member_count == 4`, each member once);
  `live_class_record_digest_matches_membership` (equals `reach_digest`; changes after inserting a fifth
  member); `live_class_record_lists_other_class_rulings` (a second class reaching reading_member with a
  Python-style inserted `holds` shows up in that member's `other_class_rulings`);
  `live_class_record_unknown_analyte_is_not_found`.
- [ ] **Step 2: Run** `DRUGREF_REVIEW_TEST_DATABASE_URL=…scratch cargo test class_lab_effects_tests -- --ignored --test-threads=1`; expect FAIL.
- [ ] **Step 3: Implement** `class_lab_effects.rs` and the target/records/queue arms. Member states come from
  `lab_effect_class_member`, `spl_lab_label_subject` and `lab_effect_label_evidence` (`role_read <> 'not_an_effect'`)
  — **never `lab_effect_coverage`**. Class rulings history reuses `RulingRow` with `subject_kind = 'class'`.
- [ ] **Step 4: Run the Step 1 tests and `cargo test` (unit) — PASS.**
- [ ] **Step 5: Measure** the record's queries for "Cellular or Molecular Interactions [MoA]" and `potassium` with
  `EXPLAIN ANALYZE` on `drugref_quote294` (read-only). Total under 3 s; record the figure for the PROJECT-NOTES
  section (Task 7). If over, restructure the query (e.g. one CTE of member uuids joined once), not the spec.
- [ ] **Step 6: `wc -l` the touched files (≤ 500 each; `lib.rs` ≤ 500); commit** (`feat(reviewer-service): class search and class lab-effect record (#294)`).

### Task 4: Service — class ruling write (holds, revise, withdraw)

**Files:**
- Modify: `reviewer-service/src/lab_effects.rs` — `insert_ruling` takes a subject: `pub(crate) enum RulingSubject { Moiety(Uuid), Class(Uuid) }` and an `Option<Uuid>` question; the drug `create` passes `RulingSubject::Moiety`, `Some(question)`.
- Create: `reviewer-service/src/class_lab_effect_write.rs` (`create_class`, route handler)
- Modify: `reviewer-service/src/lib.rs` (one route), `reviewer-service/src/class_lab_effects_tests.rs`

**Interfaces:**
- Consumes: Task 3's `load_class_in`, `reach_digest`, `class_label_release`; `decision_targets::lock_target`.
- Produces: `POST /v1/lab-effect-class-rulings` (body `CreateClassLabEffectRulingRequest`, validated) →
  `ClassLabEffectRecord`; `pub async fn create_class(pool, input: &CreateClassLabEffectRulingRequest, reviewed_by: &str) -> Result<ClassLabEffectRecord, AppError>`
  implementing spec §5.3 steps 1–7 in that order, `reviewed_by` = `authenticated.reviewer.full_name`. The
  snapshot is `curation_lab_effect.snapshot_reach`'s SQL, verbatim.

- [ ] **Step 1: Write the failing live tests**: `live_class_holds_confirms_every_member` (record has the live
  ruling; `lab_effect` has a confirmed row per member with `reached_via_class_uuid`; reach row equals the four
  members sorted); `live_class_holds_leaves_member_readings_open` (reading_member's drug record still lists its
  open reading, rule 4); `live_class_withdraw_removes_member_rows` (then no `reached_via_class_uuid` rows, no
  `ruled_no_effect` for unread_member, a reach row for the withdrawal); `live_class_withdraw_then_reassert`
  (third row live, fresh reach row, members confirmed again); `live_class_without_members_is_refused` (400,
  nothing written); `live_class_digest_mismatch_is_a_conflict` (409, nothing written);
  `live_class_without_evidence_is_a_conflict` (a class whose only member has no reading: 409);
  `live_class_withdraw_on_emptied_class_succeeds`; `live_class_ruling_is_idempotent`;
  `live_class_ruling_race_is_a_conflict`; `live_class_check_violation_is_a_bad_request` (a co-medication UUID
  that is no moiety → 400 naming the FK).
- [ ] **Step 2: Run; expect FAIL.**
- [ ] **Step 3: Implement**; the drug path's existing live tests (`lab_effects_tests.rs`) must still pass unchanged.
- [ ] **Step 4: Run the class and drug live tests and the unit tests — PASS.**
- [ ] **Step 5: `wc -l`; commit** (`feat(reviewer-service): write, revise and withdraw class lab-effect rulings (#294)`).

### Task 5: Signing class rulings (service + Tauri)

**Files:**
- Create: `reviewer-service/src/class_lab_effect_signing.rs` (`PENDING_CLASS_LAB_EFFECT_SQL`, `class_lab_effect_fields`, live tests)
- Modify: `reviewer-service/src/signing.rs` (pending kind parse `class_lab_effect`; the union gains the class arm; `challenge_at` arm `(ClassLabEffect, ReviewTarget::ClassLabEffect)`; `submit` returns `SignedRevisionRecord::ClassLabEffect(load_class_in(…))`) — dispatch lines only
- Modify: `reviewer-service/src/lab_effect_signing.rs` (vector test: `cases.len() >= 4`)
- Modify: `reviewer-app/src-tauri/src/signing.rs` (`ClassLabEffect => "curated_lab_effect"` target kind; `signed_record` arm) — dispatch lines only

**Interfaces:**
- Produces: pending rows `kind = 'class_lab_effect'`, `target_key = 'LABCLASS:' || subject_class_uuid || ':' || analyte_code`, subject = class name, object = analyte display name, decision `verdict · role · direction`, live class rows with no unobjected signature, **no question join**. `class_lab_effect_fields(conn, revision_id, &ClassLabEffectTarget, fingerprint, signed_at)` reads the row `WHERE curated_lab_effect_id = $1 AND subject_class_uuid = $2 AND analyte_code = $3 AND superseded_by IS NULL` (else 409 as the moiety arm) and renders with the existing `lab_effect_payload_fields`.

- [ ] **Step 1: Write the failing tests**: unit — the existing vector test now reproduces the two class
  cases (`>= 4`); live — `live_class_ruling_is_pending_and_signs_round_trip` (pending lists it with the
  `LABCLASS:` key; challenge → sign with the test key → submit → status `signed`, the returned record is a
  class record); `live_class_withdrawal_signs_after_class_emptied`; `live_class_revision_of_another_class_is_refused`
  (challenge with another class's key → 409/400 as the moiety test expects); Tauri unit —
  `challenge_binding_maps_class_lab_effect_to_curated_lab_effect`, `signed_record_decodes_a_class_record`.
- [ ] **Step 2: Run; expect FAIL.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: All Rust unit tests in the three crates and the ignored live set PASS**; `cargo fmt --check`, `cargo clippy` clean.
- [ ] **Step 5: `wc -l` both `signing.rs` (dispatch growth only); commit** (`feat(signing): sign class lab-effect rulings and withdrawals (#294)`).

### Task 6: GUI — class screen, ruling form, pending, #311

**Files:**
- Modify: `reviewer-app/src-tauri/src/lab_effects.rs` (commands `search_lab_effect_classes(q)`, `load_class_lab_effect_record(class_uuid, analyte_code)`, `create_class_lab_effect_ruling(input)`), `reviewer-app/src-tauri/src/lib.rs` (register them)
- Modify: `reviewer-service/src/lab_effects.rs` `load_in` (fill `class_rulings` via `class_lab_effects::reaching_class_rulings`) + a live test `live_drug_record_lists_reaching_class_rulings` (with a carved-out case)
- Modify: `reviewer-app/src/lib/types.ts` (`ReviewKind` + `"class_lab_effect"`), `lib/labEffectTypes.ts` (verdict `"withdrawn"`, `ReachingClassRuling`, `LabEffectRecord.classRulings`)
- Create: `reviewer-app/src/lib/classLabEffectTypes.ts` (mirrors Task 2), `reviewer-app/src/lib/classLabEffects.ts`
- Create: `reviewer-app/src/ClassLabEffects.svelte` (search, class + analyte pick, summary, member table), `reviewer-app/src/ClassRulingForm.svelte` (form, two-step preview, withdraw)
- Modify: `reviewer-app/src/App.svelte` (View `"classes"`, sidebar button "Class rulings", topbar title), `reviewer-app/src/PendingSignatures.svelte:58` (load the class record for `class_lab_effect`), `reviewer-app/src/lib/signing.ts:142,223` (preview branches), `reviewer-app/src/LabEffectReview.svelte` (#311 list "From a class ruling", carved-out marked)

**Interfaces (`lib/classLabEffects.ts`, pure unless noted):**
- `export type Stance = "supports" | "contradicts" | "neither"`
- `export interface ClassDraft { direction: LabEffectDirection; role: LabEffectRole; coMedication: CoMedication }`
- `export function memberStance(member: ClassMemberEvidence, draft: ClassDraft): Stance` — precedence:
  (1) own live `does_not_hold` on exactly (direction, role, co-medication) → `contradicts`; (2) a reading with
  the same co-medication and direction equal to the draft's, or reading `unspecified`, or draft `unspecified`
  → `supports`; (3) readings exist but every one with the same co-medication is in the opposite direction →
  `contradicts`; (4) else `neither`.
- `export function classSummary(record: ClassLabEffectRecord, draft: ClassDraft): { supports: number; contradicts: number; neither: number; total: number }` (over all `record.members`).
- `export const COUNT_CONFIRMATION_THRESHOLD = 200`; `export function needsCountConfirmation(memberCount: number): boolean` (`> 200`); `export function countConfirmed(memberCount: number, typed: string): boolean` (trimmed exact integer match).
- `export function classCoMedicationChoices(record: ClassLabEffectRecord): CoMedicationChoice[]` ("none" first, then distinct co-medications of members' readings).
- `export function carvedOut(member: ClassMemberEvidence, draft: ClassDraft): boolean`.
- Loaders (Tauri `invoke`, live mode only): `searchClasses(q)`, `loadClassRecord(classUuid, analyteCode)`, `createClassRuling(request)`. In browser-preview mode they reject with `Class rulings need the live review service.` and the screen shows that line (*plan call*: no preview fixture).

- [ ] **Step 1: Write the failing service live test for #311**; run; FAIL; implement `class_rulings` fill; PASS.
- [ ] **Step 2: Add the TS types and `classLabEffects.ts`**; `npm run check` 0 diagnostics.
- [ ] **Step 3: Build the screen and form.** Search shows name, source, concept type, member count. The record
  shows the banner (Global Constraints copy), analyte picker with `membersWithReadings`, the summary line
  `"<class> · <analyte> <direction>: N of M members support; K contradict; J neither"` recomputed on draft
  change, the member table (members with readings first, then name; 100 rows then "Show all"), per-member
  readings / own rulings / other class rulings / state label (`Labels read, nothing found`, `No label read`),
  a link to the drug panel when `drugTargetKey` is set, the class ruling history with signature status, and
  per live ruling "Revise" and "Withdraw". The form: direction, role, co-medication (choices above), onset,
  method (interferes only); preview step lists every member name, marks carved-out members, shows the holds
  or withdraw copy, and above 200 members requires the typed count before Submit enables. Sends
  `expectedReachDigest = record.reachDigest`, `expectedRevisionId` from the live ruling on the key.
- [ ] **Step 4: Wire App, PendingSignatures, signing.ts and #311 in LabEffectReview.**
- [ ] **Step 5: `npm run check` (0 diagnostics), `npm run build`, `cargo test` in `src-tauri`**; then run the app
  against a service on the scratch DB (the `run` skill) and walk: search the seed class, rule holds, see the
  drug panel's #311 line, withdraw, sign both from Pending. Screenshot for the PR.
- [ ] **Step 6: `wc -l` every touched file (App.svelte must stay ≤ 500); commit** (`feat(reviewer-app): class lab-effect ruling screen and #311 (#294)`).

### Task 7: Docs, issues, gates

**Files:** `reviewer-service/README.md` (scratch DB name, `db/095`, the new live test names),
`docs-site/docs/user-manual/index.md` (the class screen: evidence, holds only, withdraw, the 200-member
confirmation, "a class ruling never closes a drug's own readings"), `docs-site/docs/decisions/lab-effects-keyed-to-analytes.md`
(living record: class rulings are `holds` or `withdrawn` from the GUI; `withdrawn` is class-only and why),
`docs/PROJECT-NOTES.md` (new section "Lab effects: class rulings" with the measured record time, schema now ends
at `db/095`, **the suite total in § "How to run / test"**), `docs/ROADMAP.md` (#294 step 4 line), `docs/HANDOVER.md`.

- [ ] **Step 1: File the issue** "Class lab-effect rulings: `does_not_hold` from the GUI with a preview naming members given 'no effect'" (spec §2) and reference it in the docs.
- [ ] **Step 2: Update the docs above**; reflow edited paragraphs to the files' width; `uv run ruff check .` and the docs-site build (`mkdocs build --strict` if that is the repo's check).
- [ ] **Step 3: Full gate**: `uv run pytest` (green, and the PROJECT-NOTES suite total matches — the suite fails otherwise), `cargo test` in all three crates, the ignored live set on the scratch DB, `npm run check`, `npm run build`. Drop the scratch DB.
- [ ] **Step 4: Commit, push, open the PR to `main`** linking #294 and #311 (not closing #294), with the screenshot.
