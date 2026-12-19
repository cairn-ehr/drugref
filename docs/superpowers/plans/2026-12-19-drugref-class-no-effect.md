# Class "does not hold" from the reviewer app Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A reviewer can record a class `does_not_hold` in the reviewer app, and no drug is ruled out on all four
roles (drugref's only "no effect") without a preview having named it.

**Architecture:** `db/103` makes a class "no" cover only snapshot ∩ current members and puts the cover rule and the
"four roles" rule in views. Both ruling writes in the Rust service gain a preview mode: the real write runs in a
transaction, the coverage view is read before and after, and the transaction is rolled back. The write itself is
refused when its gains differ from the digest the preview returned. The app shows the preview on both forms.

**Tech Stack:** PostgreSQL 18 views (SQL migration), Python 3 / psycopg / pytest, Rust (axum, sqlx; crates
`reviewer-domain`, `reviewer-service`, `reviewer-app/src-tauri`), Svelte 5 / TypeScript / vitest.

**Spec:** `docs/superpowers/specs/2026-12-19-drugref-class-no-effect-design.md` (approved by the owner 2026-12-19).
Read it first; section numbers below (§) refer to it.

## Global Constraints

- All code AGPL-3.0; **no new dependency** in any crate or package.
- **One migration: `db/103_lab_effect_class_no_cover.sql`.** Never edit an applied migration. No `ruff format`.
- TDD: every test below is written and seen failing before its code. All tests pass before each commit.
- Files stay under ~500 lines. Already at the cap: `reviewer-service/src/lib.rs` (500),
  `reviewer-service/src/lab_effect_signing.rs` (500), `reviewer-app/src/lib/labEffects.ts` (499),
  `reviewer-domain/src/lib.rs` (495), `reviewer-domain/src/signing.rs` (496). New code goes in new modules.
- Inline documentation a junior contributor can follow, on every new function, view and type.
- Service: a new authenticated route joins one of the three lists in `router_validation_tests.rs`; a new ruling
  write commits through `decision_targets::commit_ruling`; writes run under READ COMMITTED.
- App: a screen that branches on why a request failed uses `invokeChecked` and a code, never message text. A field
  an older service may not send is an `Option` / nullable, and the screen says "unavailable".
- A new reader of `curated_lab_effect` (each new view) joins `tests/test_lab_effect_reader_contract.py`.
- **Never patch a lab database** (`drugref_items389` and its ancestors). Copy to a new name.
- **Branches:** Part A is built on `feat/321-class-does-not-hold` (it holds the spec and this plan, and sits on
  the issue 315 branch: rebase it onto `main` once pull request 391 is merged). Parts B and C each get a new
  branch from `main` after the previous part's pull request is merged.
- Commit messages write "issue 321", never a closing keyword. Co-author line as the repo's recent commits.
- Python tests: `DRUGREF_TEST_DSN="host=localhost port=5532 dbname=drugref_test user=postgres" uv run pytest …`.
  Never pipe a test command in a way that hides its exit code.
- Live Rust tests: the scratch-database recipe in `reviewer-service/README.md` ("Copy it, migrate the copy, run
  the whole ignored set, then drop the copy"), `-- --ignored --test-threads=1`.
- Vocabulary fixed by this plan: a **gain** is a (drug, direction) pair whose `all_roles_ruled_out` became true;
  a **loss** is one where it became false; a gain is **masked** when the drug's state after the write is not
  `ruled_no_effect`.

## Review Focus

Inputs the spec implies but does not spell out. Each has a test in the task named.

1. **The reviewer previews, presses "Keep editing", changes the draft and previews again.** The digest sent with
   the write must be the one returned for exactly the request being sent; an earlier preview's digest must never
   be reused. (Task 11: `previewIsFor`.)
2. **A drug gains on both high and low** (an `unspecified` "no"). It is listed once with both directions and
   counts once in the typed count, but both pairs are in the digest. (Tasks 7 and 11.)
3. **A class above 200 members with gains.** The typed count asks for the number of drugs in the gains, not the
   member count; with no gains the existing member-count rule still applies. (Task 11: `requiredCount`.)
4. **The service is older than the app** and has no preview route. Holds, withdrawals and drug rulings work as
   today with an "unavailable" notice; a class `does_not_hold` cannot be recorded. (Tasks 10 and 11.)
5. **Thousands of gains** (a "no" on a 3,626-member class). The list is scrollable and never truncated: a name
   cut from the list would be a drug given "no effect" unseen. (Task 12: no truncation; Task 7: the service
   returns every gain.)

---

## Part A — database and Python writer (pull request 1)

Safe to merge alone: no class `does_not_hold` is live in any database.

### Task 1: Baseline cost of `lab_effect_coverage` with rulings present

**Files:** none committed. Scratch scripts live outside the repository.

**Produces:** a scratch database `drugref_no321` (a copy of `drugref_items389`) seeded with rulings, reused by
Task 2's budget check, and four timings for PROJECT-NOTES (Task 14).

- [ ] **Step 1:** `createdb -h localhost -p 5532 -U postgres -T drugref_items389 drugref_no321`.
- [ ] **Step 2:** Seed with `curation_lab_effect.record_lab_effect_ruling` (commit at the end): 300 drug rulings
  on potassium across 300 distinct drugs that have a potassium reading (mixed `holds` / `does_not_hold`, roles
  in rotation); four co-medication-free class `does_not_hold` rulings (one per role, direction `high`) on the
  largest class (3,626 members) and on one class of 80 to 90 members.
- [ ] **Step 3:** Time, with `EXPLAIN (ANALYZE, BUFFERS)`, `SELECT moiety_uuid, direction, state,
  ruled_out_roles FROM drugref.lab_effect_coverage WHERE analyte_code = 'potassium' AND moiety_uuid = ANY($1)`
  for the members of each of the two classes. Record the four figures (two classes × before/after seeding; the
  unseeded figures on `drugref_items389` were 36 ms and 1.6 s).
- [ ] **Step 4:** Run the same query for the ~85-member class on `drugref_quote294` and find what made the
  class-rulings design's measurement 4.8 s (plan shape, table statistics, or a different query). Write one
  paragraph of findings into the scratch notes for Task 14. If it cannot be reproduced, say so.

### Task 2: `db/103` — snapshot cover, the ruled-out views, `all_roles_ruled_out`

**Files:**
- Create: `db/103_lab_effect_class_no_cover.sql`
- Test: `tests/test_lab_effect_coverage.py` (extend), `tests/test_lab_effect_reader_contract.py` (register)

**Produces (later tasks read these by name):**
- `drugref.lab_effect_class_no_cover (curated_lab_effect_id, class_uuid, analyte_code, moiety_uuid, covered)`:
  one row per live class `does_not_hold` (any co-medication) and **current** member of its class; `covered` is
  true when the member is in that ruling's `curated_lab_effect_reach.members`. A ruling with no reach row has
  every member `covered = false`.
- `drugref.lab_effect_role_ruled_out_by_ruling (curated_lab_effect_id, subject_kind, subject_uuid,
  analyte_code, query_direction, role)`: every live `does_not_hold` with `co_medication_kind = 'none'`, once per
  query direction it speaks to (`unspecified` → `high` and `low`).
- `drugref.lab_effect_role_ruled_out (moiety_uuid, analyte_code, query_direction, role, curated_lab_effect_id,
  via_class_uuid)`: the previous view per drug it covers: a moiety ruling covers its own drug (`via_class_uuid`
  NULL); a class ruling covers the `covered` members of `lab_effect_class_no_cover`.
- `drugref.lab_effect_coverage`: `CREATE OR REPLACE`, existing columns and state order unchanged, **one column
  appended: `all_roles_ruled_out boolean`**. `ruled_out_roles` is aggregated from `lab_effect_role_ruled_out`
  (fixed role order), `all_roles_ruled_out` is "all four present", and the `ruled_no_effect` arm reads it.

- [ ] **Step 1: Write the failing tests** in `tests/test_lab_effect_coverage.py`, using the file's helpers
  (`world`, `_state`, `_rule_out`, `_ruled_out`, `w.klass`, `w.member`, `w.moiety`). Add a helper
  `_all_ruled_out(conn, moiety, direction="high") -> bool` reading the new column.

```python
def test_a_drug_that_joins_after_a_class_no_is_not_covered(world):
    conn, r, a = world
    p = w.klass(conn, r, "ClassP"); w.member(conn, r, a, p)
    _rule_out(conn, subject_class_uuid=p)
    b = w.moiety(conn, r, "drugB"); w.member(conn, r, b, p)      # joins after the snapshot
    assert _state(conn, a) == "ruled_no_effect"
    assert _state(conn, b) == "not_examined" and _ruled_out(conn, b) == []

def test_a_drug_that_leaves_loses_the_cover_and_regains_it_on_rejoining(world): ...
    # remove the membership row w.member wrote -> not ruled_no_effect; add it back -> ruled_no_effect

def test_a_new_revision_snapshots_again_and_covers_the_joiner(world): ...
    # after b joins, record all four class "no" rulings again with reviewed_against="label 2" (a changed
    # field, so each is a new revision with a new snapshot) -> b is ruled_no_effect.
    # Task 3 then changes this test to re-record them unchanged.

def test_a_class_no_without_a_snapshot_row_covers_nobody(world): ...
    # INSERT the four class rows directly (no curated_lab_effect_reach row) -> member not ruled_no_effect

def test_own_two_and_class_two_make_four(world): ...
    # _rule_out(roles=ROLES[:2], subject_moiety_uuid=a); _rule_out(roles=ROLES[2:], subject_class_uuid=p)
    # -> ruled_no_effect, _all_ruled_out is True

def test_all_roles_ruled_out_is_true_beneath_a_label_statement(world): ...
    # labelled reading + class four "no": state == "stated", _all_ruled_out is True

def test_the_drug_grain_view_names_the_ruling_behind_each_role(world): ...
    # 4 rows for (a, potassium, high); via_class_uuid == p for class rows, NULL for the drug's own

def test_the_cover_view_marks_a_joiner_uncovered(world): ...
    # lab_effect_class_no_cover: (a, covered=True), (b, covered=False) for each of the four rulings
```

  The existing tests in the file (unspecified counts for both directions, a co-medication "no" counts for
  nothing, `stated` and `cannot_establish` win, a withdrawn ruling counts for nothing) must stay green unchanged.

- [ ] **Step 2:** Run `uv run pytest tests/test_lab_effect_coverage.py -q`. Expected: the new tests fail (unknown
  column or relation); the old ones pass.
- [ ] **Step 3: Write `db/103_lab_effect_class_no_cover.sql`** with the four objects above, each with a
  `COMMENT ON VIEW` stating its grain and rule (the coverage comment gains the snapshot rule and the new
  column). The header comment states issue 321, the owner's ruling of 2026-12-19 and why the rule lives in
  views (one home). `lab_effect` and the other `db/092` views are not touched.
- [ ] **Step 4:** Register the three new views in `tests/test_lab_effect_reader_contract.py` as that file
  requires for a reader of `curated_lab_effect`.
- [ ] **Step 5:** Run the coverage tests, then the whole suite: `uv run pytest -q`. Expected: all pass; the
  suite count line in PROJECT-NOTES § "How to run / test" is updated to the new total
  (`tests/test_suite_count.py` checks it).
- [ ] **Step 6: Budget check.** Apply `db/103` to `drugref_no321` (`db.apply_migrations`) and repeat Task 1
  step 3. **The largest class must answer in at most 2.5 s per read** (two reads per preview, §5.8's 5 s
  budget). If it does not, change the views' SQL shape (not their columns or meaning) until it does; the tests
  of step 1 are the guard. Record the figures.
- [ ] **Step 7: Commit** `db/103_lab_effect_class_no_cover.sql`, the tests and the count line.

### Task 3: Python writer — an identical class "no" is written when the membership changed

**Files:**
- Modify: `src/drugref/curation_lab_effect.py` (`record_lab_effect_ruling`, its docstring, the module docstring)
- Test: `tests/test_curated_lab_effect.py`

- [ ] **Step 1: Write the failing tests.**

```python
def test_an_identical_class_no_is_written_again_when_a_member_joined(world): ...
    # record class does_not_hold -> (id1, True); add a member; record the same again -> (id2, True), id2 != id1,
    # id1 superseded by id2, curated_lab_effect_reach row for id2 holds both members

def test_an_identical_class_no_with_the_same_members_writes_nothing(world): ...
    # second call returns (id1, False); one reach row

def test_an_identical_class_holds_is_never_rewritten_for_a_membership_change(world): ...
    # holds reaches live membership, so nothing is written (unchanged behaviour)
```

- [ ] **Step 2:** Run them. Expected: the first fails (`(id1, False)` returned).
- [ ] **Step 3:** In `record_lab_effect_ruling`, the "identical live row" early return also requires, for a class
  subject with verdict `does_not_hold`, that the live row's `curated_lab_effect_reach.members` equals the
  class's current sorted members. State the rule and its reason (issue 321: extending a class "no" to joiners)
  in the docstring, and add to the docstring that the function has **no "no effect" preview or guard**: a
  command that ever calls it must add one.
- [ ] **Step 4:** Run `tests/test_curated_lab_effect.py` and `tests/test_lab_effect_coverage.py` (finish
  `test_a_new_revision_snapshots_again_and_covers_the_joiner` in its final form), then the whole suite.
- [ ] **Step 5:** `ruff check .`; update PROJECT-NOTES (a new section for this round with Part A's facts and
  Task 1's figures), ROADMAP and HANDOVER (the lab database `drugref_no321` joins § Current DSN); commit; push;
  open pull request 1 to `main` ("issue 321, part 1"; it does not close the issue).

---

## Part B — domain and service (pull request 2)

### Task 4: Domain — the preview types, the error code, the request fields

**Files:**
- Create: `reviewer-domain/src/no_effect.rs`
- Modify: `reviewer-domain/src/lib.rs` (module, re-export, `ApiErrorCode::NoEffectChanged`),
  `reviewer-domain/src/lab_effects.rs` and `reviewer-domain/src/class_lab_effects.rs` (request field, class
  `validate`, record fields)

**Produces** (all `Serialize + Deserialize`, `rename_all = "camelCase"`, enums `snake_case`):

```rust
// no_effect.rs
pub enum CoverageState { Stated, CannotEstablish, RuledNoEffect, ExaminedNothingFound, NotExamined }
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoleSource {
    ThisRuling,
    OwnRuling { revision_id: i64 },
    ClassRuling { revision_id: i64, class_uuid: Uuid, class_name: String },
}
pub struct RoleRuledOut { pub role: LabEffectRole, pub source: RoleSource }
pub struct NoEffectGain {
    pub moiety_uuid: Uuid, pub display_name: String,
    pub direction: LabEffectDirection,          // High or Low only
    pub state_after: CoverageState,             // RuledNoEffect = at once; anything else = masked
    pub label_read: bool,                       // false = no label was read for this drug
    pub roles: Vec<RoleRuledOut>,               // the four roles, fixed order
}
pub struct NoEffectLoss { pub moiety_uuid: Uuid, pub display_name: String, pub direction: LabEffectDirection }
pub struct ClassStanding { pub direction: LabEffectDirection, pub ruled_out_roles: Vec<LabEffectRole> }
pub struct NoEffectPreview {
    pub counts: bool,                           // a does_not_hold with no co-medication
    pub unchanged: bool,                        // the write would write nothing
    pub standing: Option<Vec<ClassStanding>>,   // class previews: [high, low]; None for a drug
    pub gains: Vec<NoEffectGain>, pub losses: Vec<NoEffectLoss>,
    pub digest: String,
}
```

- `ApiErrorCode::NoEffectChanged` (wire `"no_effect_changed"`).
- `CreateLabEffectRulingRequest` and `CreateClassLabEffectRulingRequest` gain
  `#[serde(default)] pub expected_no_effect_digest: Option<String>`.
- `ReachingClassRuling` gains `pub verdict: Option<LabEffectVerdict>` (`None` from an older service means
  `holds`).
- `ClassLabEffectRecord` gains `pub uncovered: Option<Vec<UncoveredMembers>>` with
  `pub struct UncoveredMembers { pub revision_id: i64, pub members: Vec<UncoveredMember> }` and
  `pub struct UncoveredMember { pub moiety_uuid: Uuid, pub display_name: String }` (one entry per live class
  `does_not_hold` that has joiners).

- [ ] **Step 1: Failing tests** (in each file's `tests` module): `validate` accepts `DoesNotHold` with a reach
  digest and refuses it without ("expectedReachDigest is required for holds and does_not_hold"; update
  `router_validation_tests.rs`'s expected text for `POST /v1/lab-effect-class-rulings` in Task 7);
  `CannotEstablish` is still refused; a request JSON without `expectedNoEffectDigest` deserialises to `None`;
  `RoleSource::ClassRuling` serialises with `"kind":"class_ruling"`; `ApiErrorCode::NoEffectChanged`
  serialises as `"no_effect_changed"`.
- [ ] **Step 2:** `cd reviewer-domain && cargo test`. Expected: compile errors / failures for the new names.
- [ ] **Step 3:** Implement. Fix every struct literal of the two requests across the three crates (add
  `expected_no_effect_digest: None`).
- [ ] **Step 4:** `cargo test`, `cargo fmt --check`, `cargo clippy -- -D warnings` in `reviewer-domain`;
  `cargo check --tests` in `reviewer-service` and `reviewer-app/src-tauri`. Commit.

### Task 5: Service — the `no_effect` module

**Files:**
- Create: `reviewer-service/src/no_effect.rs`, `reviewer-service/src/no_effect_tests.rs`
- Modify: `reviewer-service/src/lab_effect_rows.rs` (`insert_ruling`), `reviewer-service/src/error.rs`,
  `reviewer-service/src/decision_targets.rs`

**Produces:**

```rust
// no_effect.rs
pub(crate) enum Mode<'a> { Preview, Write { expected_digest: Option<&'a str> } }
pub(crate) type Pair = (Uuid, LabEffectDirection);
/// A throwaway ruling id for a preview: random in [2^62, 2^63), never taken from the sequence.
pub(crate) fn throwaway_id() -> i64;
/// The (drug, direction) pairs of `moieties` whose `all_roles_ruled_out` is true on the analyte.
pub(crate) async fn ruled_out_pairs(c: &mut PgConnection, moieties: &[Uuid], analyte_code: &str)
    -> Result<BTreeSet<Pair>, AppError>;
/// md5 of the sorted "uuid:direction" pairs joined by ',' (computed in SQL, as `digest_of`).
pub(crate) async fn digest_of_pairs(c: &mut PgConnection, pairs: &BTreeSet<Pair>) -> Result<String, AppError>;
/// Gains, losses and (for a class) standing after the write, read inside the transaction.
pub(crate) async fn change(c: &mut PgConnection, before: &BTreeSet<Pair>, moieties: &[Uuid],
    analyte_code: &str, new_id: i64, class: Option<Uuid>, counts: bool) -> Result<NoEffectPreview, AppError>;
/// Refuse a write whose gains are not the ones previewed (409, `ApiErrorCode::NoEffectChanged`).
pub(crate) fn guard(preview: &NoEffectPreview, expected_digest: Option<&str>) -> Result<(), AppError>;

// lab_effect_rows.rs: one more parameter; `None` = take the id from the sequence (every existing caller).
pub(crate) async fn insert_ruling(…, explicit_id: Option<i64>) -> Result<i64, AppError>;
// error.rs
pub fn no_effect_changed(message: impl Into<String>) -> Self;   // 409 with ApiErrorCode::NoEffectChanged
// decision_targets.rs: `SET CONSTRAINTS ALL IMMEDIATE`, mapping a single-live refusal exactly as
// `commit_ruling` does (extract the shared mapping; `commit_ruling` keeps its behaviour and tests).
pub(super) async fn run_deferred_checks(t: &mut Transaction<'_, Postgres>, stale: &str) -> Result<(), AppError>;
```

`change` reads `lab_effect_coverage` (state after, `all_roles_ruled_out`), `lab_effect_role_ruled_out` (the
ruling behind each role; `new_id` becomes `RoleSource::ThisRuling`), `lab_effect_role_ruled_out_by_ruling`
(standing: the class's own rulings after the write, for `high` and `low`), `substance_moiety.display_name`, and
`spl_lab_label_subject` for `label_read`. It decides nothing itself: a gain is a pair in "after" and not in
`before`. Gains are sorted by display name, then direction.

- [ ] **Step 1: Failing tests** in `no_effect_tests.rs`. Pure: `throwaway_id()` is ≥ 2^62 on 1,000 draws;
  `guard` passes with no gains and no digest, passes with gains and the matching digest, and answers
  `NoEffectChanged` with gains and a wrong or missing digest. Live (`#[ignore]`, seeded with
  `live_class_seed`): `ruled_out_pairs` returns `(drug, High)` and `(drug, Low)` for four `unspecified`
  rulings; `digest_of_pairs` is the same for any insertion order and differs when one pair is removed;
  `insert_ruling` with `Some(throwaway_id())` inside a rolled-back transaction leaves the sequence's
  `last_value` unchanged and no row.
- [ ] **Step 2:** `cd reviewer-service && cargo test no_effect`. Expected: fails to compile.
- [ ] **Step 3:** Implement. `insert_ruling` uses `OVERRIDING SYSTEM VALUE` only when an id is given.
- [ ] **Step 4:** Unit tests, then the live set on a scratch database migrated to `db/103`. `fmt`, `clippy`. Commit.

### Task 6: Service — the drug ruling: preview mode, the guarded write, its route

**Files:**
- Create: `reviewer-service/src/lab_effect_write.rs` (the write moves here), `reviewer-service/src/lab_effect_routes.rs`
- Modify: `reviewer-service/src/lab_effects.rs`, `reviewer-service/src/lib.rs`,
  `reviewer-service/src/lab_effects_tests.rs`, `reviewer-service/src/router_validation_tests.rs`

**Consumes:** Task 5's `no_effect::*`, `insert_ruling(…, explicit_id)`, `run_deferred_checks`.
**Produces:**

```rust
// lab_effect_write.rs
pub async fn create(pool, input: &CreateLabEffectRulingRequest, reviewed_by: &str) -> Result<LabEffectRecord, AppError>;
pub async fn preview(pool, input: &CreateLabEffectRulingRequest, reviewed_by: &str) -> Result<NoEffectPreview, AppError>;
// lab_effect_routes.rs
pub(crate) fn routes() -> Router<AppState>;   // merged into lib.rs's router with one `.merge(…)`
```

- [ ] **Step 1: Verbatim move.** Move `lab_effects::create` to `lab_effect_write.rs` unchanged (re-export it so
  callers compile), run `cargo test`, confirm the test count is unchanged, commit.
- [ ] **Step 2: Failing live tests** in `lab_effects_tests.rs`:
  - `a_drug_preview_reports_the_gain_a_class_completes`: a class with three "no" roles covering the drug; the
    preview of the drug's own fourth "no" has one gain with `state_after == RuledNoEffect`, three
    `ClassRuling` sources and one `ThisRuling`.
  - `a_preview_leaves_nothing_behind`: row count, the sequence's `last_value` and the live ruling are identical
    before and after a preview, on a new key **and** on a key with a live row (a revision).
  - `a_write_with_a_gain_needs_the_previewed_digest`: missing digest → 409 `NoEffectChanged`, nothing written;
    the preview's digest → committed.
  - `a_write_without_a_gain_needs_no_digest`.
  - `a_masked_gain_is_reported`: the drug has an open label reading; `state_after == Stated`.
  - `a_preview_of_an_unchanged_ruling_says_unchanged` (`unchanged == true`, no gains).
  - `a_preview_fails_where_the_commit_check_would`: built like the lost-race test in
    `decision_targets/commit_tests.rs` (a rival live row on the same key committed by another connection after
    the service's own live-row read): the preview answers the stale-form 409 the write answers, and leaves
    nothing behind.
- [ ] **Step 3:** Implement one inner function shared by `create` and `preview`, taking `no_effect::Mode`. Order
  (§5.2, §5.3): lock and checks → `ruled_out_pairs` (before) → insert (`throwaway_id()` in `Preview`) and
  supersede → **`Write`: `run_deferred_checks`, then `change`, then `guard`, then commit through
  `commit_ruling`; `Preview`: `change`, then `run_deferred_checks`, then roll back.** The idempotent early
  return yields `unchanged`. The drug concerned is the one drug of the target key.
- [ ] **Step 4: Routes.** `lab_effect_routes::routes()` holds `POST /v1/lab-effect-rulings/preview` and the
  three existing `/v1/lab-effect-class*` routes moved out of `lib.rs` (which is at 500 lines). Add the new
  route to `REFUSALS` in `router_validation_tests.rs` with the write's refusal text.
- [ ] **Step 5:** Unit and live tests, `fmt`, `clippy`. Commit.

### Task 7: Service — the class ruling: `does_not_hold`, preview, guard, extension

**Files:**
- Modify: `reviewer-service/src/class_lab_effect_write.rs`, `reviewer-service/src/class_lab_effect_write_tests.rs`,
  `reviewer-service/src/lab_effect_routes.rs`, `reviewer-service/src/router_validation_tests.rs`

**Produces:** `class_lab_effect_write::preview_class(pool, input, reviewed_by) -> Result<NoEffectPreview, AppError>`;
route `POST /v1/lab-effect-class-rulings/preview`.

- [ ] **Step 1: Failing live tests** (`class_lab_effect_write_tests.rs`; a helper `no(pool, class, role)`
  beside `holds`):
  - `a_class_no_is_recorded_and_snapshots_its_members`.
  - `the_fourth_class_no_lists_every_member_as_a_gain`: three roles recorded; the fourth's preview has
    `standing` = high 4 roles, low 0; one gain per member; a member with no label has `label_read == false`.
    **The class has 250 members**: all 250 gains are returned (Review Focus 5).
  - `a_class_no_with_a_co_medication_does_not_count` (`counts == false`, no gains).
  - `an_unspecified_class_no_gains_both_directions`: each member appears with High and Low; the digest covers
    both pairs (Review Focus 2).
  - `a_member_s_own_rulings_can_complete_four_on_the_first_class_no`.
  - `an_identical_class_no_extends_to_a_joiner`: after a member joins, the same request (with the new reach
    digest) writes a new revision whose snapshot holds the joiner, and its preview lists the joiner as a gain
    when the class already rules out four roles; with unchanged membership it is `unchanged`.
  - `withdrawing_a_class_no_reports_the_losses`.
  - `a_class_write_with_a_gain_needs_the_previewed_digest` (409 `NoEffectChanged` without it).
  - `a_class_preview_leaves_nothing_behind` (no ruling row, no reach row, same sequence value; new key and
    revision).
  - `a_first_class_no_still_needs_a_member_reading` (the existing 409 `NO_EVIDENCE`).
- [ ] **Step 2:** Implement as Task 6 step 3, in `create_class` / `preview_class`: `does_not_hold` takes the
  `holds` path (members required, reach digest checked); the idempotent early return for a `does_not_hold` also
  requires the live row's reach members to equal the members read in this transaction; the drugs concerned are
  those members; `class = Some(class_uuid)`.
- [ ] **Step 3:** Add the preview route to `lab_effect_routes::routes()` and to `REFUSALS`; update the write's
  refusal text there (Task 4). Unit and live tests, `fmt`, `clippy`. Commit.

### Task 8: Service — two overlapping writes cannot complete four roles unseen

**Files:** Test: `reviewer-service/src/no_effect_tests.rs` (live)

- [ ] **Step 1: Failing-or-passing proof test** `overlapping_writes_on_different_targets_cannot_both_miss_the_gain`,
  in the style of `decision_targets/commit_tests.rs` (which holds
  `pg_advisory_xact_lock(hashtextextended('drugref.single_live.curated_lab_effect', 0))` from a test
  connection): the drug has its own "no" on two roles; hold the lock; spawn (a) the class "no" on the third role
  and (b) the drug's own "no" on the fourth, neither with a digest; wait until both are blocked on the lock;
  release. **Exactly one commits and the other answers 409 `NoEffectChanged`**; afterwards the drug's
  `all_roles_ruled_out` is false.
- [ ] **Step 2:** To prove the test bites, temporarily move `run_deferred_checks` after `change` in write mode:
  the test must fail (both commit). Restore. Commit the test.

### Task 9: Service — joiners, other classes' "no", and the signing vector

**Files:**
- Modify: `reviewer-service/src/class_lab_effect_members.rs`, `reviewer-service/src/class_lab_effects.rs`,
  `reviewer-service/src/class_lab_effects_tests.rs`, `reviewer-service/src/lab_effects_tests.rs`,
  `reviewer-service/src/class_lab_effect_signing_tests.rs`, `reviewer-service/README.md`
- Python vector: wherever the existing class `holds` / `withdrawn` signing vectors are published (find them from
  the test `the moiety and class lab-effect vectors are published` in `lab_effect_signing.rs`)

- [ ] **Step 1: Failing live tests.** The class record's `uncovered` lists a joiner under the live class "no"
  it joined after, and is empty (`Some(vec![])`) when there is none. A member's `other_class_rulings`, and the
  drug record's `class_rulings`, include another class's live `does_not_hold` that **covers** the drug
  (`verdict == Some(DoesNotHold)`), and not one whose snapshot predates the drug's joining; `holds` rows carry
  `Some(Holds)`. A class `does_not_hold` signs and verifies; the Rust payload equals a new Python vector.
- [ ] **Step 2:** Implement: `reaching_rows` gains a second arm reading `drugref.lab_effect_class_no_cover`
  where `covered`; a new read `uncovered_by_ruling` from the same view where `NOT covered`. No cover logic in
  Rust.
- [ ] **Step 3:** README: the live tests' migration floor becomes `db/103`. Unit and live tests, `fmt`,
  `clippy`; whole Python suite (the vector). Update the three docs; commit; push; open pull request 2
  ("issue 321, part 2").

---

## Part C — reviewer app (pull request 3)

### Task 10: Native shell and wire types

**Files:**
- Modify: `reviewer-app/src-tauri/src/lab_effects.rs`, `reviewer-app/src-tauri/src/lib.rs` (register),
  `reviewer-app/src-tauri/src/command_error.rs` (know the new code),
  `reviewer-app/src/lib/commandError.ts`, `reviewer-app/src/lib/labEffectTypes.ts`,
  `reviewer-app/src/lib/classLabEffectTypes.ts`
- Create: `reviewer-app/src/lib/noEffectTypes.ts`

**Produces:**
- Commands `preview_lab_effect_ruling(input) -> Result<Option<NoEffectPreview>, CommandError>` and
  `preview_class_lab_effect_ruling(input) -> Result<Option<NoEffectPreview>, CommandError>`. **`Ok(None)` means
  the service has no preview route**: a 404 whose body is not an `ApiErrorBody`. A 404 with an `ApiErrorBody`
  (unknown class or analyte) stays an error.
- TypeScript mirrors of Task 4's types in `noEffectTypes.ts` (`NoEffectPreview`, `NoEffectGain`, `NoEffectLoss`,
  `ClassStanding`, `RoleRuledOut`, `RoleSource`, `CoverageState`); `expectedNoEffectDigest: string | null` on
  both request types; `verdict: LabEffectVerdict | null` on the reaching class ruling; `uncovered:
  UncoveredMembers[] | null` on the class record; `ApiErrorCode = "stale_form" | "no_effect_changed"`.
- `commandError.ts`: `export function isNoEffectChanged(error: unknown): boolean`.

- [ ] **Step 1: Failing tests:** a `src-tauri` unit test for the 404 distinction (extract the decision into a
  pure function over status and body, as the existing URL test does for the query); `commandError.test.ts`:
  `isNoEffectChanged` is true only for that code.
- [ ] **Step 2:** Implement; `cd reviewer-app/src-tauri && cargo test && cargo clippy -- -D warnings`;
  `cd reviewer-app && npm run check && npm test`. Commit.

### Task 11: App — pure helpers for the previews

**Files:**
- Create: `reviewer-app/src/lib/noEffect.ts`, `reviewer-app/src/lib/noEffect.test.ts`
- Modify: `reviewer-app/src/lib/classLabEffects.ts` (`memberStance`, request builders),
  `reviewer-app/src/lib/classLabEffects.test.ts`, `reviewer-app/src/lib/labEffectTestData.ts` (builders)

**Produces** (`noEffect.ts`; every function pure):

```ts
export async function previewRuling(input: CreateLabEffectRulingRequest): Promise<NoEffectPreview | null>;
export async function previewClassRuling(input: CreateClassLabEffectRulingRequest): Promise<NoEffectPreview | null>;
/** One drug of the gains with every direction it gained on. */
export interface GainedDrug { moietyUuid: string; displayName: string; directions: LabEffectDirection[];
  labelRead: boolean; masked: boolean; roles: RoleRuledOut[] }
/** Gains grouped per drug, split into given "no effect" at once and masked; name order. */
export function gainGroups(preview: NoEffectPreview): { atOnce: GainedDrug[]; masked: GainedDrug[] };
/** "High: 3 of 4 roles ruled out (causes, more dangerous, monitoring). Remaining: interferes." per direction. */
export function standingLines(preview: NoEffectPreview): string[];
/** "causes: this class #41", "more dangerous: its own ruling #17", "monitoring: this ruling", "interferes: Class B #29". */
export function roleSourceText(role: RoleRuledOut, ownClassUuid: string | null): string;
/** The number the reviewer must type: gained drugs if any; else the member count above the 200 threshold; else null. */
export function requiredCount(preview: NoEffectPreview | null, memberCount: number): number | null;
/** True when the request that was previewed equals the request about to be sent (digest field ignored). */
export function previewIsFor(previewedRequest: object | null, request: object): boolean;
/** The copy for a class withdrawal: its own wording when the live ruling is a does_not_hold. */
export function withdrawCopy(liveVerdict: LabEffectVerdict): string;
/** The request to send: the previewed request plus the preview's digest (null with no preview). */
export function withDigest<T extends { expectedNoEffectDigest: string | null }>(request: T, preview: NoEffectPreview | null): T;
```

Also: `classLabEffects.ts` gains `classRulingRequest(form, record, verdict, expectedRevisionId)` replacing
`classHoldsRequest` (verdict `holds` or `does_not_hold`); `memberStance` takes the draft's verdict: for a
`does_not_hold` draft a member's own or another class's `holds` on the drafted key contradicts and a
`does_not_hold` supports; `uncoveredFor(record, revisionId): UncoveredMember[]`.

- [ ] **Step 1: Failing tests** (`noEffect.test.ts`, `classLabEffects.test.ts`), one `it` per rule above, plus:
  a drug gaining on high and low is one `GainedDrug` with two directions and counts once in `requiredCount`
  (Review Focus 2); 250 members and 3 gained drugs → `requiredCount` 3; 250 members and no gains → 250; 87
  members and no gains → null; `preview === null` (older service) and 250 members → 250 (Review Focus 3, 4);
  `previewIsFor` is false after any field of the draft changes and true when only `expectedNoEffectDigest`
  differs (Review Focus 1); `standingLines` is empty when `counts` is false; `gainGroups` puts a
  `state_after` other than `ruled_no_effect` under `masked`.
- [ ] **Step 2:** `npm test`. Expected: the new files fail.
- [ ] **Step 3:** Implement. `npm run check && npm test`. Commit.

### Task 12: App — the class form and screen

**Files:**
- Modify: `reviewer-app/src/ClassRulingForm.svelte`, `reviewer-app/src/ClassLabEffects.svelte`,
  `reviewer-app/src/ClassMemberTable.svelte`; possibly a new `reviewer-app/src/NoEffectPreview.svelte` (shared
  with Task 13) so neither form passes ~500 lines

**Consumes:** Task 11's helpers by the names above.

- [ ] **Step 1:** The form gets a verdict choice (holds / does not hold); its note no longer says a class
  ruling can only say the effect holds.
- [ ] **Step 2:** Preview: on Preview the form calls `previewClassRuling`, shows "Checking which drugs this
  would give 'no effect'…", and enables Record only when the preview is for the current request
  (`previewIsFor`) and the typed count equals `requiredCount`. The preview block shows, in this order: the
  standing lines; the co-medication line when `counts` is false; the two gain groups with each drug's
  directions, the never-read mark ("NO LABEL WAS READ FOR THIS DRUG") and `roleSourceText` per role; the
  losses; the cover sentence ("Covers the N members listed below as they are now. A drug that joins this class
  later is not covered until the ruling is extended to it."). Content as §5.4's sketch. **The gain lists are
  scrollable and never truncated** (Review Focus 5). `preview === null`: the "check unavailable" notice, and
  Record disabled for a `does_not_hold`.
- [ ] **Step 3:** Submit sends `withDigest(request, preview)`. On `isNoEffectChanged`: run the preview again and
  show it with "The drugs this ruling would rule out on all four roles changed since your last preview. Check
  the list again." The typed count is cleared.
- [ ] **Step 4:** Withdrawal uses `withdrawCopy`. Under each live class `does_not_hold` the screen lists
  `uncoveredFor(…)` ("N members joined after this ruling and are not covered") with **Extend to current
  members**, which opens the form on that ruling's values with verdict `does_not_hold`.
- [ ] **Step 5:** The member table's summary uses the draft's verdict (`memberStance`).
- [ ] **Step 6:** `npm run check && npm test && npm run build`; `uv run pytest tests/test_reviewer_app_css.py`
  (a new must-read style joins `MUST_READ_SELECTORS`). Walk the screen against a scratch database with the
  service running (`run` skill or the service README): record three class "no" roles, preview the fourth,
  record it, add a member by hand, extend. Commit.

### Task 13: App — the drug form

**Files:** Modify: `reviewer-app/src/LabEffectRulingForm.svelte`, `reviewer-app/src/LabEffectReview.svelte`
(the "From a class ruling" list shows each ruling's verdict)

- [ ] **Step 1:** Preview calls `previewRuling`; Record is enabled when the preview is for the current request.
  The block of §5.4 ("Drug form") appears only when the preview has a gain or a loss; with `preview === null`
  the "check unavailable" notice appears and the form works as today.
- [ ] **Step 2:** Submit sends `withDigest`; `isNoEffectChanged` re-runs the preview with the notice of Task 12
  step 3 (no typed count here).
- [ ] **Step 3:** "From a class ruling" shows `does not hold` rows (verdict `null` reads as `holds`).
- [ ] **Step 4:** `npm run check && npm test && npm run build`. Walk: a drug covered by three class "no" roles,
  record its own fourth, see the block. Commit.

### Task 14: Documents, the signature issue, the pull request

**Files:** `docs/PROJECT-NOTES.md`, `docs/ROADMAP.md`, `docs/HANDOVER.md`, `docs-site/` (*Design decisions*),
the spec's status line

- [ ] **Step 1:** PROJECT-NOTES: one section for the round (rulings, the views, the dry run, the guard, the
  lock order and why, measured figures from Tasks 1 and 2 and what explained the 4.8 s, vitest / Rust / Python
  counts, code map); the open-issue ledger; the suite count line. ROADMAP: the entry. HANDOVER: within the
  bound its own header states; `drugref_no321` in § Current DSN; the owner's remaining calls from the spec's §7.
- [ ] **Step 2:** docs-site *Design decisions*: one living record — a class "no" covers the members snapshotted
  at the ruling, and every ruling preview is a dry run.
- [ ] **Step 3:** File the GitHub issue for the spec's §7 call 6 (the reach snapshot is not under the ruling's
  signature, and now decides who is ruled out), with the consequences per option for the owner.
- [ ] **Step 4:** Spec status line → "built"; whole Python suite, all Rust crates, the app; `ruff check .`;
  commit; push; open pull request 3. Its description puts the closing keyword for issue 321 alone on its own
  line.
