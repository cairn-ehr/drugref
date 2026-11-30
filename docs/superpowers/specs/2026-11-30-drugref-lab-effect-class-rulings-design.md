# drugref — class-subject lab-effect rulings in the reviewer app (#294 step 4, part 2)

**Date:** 2026-11-30 · **Status:** design · **Issue:** #294 (step 4 remainder), #311 · **Builds on:**
[lab-effect review design](2026-11-29-drugref-lab-effect-review-design.md) (the drug-subject round this extends;
its §3 constraints and §5.3 write discipline apply unchanged), [lab-effects design](2026-11-27-drugref-lab-effects-design.md)
§6.5, §7, §12, §13 (the model and what a class ruling does), `db/090` (the table, the member rule, the reach
snapshot), `db/092` (the read view's four rules), and the Python writer `src/drugref/curation_lab_effect.py`
(the specification for the write).

## 1. Intent

A class shares lab effects with most of its members (ACE inhibitors raise potassium). The owner wants a
reviewer to record that once, for the class, in the reviewer app, **based on the evidence drugref already holds
about the class's members** (owner, 2026-11-30): the member drugs' label readings, their own rulings and the
class rulings already reaching them, shown supporting and contradicting side by side.

Today the Rust service writes only drug-subject rulings; class rulings can be written only by the Python
writer. This round adds a **class screen** (owner's pick over a class picker in the drug panel): search any
class, pick an analyte, see the members' evidence, record a class `holds` ruling or withdraw one, then sign it.

**What a class `holds` does (unchanged, `db/092`):** the moment it is saved, every member drug
(`lab_effect_class_member`: direct members and subclass members, MED-RT PK classes excluded) gets a confirmed
`lab_effect` row with `reached_via_class_uuid` set. A member's own `does_not_hold` on the same key carves it out.
**A class ruling never closes a member's own label readings** (rule 4): the member's worklist item stays open.
The owner confirmed this rule on 2026-11-30: "plenty of classes where a common class feature may not apply to
all of its members". So a class ruling saves the consumer a lookup, not the curator a drug-by-drug review.

## 2. Goals, non-goals, anti-goals

**Goals.**
- A **class screen**, its own sidebar section beside the queue: search classes, choose a class and an analyte,
  see the class record (§5.2), record, revise or **withdraw** a class `holds` ruling (§5.3, §5.4).
- The service writes class rulings with the Python writer's rules: refuse a class that reaches no drug, append
  then supersede on the natural key, idempotent on an unchanged ruling, and **snapshot the reach into
  `curated_lab_effect_reach` in the same transaction**.
- Class rulings appear in the pending-signatures list and are signed under `curated_lab_effect/v1`,
  verifiable by `drugref verify`.
- **#311** (*my call*, the drug-side counterpart): the existing drug panel lists the live class rulings that
  reach its drug for its analyte, read-only, naming the class.

**Non-goals.**
- **A class `does_not_hold`** (owner, 2026-11-30: `holds` only this round). A class "no" covering all four
  roles gives `ruled_no_effect`, drugref's only "no effect", to every member with no statement of its own,
  including members whose labels were never read. A "no" stays drug by drug. File an issue for a later round
  that adds it with a preview naming the members who would be given "no effect".
- `cannot_establish` for a class: `db/090` already forbids it.
- Any change to `db/092`'s rules or views (class rulings still never close member readings). The one
  migration is `db/095` (§5.4), which widens two CHECKs and touches no view.
- Unasked special rulings on a drug (biotin interference): still open (step-4 design §2).
- A class worklist (no gap view lists classes); the screen is reached by search.
- Any change to the drug-subject wire contract, its write path or its screens, except #311's read-only list.

**Anti-goals (a failure even if it works).**
- **Absence presented as contradiction or as "no effect".** A member whose labels were read and say nothing,
  or were never read, is shown as exactly that, never counted against the class and never as safe.
- **A class ruling written without its reach snapshot**, or a snapshot that differs from who the ruling
  reached at commit (the decision audit, #258).
- **The reviewer not seeing who a ruling reaches before submitting**: the preview names the member count and
  lists every member, and the write refuses if membership changed after the record was read (§5.3).
- **A mistaken class ruling that cannot be taken back** (owner, 2026-11-30: add a `withdrawn` state, §5.4).
- A Rust payload for a class-subject row differing from Python's (signatures `drugref verify` rejects).
- Silently losing a concurrent ruling on the same class key.

## 3. Constraints

All of the step-4 design's §3 apply: the Tauri → Rust service → PostgreSQL boundary; `db/090`'s CHECKs are the
authority (CHECK / FK violations map to 400 with the constraint name, as `lab_effects::insert_ruling` does);
`reviewed_against` is derived by the service, never sent by the client; ~500-line file cap, and
`reviewer-service/src/signing.rs` (1,268 lines) and `reviewer-app/src-tauri/src/signing.rs` (861) grow by
dispatch lines only; AGPL-3.0, no new dependency; one migration, `db/095` (§5.4); live tests run against a
database at `db/095`.

Measured on `drugref_quote294` (2026-11-30):
- 2,644 classes reach at least one drug: MED-RT 2,080, MeSH 502, FDA-CYP 62. One concept often exists several
  times with different members (ACE inhibitors: MeSH 42 members, MED-RT [MoA] 36, MED-RT [EPC] 17).
- MED-RT's top-level umbrella classes reach 3,300–3,600 drugs each ("Cellular or Molecular Interactions [MoA]"
  3,626, "Therapeutic Categories [TC]" 3,514, "Physiological Effects [PE]" 3,349).
- 7 analytes.
- `lab_effect_coverage` filtered to the 84 members of one class and one analyte took 4.8 s: **the class record
  must not read that view.** Its states are derivable directly (§5.2).

## 4. Approaches considered

- **A. Class modules beside the drug ones (chosen, 2026-11-30).** New domain types, a service module, routes, a
  Tauri command set and a Svelte view for the class screen; the existing lab-effect helpers (insert, co-medication
  key, ruling-row parsing) are generalised over the subject and reused; signing gains a class arm. *Trade-off:*
  some parallel code; the drug path's contract and screens, signed off in PR #316, stay as they are.
- **B. Generalise the drug module to "drug or class".** One record type, form and write. Rejected: it reopens
  the drug wire contract, TypeScript types and tests just merged, and the shared types would carry fields that
  mean nothing on one side (the drug's question, its open readings, its quotes).
- **C. Python CLI only.** Ruled out by the owner's choice of a screen.

## 5. Design

### 5.1 Finding a class

`GET /v1/lab-effect-classes?q=…` returns classes **that reach at least one drug** (`lab_effect_class_member`)
whose `class_name` contains the search text (case-insensitive), each with `class_uuid`, `class_name`, `source`,
`concept_type` and `member_count`, bounded (the builder picks the bound, and says when results were cut). The
result list shows source and member count beside every name, so three "ACE inhibitor" classes read as three
different member lists. A class with no member is not offered (it could only be refused at write time).

### 5.2 The class record (read)

`GET /v1/lab-effect-class-record?class_uuid=…&analyte_code=…` returns:
- The class (name, source, concept type) and the analyte (code, display name); the class's analyte choices are
  the 7 analytes (*my call*: the picker lists all seven, each with how many members have a label reading on it,
  so the reviewer sees where evidence exists).
- **The live class rulings** on this class and analyte, and their history (every `curated_lab_effect` row with
  this class subject and analyte, live and superseded, with signature status), as the drug panel shows rulings.
- **One row per member drug** (from `lab_effect_class_member`), carrying:
  - its **label readings** on the analyte: per (direction, role read, co-medication), the distinct label count
    and strongest section, from `lab_effect_label_evidence`, **all** readings (answered ones included; this is
    evidence, not a worklist), `not_an_effect` occurrences excluded;
  - its **own live rulings** on the analyte; a `does_not_hold` is shown as contradicting the class;
  - **live class rulings from other classes** that reach it on the analyte (naming the class);
  - its **state**, one of: *has label readings*, *labels read, nothing found* (the drug has a row in
    `spl_lab_label_subject` but no reading on the analyte), *no label read*. Derived directly, not from
    `lab_effect_coverage` (§3). The two absence states are displayed as absence, never as contradiction.
- **A summary line** at the top, **relative to the ruling being drafted** (direction, role, co-medication in the
  form; recomputed in the GUI as the form changes, from the per-reading rows above, no re-fetch), e.g.
  "Angiotensin Converting Enzyme Inhibitor [EPC] · potassium high: 16 of 17 members support; 0 contradict;
  1 has no label read". *My call*, settling the builder check's question:
  - **supports**: a member reading on the analyte in the drafted direction (or `unspecified`), with the same
    co-medication, in any role (as a `holds` answers a reading in any role, `db/092` rule 1);
  - **contradicts**: a member whose readings on the analyte are only in the opposite direction, or whose own
    live `does_not_hold` is on the drafted key (`db/092` rule 3: it is carved out);
  - **neither**: labels read with nothing found on the analyte, and no label read. Shown as absence, never as
    contradiction (the anti-goal).
  Counts only: **no threshold decides anything** (not the class profiles' 75% rule).
- `reach_digest`: a digest of the sorted member UUIDs (*my call*, e.g. `md5` of the array's text form), which
  the write echoes back (§5.3).
- `next_reviewed_against`: what a new ruling would cite (§5.3).
- The line "Machine-read label statements, not confirmed. No reading is not the same as no effect." as on the
  drug panel.

Members are listed in a stable order (members with readings first, then by name). **Umbrella classes**: a
record for a class of thousands of members must still load; the builder bounds the per-member evidence rows
(paging or a cap with the true total shown), but the summary counts are always over **all** members, and the
**names** of all members are always available for the preview's full list (§5.3; 3,626 names is a small
payload).

**Quotes**: a member row links to that drug's existing lab-effect record (`GET /v1/lab-effect-record`, the
drug panel's read) when its (drug, analyte) question is registered, opened in place or as the drug panel (*my
call*: reuse, no second quote reader). A member with no registered question has no label evidence to quote.

### 5.3 The class ruling (write)

`POST /v1/lab-effect-class-rulings` with `class_uuid`, `analyte_code`, `direction`, `role`, `co_medication`
(none, or one moiety or class), `verdict` (**`holds` or `withdrawn` only**, §2 and §5.4), optional
`onset_min_days` / `onset_max_days`, optional `method` (only with `interferes`), `expected_revision_id`, and
`expected_reach_digest` (the record's `reach_digest` the preview showed). The same domain validation as the drug
request (method only with `interferes`, onset non-negative and ordered, method bounded as clinical prose);
`withdrawn` additionally requires a non-null `expected_revision_id` (there is nothing to withdraw on a new key)
and carries no onset or method.

**Co-medication choices** (*my call*, as the drug form): "none" plus the co-medications named by the members'
readings on this analyte.

The service, in one transaction:
1. Takes the target lock on the class key (`LABCLASS:<class uuid>:<analyte code>`, lowercase hyphenated UUID,
   `[a-z0-9_]+` code; the same advisory-lock namespace as `lock_target`).
2. For `holds`: **refuses a class that reaches no drug** (400, the Python writer's message: rule on its members
   instead), and **refuses if the membership digest differs from `expected_reach_digest`** (409, "the class's
   members changed since this record was loaded; reload it"), both checked inside the transaction, since
   membership is rebuilt by ingest. Neither check applies to `withdrawn`: taking back a ruling is always allowed,
   even on a class that has since lost its members.
3. Reads the live row on the natural key (subject kind `class`); if its id differs from `expected_revision_id`,
   409.
4. Derives `reviewed_against`: the distinct `upstream_release` of the `SPL_LAB` ingest runs behind the members'
   label readings on this analyte (the same aggregation as `lab_effects::label_release`, over the class's
   members, `not_an_effect` excluded). If no member has a reading: the live row's `reviewed_against`, else 409
   "no member has a label reading on this analyte; a new class ruling needs evidence" (*my call*, mirroring the
   drug path: a new class ruling must rest on evidence in the system, as the owner asked).
5. If the live row carries the same verdict, onset, method, question (NULL), reviewer and `reviewed_against`
   (Python's `_COMPARED`), writes nothing and returns the record.
6. Otherwise INSERTs (`subject_class_uuid` set, `subject_moiety_uuid` NULL, `question_uuid` NULL,
   `source = 'DRUGREF'`, `reviewed_by` = the reviewer's full name as the drug path stores it), supersedes the old
   live row (409 if someone else superseded it first), and **inserts the reach snapshot** with exactly the SQL of
   `curation_lab_effect.snapshot_reach` (sorted member array, `captured = 'at_ruling'`), for every class row,
   `withdrawn` included (the replay expects one reach row per class ruling).
7. Returns the refreshed class record.

**The preview** (two steps, as the drug form): the exact row, the member count, **the full member list**
(scrollable), and the line "this ruling is read by consumers as soon as you submit it, for every member listed;
signing comes after". Members that already have their own `does_not_hold` on the same key are marked "carved
out", read from the record's per-member rulings, not from a TypeScript copy of `db/092` rule 3 beyond matching
the key. **Above 200 members** (owner, 2026-11-30), submitting requires typing the member count; no class is
refused for its size. The 200 is a named constant in one place (the GUI's pure helper); the service does not
enforce it (*my call*: it is a slip guard for the screen, and the Python writer has none).

A withdrawal's preview says what it does: "every member loses this class-confirmed effect; members' own rulings
and label readings are unchanged; nothing is marked 'no effect'".

### 5.4 The `withdrawn` state (`db/095`)

Owner, 2026-11-30: a mistaken class ruling must be retractable from the screen, by a `withdrawn` state, the
mechanism the repo already uses where supersession alone cannot withdraw anything (`db/029` §"SUPERSESSION
ALONE CAN NEVER WITHDRAW ANYTHING"; `class_expansion_policy.decision = 'withdrawn'`).

`db/095` (a new file; `db/090` is applied and immutable) drops and re-adds two CHECKs on `curated_lab_effect`:
- `curated_lab_effect_verdict`: adds `withdrawn`;
- `curated_lab_effect_class_subject_verdict` becomes: a class subject may be `holds`, `does_not_hold` or
  `withdrawn`; **a moiety subject may not be `withdrawn`**.

**Class-only, and no view changes** (*my call*, checked against `db/092`): every view reads a verdict by exact
value (`holds`, `does_not_hold`, `cannot_establish`), and class rulings never answer readings (rule 4), so a
live class `withdrawn` row is simply read by nothing: members lose the class `holds` rows, gain no
`ruled_no_effect`, and their worklist items are untouched. A moiety `withdrawn` would answer readings under rule
1 (`x.role = st.role_read`), hiding label statements nobody ruled on; hence the CHECK. Drug withdrawal is not
asked for (a drug ruling is already revisable to any verdict on its key).

Ripple: the Rust `LabEffectVerdict` gains `Withdrawn`; the drug request's `validate()` refuses it (400, before
the CHECK would); the Python writer's no-member refusal is skipped for `withdrawn` (its tests add that case);
the TypeScript verdict labels gain it; the docs-site and the `curated_lab_effect` table comment name it. The
`lab_effect_coverage` and `lab_effect` comments need no change.

### 5.5 Signing

- **Pending**: a class arm beside `PENDING_LAB_EFFECT_SQL` (live, `subject_kind = 'class'`, no unobjected
  signature; **no question join**), target key `LABCLASS:…`, subject name the class name, object the analyte
  name, decision `verdict · role · direction` (so a withdrawal reads `withdrawn · …`).
- **Challenge**: the class arm refuses a revision that is not live, not a class ruling, or not on the key's class
  and analyte (as the moiety arm does for its key). The payload builder `lab_effect_payload_fields` is already
  subject-agnostic; only the row read is keyed.
- **Submit** returns the class record for a class key.
- **The review kind**: the builder chooses whether the class key travels as a new `ReviewKind` variant or as a
  second key shape under `lab_effect`; the drug path's existing wire strings must not change.
- **Cross-language vectors**: add Python-generated `curated_lab_effect/v1` cases to
  `tests/fixtures/signing_vectors.json` for a class-subject `holds` row (subject class set, moiety NULL,
  `subject_kind = class`, `question_uuid` NULL, a class co-medication) and a class `withdrawn` row; the Rust
  tests reproduce their bytes.

### 5.6 #311 in the drug panel

The drug record (`LabEffectRecord`) gains a read-only list of the live class `holds` rulings reaching its drug
on its analyte: class name, source, direction, role, co-medication, whether this drug's own `does_not_hold`
carves it out. Additive field; the drug panel shows it under the rulings with "from a class ruling".

### 5.7 Tests (TDD)

Domain unit tests (class key parse, request validation: only `holds` / `withdrawn`, `withdrawn` needs an expected
revision and no onset/method; the drug request refuses `withdrawn`). Migration tests for `db/095` (a class
`withdrawn` is accepted, a moiety `withdrawn` refused, the old verdicts unchanged), and a view test that a live
class `withdrawn` removes the members' class rows and adds no `ruled_no_effect`. Live service tests on seeded
fixtures (#282's self-contained pattern): search returns only classes with members, with counts; the class
record's member states and per-reading rows; a class `holds` write creates the ruling, the reach snapshot equal
to the members at commit, and `lab_effect` rows for every member; a member's open label reading stays open after
the class ruling (rule 4); the no-member refusal; the digest-mismatch 409; the no-evidence 409; withdrawal
(including on a class with no members left); the 409 race; idempotence; pending signatures and a full sign
round trip for a class ruling and a withdrawal; the cross-language vectors; #311's list including the carve-out.
GUI display logic (support / contradict / neither counts, the 200-member confirmation) in testable `lib/*.ts`
pure functions. Python: `record_lab_effect_ruling` withdraws a class with no members.

## 6. Left to the builder

Module and file names; the search and member bounds and paging (§5.1, §5.2); route shapes beyond what §5.1–§5.3
fix; the review-kind carrier (§5.5); the screen's layout within the existing frame; the query shapes for the
member states (any that avoid `lab_effect_coverage`).
