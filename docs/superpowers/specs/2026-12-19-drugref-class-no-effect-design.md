# drugref — a class "does not hold" from the reviewer app, and who it gives "no effect" (#321)

**Date:** 2026-12-19 · **Status:** design, awaiting owner approval · **Issue:** #321 · **Builds on:**
[class rulings design](2026-11-30-drugref-lab-effect-class-rulings-design.md) (the class screen, its record and
write; §3 constraints and §5.3 write discipline apply unchanged unless this document says otherwise),
[lab-effect review design](2026-11-29-drugref-lab-effect-review-design.md) (the drug form),
[lab-effects design](2026-11-27-drugref-lab-effects-design.md) §8 and §12.2 (coverage and "no effect"),
`db/090` (the ruling table and the reach snapshot), `db/092` (the views), `src/drugref/curation_lab_effect.py`.

## 1. Intent

The class screen can say an effect **holds** for a class, or take a ruling back. It cannot say an effect **does
not hold**: the owner kept that out on 2026-11-30 because a class "no" can give a drug `ruled_no_effect`,
drugref's only "no effect", without anyone having looked at that drug. A "no" has had to be recorded drug by
drug.

This round lets a reviewer record a class "no" in the app, and makes sure **nobody is given "no effect" without
a reviewer having seen that drug's name on a preview first.**

**How "no effect" arises (`db/092`, `lab_effect_coverage`).** One ruling covers one role (causes, more
dangerous, monitoring, interferes). For one drug, one analyte and one direction (high or low), the state is
`ruled_no_effect` only when a live `does_not_hold` **with no co-medication** exists for **every one of the four
roles**, each either the drug's own ruling or a class's. A ruling with direction `unspecified` counts for both
high and low. `stated` and `cannot_establish` win over it. So no single ruling means "no effect"; it is the
fourth piece that does, and the pieces can come from different rulings, reviewers and classes.

**A drug can also be ruled out on all four roles and not read "no effect" yet**, because a label reading or a
`holds` makes it `stated`, or its own `cannot_establish` stands. When that goes away (a re-ingest drops the
reading, a ruling is withdrawn) the drug reads "no effect" **with no ruling written at that moment**. So this
design previews and guards on **"all four roles ruled out"**, not on the state shown today.

**Owner rulings, 2026-12-19.**
1. Every class "no" preview **says where the class stands**: how many of the four roles are ruled out, and on
   the ruling that gives any drug "no effect" it names those drugs, marks the ones whose labels were never read,
   and requires a typed count whatever the class size.
2. **A class "no" covers only the members previewed at the time of the ruling.** A drug that joins the class
   later is not covered. A database change is acceptable (nobody uses drugref outside testing and development
   yet).
3. The five consequences listed in §4 must all be addressed.

## 2. Goals, non-goals, anti-goals

**Goals.**
- The class form offers **`does_not_hold`** beside `holds`; the service accepts it.
- **Snapshot cover** (`db/103`): a class `does_not_hold` rules a role out only for drugs that are in the
  ruling's reach snapshot **and** are still members. Joiners are not covered; leavers lose the cover.
- **Every ruling preview is a dry run** (drug form and class form, every verdict): the service performs the
  write in a transaction, asks the database for which drugs all four roles become ruled out (or stop being so),
  and rolls back. The preview lists them. No rule about "no effect" is written in Rust or TypeScript.
- **The write is refused if it would rule out all four roles for a different set of drugs than the preview
  showed**, also when another reviewer's write on another drug or class lands in between (§5.3).
- The class screen shows, for a live class "no", **the members that joined after it** and offers to extend the
  ruling to them (a new revision, through the same preview).
- Another class's "no" that covers a member is shown as evidence in the class record and the drug panel (today
  only another class's `holds` is listed).
- A withdrawal of a class "no" has its own preview copy and names the drugs that lose "no effect".

**Non-goals.**
- Changing what a class **`holds`** reaches: it still reaches every current member, joiners included (the error
  direction there is a warning too many, not reassurance).
- A worklist for joiners. An uncovered joiner simply has no "no effect" (it reads `examined_nothing_found` or
  `not_examined`), which is the safe state. The class screen shows joiners when someone opens it.
- A preview or a guard in the **Python writer** (`record_lab_effect_ruling`). No command calls it today (only
  tests do); it is the specification of the write. It follows the new idempotence rule (§5.6) and the
  database's cover rule. **The anti-goals below are about the reviewer service and app.** If a command ever
  calls the Python writer, it must carry the same guard; its docstring says so.
- Putting the reach snapshot under the ruling's **signature** (§7, call 6).
- `cannot_establish` for a class (`db/090` forbids it), and any change to rules 1 to 4 of `db/092` (a class
  ruling still never closes a member's label readings).

**Anti-goals** (the round has failed if any of these is true, even with every test green).
- A drug has all four roles ruled out (and so reads "no effect", now or once a masking statement goes) through
  a write of the reviewer service, and no preview ever listed it.
- The rule for "who is covered" or "what makes four" exists in two places that can drift apart.
- A preview leaves anything behind in the database: a row, a revision number, a lock.

## 3. Constraints

All of the class-rulings design's §3 apply (Tauri → Rust service → PostgreSQL; `db/090`'s CHECKs are the
authority; `reviewed_against` is derived by the service; ~500-line file cap, and `reviewer-service/src/lib.rs`
and `lab_effect_signing.rs` are already at 500 lines, so new service code goes in child modules; AGPL-3.0, no
new dependency). Also:

- **One migration, `db/103`.** Applied migrations are immutable. Only the lab databases carry `db/079`+; live
  Rust tests need the new migration (the service README states the floor; it moves to `db/103`).
- A new authenticated route joins one of the three lists in `router_validation_tests.rs`. A screen that
  branches on why a request failed uses `invokeChecked` and a code, never the message text. A field an older
  service may not send is an `Option`, and the screen says "unavailable".
- A new reader of `curated_lab_effect` joins `tests/test_lab_effect_reader_contract.py` (a live row may be
  `withdrawn`: it states nothing).
- A ruling takes effect when **saved**, not when signed (unchanged).

**Measured, 2026-12-19, on `drugref_items389` (which holds no ruling at all).** Reading `lab_effect_coverage`
for one analyte: 36 ms for an 87-member class, **1.6 s for the largest class (3,626 members)**. The
class-rulings design measured 4.8 s for an 84-member class on `drugref_quote294`. **The difference is not
explained**, and the view's cost with live rulings present has never been measured (its `live` CTE is read
once per drug, direction and role). §5.8 makes measuring it the first task.

**Checked, 2026-12-19, on `drugref_test` (at `db/099`).** In one transaction: an `INSERT … OVERRIDING SYSTEM
VALUE` of a ruling with an id far above every real one (2^62 + 12345) on a live class ruling's key, the
`UPDATE` that supersedes the live row, the reach row, `SET CONSTRAINTS ALL IMMEDIATE`, then `ROLLBACK`. The
identity sequence was unchanged (`last_value` 68 before and after) and no row remained. **A negative id does
not work:** `forbid_overlay_rewrite` (`db/020`) refuses a `superseded_by` that is not a later row. Not
exercised: `db/100`'s commit lock (the test database predates it); §5.7 tests it.

## 4. Approaches considered

**How the preview learns who gains "no effect".**
- **A. Dry run in the database (chosen by the owner, 2026-12-19).** Perform the write in a transaction, read
  the coverage view before and after for the drugs concerned, roll back. *Trade-off:* a preview costs two
  coverage reads (seconds on the largest classes); the answer is the database's own, so it cannot drift.
- **B. Predict in the service.** One coverage read, then "roles already ruled out plus this one makes four" in
  Rust. Faster, but a second copy of the four-role, direction and co-medication rules. Rejected: this repo has
  repeatedly lost rounds to one rule kept in two places, and the issue forbids exactly this for TypeScript.
- **C. A database function that takes a hypothetical ruling.** Exact and write-free, but it either duplicates
  the view's rule or forces the view to be rebuilt around the function. Rejected as more migration for no gain
  over A.

**How a class "no" treats later joiners.**
- **Snapshot cover (chosen by the owner).** The cover rule reads the reach snapshot the ruling already writes.
- **Live membership, with a warning.** Rejected by the owner: reassurance for a drug nobody previewed.

**The five consequences of A the owner asked to have addressed, and where each is answered.**

| # | Consequence | Answer |
|---|---|---|
| 1 | A drug that joins the class later gets "no effect" unseen | Snapshot cover, §5.1; joiners shown, §5.5 |
| 2 | "No effect" can emerge from the sum of class and own rulings, decided by nobody | Every preview is a dry run, the drug form included, and names where each role came from, §5.2, §5.4; overlapping writes cannot both miss it, §5.3 |
| 3 | The typed count fires where the reviewer does not expect it | The preview names, per drug, the rulings that supplied the other roles, §5.4 |
| 4 | Previews leave gaps in revision numbers | The dry run uses a throwaway id above every real one and never touches the sequence, §5.2 |
| 5 | Preview right, submit refused; cost uncertain; commit-time check skipped | Re-preview with the difference shown, §5.3; measured first with a budget, §5.8; the dry run runs the deferred checks, §5.2 |

## 5. Design

### 5.1 The cover rule (`db/103`)

Today `lab_effect_coverage` counts a class `does_not_hold` for every current member
(`lab_effect_class_member`). `db/103` changes that to: **in the ruling's reach snapshot
(`curated_lab_effect_reach.members`) and a current member.** A class "no" with no snapshot row covers nobody
(fail closed; every class ruling writes one).

So that the rule has **one home**, `db/103` states it in views that everything else reads:

- **Ruling grain:** every live, co-medication-free `does_not_hold`, listed under each query direction it speaks
  to (`unspecified` under both). This is "which rulings rule a role out" and is what "where the class stands"
  reads.
- **Drug grain:** the same, per drug it covers: a drug's own ruling covers that drug; a class ruling covers
  snapshot ∩ current members. One row per (drug, analyte, query direction, role, ruling), carrying the ruling
  id and, for a class ruling, the class. This is "which ruling rules out which role for which drug".
- **`lab_effect_coverage`** is replaced (`CREATE OR REPLACE`, the same columns and state order, **one column
  added at the end**: `all_roles_ruled_out`) so that `ruled_out_roles` is built from the drug-grain view, the
  new column says whether that is all four, and the `ruled_no_effect` arm reads the column. "Four means all"
  then also has one home. The view's comment states the snapshot rule.

View names, exact SQL and indexes are the builder's (§6). The behaviour is fixed by tests (§5.7).

**What changes for existing data:** nothing. No class `does_not_hold` is live in any database.

### 5.2 The dry run (service)

Both ruling writes (`lab_effects::create` for a drug, `class_lab_effect_write::create_class` for a class) gain
a **preview mode** that shares every step with the real write:

1. Begin; take the target lock; run every check the write runs (validation, 404s, reach digest, expected
   revision, evidence, the idempotent comparison).
2. Read the coverage state (`lab_effect_coverage`, this analyte, both directions) of the **drugs concerned**:
   the one drug for a drug ruling; the class's current members for a class ruling.
3. Insert the ruling, supersede the live row and (class) write the reach snapshot, exactly as the write does.
   **In preview mode the new row takes a throwaway id far above every real one** (`OVERRIDING SYSTEM VALUE`;
   random in the top half of the `bigint` range, so two previews never meet on the primary key), and the
   identity sequence is never touched.
4. Read the coverage state again. **Gains** are (drug, direction) pairs for which `all_roles_ruled_out` became
   true; **losses** are pairs for which it became false. Each gain carries the drug's state after the write:
   `ruled_no_effect` (it reads "no effect" at once) or `stated` / `cannot_establish` (masked: it would read
   "no effect" if that statement or ruling went away).
5. `SET CONSTRAINTS ALL IMMEDIATE`, so the commit-time checks (the deferred single-live trigger of `db/100`)
   run and a preview fails where the write would. **Preview mode does this after step 4**, so a preview holds
   `db/100`'s table-wide lock for milliseconds. **Write mode does it before step 4** (§5.3).
6. Preview mode: read what §5.4 displays, then **roll back**, always. Write mode: §5.3, then commit.

If the idempotent comparison (step 1) finds nothing to write, the preview says so and reports no gains or
losses.

**Routes:** `POST /v1/lab-effect-rulings/preview` and `POST /v1/lab-effect-class-rulings/preview`,
authenticated, taking the same request bodies as the writes (the digest of §5.3 ignored). They answer with a
**no-effect preview**:

- `counts`: whether this ruling can count toward "no effect" at all (a `does_not_hold` with no co-medication).
- `standing` (class only): for high and for low, the roles this class's own live rulings rule out **after**
  this ruling, read from the ruling-grain view inside the transaction.
- `gains`: per (drug, direction): the drug's name, its state after the write (step 4), whether any label was
  read for it (`MemberState`), and for each of the four roles the ruling that rules it out (this ruling, the
  drug's own ruling #id, or a class's ruling #id with the class name), read from the drug-grain view inside the
  transaction.
- `losses`: per (drug, direction): the drug's name.
- `digest`: a digest over the sorted gains (drug, direction). Empty gains have a fixed digest.
- `unchanged`: set when the write would write nothing.

### 5.3 The guarded write

Both write requests gain `expected_no_effect_digest: Option<String>`. In write mode the service computes the
gains' digest the same way. **If the write has any gain and the digest sent differs or is missing, it is
refused** (409, with its own error code, e.g. `no_effect_changed`), and nothing is written. A write with no
gains needs no digest. Losses are not guarded (they are the safe direction).

**Overlapping writes on different targets.** The target lock is per drug or per class, so a class "no" and a
member's own "no" (or two classes sharing a member) do not exclude each other, and under READ COMMITTED each
could read coverage without the other's uncommitted row, find no gain, and commit: four roles ruled out and no
preview. So **in write mode the deferred checks run before the second coverage read**: that takes `db/100`'s
table-wide lock, the later writer waits for the earlier commit, then sees it in its second read, finds a gain
its digest does not cover, and is refused. The step order is load-bearing and has a concurrency test (§5.7).
The cost: lab-effect commits queue behind one coverage read of the drugs concerned (milliseconds for a drug
ruling, up to §5.8's budget for the largest class).

So the set of drugs a write rules out on all four roles is always exactly a set some preview showed. An app
older than the service sends no digest and is refused only in the case that matters.

**When refused**, the app runs the preview again and shows it with a notice that the drugs given "no effect"
changed since the last preview; the reviewer confirms again. A refused write may skip a revision number, as a
failed commit already can today; a preview never does.

### 5.4 The previews (app)

Both forms call the preview route when the reviewer presses Preview, show "Checking which drugs this would give
'no effect'…" while it runs, and enable Record only once it has answered. If the preview route does not exist
(a service older than the app), the form says the check is unavailable and behaves as today; a class
`does_not_hold` cannot be recorded against such a service.

**Class form.** The verdict is a choice: holds / does not hold. For a `does_not_hold` the preview shows:

```
Does not hold · monitoring · high · drug alone

Where this class stands after this ruling
  High: 3 of 4 roles ruled out (causes, more dangerous, monitoring). Remaining: interferes.
  Low:  0 of 4 roles ruled out.

This ruling rules out all four roles for 3 drugs.
Given "no effect" at once (2):
  drug A · high · labels read, nothing found
      causes: this class #41 · more dangerous: its own ruling #17
      monitoring: this ruling · interferes: Class B #29
  drug B · high · NO LABEL WAS READ FOR THIS DRUG
      causes, more dangerous, interferes: this class #41, #42, #44 · monitoring: this ruling
Not yet, because something still states an effect (1):
  drug C · high · a label reading states an effect; it would read "no effect" if that reading went away
      causes, more dangerous, interferes: this class #41, #42, #44 · monitoring: this ruling
  Type 3 to enable "Record class ruling".

Covers the 87 members listed below as they are now. A drug that joins this class later is not covered until
the ruling is extended to it.
```

- With no gains: 'This ruling rules out all four roles for no drug, so it gives no drug "no effect".' and no
  typed count beyond the existing rule for classes above 200 members.
- With a co-medication: 'This "no" is for a co-medication, so it never counts toward "no effect".' and no
  standing lines.
- **The typed count is the number of drugs in the gains** (both groups), required whenever that number is
  above zero, whatever the class size (owner ruling 1, extended to "any class no": a member's own rulings can
  supply the other roles, so a class's first "no" can already complete four for it).
- Any class preview (holds, revision, withdrawal) with **losses** lists them: 'These drugs are no longer ruled
  out on all four roles: …'. Gains are listed the same way on every class preview that has them, with the
  typed count.
- **Withdrawing a class "no"** has its own copy: members lose this class-level "does not hold"; any "no effect"
  it completed is lost (the list follows); members' own rulings and label readings are unchanged.

**Drug form.** The preview stays as it is and adds one block **only when the dry run reports a change**:
'This ruling rules out all four roles for {drug} on {high/low} {analyte}: it reads "no effect"' (or, masked,
'… it would read "no effect" if {what masks it} went away'), with the four role sources as above; or '{drug}
is no longer ruled out on all four roles on …'. No typed count for one drug (§7, call 3); the digest of §5.3
guards the write.

### 5.5 Joiners, and other classes' "no" (record)

- The class record marks each **live class `does_not_hold`** with the current members it does not cover (they
  joined after its snapshot), read from the database's cover rule. The screen lists them under the ruling:
  "3 members joined after this ruling and are not covered" with an action **Extend to current members**. That
  opens the form on the same values; the preview and the write are the ordinary ones, and the new revision
  snapshots today's members.
- `other_class_rulings` (class record) and the drug panel's "From a class ruling" list gain the live class
  `does_not_hold` rulings that **cover** the drug, with their verdict. In the member table's supports /
  contradicts summary, another class's ruling with the opposite verdict on the drafted key contradicts the
  draft. New wire fields are `Option`s for an older service.

### 5.6 Writers: idempotence and validation

- `CreateClassLabEffectRulingRequest::validate` accepts `does_not_hold`; it needs `expected_reach_digest` as
  `holds` does (the reviewer must have seen the current members, since they become the snapshot).
- **A class `does_not_hold` that repeats the live row field for field is written anyway when the live row's
  snapshot differs from the current members** (otherwise "extend" would be a no-op). With an equal snapshot it
  writes nothing, as today. The Rust write and the Python writer (`record_lab_effect_ruling`) both follow this,
  so the two agree.
- **The evidence check is kept for a class "no"** (class-rulings design §5.3 step 4): a first class ruling on
  a key needs a member with a label reading on the analyte, and `reviewed_against` cites the releases behind
  the members' readings. So a class "no" cannot be recorded where no member's label mentions the analyte at
  all, exactly as a drug ruling cannot (§7, call 9).
- A class "no" is signed like any class ruling (`curated_lab_effect/v1`); the Rust payload reproduces a Python
  vector for a class `does_not_hold`.

### 5.7 Tests (TDD, each written first)

**Database (`tests/test_lab_effect_coverage.py` and beside it).** For a class with four co-medication-free
"no" rulings: a snapshot member is `ruled_no_effect`; a drug that joined after the snapshot is not; a drug that
left is not, and is again if it rejoins; a re-snapshot (new revision) covers the joiner; a class "no" with no
snapshot row covers nobody; own two plus class two makes four; `unspecified` counts for high and low; a
co-medication "no" counts for nothing; `stated` and `cannot_establish` still win, with `all_roles_ruled_out`
true beneath them. The drug-grain view names the ruling behind each role.

**Python writer.** An identical class "no" with a changed membership writes a new revision and snapshot; with
an unchanged membership it writes nothing.

**Service (live, seeded on `db/103`).** A preview returns the gains (given at once and masked), losses,
standing and sources, and **leaves no row, the same sequence value and no reach row**, also on a key that
already has a live row (a revision, a withdrawal, an extension). A write whose gains match the digest commits;
with a wrong or missing digest and any gain it answers the new 409 code and writes nothing; with no gains it
needs no digest. A preview of a write that would break single-live fails as the write does. The drug write's
preview reports a gain completed by class rulings. **Two overlapping writes on different targets that together
complete four roles: the second is refused** (in the style of `tests/test_cli_lost_races.py` and the `db/100`
tests). Both new routes are in `router_validation_tests.rs`.

**Domain.** `validate` accepts `does_not_hold` with a digest and refuses it without.

**App (`src/lib/*.test.ts`).** Pure helpers: the standing lines, the gains list in its two groups with role
sources and the never-read mark, the typed-count rule (gains above zero), the refusal → re-preview path's message, the
withdrawal copy choice, joiners per ruling, the flipped supports / contradicts summary.

### 5.8 Order of work and the cost budget

1. **Measure first.** On a copy of a lab database at `db/103`, seed live rulings (hundreds of drug rulings and
   class "no" rulings on large classes) and time the two coverage reads of a class preview for an ~85-member
   class and for the largest class. **Budget: a preview of the largest class answers within 5 s.** Since
   `db/103` rewrites the view, a miss is fixed there (for example, by not materialising `live` once per row).
   Record the figures and what explained the 4.8 s in the results section of PROJECT-NOTES.
2. `db/103`, its tests, the Python writer.
3. Domain and service (dry run, guarded write, record additions).
4. App.
5. Docs: PROJECT-NOTES, ROADMAP, HANDOVER, the service README's migration floor, and a docs-site *Design
   decisions* record for the snapshot cover and "every preview is a dry run".

Steps 2 and 3–4 may be separate pull requests; step 2 is safe to merge alone (no class "no" is live).

## 6. Left to the builder

- View names, SQL shape and indexes in `db/103`, within §5.1's one-home rule and §5.8's budget.
- How preview mode is threaded through the two write functions (a mode argument, a shared inner function),
  the module split under the 500-line cap, and the Tauri command names.
- The digest's exact encoding, and the new error code's spelling.
- Wire-type names and the exact screen copy (the sketch in §5.4 fixes the content, not the words).
- Whether the drug-concerned coverage reads use the view directly or a narrower query through the same views.

## 7. Calls made by the builder of this design (owner to check)

1. **Cover = snapshot ∩ current members.** A drug that leaves the class loses the cover; if it rejoins it is
   covered again (it was previewed).
2. **Every ruling preview is a dry run**, not only a class "no": a withdrawal or a `holds` elsewhere can also
   uncover or complete a "no effect".
3. **No typed count on the drug form** (typing "1" adds nothing); the preview block and the digest guard it.
4. **The typed count on the class form is the number of drugs ruled out on all four roles by the ruling**, not
   the member count.
5. **A refused write may skip a revision number**; only previews are guaranteed gap-free.
6. **The snapshot is not put under the signature this round.** It now decides who is given "no effect", and it
   is insert-only and exported with the curated data (#258), but a signature covers only the ruling row. Signing
   it means a new payload version; an issue is to be filed for the owner to decide.
7. **The Python writer gets no preview and no guard**, only the shared rules; no command calls it today.
8. **Losses are listed but never block a write.**
9. **The evidence check stays**: a class "no" needs a member whose label mentions the analyte, so the plainest
   "no" (no label mentions it at all) cannot be recorded in the app, as for a drug today.
10. **Previews and the guard work on "all four roles ruled out", masked drugs included**, so a drug whose label
    still states an effect is listed (and counted) too.
11. **Lab-effect commits queue behind one coverage read** (§5.3), so that two overlapping writes cannot
    complete four roles unseen.
