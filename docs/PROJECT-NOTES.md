# PROJECT-NOTES — drugref

> **The stable half of the working scaffolding** (#63). Traps, current state by layer, how to run and test,
> the schema and code map, upstream errata, repo facts. **Edited IN PLACE and under no line bound** — that is
> the whole point: `docs/HANDOVER.md` is regenerated each round and its history answers nothing, so anything
> whose history is worth reading lives here instead.
>
> Still **not** a source of truth. The canonical what/why is the design specs under
> [`docs/superpowers/specs/`](superpowers/specs/); living decisions are in `docs-site/docs/decisions/`. If this
> file disagrees with either, they win.
>
> **Its git history starts 2026-08-05.** That is the honest cost of the split: it buys a readable history
> going forward, not retroactively.

## Standing rules that outlive the issues that produced them

Each came out of a debt round, each is pinned by a test, and each states a bet this project has already lost at
least once. **Moved here from HANDOVER.md** in the #64 review round: they are durable by definition, and a rule
worth keeping does not belong in the file whose history is deliberately disposable.

- **ANALYSE A BULK-LOADED TABLE BEFORE LOADING ANYTHING THAT REFERENCES IT** — *and the guard for it says
  `reltuples > 0`, never `>= 0`, because 0.0 means "analysed while still empty", which pins the same wrong plan*
  (issue 160, 2026-09-01, and it
  cost 630 seconds of every SPL ingest). A foreign-key check is a QUERY, and the planner may satisfy it with
  any parent index whose leading columns its equality quals cover — so a parent carrying a second index whose
  key is a *proper subset* of the referenced columns offers a plan that matches the whole table and filters.
  On a freshly `COPY`d parent (`relpages = 0`, `reltuples = -1`) the good and the catastrophic plan **cost the
  same**, and the choice is a coin toss. **The plan is chosen at first use, inside the load**, so by the time
  an end-of-run `ANALYZE` exists the `COPY` has already been paid for at the bad plan's price. Measured:
  493,539 ms → 1,352 ms for one `COPY`, bought by 112 ms of `ANALYZE`. Censused across all 138 foreign keys in
  the schema and pinned by two tests, against four mutants; full account in § "The COPY-cost round".
  ⇒ **And its meta-rule: A REFUTATION IS A MEASUREMENT PLUS AN EXPLANATION, AND ONLY THE EXPLANATION IS
  LOAD-BEARING WHEN IT IS QUOTED FORWARD.** This cause was ruled out for a round by a docstring whose 175 ms
  measurement was real and whose stated reason was invented. **Where a cost is concentrated in one statement,
  sample the process before designing an experiment about it** — the three hypotheses on the issue were all
  wrong, and eight seconds of `sample` named the fourth.
  ⇒ **And the meta-rule that round then broke while writing it: A ROUND IS MOST LIKELY TO COMMIT THE FAILURE IT
  IS CURRENTLY NAMING.** Its own fix docstring invented a second mechanism ("the plan is CACHED for the rest of
  the session") one paragraph after retracting the first. **Reasoning is not measurement even when it sits in
  the same sentence as one, and least of all in the paragraph that just said so.**
- **CODE MUST EXPLAIN ITS OWN CONTRACT.** The repository-wide house rules now live in
  [`CONTRIBUTING.md`](../CONTRIBUTING.md): docstrings are mandatory; behavioural numbers are named constants;
  dynamically typed code carries complete type hints; and pure reusable logic belongs in focused modules where
  meaningful. New work complies in the same change, and a touched older unit is brought forward with it.
- **INGEST WHAT IS UNAMBIGUOUS; SET ASIDE FOR CLINICIAN REVIEW WHAT IS NOT. ERR ON THE SIDE OF CAUTION.**
  Stated by the project owner during the 5c.2g design round (2026-08-16) as the rule governing **every source
  round**, and written here rather than in that slice's spec because it is not that slice's rule. Two
  corollaries it already forced, both of which look like extra work and are not:
  - **A disposition records what was OBSERVED, never what the round suspects it MEANS.** 5c.2g's
    resolution residue splits into six recognisable categories — enantiomer, synonym, metabolite, group
    term, combination, non-drug — and only the last two are stored, because only those two are asserted by
    the SOURCE. Labelling `R-venlafaxine` an "enantiomer of a held racemate" is a chemical relationship
    inferred **from a string prefix**, which is #122's manufactured-cause defect wearing a different hat.
    The other four collapse to one honest `unresolved_substance`. (`ambiguous_substance`, added by #132 /
    `db/075`, is not a fifth inferred category: "several moieties carry this exact name" is observed in
    drugref's own registry, not suspected.)
  - **A near-name candidate is EVIDENCE, never coverage, and no count may be quoted against it.** The
    DrugCentral evaluation already paid for this one: its prefix heuristic "matched" `glycerol` to
    `glycerol 1,3-dimethacrylate`, a different substance, and its own note says *"treat it as the shape of
    the problem, not a count to quote."*
  The first thing this rule refused is filed as [#128](https://github.com/cairn-ehr/drugref/issues/128)
  (stereoisomer assertions against a held racemate — pharmacology with a literature behind it, not a naming
  convention), and it is scoped to every source, not to the three rows that raised it.
- **THE VIEW'S GRAIN MUST BE THE `gap_key`'S GRAIN** (#41) — a gap view that groups more coarsely than its key
  folds two gaps onto one immortal `question_uuid`. Pinned per kind, Plan C's two compound-key views included.
- **One reader, one clear, one checksum — and one supersession** (#40, #43, #59): `mesh.iter_records`,
  `db.clear_source_tables`, `ingest/checksum.py` and `overlay.supersede` each live in one place, and every
  writer's table tuple is **restated independently** in `tests/test_source_clear_contract.py` so a dropped table
  fails. The grep contracts in `tests/test_overlay_contract.py` are the same shape for the other three.
- **A vocabulary written down twice is two things that can disagree** (db/006, #59, #64). The decision values
  live in `db/027`'s CHECK and nowhere else — `--decision` has no argparse `choices`, and the error message
  quotes `pg_get_constraintdef` rather than restating them. `interactions.WITHDRAWN` is the ONE Python name for
  the one value Python must spell, pinned by grep. **This applies to prose numbers too:** HANDOVER's line bound
  was stated in three files, two disagreed, and the file exceeded both.
- **A branch the release cannot exercise is pinned on controlled input and verified by mutation** (#42): desc2026
  and supp2026 share **0** ConceptUIs. **#53's `is_cap_exempt`, #47's named-row tie-break and ALL of #35's new
  behaviour** — no release-derived database holds a superseded or withdrawn row — are the same shape.
- **A DETECTOR NOBODY CALLS IS NOT A DETECTOR** (db/010 → #59's note → issue 76). Shipping a gap/operator view
  with no consumer has now happened **twice**: `expansion_policy_unresolved` (db/010, repaired) and
  `curated_target_unresolved` (db/029, repaired by the round below). A view is half a feature; the other half is
  the caller. **When a migration adds a detector, name its consumer in the same round or file the issue before
  the branch merges.**
- **A MEASURED FIGURE INSIDE A `COMMENT ON` IS SHIPPED DATA, AND NEEDS A TEST LIKE ANY OTHER** (the review of PR
  [#78](https://github.com/cairn-ehr/drugref/pull/78)). `db/029` carried the stale `~739` inside
  `COMMENT ON TABLE curated_interaction`; the whole-branch review corrected it and **nothing pinned the
  correction**, so the post-merge round had to read the live catalog by hand and the state files claimed a test
  coverage that did not exist. A `--` comment is stripped, but a `COMMENT ON` lands in the catalog where
  consumers read it, and it is exactly where a later rewrite restates the design spec's approximate prose. Pinned
  now by `tests/test_curated_interaction_comment.py`, asserted against the CATALOG rather than the migration
  text — the file a grep could check is not the one that shipped once a migration merges — with a guard beside it
  driving the same pure predicate with the comment that actually shipped.
- **A READING THAT IS IDENTICAL ON THE BROKEN VERSION IS NOT EVIDENCE** (the review of PR #78). The post-merge
  round "confirmed" the `pair_count` fix from `max`/`sum`/`count`, which are identical on the drifted and merged
  databases *by the finding's own argument*. Before recording a fix as verified, name the observation that
  **differs** between the two versions — here `pg_get_viewdef`, run on both — or record it as unverified.
- **A CONFIG BLOCK UNDER THE WRONG HEADER IS SILENT IN BOTH TOOLS** (issue 66). `line-length = 88` sat inside
  `[tool.pytest.ini_options]` for a whole draft and nothing failed — 88 is also ruff's default, so lint looked
  configured. The only symptom was pytest's `PytestConfigWarning: Unknown config option: line-length`. **Verify
  effective settings from the tool (`ruff check --show-settings`), never from reading the file.** Issue 79's
  round added the second half: **a nested config REPLACES its parent, it does not layer onto it.** `tests/`
  is bounded at 120 by `tests/ruff.toml` (measured: the suite's ceiling has been 119 at every measurement,
  while the count over 88 went 324 → 334 → **415** — a count that grows while the ceiling stands still is an
  unstated convention, not drift). Its `extend = "../pyproject.toml"` is load-bearing **and its absence has no
  symptom**: without it `select = ["E", "F", "W"]` never reaches `tests/`, the suite silently falls back to
  ruff's default `["E4","E7","E9","F"]`, and the column bound the file exists to set carries on working
  perfectly while lint checks LESS than before. `tests/test_lint_bounds.py` drives ruff at a path in each tree
  and pins all of it, using **W291** as the discriminator — that rule is absent from ruff's default set, so it
  is the one probe whose verdict can only be explained by `extend` having worked. Every case there is a
  positive control: a bound asserted only by what passes is satisfied by a lint run that checks nothing.
- **A COUNT WITH NO DENOMINATOR CANNOT TELL HEALTH FROM AN EMPTY TIER** (issue 111, the low-hanging-debt
  round). `drugref status`'s class-grain block printed three zeros on a fully-migrated database — **byte-
  identical to a healthy, fully-curated registry** — because all three detectors report only on rules that
  EXIST. Per-source rebuilds are delete-and-rebuild, so an ONCHIGH re-ingest whose parser yields nothing
  empties the tier and silences every detector at once, while `loaded_release` still shows ONCHIGH loaded and
  the command still exits 0. The compensating control (`curated_target_unresolved`) fires only if curated rows
  already exist, so on any node that has not begun curating an emptied tier is invisible. **Print the
  population beside the faults**, and count it at the SAME grain as the numerators or the operator diffing them
  sees rules appear and disappear on a re-ingest that changed nothing. The test asserts the two renderings
  DIFFER (`emptied != healthy`) with all three detectors pinned at zero on both sides — a substring check on
  the new wording would be satisfied by any two identical outputs.
- **A TEST WHOSE EXPECTED RESULT IS OVER-DETERMINED CANNOT FAIL** (the review of PR #80). A negative assertion
  (`== []`, "no rows", "no error") is only evidence if **exactly one** thing could have produced it. The superseded
  -orphan test held whether or not the view filtered on `superseded_by`, because it never removed the candidate,
  so two independent clauses each sufficed. **Before trusting a test that asserts absence, name every reason the
  result could be empty; if there is more than one, the test is pinning none of them.** Mutation is how you check.
- **A SHELL PIPELINE SWALLOWS THE EXIT CODE OF EVERYTHING BUT ITS LAST STAGE** (the review of PR #80). CI's
  anti-skip guard ran `pytest … | tee out.txt && ! grep …` under `bash -e`, which does **not** set `pipefail`, so
  five test failures exited 0 and only the grep decided the step. **In any CI step, redirect rather than pipe, or
  set `-o pipefail` explicitly** — and remember `uv sync` re-resolves a drifted lockfile silently, so a pinned
  tool version is only pinned under `uv sync --locked`.
- **A GREP-SHAPED GUARD MUST MATCH THE PARSE, NOT THE SOURCE TEXT** (the review of PR #80). The "no SQL in
  `cli.py`" test matched a literal `FROM drugref.<table>` against raw source, so a two-line string, an `INSERT`,
  an `UPDATE`, a `JOIN` or a double space all walked past it — and **the same round's 88-column lint rule is what
  forces long SQL to wrap**, so one gate was quietly weakening another. `ast.parse` folds implicit concatenation,
  which closes every one of those at once. **When you add a formatting rule, re-check every guard that reads
  source text.**
- **DERIVE THE COVERED SET FROM THE CATALOG, NEVER FROM A LIST YOU MAINTAIN** (the review of PR #80). Seven
  single-live tables were covered by three hand-written literal lists, and the number "seven" appeared in prose
  four times while nothing asserted it — so an eighth table was invisible to the entire suite. Reading
  `pg_trigger.tgargs` makes the fixture assert what the trigger actually asks for, and makes new tables covered
  the day their migration lands. Same for any "all N of these" claim: if a catalog knows N, ask it.
- **A TEST PINNING AN ABSOLUTE DATE AGAINST `now()` PASSES ONLY UNTIL IT DOESN'T** (slice 5c.4, task 9 → task 10).
  `test_signature_backdated_*` compared a hardcoded `SIGNED_AT = 2026-08-09` against `recorded_at` (= `now()`), so
  the moment wall-clock crossed 2026-08-10 every "normal" signature became backdated and the test went red
  overnight — **its own review had run clean the day before**, and the next round's implementer then reported it
  as "pre-existing, unrelated" and deselected it. Two failures for the price of one: a time bomb, and a green
  claim built on a deselection. **Derive both sides of any time comparison relative to `now()`** so they sit on
  opposite sides of the boundary *by construction*; keep literal dates only where the value is payload, not a
  comparand. The fix is verifiable by simulation — shifting both literals back 1, 3 and 10 years must leave the
  suite green. And: **a `git diff` showing your commits didn't touch a file is not evidence the failure predates
  the branch; `git log --diff-filter=A -- <file>` is.**
- **CONSOLIDATING A DUPLICATED RULE WITHOUT PINNING IT MAKES THE SINGLE POINT OF FAILURE QUIETER, NOT SAFER**
  (slice 5c.4, task 8). Two rules above push toward one home — "a vocabulary written down twice" and "derive the
  covered set from the catalog" — and this is the half they do not say. A duplicated verdict-precedence table was
  correctly collapsed to one definition, and the survivor was left untested: **reversing it left 177 tests
  green**, and replacing the collapsing function's body with `verdicts[0]` left every releases test green. Two
  copies at least disagree loudly when one drifts; one unpinned copy fails in silence. **When you delete the
  second copy, add the test that kills the first** — and pin it against *behaviour* (drive the real function and
  derive the ordering from what it does), not against a second literal, which is the duplication coming back.
- **A WRONG *WHY* COMMENT IS WORSE THAN NONE, BECAUSE A READER ACTS ON IT** (slice 5c.4 — **four** in one slice).
  A missing rationale makes a reader cautious; a confident wrong one gives them a reason to delete the guard it
  describes. All four sounded right: psycopg returns `bytea` as `memoryview` (**false** — it returns `bytes` in
  both binary modes); the two-predecessor state is "unreachable at `COMMIT`" (**false** — the reviewer committed
  it with `SET CONSTRAINTS ALL IMMEDIATE`, and this one pointed the wrong way about a guard that demonstrably
  fires); "so there is no cycle" (**false** — there is one, broken only by a function-local import); and
  `rollback()` is "the one place every recovery path goes through" (overstated by one handler). Three came from a
  task brief, i.e. from the person with the most context. **Measure the claim before you write it down, and when
  a review reworks a comment, re-verify the NEW wording against the code rather than accepting the rewording** —
  the whole finding was that plausible prose was wrong.
- **VERIFICATION MUST RECONSTRUCT THE PAST, NOT DESCRIBE THE PRESENT** (slice 5c.4, tasks 7 and 8). Code checking
  a historical record must read its parameters **back from the record**, never re-derive them from current
  configuration. `payload_context` and `algorithm` were both re-derived from the live `signature_target_kind`
  catalog instead of from the signature row — **twice, in two modules, the second time after the first was found
  and fixed**, which is what makes it a rule rather than a bug. It passes every test until a `/v2` context or a
  second algorithm exists, and then reports every historical `/v1` signature as forged. **Wherever a stored
  record has a format/version/algorithm field, the verifier reads that field; if it never reads it, the field is
  decoration and the guard is missing.** The same instinct is why `signing_contexts.FIELD_LISTS` is frozen rather than
  derived — the one place in this repo where deriving from the catalog is the wrong answer.
- **A PROSE RULE THAT HAS FAILED SIX TIMES IS NOT A RULE, IT IS A WISH — AND IT IS NOW A HOOK** (#114 and #118,
  closed by the guard round). The sweep-closed-but-unfixed pattern happened **six** times — #31, #35, #40, #61,
  **#108**, #114 — and `ed1ab5e`'s body reads *"Filed rather than fixed: #114 …"*, the **identical sentence
  template** that closed #61 via `92baaea`, in a repo where this very file already documented the trap, named
  the token-adjacency mechanism, and warned that *"a colon in between does not save you"*. Only #114 closed,
  because no keyword sits next to #115, #116 or #117 in the same sentence.
  **⇒ AND THE COUNT ITSELF WAS WRONG UNTIL A MACHINE TOOK IT.** #108 (`293758c`, the same sentence, one round
  before #114) was found only by running the finished guard over all 363 commits, and every document here said
  five. **A failure that is silent by construction cannot be counted by hand, and the count was the evidence the
  prose rule was failing** — so the undercount understated the case for fixing it, for a round.
  **The rule stands** (near `close`/`fix`/`resolve` in any inflection, write the number WITHOUT a `#`), and it
  is now **enforced** by `.githooks/commit-msg` → `drugref.commit_lint`; install with
  `git config core.hooksPath .githooks` (§ "How to run / test"), escape with `--no-verify`. **The hook cannot
  see PR DESCRIPTIONS, which GitHub also parses.** Since 2026-12-17 CI checks them
  ([#124](https://github.com/cairn-ehr/drugref/issues/124), § "A PR description that closes an issue by accident fails CI"): **in a PR body a close is meant
  only when it stands alone on its own line**; anywhere else keep writing *"issue 114"*.
- **A FIGURE QUOTED FROM AN ISSUE'S PROSE INTO A `COMMENT ON` OUTLIVES THE ISSUE** (#117, the db/038 round).
  `db/035` quoted issue 96's failure-scenario prose faithfully — `class_rules_written=9` — and that number was
  never reconciled against issue 94, which **withheld SEVEN** class×class ONC entries. The 9 then landed in the
  catalog, where it is shipped data rather than a draft, and `db/037`'s first draft re-imported it: **one file
  carrying "seven" on line 10 and "~9" on line 63**, because its author read db/035 for one and the issue for
  the other. Corrected in the catalog by `db/038` § 3 (a `COMMENT ON` re-issue, db/027's precedent — db/035 is
  merged and immutable, so its `--` file prose CANNOT be corrected and this note is the only record of that
  half). **The rule: a figure copied out of an issue into a migration is a MEASUREMENT as soon as it merges —
  re-derive it from the data before writing it down, and never from the issue that motivated the work.**
- **A RE-ISSUED `COMMENT ON` MUST BE DIFFED *WHOLE* AGAINST THE *LIVE CATALOG*, NEVER AGAINST A MIGRATION FILE**
  (the PR #119 review). `COMMENT ON` **overwrites; it does not merge**, so the text you are replacing is
  whichever statement ran LAST — not the one you happen to be reading. `db/038` § 3 rebuilt this same comment
  from **db/035** while the live text was **db/036's**, and thereby reverted db/036 § 1's correction of the
  frozen `gap_key` spelling (`AXIS:` → `CI_AXIS:`) and deleted the parenthetical recording it. Three migrations
  now state that one comment; **count them before re-issuing** (`grep -c "COMMENT ON VIEW drugref.<name>" db/`).
  **AND THE VERIFICATION MUST NOT BE SCOPED TO THE WORD YOU CHANGED**: db/038 grepped `%nine ingested%` /
  `%seven ingested%`, which is structurally incapable of reporting what the overwrite DROPPED. Pin the whole
  comment (`tests/test_class_grain_comment.py`, `tests/test_curated_interaction_comment.py`).
- **`CREATE OR REPLACE VIEW` PRESERVES THE VIEW'S COMMENT** (same review). Re-defining a view does NOT refresh
  its `COMMENT ON`, so a migration that corrects a rule in SQL leaves every prose statement of that rule
  standing. `db/038` § 1 changed the precedence to `effective_rank` and left db/037's
  `COMMENT ON VIEW curated_ddi_pair` prescribing `ORDER BY severity_rank NULLS FIRST` — the FIRST thing `\d+`
  prints. **When a migration changes a rule, re-issue every catalog comment that states it, in the same file.**

## Merged rounds, compressed — the traps only

**The identity-spine fix round (#34: #27, #17, #26).** Spec: [moiety gate
redesign](superpowers/specs/2026-07-27-drugref-moiety-gate-redesign.md). Four defects, none visible to the committed fixtures;
required columns are now **declared and checked**, because `or ""` absorbed a structural mismatch silently. The gate is
`INN_ID | USAN_ID | (RXCUI & drug-like SUBSTANCE_TYPE) | UNII allow-list`, and **the asymmetry is the design** — uniform
type-filtering was measured and rejected because it deletes heparin, enoxaparin, protamine and 346 gene/cell therapies.
**Strictly monotone, pinned by a test**, because `moiety_uuid` is immortal. **5,227 moieties rest on `RXCUI` alone**, the
natural head of a #19 worklist. Do **not** "fix" issue 33 by allow-listing the hydrate UNIIs. **Every fixture is extracted from a
real release** — the last hand-written one invented an `INN_ID`, a CAS and a UNII.

**Plan B — DAG-descendant expansion (#32 + the #38 review round, `db/010` + `db/012`).** Design: §3.2 / §7.1 / §11 of the
[additive-effect spec](superpowers/specs/2026-07-25-drugref-additive-effect-and-open-question-design.md). `ddi_candidate_pair`
joined **direct** membership only, hiding **85.2%** of `CI_PE` pairs, because MED-RT files membership at the most *specific*
node and writes rules against the *parent* — and **for a contraindication, fewer rows is the harm direction**. It now descends
the DAG through one cycle-safe view (`ci_class_subtree`), bounded by `class_expansion_policy`: a deny-list held as **data**,
cleared by no ingest (11 denied, 3 allowed, all 14 PE). **Three traps.** (a) **`WHERE is_direct` reproduces the pre-Plan-B row
set exactly**, so a consumer who forgets the filter errs toward recall. (b) **`allow` is not the same as absent** — absent
means *unreviewed*, which expands **and** raises a question. (c) **The deny-list filters the RULE'S OBJECT CLASS, never the
walk**: *Decreased Coagulation Activity* is a descendant of a denied root, so a traversal-barrier reading deletes the case
Plan B most exists to fix — pinned by `test_a_descendant_of_a_denied_root_still_expands`; **do not delete that test.**
Residue: #36, #37 (#35 is closed by the round below).

**The interaction debt round (#39, #31, #45, #50 — `db/018`, merged #49) — the four traps it leaves.**

1. **ONE WRITER PER `(source, reason)`** on `ingest_unmatched_ingredient` — add a value, never share one; `medrt_run`
   and the MeSH-keyed run both open under `MED-RT`, so `reason` tells their rows apart. **NOT NULL, NO DEFAULT**,
   because it scopes a DELETE, which `db.clear_source_tables`'s `match=` keeps in one place (#43). `db/026` added the
   fourth value — see the ingest-operability round below.
2. **One quantity stated twice is a quantity that will disagree** (db/006). Two near-identical CTEs, only one of which learned
   that a rule's own subject is not a partner, left a whole class of dead rules reported by *nothing* (#31). Now **one view,
   `ci_rule_partner_reach`**, the two gap views complementary filters on one column — and `condition_indication_reach` /
   `gap_condition_without_indication` inherit it.
3. **Two implementations of one expansion rule is the danger.** `contraindications_for_condition` walks UP and the expanded
   view walks down; equivalence is pinned by test *and* on the release. 5b.2's pair owes the same.
4. **Re-measure before quoting an issue.** Two of three issue texts proved stale; #50 moved a published figure (300 → **299**:
   clomiphene is its own rule's subject).

## Current state, by layer

**Slice 1 — the identity spine.** Schema `drugref` (`ingest_run`, `substance_moiety`, `identity_claim`) + an append-only
row-level floor. Own immortal `moiety_uuid` (`UUIDv5` on UNII at first sighting, then **pinned forever**; namespace
`d07651ee-311d-552b-a97b-591219eb3ad3`), never keyed on a name; external IDs are **append-only claims** (UNII, INN, RXNORM_IN,
CAS, PUBCHEM_CID, INCHIKEY, CHEBI), so drugref doubles as a public cross-walk. Membership gate (since #26) = **`INN_ID |
USAN_ID | (RXCUI & drug-like SUBSTANCE_TYPE)`** **or** the closed **UNII-keyed** legacy allow-list, the admitting signal in
`moiety_admission` (`db/011`). Seeded from UNII (public domain), INN, ChEBI (CC BY 4.0), **RxNorm demoted to a claim**, a
closed USAN↔INN crosswalk. **Floor scope:** row-level UPDATE/DELETE only — `TRUNCATE` and the owning role remain bypasses
(#2).

**Slice 2a / 2a.1 — the classification DAG.** `substance_class`, `class_parent`, `class_membership` seeded from **MED-RT**:
3,634 classes, 3,961 edges, 27,540 memberships over 6,012 ingredients at the terminology level — **18,639 rows survive the
moiety gate** (the two grains are routinely confused). Class identity is immortal *by determinism* (`class_uuid =
UUIDv5(CLASS_NAMESPACE, SOURCE + ":" + code)`), so a rebuild re-derives it; edges are rebuildable projections outside slice
1's floor. **Existing MED-RT class UUIDs are pinned by frozen literals** — the derivation is the join key of both edge tables,
so a drift would orphan every edge with no error anywhere. The stored `source` and the UUID key derive from one
canonicalisation (`ids.canonical_source`); **extend that AND `db/003`'s CHECK together when an authority lands**. **Licence
scoping is structural**: only MED-RT concepts are *defined* in the release, so requiring both endpoints of every edge to be an
ingested class keeps unlicensed content out.

**Slice 2b — MeSH PA.** 568 PA class descriptors, their tree-number DAG and memberships, on the **same three tables** (no
schema change). `ingest/mesh.py` is a pure streaming (`iterparse`) parser; `ingest/mesh_run.py` holds the **two-key bridge** —
UNII-primary → CAS-fallback against slice-1 `identity_claim` rows, **no new external source**. **22,179 has_PA rows** over
10,506 member substances, and **the old "73% joinable" line was ambiguous**: 72.8% carry an identity KEY, only **40.6% reach a
gated-in moiety** (both shortfalls counted; part of the residual is #33).

**Slice 5a — the first interaction data.** `db/004` `class_contraindication` (rebuildable projection) + read-time pair
expansion; `db/006` replaced the comment-enforced CHECK↔CASE coupling with a **`ci_axis` table the vocabulary is a foreign key
into**. **Candidate tier only, 5a/5b/5b.2 alike** — MED-RT does not track label updates, nothing alerts.

**Slice 5b — MeSH-keyed contraindications** (`db/013`–`db/016`, merged #44; spec:
[slice-5b](superpowers/specs/2026-07-28-drugref-slice-5b-mesh-contraindication-design.md)). A **third endpoint type**: a
`condition` is neither a moiety nor a `substance_class`, because nothing is a *member of* pregnancy and `substance_class`'s
axis vocabulary is entirely pharmacological. Hence `condition` + `condition_parent` (a rebuildable MeSH-only projection, DAG
from tree-number nesting) holding the **descendant closure** of the referenced conditions — without which a rule on Epilepsy
would have nothing to expand into and the feature would be inert while appearing to work. Two relations, because the objects
are different kinds of thing: `moiety_condition_contraindication` and `moiety_contraindication` (**drugref's first exact
pairwise DDI data**). `condition_ci_axis` carries `expands_descendants` with **no DEFAULT** (`db/012` finding 5). Read path
`condition_subtree` + `condition_contraindication_expanded`. Measured: **9,471** condition rows · **1,442** exact pairs (one
self-pair, `db/014` forbids it) · `gap_unresolved_ci_object` **103 rows / 405 rules**. **Do not grep for `MeshCiSummary`** —
it became 5b.2's nested `MeshRelSummary`. `object_kind` splits the 103 into `CHEMICAL_CLASS` **96** and
`UNREGISTERED_SUBSTANCE` **7**: the 7 are ordinary coverage work, the 96 need a curator ruling and are **withheld rather than
expanded**, because MeSH's chemical tree is *structural* (see
`docs-site/docs/decisions/withheld-chemical-class-contraindications.md`). **Five numbers moved and every one was the spec, not
the code**, three because **the spec measured at the MeSH CONCEPT grain and drugref stores at the RECORD grain**: **103 was
adjudicated twice — do not "fix" it by keying the worklist on the concept.** **The source-blind walk stays LATENT** — no MeSH
chemical class is registered in `substance_class`; it goes live when `has_SC` (**248 of its 3,632 assertions target MED-RT
itself**) or the class arm lands.

**Plan A — the open-question registry** (`db/007`, `db/008`). Coverage gaps are published as a **queryable register** rather
than hidden. **The hybrid split is the design:** `open_question` is a rebuildable projection re-derived every ingest; curator
intent (`question_state`), tier watermarks (`question_source_check`) and findings (`question_evidence`) are **append-only**,
keyed off an immortal `question_uuid` external tooling can cite — so a rebuild can never erase a `withdrawn`. **Populated is
per axis** (joins `ci_axis`). **Watermark, not closure:** only `withdrawn` is terminal. **A closed gap carrying curator work
is retired, not deleted** (`is_current`) — the curated tables cascade from `open_question` *and* refuse `DELETE`. Rebuilt
before commit by **five of the seven orchestrators**. **TWENTY-ONE** gap kinds — twelve by Slice 3, then `db/029`'s
two (5c.1), `db/031`'s `unresolved_onc_endpoint` (5c.2), `db/035`'s `uncurated_class_interaction_rule`, `db/039`'s
`fda_cyp_unadjudicated` (5c.2g), `db/049`'s `unresolved_ddi_endpoint` (DrugCentral), `db/061`'s
`unconfirmed_class_property`, `db/066`'s `unconfirmed_label_class_statement` and `db/092`'s
`unconfirmed_label_lab_effect` (#294; found saying EIGHTEEN on 2026-11-27: two stale, plus db/092's). **This line said TWELVE for
four rounds after it stopped being true, and then said SIXTEEN for two more**, because each round updates its own
section and not this one; the count belongs here, so **change it here** — and read it off `pg_constraint` rather
than off this file. `db/049`'s own comment records that the live catalog already held SEVENTEEN where the plan that
wrote it assumed sixteen, which is exactly how `db/039` found sixteen where its plan assumed fifteen: **the
migrations are right both times because they copy the live CHECK verbatim before extending it, and it is this line
that has now been stale twice.** Re-derived end to end on `drugref_db035` (2026-08-14, `register_from_gaps` in
4.1 s, rolled back), **21,840 live** — the table below is *that* measurement, and the two kinds added since are
deliberately NOT folded into it, because their counts come from different databases and a table carrying two
denominators is how [#115](https://github.com/cairn-ehr/drugref/issues/115) happened:

| kind | live | | kind | live |
|---|---|---|---|---|
| unclassified_moiety | 16,089 | | unpopulated_contraindication | 13 |
| unruled_composition_activity | 2,245 | | dead_by_expansion_policy | 1 |
| unmatched_ingredient | 2,150 | | unreviewed_expansion_root | 0 |
| uncurated_interaction_rule | 593 | | uncurated_threshold | 0 |
| uncurated_additive_effect | 381 | | ineffective_contribution | 0 |
| uncurated_condition_contradiction | 168 | | ungraded_contribution | 0 |
| unresolved_ci_object | 103 | | unresolved_onc_endpoint | 0 |
| condition_without_indication | 97 | | **uncurated_class_interaction_rule** | **0** |

**The two kinds added after that measurement, each named with the database it was measured on rather than folded
into a table that predates them.** `fda_cyp_unadjudicated` (kind **17**, `db/039`, slice 5c.2g) — **55** questions
on `drugref_5c2g`, split `withheld_qualified` 33 · `combination_regimen` 9 · `unresolved_substance` 8 ·
`non_drug_entity` 5. `unresolved_ddi_endpoint` (kind **18**, `db/049`, DrugCentral) — **10** on `drugref_dc049`,
one per folded endpoint name over 37 unresolvable rows. Neither shows up in the `drugref_db035` table above, and
neither shows up in the `drugref_dc101` reference database either: the documented `ingest chain` runs neither
FDA-CYP nor DrugCentral, because both are standalone subcommands.

**21,840 DERIVED vs 21,848 STORED, and the 8-row gap is a real finding, not rounding**
([#104](https://github.com/cairn-ehr/drugref/issues/104)): `drugref curate` is deliberately not a chain step, so
the 8 questions ONCHIGH curation answered stay on the worklist until the next ingest re-derives. **Verified
identical on `drugref_db034`, so it predates `db/035`.** The views are right (`gap_uncurated_interaction_rule`
returns 593); only the stored projection lags. **Made visible 2026-11-21** (the issue's option 3): `drugref status`'s
eighth block (§ "The registry-drift block"). The earlier **EXPECTED 2,226 / 21,060** hedging was settled at Slice
3 — the assembled registry gave **2,245**, 19 more than the raw-extract query predicted, the 19 being composites
whose only activity ruling sits on a mirror record the orchestrator does not read a ruling from (Slice 3 erratum
below). `unruled_composition_activity` is gap kind 12 (`db/028`, Slice 3 Task 5): composites carrying components
but no activity ruling at all, populated from day one like the coverage kinds, not curation-dependent like Plan
C's four.

**Slice 5c.4 — signing, the overlay's authenticity layer** (`db/030`). Six tables and no projection: `signing_key`
(on the overlay floor — revocation is a correction, never a column edit), the seeded `signing_key_status_kind`
carrying the revocation rule **as data** (`is_revocation` × `invalidates_all_signatures`), the strictly insert-only
`assertion_signature`, `signature_target_kind`, and `release_manifest` + `release_manifest_entry`. Curators hold
their own Ed25519 private keys — **drugref never holds one**, because a server-held key proves only what the
unauthenticated `reviewed_by` column already claims. Both 5c.1 read views gained a trailing `signature_status`
column by `CREATE OR REPLACE`, and **a signature never gates a read**: fewer rows is the harm direction for a
contraindication, so a key-management event must not be able to withdraw advice. `signed` means "the registry
raises no objection", **not** "the mathematics was checked" — Postgres cannot verify Ed25519, only `drugref
verify` can. Full account and the traps: § "Slice 5c.4" below.

**Decision audit — what was known when a decision was made** (`db/080`–`db/082`, #258). A clinical decision is
anchored on a **release tag**: `current_release` names the release the database answers from and whether it has
drifted, and `drugref interactions` / `status` print that line first. With `DRUGREF_ARCHIVE` set, every ingest
archives its input files and publish writes a release record and a curated export, and `drugref audit replay`
rebuilds a release into an empty database from them (#259). Each class ruling keeps the drugs it reached when
written, and the orphan banner reads it. Full account and the traps: § "The decision audit" below.

**Slice 8a — PBS localisation, the local tier's first attachment.** `db/009` (three tables, a rebuildable projection with
**no** append-only floor, because a de-listed PBS item must be able to disappear); `ingest/pbs.py` (pure parser), `local.py`
(single writer), `ingest/pbs_run.py` (orchestrator), bridging PBS products to the global spine **by name alone** — the only
licence-clean join, since PBS carries no UNII/CAS/InChIKey. Measured (14,840 items): the bridge reaches **13,719 = 92.4%**,
**exactly the ceiling** over all UNII substance names — so **the moiety gate, not the bridge, was the binding constraint**,
though it took the gate fix *and* the display-name index to show it.

**Licence posture — read before extending slice 8a.** Node-local plug-in only: AGPL-3.0 ingest code and schema, **never a PBS
release**, with one stated exception — `tests/fixtures/pbs_items_subset.csv` commits 11 real rows and is the thing that goes
if [#25](https://github.com/cairn-ehr/drugref/issues/25) lands negative. ATC (WHO, NC+ND) and AMT/SNOMED CT-AU are quarantined
**structurally**: the parser reads a fixed allow-list, no table has anywhere to put them, and a test proves it with a fixture
carrying **planted** `atc_code`/`amt_code` columns (matched by substring).

## Slice 5b.2 — MeSH-keyed indications (`db/019`, merged #54)

Spec: [slice-5b.2](superpowers/specs/2026-07-30-drugref-slice-5b2-mesh-indication-design.md). MED-RT's other MeSH-keyed half —
`may_treat` / `may_prevent` / `may_diagnose` and `induces` — over the **same** condition registry, which one orchestrator
(`ingest/mesh_rel_run.py`) owns for both halves. **No new source**, but `NOTICE` was corrected to name all six predicates.
Measured (table in ROADMAP): **14,674 / 154** indication and induced rows · `condition`/`condition_parent` **5,963 / 8,507** ·
`condition_contraindication_expanded` **192,161** (+0.226%). **Must not move, and did not:** 9,471 · 1,442 · 103/405 · 21,664.

**Traps a future change can still break.**
- **The generalisation walks UP, never down.** Down distributes a therapeutic claim over the object's subclasses — one
  `may_treat` on *Neoplasms* manufactures 708 claims (14,674 rows → 276,343). Nothing derived is stored; ancestor rules come
  back `is_direct = false`, a **weaker** claim not a wider one. The column is `generalises_to_descendants`, deliberately
  **not** `expands_descendants`; do not unify them.
- **The two-table split is structural.** `induces` has its own relation, **no axis row** and no walk: the unfiltered read of a
  table must be one true sentence, and a shared table plus a forgotten filter reads "carbamazepine treats agranulocytosis".
  **The gap view is deliberately scoped** to C/F-tree diseases plus tree-less `SCRClass = 3` rare diseases; the 842 excluded
  conditions are counted in its `COMMENT ON`, because `question_uuid` is immortal.
- **One registry, so widening it moves the contraindication half — upward, and that is a completion.** An edge needs **both**
  endpoints registered; 10 of 641 CI roots grew, none shrank, the root set is byte-identical, every **direct** figure
  unchanged. **Expect this every time the registry widens.**
- **Two widenings survive the upward walk; both are COUNTED, not fixed.** **168 pairs** are indicated *and* contraindicated
  for one condition (carvedilol/*Heart Failure*); **422 of 18,314** assertions **name a subordinate concept**, so their rows
  sit on a **broader** record than MED-RT named. **Mind the grain:** 422 is RELEASE-grain (above the moiety gate, **not** a
  row count), 168 is ROW-grain; the slip is pinned by `test_the_widening_counters_are_release_grain_not_row_grain`. Remedies
  #51 / #52 (5c); a consumer ignoring `is_direct` gets all 276,343 rows (#55). **The spec's 66 / 12,311 / ≈192,500 predate the
  moiety gate** and reproduce exactly re-measured that way; `db/019`'s comments carry the post-gate figures, `db/015`'s stay
  5b's.
- **The #53 round (#56): the fixture holds 2 overlapping pairs across 3 rows — do not reduce that.** The collision counter
  reports PAIRS; with one overlapping row and one overlapping pair a test could not tell the grains apart (proved by
  mutation). **Mannitol** fixed it; the assertion that catches the mutation is `also_contraindicated_pairs == overlap`, kept
  able to catch anything by the `3 != 2` row assertion beside it. `make_medrt_subset.py`'s cap exempts overlap assertions,
  **scoped by `is_cap_exempt`** to the therapeutic predicates (`Synonym Of` shares their endpoint shape).

## Plan C — the accumulation model (`db/020`–`db/024`, merged #57)

Design: §4–§8 / §11 steps 6–7 of the [additive-effect
spec](superpowers/specs/2026-07-25-drugref-additive-effect-and-open-question-design.md). The model the pairwise projection
cannot express — *many drugs, one effect that adds up* — plus the role-based exception a count cannot represent. **Ships with
an EMPTY curation set.** **No new source**; drugref becomes an authority in its own registry (`source = 'DRUGREF'`, the trio
all extended). Five tables — four curated assertions on the §5.0 overlay shape, `interaction_group` the deliberate exception —
plus two read views and four gap views, **gap kinds 8–11**. New: `class_subtree` **22,754** · `gap_uncurated_additive_effect`
**381** of 1,873 PE classes · the other three gap views and both read views **0**, correct with nothing curated.

**Traps a future change can still break** (the last five are the `db/023`–`db/024` review round, measured not reasoned).
- **THERE ARE NOW TWO WALKS DOWN `class_parent`, AND THAT IS MEASURED, NOT SLOPPY.** Re-expressing `ci_class_subtree` as a
  filter over the unscoped closure gives a **byte-identical** `ddi_candidate_pair` and costs the hot path **5×** (3.6 → 18.8
  ms): scoping to the 104 classes a CI rule *names* is what makes it cheap, while a **discovery** view's roots are the classes
  absent from the curated tables. `db/021` re-issues `db/012`'s now-false "THE ONE PLACE" comment. Do not merge them
  without re-measuring.
- **Spec §5.0's partial unique index cannot work here** — a correction keeps the SAME natural key, so both rows are live
  between the INSERT and the UPDATE (`db/007` met this on `question_state` first). One **deferred** constraint trigger,
  generalised over the key, now carrying 15 tables (`question_state` since `db/100`); published as
  `decisions/correcting-a-curated-assertion.md`. **A test that never commits proves nothing** — force it with `SET CONSTRAINTS
  ALL IMMEDIATE`, which switches the mode for the rest of the transaction.
- **FOUR ruling columns the spec does not have, all because NOTHING COULD BE RETIRED** (supersession must point at a later row
  with the same key, so every correction leaves one live): `interaction_group_member.satisfies_role`,
  `additive_effect.accumulates`, `interaction_group_assertion.applies` (`db/023`, retiring a GROUP as a whole), and
  `class_expansion_policy.decision = 'withdrawn'` (`db/027`). None has a DEFAULT. **Ask what WITHDRAWING one of a table's
  statements looks like before deciding it needs no ruling column** — three rounds have now had to.
- **Promotion REGRADES, never RECRUITS**: contributors come from membership, promotions are LEFT JOINed on.
  **`gap_ungraded_contribution` lists classes with NO row at all, not classes graded `minor`** — an explicit `minor` is
  *reviewed* and leaves the queue. Probed: *Decreased Coagulation Activity [PE]* has **83 contributors**, 3 promotions regrade
  9, the queue is **6, not 83**.
- **`group_fires` returns False on an empty required set** (`set() <= anything` is true, so the subset test would fire a
  fully-retired group on every regimen). **First COMPOUND `gap_key`** (`CLASS:a/CLASS:b`): one contributor class can be sound
  for one effect and a no-op for another, so folding onto either half hands two gaps one immortal `question_uuid`. Pinned per
  kind.
- **MEASURE RECURSION AGAINST A REAL DAG OR DO NOT MEASURE IT.** `gap_ineffective_contribution` named `class_subtree` twice
  inside a **correlated** `NOT EXISTS`, re-running the 22,754-row closure **per curated row**: 400 promotions cost **59 s**,
  **465 ms** after `db/024` hoists the walk out, identical rows. A synthetic probe looked fine because its fixture had **no
  edges**. **The verdict is per (effect, contributor) PAIR.**
- **GENERIC MUST NOT MEAN UNINDEXABLE.** `db/020`'s single-live trigger compared `to_jsonb(t) @> $1`: servable by no index,
  and FOR EACH ROW, so a bulk load went **quadratic** (2,000 rows **5,773 ms**). Rebuilt as one equality predicate per
  natural-key column over partial `<table>_live_key` indexes — **42 ms, linear**. **Nothing but the trigger reads those
  indexes**, so a test names each one (`db/027`'s included).
- **`gap_uncurated_threshold` counted the wrong population** and cleared on curation that reviewed nobody. The gate is now
  `ungraded_member_count >= threshold_total`; an explicit `minor` still clears the members it *reaches*, and **an effect with
  fewer contributors than `threshold_total` drops out** until an ingest brings members in.
- **`interaction_group_member_moiety` is deliberately NOT unique** on (group, role, moiety): a moiety reached through both a
  class and its descendant appears once per route, because `via_class` is what a curator needs to correct a member. Safe — the
  consumer takes a SET of roles — but its sibling `additive_effect_contributor` *promises* uniqueness. Now in the `COMMENT ON`
  and asserted. **And a test whose fixture does not build the case its docstring describes proves nothing**: two threshold
  tests asserted over an effect with **no members at all**.

## The ingest-operability round (#16, #47) — `db/025`–`db/026`

Spec: [ingest-operability](superpowers/specs/2026-08-02-drugref-ingest-operability-design.md). A crashed ingest now leaves a
trace, and an ingest is runnable outside a test. `provenance.py` is the ONLY file under `src/drugref` that writes a run record
— two contract tests grep for `INSERT INTO drugref.ingest_run` and `SET finished_at`. `chebi.py` gained the
try/rollback/logging the other five have. Measured on a fresh `drugref_ops` (**110.37 s**, figures in ROADMAP): every prior
count unchanged, `loaded_release` **4** rows with both MED-RT writers.

**Traps a future change can still break.**
- **`open_run` COMMITS its row; `finish_run` deliberately does NOT.** Symmetry would let `finished_at` be true about work that
  later rolls back. Two transactions on one connection. The window starts at `open_run`, and three orchestrators parse BEFORE
  it — a crash during MeSH's 750 MB parse still leaves no row.
- **`writer` is NOT NULL with no DEFAULT, and `'unattributed'` is not a writer** — it marks rows nothing can attribute
  retrospectively. A new orchestrator adds its value to `db/025`'s CHECK **and** to `provenance.WRITERS`.
- **`loaded_release` is per `(source, writer)`, not cosmetically**: folding it onto `source` re-hides the MED-RT staleness
  split (#39 one layer up). **`ingest_run_incomplete` could only ever have been EMPTY before this round.**
- **The chain's globs error on zero AND on several matches**, and every selected step's inputs resolve before any step runs.
  **The UNII glob names `UNII_Records_*.txt`, NOT `UNII_Names_*.txt`** — Names carries none of the moiety gate's four
  membership signals, and the round shipped the wrong one until the measurement ran. Steps resolving to the SAME file must
  agree on the tag, or identical bytes enter `ingest_run` as two releases — **and that guard now blocks the documented
  four-source invocation, #60**. The tag is **stated, never parsed from a filename**.
- **`drugref migrate` cannot report success having applied nothing.** From a wheel it used to: no `.sql` shipped, and
  `Path.glob` on a missing directory is silent. `db.migration_dir()` prefers the packaged copy, falls back to the checkout,
  and raises `MissingMigrationsError` when neither holds one — before touching the ledger.
- **`gap_unmatched_ingredient`'s tie-break now states its own reason.** `db/026`'s fourth `reason` is
  **`contraindication_class`, NOT the `class_contraindication` #47 proposed** — that string sorts BEFORE `classification` and
  would invert db/018's, whose *other* justification was already false (**0 of 4,389 rows carry a name**). Verified by
  mutation.
- **THREE defects in this round's own PLAN text, found by measuring** — the writer count ONCE (the *second* occurrence
  was in `db/026`, a migration), an error-message assertion contradicting its own test, and the UNII glob — each fixed
  in the code and left standing in the plan until the final review. **Plus TWO claims in `cli.py`'s own comments**: the
  docstring's DB-free boundary was drawn at `main`, the LAST function in the file, so the four `_handle_*` entry points
  and six `_run_*` wrappers fell on the wrong side of it — scoped to the argument layer, which is DB-free but **NOT
  filesystem-free**, since `resolve_inputs` globs; and **the step order is NOT a dependency order** — only UNII-first
  is, and the test asserting `medrt` before `mesh-relations` as a dependency was removed rather than left true by
  passing.

## The expansion-policy history round (#35) — `db/027`

Spec: [expansion-policy history](superpowers/specs/2026-08-03-drugref-expansion-policy-history-design.md). The last curated
table edited in place — and the one that **gates recall** — takes Plan C's overlay floor: surrogate `policy_id`, one-way
`superseded_by`, both generic trigger functions reused with no new PL/pgSQL — `forbid_overlay_rewrite` as `db/020` wrote it,
`forbid_multiple_live_assertions` as **`db/023`** rewrote it (equality predicates; `db/020`'s `jsonb` body was unindexable),
over a partial `class_expansion_policy_live_key` index that only pays off against `db/023`'s. Measured on a fresh
`drugref_policy`: `ddi_candidate_pair` **21,664** · `gap_dead_by_expansion_policy` **1** ·
`gap_unreviewed_expansion_root` **0** · `open_question` **18,834** · the **14** seeded decisions all live and binding ·
`expansion_policy_unresolved` **0**.

**Traps a future change can still break.**
- **`withdrawn` is NOT `allow`.** The third `decision` value means *no current judgement*, so the class returns to
  `gap_unreviewed_expansion_root`; folding the two together silently retires a question nobody answered. It exists because
  supersession alone retires nothing (Plan C's finding, a fourth time) and because `medrt_run`'s "re-key or withdraw" warning
  advised a `DELETE` the floor now refuses.
- **The view is `_current` (binding), NOT `_live` (unsuperseded).** A withdrawn row is live and does not bind; the writer
  deliberately asks the other question, in exactly one place. Merging them breaks withdrawal.
- **FOUR readers, one view** (`ddi_candidate_pair`, `gap_unreviewed_expansion_root`, `gap_dead_by_expansion_policy`,
  `expansion_policy_unresolved`), pinned from `pg_depend` by `test_only_the_current_view_reads_the_policy_table_directly`;
  a fifth naming the base table fails there; reverting one costs **233** ruled-out pairs. Also keeps the `LEFT JOIN` 1:1.
- **The natural key is deliberately NOT unique**, and nothing says so but a partial index and a deferred trigger. Adding
  `UNIQUE (source, source_code)` back "for safety" forbids every correction. **`db/010`'s now-false tier prose is corrected in
  `decisions/expansion-policy-is-append-only.md`** — not in the migration (applied, immutable).
- **Provenance stays `reviewed_by`/`reviewed_against`/`reviewed_at`**: Plan C's `ingest_run` triple is a decision against, not
  an oversight — the seed rows are written by a migration and have no run, and `source` here means *who defines the class* and
  is half the natural key.

## The policy-surface debt round (#59, #60, #61, #63) — `overlay.py`, `cli_policy.py`

Spec: [policy-surface debt round](superpowers/specs/2026-08-05-drugref-policy-surface-debt-round-design.md). Four follow-ups
the expansion-policy history round filed against itself, cleared together; **no SQL and no ingest logic changed**, which is
why every published figure below had no licence to move. **#59** promotes the insert-then-supersede rule — three hand-written
copies once `db/027` gave `interactions.py` its own — into one primitive, `overlay.supersede(conn, table, pk_column, new_id,
key_columns, key_values)`. Task 1 **deleted** `accumulation._supersede`; its four call sites (`curate_effect`,
`grade_contribution`, `assert_group`, `set_group_member`) now call `overlay.supersede` directly, alongside
`questions.set_state` and `record_expansion_decision`; `test_only_overlay_points_a_row_at_its_successor` greps `src/` for `"SET superseded_by"` and
asserts the only file is `overlay.py`. **#60** lets `IngestStep` declare an input `secondary` — read but not dated — so
`check_release_agreement` stops comparing `mesh`'s and `mesh-relations`' tags on the `desc*.gz`/`supp*.gz` files they share,
and the documented `drugref ingest chain --unii-release … --medrt-release … --mesh-release … --mesh-relations-release …`
stops refusing itself. **#61** gives an operator `drugref policy record|withdraw|show`, in a new `cli_policy.py` split out of
`cli.py` to hold CLAUDE.md's ~500-line rule.

**Measured on a fresh `drugref_policy_cli`, through the exact chain invocation #60 says is refused** — it ran, in
**113.99 s**: `ddi_candidate_pair` **21,664** · `open_question` **18,834** · `gap_dead_by_expansion_policy` **1** ·
`gap_unreviewed_expansion_root` **0** · `expansion_policy_unresolved` **0** · `class_expansion_policy` **14 / 14** ·
`loaded_release` **4** · `ingest_run_incomplete` **0** — all unchanged. `drugref policy withdraw` on the seeded
`N0000009020` moved `gap_unreviewed_expansion_root` 0 → 1; `policy show` on that code printed both rows, oldest first,
the live one marked `*`. **844 tests** at the end of the branch — 810 at branch start, 831 at the measurement above,
+4 from the whole-branch review, +9 from the PR-#64 review round whose traps are the last five bullets below.

**Traps a future change can still break.**
- **The `secondary` exemption filters the CLAIM, never the read.** `mesh-relations` still *reads* `desc*.gz`/`supp*.gz` in
  full — MED-RT's `to_code` resolves against them exactly as before — it just does not *date* them, so
  `check_release_agreement` stops comparing `mesh`'s and `mesh-relations`' tags on that one shared pair of files.
  A future change that mistook the exemption for permission to skip *resolving* a secondary input, rather than merely not
  dating it, would break the orchestrator on the first ConceptUI it could not look up.
- **`medrt_run.py` names `drugref.class_expansion_policy` in PROSE, not SQL** — the operator warning that tells them the
  table is append-only and names the two functions that can revise it (`withdraw_expansion_decision`,
  `record_expansion_decision`). `POLICY_TABLE_NAMINGS` in `tests/test_overlay_contract.py` counts it deliberately
  (`medrt_run.py: 1`, `interactions.py: 3`) — a grep that special-cased the sentence on the theory that a warning is not a
  "read" would silently stop catching a real fourth SQL reference landing beside it. The pin matches by **regex with a
  negative lookahead** (`r"drugref\.class_expansion_policy(?!\w)"`), not `str.count`, because `class_expansion_policy_current`
  — the one approved VIEW read — **contains the base-table name as a prefix**: a substring count would read that view read as
  a base-table read, which is exactly the substitution the pin exists to catch (a Task 3 plan defect, caught before it
  shipped, not after).
- **`record_expansion_decision` still accepts `withdrawn`; only the CLI refuses it.** Rejecting the value in the library
  would put a member of db/027's decision vocabulary back into a second place (Python, beside the CHECK constraint); its
  docstring says so instead. A caller reaching for `interactions.record_expansion_decision` directly from Python — which
  `_handle_policy_record` deliberately does not do, refusing `--decision withdrawn` before any write — still bypasses both
  of `withdraw_expansion_decision`'s guarantees: `NoLiveDecisionError` on a class with no live row, and carrying
  `class_name` forward into the audit trail. The door is left open on purpose, not by oversight.
- **`except CheckViolation` MUST NOT go on `cli.main`'s `try`, and this round put it there and had to take it back.**
  That `try` wraps EVERY handler, ingest included, and the same exception means opposite things on the two surfaces: from
  `policy` the failing value came off the command line, so one clean line is right; from an ingest it is a **defect in
  drugref** — a parser feeding a value `db/006` or `db/014` forbids — where the traceback naming the writer is the most
  useful thing the process prints, and exit 2 additionally reports a drugref bug as *operator error*. Only the caller can
  tell them apart, so the catch lives in `cli_policy._write`, which is also the only place that knows the value was typed.
  `test_main_does_not_swallow_a_check_violation_from_an_ingest` pins it by stubbing a handler that raises.
- **`cli_policy._write` ROLLS BACK before it reads the catalogue, and the order is load-bearing.** The violation aborts
  the transaction, so the `pg_get_constraintdef` lookup that makes the message actionable would itself raise
  `InFailedSqlTransaction` — turning a tidy rejection into the traceback the guard exists to prevent.
  `test_the_connection_survives_a_rejected_write` fails without the rollback. **The message quotes the CHECK rather than
  restating it** (`db.constraint_definition`): an operator learns the accepted values *by reading the constraint*, so the
  message is actionable AND `db/027` stays the vocabulary's one home. Never hand-write the values into a message.
- **"It expands" is unconditional; "it raises a question" is NOT** — and `policy show` stated the second flatly for a
  whole round, 25 lines below the comment in `_handle_policy_withdraw` explaining why it does not follow.
  `gap_unreviewed_expansion_root` **also requires a `substance_class` row** for the code, so a class no loaded release
  defines (or an operator's typo, the likelier way to reach that line) raises nothing. Both messages are now hedged
  identically. A test had pinned the false sentence, which is how it survived review.
- **`argparse`'s `required=True` checks PRESENCE, not content, on the READ path too.** `--source '' --code ''` satisfies
  `_Parser`'s both-or-neither rule — `''` is present — then matched nothing and printed the no-decision answer about a
  class that cannot exist, at exit 0. `_reject_blank` now guards `show` as well as the writers. Nothing is corrupted on a
  read; being told something false is the part worth refusing.
- **An operator warning that names a command must name every REQUIRED flag.** `medrt_run`'s remedy trailed off in `...`,
  and all five of `policy withdraw`'s flags are `required=True` — so an operator following the warning literally met an
  argparse usage error instead of the remedy. `test_the_unresolved_warning_names_every_flag_its_remedy_needs` extracts the
  backtick-quoted command **from the warning**, fills the `<placeholders>`, and parses it, so a flag added later fails the
  test rather than quietly going unmentioned.
- **The `policy` handlers COMMIT; the library functions do not.** `_handle_policy_record`/`_handle_policy_withdraw` reach
  `conn.commit()` through `_write` after `interactions.record_expansion_decision`/`withdraw_expansion_decision` return — consistent with
  every other CLI handler, but unlike the DB-gated tests of the library layer, which rely on the `conn` fixture's rollback.
  **Committed policy rows cannot be deleted** — the overlay floor refuses it, same as Plan C's other four tables — so
  `tests/test_cli_policy.py`'s `committed` fixture restores in a `finally` by **recording a further correction** (a fresh
  `deny` on the seeded root `N0000009020`, `Dermatologic Activity Alteration [PE]`), never a `DELETE` or a `ROLLBACK`.

**This round reopened [#61](https://github.com/cairn-ehr/drugref/issues/61)**, closed in error by `92baaea`: its own commit
body reads "Filed rather than fixed: #61 …", and GitHub's linker accepts `fixed:` immediately before a number as a closing
keyword — the sentence *declaring the issue unfixed* is what closed it. Reopened after checking `build_parser` directly:
nothing #61 asks for existed at that commit. **The fourth occurrence of the sweep-closed-but-unfixed pattern** (#31, #35,
#40, #61) — and the first where the author was deliberately writing prose to dodge it, which is what makes it worth
restating rather than assumed solved: keep the number away from `close`/`fix`/`resolve` **in any inflection** (closes,
closed, fixing, fixes, resolved, …), because the linker matches on **token adjacency**, not meaning. A colon in between does
not save you.

## Slice 3 — the composition tree (BUILT 2026-08-05, `db/028`, measured end to end)

Spec: [slice-3 composition tree](superpowers/specs/2026-08-05-drugref-slice-3-composition-tree-design.md). Published
record: [GSRS relationship direction](../docs-site/docs/decisions/gsrs-relationship-direction.md). The first new
external source since 2b, so **rule 6 was a gate, not a formality**: GSRS data is **CC0 1.0**, software **Apache-2.0**,
cleared BEFORE anything was downloaded (caveat above); `NOTICE` carries the entry. Shape: **composition edges over ONE
registry** — no second identity, no dual residence. `substance_composition (substance_unii TEXT, component_moiety uuid,
relation, is_active_component)`, a rebuildable `GSRS`-keyed projection. Code: `ingest/gsrs.py` (pure streaming parser),
`composition.py` (single writer), `ingest/gsrs_run.py` (orchestrator), `gsrs` chain step.

**MEASURED on the assembled chain** (UNII 26Feb2026 → MED-RT 2026.07.06 → MeSH 2026 → GSRS 2026-02-26, 2026-08-05,
137 s): **8,671 rows** (7,962 salt + 709 solvate) over **7,377 composites** and **4,433 component moieties**; **4,433
moieties (22.8%) gain ≥1 child** — 4,092 (21.1%) of them through a salt edge, which is what the earlier "4,092" figure
counted. `is_active_component` **TRUE 5,011 / FALSE 992 / NULL 2,668**; **gap kind 12 over 2,245** composites.
**Nothing pre-existing moved**: `ddi_candidate_pair` **21,664**, `substance_moiety` **19,438**, and `open_question`
grew by exactly the new gap rows, 18,834 → **21,079**.

**The predicted activity split was refuted, and the row set was not.** Design measurement predicted TRUE 5,029 / FALSE
1,001 / NULL 2,641 and 2,226 gap-12 composites. The edge set matched to the row; only the split moved. Cause,
reproduced exactly against the dump: the prediction scripts used a **global** `unii → active moieties` lookup, while
`gsrs_run.py` only lets a ruling come from the composite's **own record** (that is what the mirror-merge is keyed on).
The two disagree on exactly the **27** in-registry edges GSRS stores *only* on the component's record — 18 TRUE and 9
FALSE become NULL, leaving 19 more composites wholly unruled. The shipped reading is the conservative one (it only ever
*adds* NULLs, never downgrades a ruling), so it under-claims activity and over-reports the gap. **Left as-is
deliberately during a verification round; whether the composite's own `ACTIVE MOIETY` should rule on an edge that
arrived from the other end is filed as [issue 69](https://github.com/cairn-ehr/drugref/issues/69).**

**Filed by this round, deliberately not fixed here** (each errs toward under-claiming or over-counting, the safe
direction, and each is its own round): [issue 69](https://github.com/cairn-ehr/drugref/issues/69) above ·
[issue 70](https://github.com/cairn-ehr/drugref/issues/70) **354 all-false composites are reachable by nothing and
queued by nothing** — `moiety_active_in_composite` propagates only `TRUE`, `gap_unruled_composition_activity` queues
only a composite where *every* component is `NULL`, and a composite whose components are all `FALSE` satisfies
neither predicate · [issue 71](https://github.com/cairn-ehr/drugref/issues/71) **8,163 of 16,834 normalised edges are
dropped for an unregistered component** and counted only as the transient `components_not_in_registry` integer, never
persisted as a worklist the way gap kind 12 is.

**Traps, all measured before the first line of code.**
- **THE DIRECTION CONVENTION IS INVISIBLE WHEN WRONG** (full statement in the upstream-errata section above). Inverted, it
  yields a *fully populated, entirely wrong* table that no aggregate count would flag. It lives in ONE function, pinned by
  the mirror check AND the solvate functional check. **Do not delete either test.**
- **`ACTIVE MOIETY` IS A DISCRIMINATOR, NEVER AN EDGE, and never a substance-equivalence join.** The temptation is
  specific: it *appears* to close issue 33. It also asserts that **levomefolate magnesium** is interchangeable with magnesium
  sulfate — 35 substances share `MAGNESIUM CATION`, **27 of them drugref moieties**. Same shape as the withheld
  sulfonamide expansion. **Its 23,944 self-edges (71%) are not compositions either**; filtering them is load-bearing, or
  every moiety becomes its own component.
- **`is_active_component` NULL means UNRULED, not inactive** — no DEFAULT. `allow` ≠ absent (`class_expansion_policy`) and
  `withdrawn` ≠ `allow` are the same lesson; this is the fourth table to need it. Only **6,696 of 14,090** salts declare an
  active moiety at all. Where they do, it IS one of their own components **95.1%** of the time (6,368/6,696), selecting a
  strict subset in 589 multi-component cases — that is what separates drug from counterion. The 328 whose declared active
  moiety is *not* among its components are counted, not repaired.
- **`substance_unii` is deliberately NOT a foreign key.** Adding one deletes **4,425** composites — two-thirds of the
  table — and re-opens the second-registry question the design exists to avoid.
- **3,195 GSRS salts are ALREADY drugref moieties, and that is not a bug to fix.** `moiety_uuid` is immortal and the gate
  is strictly monotone, so they cannot be demoted; a row may be a moiety *and* have components. (42 are both salt and
  parent.) Relatedly, **3,631 drugref moieties carry an `ACTIVE MOIETY` edge to something else** — GSRS would not call
  them active moieties. That is a **moiety-gate** question (#26's lineage), not a composition one.
- **`parent_moiety_uuid` was refuted, not simplified away**: 1,089 salts (7.7%) have >1 parent, 800 in-registry.
- **The slice does NOT close issue 33 or issue 30** — ROADMAP's annotations are withdrawn. Nothing in GSRS points at
  `DE08037SAB` (**0 inbound references** across 173,080 records); a composition hop recovers **94 of 706** MeSH UNII keys
  and **68 of 1,977** CAS keys, and the magnesium flagship is not among them. Issue 30 stayed unmeasured through the
  build: the verification database carries no PBS release. **Re-measure before quoting either issue** — the fourth round
  to find an issue text stale.
- **The activity split is scope-sensitive, and the published figures are the pipeline's.** Any re-measurement done with a
  standalone script that maps `unii → active moieties` globally will read 5,029/1,001/2,641 and 2,226. That is a
  different question from the one the projection answers; see the erratum above before treating a mismatch as a
  regression.

### The PR #72 review round (2026-08-06) — what a full test suite was not testing

Five findings, all fixed on the branch; 894 → **897 tests**. The two worth carrying forward:

- **A 100%-green suite did not test the slice's central semantic.** `is_active_component` exists to keep *"the release
  ruled on nothing"* (NULL) distinct from *"this component is inactive"* (false) — the distinction the whole read path
  and gap kind 12 are built on. Deleting the `if record.active_moieties else None` guard in `gsrs_run.py`, which
  collapses every unruled edge to `false`, **passed all 895 tests**. So did replacing `unruled_composites` with a
  literal `0`. Both are now killed by two orchestrator tests. **The lesson is about WHERE the assertions were:** the
  writer had `test_null_is_stored_as_null_not_false` (passes an explicit `None`, so an orchestrator-level mutation is
  invisible to it) and the parser had its own NULL tests — the two ends were covered and the *decision between them*
  was not. A summary field returned by an orchestrator and printed by the CLI is a claim; assert it.
- **A fixture record cut for a purpose was not serving it.** `make_gsrs_subset.py` kept PHYTATE SODIUM as the genuine
  gap case and `7IGF0S7R8I` alongside it "so the gap-view edge resolves against the registry" — but `test_gsrs_run`'s
  `registry` fixture never registered `7IGF0S7R8I`, so the orchestrator dropped the edge as unresolved and the case
  reached the gap view **never**. The view was populated in that test only incidentally, by ~98 chlortetracycline salts
  nothing asserted on. **A fixture comment stating a role is not evidence the role is exercised**; the gap view had
  rows, which is exactly what made it look covered.

Also fixed: `test_gsrs_run`'s `registry` committed moieties and claims that outlived the file (nothing broke only
because `test_ingest_run.py` sorts later and TRUNCATEs those tables) — and note that a committed seed on the
append-only floor **cannot** be unpicked with DELETE at all, since `db/001`/`db/005` triggers RAISE on it; TRUNCATE is
the only tool. `GsrsRecord.display_name` was parsed for every one of 173,080 records with no consumer, and removed.
`records_in_release`/`edges_in_release` were renamed `records_with_unii`/`edge_statements_read` — the first skipped the
5,078 records with no `approvalID`, the second double-counted mirrored edges, and both names claimed the release total.
Deferred as [#73](https://github.com/cairn-ehr/drugref/issues/73): both views over `substance_composition` read every
source at once, unfixable in `db/028` because it is applied and immutable.

## Slice 5c.1 — the curated overlay's assertion shape (`db/029`, measured 2026-08-06)

Spec: [slice-5c.1 curated
overlay](superpowers/specs/2026-08-06-drugref-slice-5c1-curated-overlay-design.md). Published record:
[curating a drug–condition pair](../docs-site/docs/decisions/curating-a-drug-condition-pair.md). Plan C's overlay
mechanism (surrogate key, deferred single-live check, one-way supersession, no new PL/pgSQL) gets its sixth and
seventh tables: `curated_interaction`, keyed on the class-level `CI_MoA`/`CI_PE` **rule**
(`subject_moiety_uuid, object_class_uuid, relationship`), and `curated_condition`, keyed on the (drug, condition)
**pair** (`subject_moiety_uuid, object_condition_uuid`) — **deliberately without `relationship`**, because the
same pair can carry both an indication and a contraindication (168 cases, issue #51) and keying on the predicate
would write that one judgement twice with nothing to stop the copies disagreeing. Two inner-joined read views
(`curated_ddi_pair`, `curated_condition_ruling`), two gap views (`gap_uncurated_interaction_rule`,
`gap_uncurated_condition_contradiction`), one operator check (`curated_target_unresolved`). **Ships EMPTY** — no
seed, no curation content; curation is step 8.

**MEASURED on a fresh `drugref_5c1`**, built from the real releases (UNII 26Feb2026 → MED-RT 2026.07.06 → MeSH
2026 → MeSH-relations 2026.07.06 → GSRS 2026-02-26), chain wall-clock **127.5 s**. Every count this slice must not
move, held exactly: `ddi_candidate_pair` **21,664** · `substance_moiety` **19,438** ·
`moiety_condition_contraindication` **9,471** · `moiety_condition_indication` **14,674** ·
`condition_contraindication_expanded` **192,161**. New: `gap_uncurated_condition_contradiction` **168** (exact
match to issue #51's own figure) · `gap_uncurated_interaction_rule` **595** · `curated_target_unresolved` **0** ·
`curated_ddi_pair` **0** · `curated_condition_ruling` **0**. `open_question` **21,842** = the pre-slice **21,079**
plus exactly 168 + 595 = 763, and no other `gap_kind` moved (each of the other ten reproduces its Slice-3 figure
exactly). Test suite: **936 passed**.

**`gap_uncurated_interaction_rule`'s 595 is not the design spec's own "~739", and that is the spec's prose being
approximate, not a defect in the view.** 739 is the raw MED-RT terminology-level `CI_MoA`/`CI_PE` count *before*
the moiety gate — quoted in `curation.py`, the design spec and ROADMAP, but never pinned by a test or measured as
`class_contraindication`'s actual row count. The real, gated figure (`MedrtSummary.contraindications`) is **635**.
Of those, 40 rules pair with **nobody** in `ddi_candidate_pair` and are excluded by the view's own `INNER JOIN`
(its `COMMENT ON` says so: grading a rule with no reachable pair is a provable no-op) — 635 − 40 = 595 exactly.
All 40 are already explained by the two pre-existing "this class has no reachable members" gap views from the
interaction debt round: 39 via `gap_unpopulated_contraindication`'s 13 classes, 1 via
`gap_dead_by_expansion_policy`'s single class — the same "13 classes / 39 dead rules" finding that round already
measured, confirmed again here from a different angle. **Re-measure "~739" against `class_contraindication`
directly before quoting it as a row count** — the fifth time this project has found an issue or design-doc figure
stale on re-measurement (5b, the interaction debt round, #50, #53's round, and now this one).

**The list of where "~739" was quoted above was itself incomplete: `db/029_curated_overlay.sql` had it twice,
once in the section-1 header comment and once inside `COMMENT ON TABLE drugref.curated_interaction` — the
second one would have shipped into the catalog as a permanent, wrong figure the moment this migration applied
outside its branch.** Found by the final whole-branch review of slice 5c.1 and corrected in the same migration
(sanctioned while `db/029` is unapplied everywhere but this branch, per its own section 6 precedent) to 635
rules, of which 595 reach the worklist, with the distinction stated explicitly rather than repeating a single
approximate figure.

**THE FINAL WHOLE-BRANCH REVIEW (`1b92e99`) found six; three belong here rather than only in a commit message,
because two later paragraphs count from them. Suite 936 → 940.**

1. **BLOCKING — `curated_interaction.relationship` shipped as `CHECK (relationship IN ('CI_MoA', 'CI_PE'))`,
   under a comment claiming it mirrored `class_contraindication`'s own CHECK. That claim was false**: `db/006`
   finding 1 had *replaced* that CHECK with an FK into `ci_axis` precisely so the CI vocabulary would have one
   home, after `db/004` shipped it as a CHECK **plus** a matching `CASE` inside `ddi_candidate_pair` and
   widening only the CHECK inserted rows that expanded to zero pairs with no error (an unmapped `CASE` arm
   yields NULL and joins nothing). A hardcoded CHECK on the grading table is that same second list again, and it
   drifts in **both** directions the moment `ci_axis` grows a third axis: `class_contraindication` accepts the
   new predicate by FK, `ddi_candidate_pair` projects candidates for it and `gap_uncurated_interaction_rule`
   **queues them** — while `curated_interaction` refuses the very row a curator is being asked to write, so
   `curation.py` cannot answer its own worklist. Now the same FK, `curated_interaction_relationship`, and pinned
   by `test_an_unknown_relationship_is_refused_by_the_foreign_key`. `ci_axis` holds exactly **two** rows today
   (`CI_MoA`→`has_MoA`, `CI_PE`→`has_PE`, both `expands_descendants`), which is why the CHECK and the FK were
   indistinguishable by every test and every count in this section.
2. **Two mutations survived all 936 green tests, and both were the SAME property: `relationship` is part of
   `curated_interaction`'s natural key.** Dropping it from `curated_interaction_single_live`'s trigger arguments,
   and dropping it from `curated_interaction_live_key`'s index column list, each left the suite green — the
   first is now killed by a behavioural coexistence test
   (`test_two_live_rows_differing_only_by_relationship_may_coexist`), the second by an explicit column-list
   assertion, now inside the shared `assert_live_key_index` fixture that issue 74 built. Each was verified by
   hand-mutating `db/029`, confirming the new test fails, and reverting. **These are the "two" the paragraph
   below counts from.**

Also from that round, and recorded above rather than here: the stale `~739`, in `db/029` twice (once inside a
`COMMENT ON TABLE`) and in `curation.py`.

**The PR-review round (PR [#77](https://github.com/cairn-ehr/drugref/pull/77)) found a THIRD untested
load-bearing clause and one latent count defect. Suite 940 → 943.**

1. **`register_from_gaps`' retention guard names five tables; only the `curated_condition` clause had a test.**
   Deleting the `curated_interaction` clause passed all 940 tests. The sequence it breaks is the ordinary one,
   not a contrived one: grading a rule is exactly what retires it from `gap_uncurated_interaction_rule`, so the
   first curated interaction row citing its question makes the next ingest `DELETE` that question, cascade into
   an append-only table, and abort the whole transaction with `RaiseException` out of `forbid_overlay_rewrite`.
   Measured both directions before and after. **This is the sixth round in which the slice's own load-bearing
   property was the one thing no test killed** — and the second within slice 5c.1 alone, after the whole-branch
   review's two. The lesson has stopped being "remember to test the guard" and become **"for every clause in a
   multi-table guard, name the test that kills its removal, one per clause."**
2. **`gap_uncurated_interaction_rule.pair_count` was `count(*)` over a join that omits `source`, while
   `class_contraindication`'s primary key includes it** (`db/006` widened it there deliberately, so a second
   authority's row is not swallowed). The join omits source correctly — drugref's judgement is about the clinical
   fact, not about who asserted it — so the two are individually right and jointly wrong: a rule asserted by two
   authorities counts every candidate row once per source. Correct today **only** because
   `class_contraindication_source` admits `MED-RT` alone, which is exactly what made it invisible. Measured under
   a second source: **4 where the answer is 1**. Now `count(DISTINCT p.partner_moiety)` — a no-op against current
   data, and what keeps the measured `sum(pair_count) = 21,664` partition true when a second authority lands. The
   test drops the source `CHECK` inside the test transaction (the `conn` fixture rolls back) to reach the shape,
   rather than waiting for a future migration to discover it.
3. **`question_uuid` was an unindexed foreign key on both curated tables.** Postgres indexes the *referenced*
   side of an FK automatically and the *referencing* side never, and this column has two per-ingest readers: the
   retention guard's `NOT EXISTS` runs once per gap kind (fourteen a run), and the `ON DELETE CASCADE` must find
   the rows before the append-only trigger can refuse the delete. `question_source_check_by_question` (`db/007`)
   exists for exactly this. Added `curated_interaction_by_question` and `curated_condition_by_question`, each
   asserted by name — nothing but the planner reads them, so they look unused to a catalog sweep.

**`db/029` was therefore edited in place a SECOND time, and any database that already applied the earlier
version must be rebuilt.** `db.apply_migrations` refuses a file whose checksum changed after it was applied
(`RuntimeError: migration ... changed after it was applied`) — so `drugref_5c1` and any dev database carrying
the previous `db/029` need `DROP SCHEMA drugref CASCADE` and a re-apply. The test suite is unaffected: its
`_migrated` fixture migrates a fresh database every session (#153), which is also why all three defects above
were reachable by test at all.

**POST-MERGE RE-MEASUREMENT (2026-08-08, `drugref_5c1m`) — because every figure above was measured on a schema
that the review rounds then edited twice, and the MERGED `db/029` had never been run end to end.** The next
session found `drugref_5c1`'s ledger recording the pre-merge checksum where the merged file hashes to something
else — the drift the paragraph above predicted, sitting in the database the Dev DSN bullet pointed readers at.
**Both checksums are quoted in full, once, in § "How to run / test"** (at the twelve hex characters
`db.apply_migrations` itself prints, so the documented value can be compared to its error text as a string
rather than eyeballed). Rebuilt
from scratch on the merged file: chain wall-clock **144 s**, against the **127.5 s** above.

**That +13% is NOT explained here.** Same five releases, same order, same machine — and no control was taken: no
repeat run on `drugref_5c1m` for the run-to-run spread, no per-leg breakdown, nothing separating cache warmth
from real cost in a file that added an FK lookup and two indexes to the write path. An earlier draft of this
paragraph attributed it to "a warmer machine" and told the reader to treat both as "~2.5 min, not a regression";
that was reasoning presented as measurement, which the review of PR
[#78](https://github.com/cairn-ehr/drugref/pull/78) flagged and this round removed. Filed as
[#81](https://github.com/cairn-ehr/drugref/issues/81) with the three measurements that would settle it. This
section demands "three controls, not reasoning" of a view twenty lines below; it owes its own timings the same
standard.

**WHAT REPRODUCED, AND WHAT WAS NOT RE-RUN — the distinction matters, because "every figure above" was too
wide.** Reproduced **EXACTLY**: every count in the measurement paragraph above (listed there once, deliberately
not restated here) and all four ingest summaries (635 contraindications, 168 also-contraindicated pairs, 422
broadened, 8,163 components not in registry). **NOT re-measured on `drugref_5c1m`:** the five `EXPLAIN ANALYZE`
timings below, `gap_uncurated_interaction_rule`'s ≈2.7 s among them — and the suite figure, which is a property
of the repo rather than of any database (936 at the measurement above, **943** by the end of 5c.1's two review
rounds, higher since — the current number lives in § "How to run / test" below, and nowhere else). An operator told
this database holds *every* figure would query it for the 2.7 s or the 936 and conclude the schema had drifted
again.

**All four review fixes verified in the live catalog — three by inspection, `pair_count` by the only check that
can tell the two definitions apart.** `curated_interaction_relationship` is an **FK into `ci_axis`** (no
hardcoded CHECK) · `COMMENT ON TABLE` carries **635/595 and no `739`**, and is now pinned by
`tests/test_curated_interaction_comment.py` — the reason this round had to read it by hand is that nothing tested
it, and the next round will not have to · `curated_interaction_by_question` /
`curated_condition_by_question` both exist.

**`pair_count` needed `pg_get_viewdef`, because the row counts CANNOT distinguish the fixed view from the broken
one.** `max`/`sum`/`count` are **244 / 21,664 / 595** on *both* databases — identical, exactly as the finding
predicted, since `class_contraindication_source` admits `MED-RT` alone today. Which means an identical reading is
also precisely what an ABSENT fix produces, so on its own it is evidence of nothing: an earlier draft offered it
as the confirmation, and the review of PR #78 caught that. The discriminating check, run on both databases:
`pg_get_viewdef('drugref.gap_uncurated_interaction_rule'::regclass, true)` yields `count(DISTINCT
p.partner_moiety) AS pair_count` on `drugref_5c1m` and `count(*) AS pair_count` on `drugref_5c1`. **That is the
control, and the reason `drugref_5c1` is kept rather than dropped.** The fix is **LATENT, not cosmetic** — the
divergence arrives with the second authority. **Do not read the equality as evidence the fix was unnecessary.**

**`EXPLAIN ANALYZE` on all five new/touched views** — `curated_ddi_pair` (filtered on a subject that actually
carries a rule, per the brief's own warning against inventing a literal) **2.5 ms** · `curated_condition_ruling`
(filtered) **0.09 ms** · `gap_uncurated_condition_contradiction` **15.3 ms** · `curated_target_unresolved`
**0.10 ms** · `gap_uncurated_interaction_rule` **≈2.7 s** — three orders of magnitude above every other view here,
and the one db/024's own precedent says to check rather than reason about.

**Checked against db/024's shape, and it is NOT that shape.** `gap_uncurated_interaction_rule` names
`ddi_candidate_pair` exactly **once** (not correlated, not repeated inside a `NOT EXISTS`); the `NOT EXISTS`
against `curated_interaction` is a cheap indexed anti-join over an empty table. Three controls, not reasoning:
(1) `EXPLAIN ANALYZE SELECT count(*) FROM drugref.ddi_candidate_pair` — none of this slice's SQL involved — costs
**2.68 s**, statistically identical, so the cost is 100% inherited from the pre-existing view. (2) Raising
`work_mem` from the default to 600 MB removes the ~384 MB disk spill inside `ddi_candidate_pair`'s own `Sort` but
only drops the time to 2.47 s — genuine CPU cost (a ~3.78M-row intermediate before the DAG-scoped merge with
`subtree`), not a tunable spill artifact. (3) The recursive CTE appears once in the plan. **Why it's new:** every
previously published `ddi_candidate_pair` figure (2.876 ms, 3.1 ms — PROJECT-NOTES, #37) is for the *filtered*
lookup; every other view that reads the class DAG operates at the class grain via `ci_class_subtree`, never
through a full unfiltered scan of `ddi_candidate_pair`. This gap view is the first consumer to do that, and the
access pattern was simply never measured before. **Not fixed here**: the fix belongs inside
`ddi_candidate_pair`'s own definition (a prior slice's hot path whose row count must not move), and this project
has already measured and rejected building a second, differently-scoped implementation of the class DAG walk
(the "TWO WALKS DOWN `class_parent`" finding, Plan C section above) — doing that locally to dodge this view's cost
would repeat exactly that mistake. Filed as
[#75](https://github.com/cairn-ehr/drugref/issues/75).

**Traps a future change can still break.**
- **The gap views test for a LIVE row of any ruling; the read views test for a live ASSERTING row — and the two
  predicates are not interchangeable.** `curated_ddi_pair`/`curated_condition_ruling` require `applies` /
  `ruling <> 'spurious'`, because a NULL severity beside a real candidate reads as "reviewed and harmless."
  `gap_uncurated_interaction_rule`/`gap_uncurated_condition_contradiction` test only for the absence of *any* live
  row, because a `spurious` ruling or `applies = false` still means a curator looked and must leave the worklist.
  Unifying the two predicates breaks whichever end it is collapsed toward — the same `_current`-vs-`_live` lesson
  `db/027` learned on `class_expansion_policy`, now on a second subsystem.
- **The retention guard in `questions.register_from_gaps` now covers FIVE tables**, not three: `question_state`,
  `question_source_check`, `question_evidence` (Plan A), plus `curated_interaction` and `curated_condition`
  (this slice). Both new tables reference `open_question` with `ON DELETE CASCADE`, and `register_from_gaps`
  deletes a question whose gap has closed — but only when nothing cites it. Dropping either curated table from
  the guard's `NOT EXISTS` list means the first curated row on a gap that later closes hits the append-only
  trigger on `DELETE FROM open_question` and **aborts the whole ingest**, not just that one row.
- **Curated rows reference their candidate by natural key, never by foreign key**, because both candidate
  families are rebuildable projections and an FK would either block a per-source rebuild or cascade curator
  judgement away with it. `curated_target_unresolved` is the *only* thing that reports an orphaned reference —
  modelled on `expansion_policy_unresolved`, deliberately not a gap kind (an upstream-change signal for an
  operator, not a clinical question for a curator). It has no other reader; nothing else needs to know.
- **`curated_condition`'s key deliberately omits `relationship` while `curated_interaction`'s includes it.** Not
  an oversight, not a missed normalisation — the object class fixes the axis on the interaction side (an MoA
  class only ever takes `CI_MoA`) so mirroring the candidate key there costs nothing, while the condition side has
  no such fixed axis: the same pair can be indicated and contraindicated at once. "Make the keys match" is the
  wrong instinct here; see the decision record for the full argument.
- **`ROADMAP.md`/`PROJECT-NOTES.md`'s "signed overlay" wording is corrected to "signable"** (§ Architecture in
  one breath, below) — this round also caught and fixed one instance ef16b60 missed
  (`ROADMAP.md`'s Slice 5 intro) and one in the public docs site (`decisions/hybrid-store.md`'s title and body).
  **DDInter is CC BY-NC-SA and stays off the bundled ladder permanently** (ef16b60; unchanged by this round).

## The gates-that-do-not-fire round (issues 74, 66, 76) — 2026-08-08, no migration

Three issues with one shape: **a check that exists and never fires.** A lint rule never selected, a test that
could not fail, and a detector nothing called. No schema change, no migration — `db/029` is merged and frozen.
Suite **943 → 956**.

### Issue 74 — the live-key index tests could not fail

Eight tables carry a single-live natural-key partial index (**seven** when this round ran; `db/030`'s `signing_key`
is the eighth, and the catalog-derived guard below picked it up the day that migration landed). The tests
protecting them asserted the property
in **three different strengths**: 5c.1's two checked existence + partial + non-unique + column list, the
accumulation suite's four parametrized ones checked existence + the `WHERE` substring, and
`class_expansion_policy_live_key` — the one the parametrized test never covered, because `db/027` added it four
migrations after Plan C's four — **counted the index by name and nothing else**.

**Measured, not reasoned**: with the index rebuilt as `CREATE UNIQUE INDEX … WHERE superseded_by IS NULL`, the
old accumulation-style assertion (`indexdef LIKE '%superseded_by IS NULL%'`) returns **true**, and the old
expansion-policy-style assertion (`count(*) = 1`) returns **true**. Five of the seven tests passed the mutation
that **forbids every correction the overlay exists to make** — a correction is briefly two live rows on one
natural key, and a partial index cannot be `DEFERRABLE`, so `UNIQUE` is enforced at statement time.

Fixed by moving all three properties plus the column list into **one** `assert_live_key_index` fixture in
`conftest.py` (shared via conftest, not cross-file import — the precedent commit `6621382` set), used by all
seven call sites. **Consolidating created a new single point of failure**, so the guard got a guard:
`tests/test_live_key_index_guard.py` mutates the real index inside the test transaction (Postgres DDL is
transactional; the `conn` fixture rolls back) and asserts the fixture rejects each of missing / non-partial /
UNIQUE / narrowed-columns, plus a control that it accepts the real index. **One test per property**, per the
standing rule 5c.1's PR review produced.

### Issue 66 — the lint gate ran nowhere

The issue said "ruff runs with default rules, so E501 is never checked". True, and **two things it did not say
were worse**: `ruff` was **not a project dependency at all** (`uv run ruff` fell through to a pyenv shim at
0.11.0, so the linter's version was whatever the developer happened to have), and **CI never ran ruff** — the
only workflow job was pytest. There was no lint gate to weaken.

**The measurement corrected the issue's premise.** "50+ lines exceed the ~88-column convention every file is
written to" is right for `src/` and wrong overall:

| bound | `src/` | `tests/` |
|---|---|---|
| 88 | **52** | **324** |
| 100 | 0 | 41 |
| 110 | 0 | 9 |
| 120 | 0 | 0 |

`src/` genuinely is written to 88; `tests/` is written to ~120 and never was 88. So: `[tool.ruff]` with
`line-length = 88` and `select = ["E", "F", "W"]`, `src/`'s 52 lines reflowed, ruff pinned into the dev group,
a `lint` job added to CI, and `tests/**` carved out of E501 via `per-file-ignores` with the debt filed as
**[#79](https://github.com/cairn-ehr/drugref/issues/79)** and a comment in `pyproject.toml` saying to delete the
block when 79 closes.

**`extend-exclude = ["downloads", "docs-site/site"]` is BELT-AND-BRACES, and this entry originally had the
causation backwards.** It claimed the exclusion is what stops `ruff check .` hanging on the GSRS dump — which is
why every instruction in this repo used to say `ruff check src tests`. **The review of PR #80 measured it and the
claim does not reproduce**: with `extend-exclude` emptied, `ruff check .` still completes in **0.18 s** over a
614 MB `downloads/`. Two things make it safe, neither of them this setting — ruff honours `.gitignore` and
`downloads/` is ignored (`.gitignore:7`, since 2026-07-24), and ruff only ever opens `.py`/`.pyi`, so a data blob
costs nothing even when gitignore is bypassed. The setting earns its place only for the day one of those paths
stops being ignored; `docs-site/site` is the one that would bite (bypassing gitignore surfaces 662 E501s from it).
**Note the shape of the error**: a true statement ("the bare command is now safe") was given a false cause, and
the false cause is what a later contributor would act on.

Also corrected there: the dump is **one** artefact, not two — 321,487,817 bytes gzip → ~2.05 GB, exactly as
§ "How to run / test" states it. An earlier draft read that as "a 2.05 GB dump and a 321 MB gzip".

**TWO TRAPS THIS ROUND WALKED INTO, both worth the next reader's attention:**

1. **The `[tool.ruff]` header was missing from the first draft**, so `line-length` and `extend-exclude` sat
   inside `[tool.pytest.ini_options]`. **Nothing failed** — 88 is ruff's own default, so the lint run looked
   correct — and the only symptom was `PytestConfigWarning: Unknown config option: line-length` buried in test
   output. Now a standing rule above. Verified afterwards with `ruff check --show-settings`
   (`linter.line_length = 88`, `file_resolver.extend_exclude = ["downloads", "docs-site/site"]`) and a positive
   control: a deliberately 93-character file in `src/` **does** fail, and a 119-character line in `tests/` does
   not.
2. **An automated reflow destroyed a dataclass body.** The first script fell back to a bare-indent prefix when a
   line was not a comment, which makes a run of same-indent CODE look like a prose paragraph; it rewrapped
   `medrt.py`'s `MedrtSummary` fields into an unparseable blob. Caught by an IDE syntax diagnostic, then by
   `ast.parse` over every touched file. **Three files were reverted and redone by hand**, and the script was
   narrowed to comment blocks only.

**The reflow is provably content-preserving — FOR STRING CONSTANTS, which is not the same as for comments.**
Every NON-DOCSTRING string constant was compared between `HEAD` and the working tree via `ast.parse` across all
16 touched files — Python folds implicit concatenation at parse time, so splitting `"AAA BBB"` into `"AAA "
"BBB"` is invisible while a lost or doubled space is not. **All 16 identical** (`cli.py` 119 strings,
`questions.py` 117, `cli_policy.py` 92, …). Do this check after any line-wrapping pass over SQL string literals;
there were nine of them here.

**The review of PR #80 then found what that check by construction could not see**, and it is worth stating
because the phrase "provably content-preserving" invites over-reading:

- **One comment lost a word.** `medrt.py`'s `inactive_concepts` counter went from `# right CTY, but upstream no
  longer marks it active` to the same line without `but` — the line was 89 characters, so the script dropped a
  word rather than the alignment padding, and the two sibling counters beside it still read "but". Restored by
  trimming the padding. A word-bag diff over comments (via `tokenize`, so trailing comments count) is the check
  that catches this; the string-constant check cannot.
- **29 of `mesh_rel_run.py`'s 77 indented continuation lines were flattened**, inconsistently and within single
  blocks — step 7 ended up with three flat paragraphs and one still indented, which reads as though the indented
  one were a deliberate sub-point. No words moved, so every automated check passed. Restored, then re-verified
  word-identical to `main`.

**Standing rule: a reflow needs TWO checks, not one** — `ast.parse` over string constants for content, and a
comment word-bag plus an indentation count for structure. Neither sees what the other does.

### Issue 76 — `curated_target_unresolved` had no consumer

`db/029` section 5 shipped the orphan detector — live curated rows whose candidate is no longer projected after
a per-source rebuild — and **nothing read it**. The second instance of the same mistake; the first
(`expansion_policy_unresolved`, db/010) is recorded in `interactions.unresolved_expansion_policy`'s own
docstring as "precisely the failure mode it was written to catch". Now a standing rule above.

`curation.unresolved_targets(conn) -> list[UnresolvedTarget]` is the read, and `drugref status` grew a **third
block** that calls it. Two design points a later reader will otherwise re-litigate:

- **The read lives in `curation.py`, not in `cli.py` — for OWNERSHIP, not for `pg_rewrite`.** The original
  wording here (and in `cli.py`'s own docstring) said the `pg_rewrite` argument "applies in full" to the third
  block. It does not, and the review of PR #80 was right to press it: `curation.unresolved_targets` is *also* a
  SELECT embedded in Python, and moving it out of `cli.py` does not make it visible to `pg_rewrite` — nothing can.
  What the placement actually buys is that the read sits beside the curated write path it belongs to, exactly as
  `unresolved_expansion_policy` sits in `interactions.py`, and that a grep test can then hold the line. Keep the
  rule; state the real reason for it.
- **`drugref status`, not an ingest summary**, which is what issue 76 itself proposed. `curated_target_unresolved`
  has **no `source` column** — it compares curated rows against three projections at once — so unlike its
  expansion-policy sibling it cannot be scoped per-run, and `db/029` is merged and frozen, so adding one would
  need a new migration. That makes it a whole-database question.

`UnresolvedTarget` **was** built positionally from the SELECT, pinned by one test asserting all six fields
against real SQL. **The review of PR #80 replaced testing-for with cannot-happen**: a single
`_UNRESOLVED_COLUMNS` tuple now generates the SELECT *and* binds the record by keyword, so the two hand-maintained
lists that sat a few lines apart are one, and `zip(..., strict=True)` turns a gained or lost column into a
`ValueError` instead of a mis-populated record. Worth keeping the arithmetic that motivated it: four text columns
and two uuid ones admit **48 type-compatible orderings**, exactly one correct, and every wrong one is well-typed.

Note what was NOT the risk, because the PR description got this wrong and a later reader will too: the SELECT
names its columns explicitly, and `CREATE OR REPLACE VIEW` cannot reorder or rename existing columns anyway, so
**a view change could never have silently reordered the result**. The exposure was entirely inside `curation.py`.

Confirmed end to end on `drugref_5c1m` — `drugref status` prints `unresolved curated targets: none` alongside the
five loaded releases. A database predating db/029 now raises a `RuntimeError` naming `drugref migrate` rather than
a raw psycopg `UndefinedTable` traceback arriving after two blocks of real answers.

`cli.py` is now **508 lines — OVER CLAUDE.md's ~500 cap**, having been 479 when this round first flagged it as
"close enough that the next handler should split". The review's fixes (the `UndefinedTable` re-raise, the docstring
correcting the `pg_rewrite` claim) pushed it past. **Splitting it is the next change to that file, before any new
handler** — the natural seam is the four `_handle_*` entry points, which already take a connection and are
deliberately thin, versus the DB-free argument layer above them. Filed as debt here rather than done in a review
round, because moving 500 lines while fixing gates would have made both unreviewable.

### What the review of PR #80 found — three gates this round ADDED that did not fire

The round's own thesis, one level up. All three confirmed by mutation against the real database, and all three
now verified dead the same way.

1. **`test_a_superseded_judgement_is_not_an_orphan` could not fail.** It recorded a judgement, corrected it, and
   asserted the result was empty — but never deleted the candidate, so *both* rows resolved through the view's
   `NOT EXISTS` and the empty result was over-determined. Removing `WHERE c.superseded_by IS NULL` from **both**
   arms of db/029's view left the whole suite green. Its own failure message admitted it ("the candidate is still
   projected, so neither row is an orphan"). Now it orphans the candidate and asserts exactly one row, carrying
   the **correction's** `reviewed_against` rather than the predecessor's.
2. **CI's `Confirm nothing was skipped` step could not fail on a failing pytest.** `pytest … | tee out.txt && !
   grep -q skipped out.txt` runs under GitHub's default `bash -e`, which has **no `pipefail`**, so the pipeline's
   status is `tee`'s — always 0 — and only the grep decided the step. A run with 5 failures and 0 skips passed.
   This is the second pytest run against a service container the first run has already written to, so it is
   precisely where a state-dependent failure would first appear. Redirect, don't pipe. (The grep was also
   case-sensitive against `-rs`'s `SKIPPED` lines; it is anchored on `[0-9]+ skipped` now.)
3. **The "no SQL in `cli.py`" guard was being weakened by this round's own lint rule.** It matched
   `f"FROM drugref.{table}"` against raw source, so it was blind to a SELECT split across two lines — and
   **E501 at 88 columns is what forces long SQL to wrap**; this branch splits SQL literals in eleven places. Also
   blind to `INSERT`, `UPDATE`, `JOIN` and a double space. A Python-embedded *writer* to an append-only curated
   table is strictly worse than a reader, and neither the guard nor `pg_rewrite` could see one. Rewritten over
   `ast.parse`d string constants (which fold implicit concatenation, killing all seven evasions at once) and
   extended to **`cli_policy.py`**, which the module docstring's rule is actually about and which nothing scanned.

**Two more surviving mutants**, both now dead: the view's `cc.relationship = c.relationship` predicate could be
replaced by `true` (both orphan tests deleted the candidate table *wholesale*, so only the all-or-nothing case was
exercised — a MED-RT **re-key** is the realistic orphan and now has its own test), and the UNION's second arm had
no field-level pin, so swapping `reviewed_by`/`reviewed_against` there survived while arm 1's assertion stayed
green. **Standing rule: a UNION's arms are two independent column lists. Pin each one.**

Two gates that never fired anywhere are also closed. The seven live-key tables were **three hand-maintained
literal lists across three files**, with "seven" appearing in prose four times and asserted nowhere — an eighth
table shipping a `*_single_live` trigger with a UNIQUE index, or none, was invisible. They are now **derived from
`pg_trigger.tgargs`**, which is the trigger's own natural key, so the fixture asserts the real invariant ("the
index matches what the trigger asks") rather than a literal someone typed; verified by building a synthetic
eighth table in a transaction and watching it be discovered and rejected. And `conftest`'s CI hard-fail branch —
the one thing standing between this suite and a vacuous green — **had never been observed firing**, because the
DSN is set both locally and in CI. It is now a pure `dsn_verdict(dsn, in_ci)` predicate with
`tests/test_dsn_verdict.py` driving all three verdicts DB-free, and it keys on the **presence** of `CI` rather
than its truthiness (some runners export `CI=""`, which the old `os.environ.get("CI")` read as falsy).

Suite **956 → 969**. Orphan exit-code channel deferred to
[#82](https://github.com/cairn-ehr/drugref/issues/82) — `drugref status` still `return 0`s on an orphan, so the
rebuild script that caused it cannot gate on it; that is a CLI-contract decision, not a cleanup.

## Slice 5c.4 — signing the curated overlay (`db/030`, measured 2026-08-10 on `drugref_5c4`)

Spec: [slice-5c.4 signing](superpowers/specs/2026-08-09-drugref-slice-5c4-signing-design.md). Published record:
[signing the curated overlay](https://docs.drugref.org/decisions/signing-the-curated-overlay/). Suite **969 → 1297**
(1260 before the five-reviewer round below).

**⇒ THE FIVE-REVIEWER ROUND (PR [#84](https://github.com/cairn-ehr/drugref/pull/84)) FOUND FOUR THINGS THE FOUR
EARLIER ROUNDS DID NOT, and two of them were MEASURED rather than argued.** Read this block before trusting any
"already reviewed" claim about this slice.

1. **THE RELEASE LAYER'S ED25519 CHECK HAD NO NEGATIVE TEST.** Replacing `_verify_manifest_signature`'s
   `signature_ok = key is not None and signing.verify(...)` with `signature_ok = key is not None` — deleting the
   cryptography from the release layer outright — left the suite **green at 1260 passed**. The row layer had
   `test_a_forged_signature_reports_bad_signature`; the release layer's only BAD_SIGNATURE mentions called
   `_worst_verdict` directly or hand-built a `ManifestVerdict`, so the production call site was never driven.
   Closed by `test_a_manifest_signed_by_a_different_key_reports_bad_signature` and
   `test_a_manifest_body_tampered_after_signing_reports_bad_signature`, **both confirmed to fail under that exact
   mutation**.
2. **A `compromised` REVOCATION WAS UNDOABLE BY ONE ORDINARY COMMAND.** `keys.key_status` and
   `curated_signature_status` both resolved a key's status from the LIVE ROW, and `keys.revoke` refuses no
   transition — so `drugref keys revoke --status active` on a compromised key returned every signature it ever
   made, INCLUDING the thief's, to `valid`/`signed`. Blanket revocation is the design's only answer to a stolen
   key, and it was reversible by the same command that applied it. **db/030 section 3's own comment justified the
   whole insert-then-supersede shape on the grounds that the status history is readable — and NOTHING read it.**
   Both halves now read the whole history; only `invalidates_all_signatures` is permanent, so `rotated`/`retired`
   stay correctable. Distinct from [#85](https://github.com/cairn-ehr/drugref/issues/85), which a floor on
   `signing_key_status_kind` would close and this needed no raw SQL to reach.
3. **A PLANTED `payload_context` DENIED VERIFICATION PERMANENTLY.** `verify_target` subscripted
   `signing.FIELD_LISTS` with the value off the signature row, so one INSERT (`bogus/v9`, or another kind's
   context) raised `KeyError`/`UndefinedColumn` — neither a `RuntimeError`, so `cli.main` printed a traceback —
   and `assertion_signature` being insert-only, the row could never be removed. `signing.entry_context_is_
   reproducible` existed for exactly this and had been wired into the RELEASE path only. Now
   `signing.context_is_usable_for` gates both, and an unusable context is a **verdict** (BAD_SIGNATURE), so the
   honest signatures on the same row still report VALID.
4. **`release_manifest_entry` HAD NO APPEND-ONLY FLOOR TEST.** Removing its trigger left the suite green;
   `DELETE FROM release_manifest_entry` is the most direct way to erase a `dropped` finding. Five tests now fail
   without it. Spec §12 item 10 named all three insert-only tables; only two were covered.

**Also closed in that round:** `drugref verify` exited **0** on `unknown_key` — the CHEAPER forgery (an attacker's
own keypair) — while failing only on `bad_signature`, the harder one; `generate_keypair` returned an unpackable
`tuple[bytes, bytes]`, so a transposed unpack wrote the PRIVATE key into `signing_key.public_key` (32 bytes either
way, on a table the floor forbids DELETE and UPDATE on) — it is now `signing.Keypair`, which raises `TypeError` on
unpacking; `ManifestVerdict`'s three finding lists were MUTABLE inside a `frozen=True` dataclass, so
`verdict.dropped.clear()` flipped `is_intact`; `_CURATED_KINDS`' alarm fired on editing the Python constant and
never on the CATALOG gaining a curated kind; `upstream_releases`' only coverage was `assert isinstance(x, list)`
(true for `[]`, which is what it always got) riding on ambient rows another test file left behind; and four
verification-core paths raised `ValueError`/`KeyError` outside `cli.main`'s catch, now all `signing.SigningError`.
**`signature_backdated` had no caller at all** and is now `drugref status`' fourth block.

**The published canonical-format reference still specified `$`** — the regex this branch had already fixed to `\Z`
because `$` also matches before a trailing newline, which is the context-line injection the validator exists to
stop. It sat inside the comment that bills itself as "reimplementable from this comment alone", so a third-party
reimplementation would have inherited the exact defect. **`db/030` and the canonical payload format are otherwise
UNCHANGED; no committed vector moved** (`make_signing_vectors` reproduces `signing_vectors.json` byte for byte).

**RULE 4 BREACHED AND LODGED, NOT HIDDEN**: `signing.py` 480 → **582** and `release_verification.py` 467 → **532**
crossed the ~500-line guideline in this wave — almost entirely the mandatory prose documenting the four defects
above. Splitting the most security-critical pure module inside the same PR that changed how verdicts are reached
would have made the diff unreviewable as a set of fixes, so it is
[#89](https://github.com/cairn-ehr/drugref/issues/89), with the natural seam named there.

**HOT PATH RE-MEASURED after the view change**, because the compromise fix adds a `NOT EXISTS` to
`curated_signature_status`: on a `TEMPLATE drugref_5c4` clone, old view **1.337–1.371 ms**, new view
**1.309–1.455 ms** — no regression, consistent with the ~1.4 ms below.

**Two layers, one payload format, one key registry.** Curator-held Ed25519 keys sign one curated row's canonical
payload (`assertion_signature`); an institutional key signs a per-release **content manifest** enumerating every
live curated assertion (`release_manifest` + `release_manifest_entry`). Signatures are **detached rows, never a
column** — which is what lets a row be signed at any later time and lets a second reviewer counter-sign.
`cli.py` 508 → 347 lines, split into `cli.py` + `cli_chain.py` (the pure, DB-free argument layer), then
`cli_signing.py` + `cli_signing_release.py`.

**MEASURED on a fresh `drugref_5c4`**, built from the real releases (UNII 26Feb2026 → MED-RT 2026.07.06 → MeSH 2026
→ MeSH-relations 2026.07.06 → GSRS 2026-02-26). **Every count that must not move held exactly** —
`ddi_candidate_pair` **21,664** · `substance_moiety` **19,438** · `open_question` **21,842** ·
`gap_uncurated_interaction_rule` **595** · `gap_uncurated_condition_contradiction` **168**. This slice adds no
projection and no gap kind, so none of them had licence to move; every ingest summary also reproduced 5c.1's.
**ALL FIVE WERE TAKEN BEFORE THE END-TO-END SIGNING EXERCISE**, which afterwards left two curated rows in that
database — so `drugref_5c4` READS 593 for `gap_uncurated_interaction_rule` TODAY, not 595, and the qualifier
belongs here at the claim rather than only in § "How to run / test"'s Dev DSN bullet. Re-measure on a fresh
build. (No line distance is given: the two earlier drafts of this pointer both stated one, and both rotted.)

**Chain wall-clock 132.96 s, and this is [#81](https://github.com/cairn-ehr/drugref/issues/81)'s per-leg
breakdown** — the thing that issue has been waiting for, against 127.5 s (5c.1) and 144 s (post-merge):

| leg | wall-clock | share |
|---|---|---|
| `unii` | 7.17 s | 5.4% |
| `medrt` | 9.78 s | 7.4% |
| `mesh` | 41.78 s | 31.4% |
| `mesh-relations` | 58.91 s | 44.3% |
| `gsrs` | 15.02 s | 11.3% |
| startup + input resolution | 0.28 s | 0.2% |

**The two MeSH legs are 75.7% of the run** — which CONFIRMS the long-standing "the MeSH-keyed leg is the slowest"
note in § issues 7/29 and locates the cost precisely for the first time. GSRS costs **15 s**, not the "~23 s" the
run-instructions block estimates. Nothing here explains the 127.5 → 144 → 133 spread, which stays uncontrolled
and machine-level; **#81 should be read as answered on the breakdown and still open on the variance**, if it is
kept open at all.

**Hot path re-measured**, against 5c.1's recorded 2.5 ms: filtered `curated_ddi_pair` runs **~1.32 ms** with an
empty overlay (matching task 9) and **~1.42 ms** with a populated, signed overlay where the new LEFT JOIN
actually executes and returns 9 rows. The signature join costs **~0.1 ms**. No regression.

**Exercised end to end on that database** — key generate → register → sign a real judgement (cyclosporine ×
`Immunologic Adjuvants [MoA]`, `CI_MoA`, the 9-pair gap row) → verify (`valid`) → publish → verify release
(`intact`) → revoke `compromised` → verify (`key_revoked_compromised`, **and all 9 rows still served**, labelled
`signed_by_revoked_key`). Also confirmed live: a second key counter-signing restores `signed` (one good
signature outweighs one revoked); a `rotated` key's earlier signature stays `valid` (time-scoped, unlike
blanket); adding an uncurated row to a published release is caught as `added` with `signature=valid intact=False`
and exit 1 — **authenticity and integrity are separate answers, and the CLI reports them separately**.

**Traps a future change can break.**
- **The frozen field lists invert this project's own standing rule ON PURPOSE.** Everywhere else a column list is
  derived so it cannot drift; `signing.FIELD_LISTS` is written down, because a signature must verify against the
  payload that *was* signed. Deriving it means the payload silently changes the day the table gains a column,
  invalidating every historical signature. A reviewer who "fixes" this to match the house style breaks every
  signature ever made. The catalog-drift alarm is the guard: it fails when a frozen list and the live table
  disagree, so the mismatch is *reported* rather than silently absorbed.
- **Verification must reconstruct the PAST, not describe the present.** `payload_context` and `algorithm` are
  read back from the recorded signature row, never re-derived from `signature_target_kind`. This was found and
  fixed TWICE, independently — in `signatures.py` (task 7) and then again in `releases.py` (task 8), the second
  time *after* the first was known. Re-deriving passes every test until a `/v2` context or a second algorithm
  exists, at which point every historical `/v1` signature reports `bad_signature`. There is a standing rule for
  this now.
- **`is_revocation` is what makes `status_from` an END boundary**, and dropping it is nearly invisible. Only a
  signature made at or after a *revoking* status's `status_from` is expired; an `active` key's `status_from` is
  its registration time, so treating it as a boundary would expire every signature ever made. Note the covering
  test is narrow: `test_a_signed_curated_row_reads_signed` does NOT pin it (its fixed `SIGNED_AT` predates the
  key's `status_from`, masking the comparison) — only
  `test_one_good_signature_outweighs_one_revoked_one`, which signs LATER, catches its removal. **That one test
  was itself a dated time bomb that failed OPEN** (final review): the key it compares against registered at the
  DATABASE's `now()` while the signature sat at the fixed literal `2026-12-01`, so on and after that date the
  comparison flips and the mutation survives with the suite green. Measured both ways. **Standing rule, second
  instance in this same file: when a test compares two instants, BOTH must be absolute** — moving the literal
  alone does not fix it. `test_the_sql_filter_and_signing_verdict_agree` is now a second, independent guard,
  driving `db/030`'s SQL re-typing and `signing.verdict` over the same nine inputs (Postgres cannot call Python,
  so the duplication is unavoidable — what was missing was anything pinning the two together).
- **The read views join signatures with a LEFT join, and INNER would be a silent recall cut.** An unsigned
  curated row must still be served, labelled `unsigned`. Flipping either join to INNER fails exactly the
  unsigned-row tests and nothing else — **fewer rows is the harm direction for a contraindication**, and a
  key-management event must never be able to cause it.
- **`signed` ≠ verified, and the column cannot ever mean that.** Postgres cannot check Ed25519, so
  `signature_status` reports registry-level facts only. **No verification result is ever cached in a column** — a
  stored "verified" flag is a claim nothing re-checks, which is the failure mode the slice exists to remove.
- **The payload is rebuilt PER SIGNATURE, not once per target.** Two signatures on one row can legitimately carry
  different `signed_at` and different signer fingerprints, both of which are *inside* the signed payload.
  Hoisting the rebuild out of the loop is an obvious-looking optimisation that silently makes the second
  signature unverifiable; two tests guard it, and hoisting even the shared attestation fields trips three more.
- **An empty manifest is a statement, not a wildcard.** Verifying a database that holds curated rows against a
  manifest over zero rows must FAIL with `added`. This is the vacuous-pass shape this project keeps rediscovering,
  and it has its own test in both directions.
- **`row_count_ok` / `manifest_digest_ok` answer manifest SELF-consistency, not live drift.** Both columns are
  writer-asserted, and the verifier recomputes them from `release_manifest_entry` — so a row added to the live
  overlay leaves `row_count_ok=True` while `added` is non-empty, which is correct and looks wrong. Live drift is
  reported by `dropped`/`added`/`altered` alone.
- **Manifest entries key on `natural_key`, never `target_id`.** A `target_id` is a DB-local IDENTITY value, so a
  node that *rebuilt* rather than restored gets different ones and would report 100% churn against a manifest
  whose signed payload is byte-identical. Correction-vs-alteration is decided by walking the supersession chain
  with the digest comparison FIRST, never by comparing ids.
- **WHICH COLUMNS render a `natural_key` is FROZEN in `signing.NATURAL_KEY_COLUMNS`, not read from
  `pg_trigger`** (final review, C1). This is the SECOND place the house derive-from-the-catalog rule is
  deliberately inverted, and it is much easier to miss than the field lists: a natural key looks like
  bookkeeping, but `release_manifest_entry.natural_key` is a *rendered string* recorded at publish time, a signed
  member of the entry group, AND the key verification pairs on. Deriving it from `pg_trigger.tgargs` (as
  `releases._natural_key_columns` did) compares a past recording against today's schema — widen a curated table's
  single-live trigger by one column, the additive migration `db/029` itself contemplates, and every live key
  re-renders, none pairs, and an untouched database reports 100% churn. `enumerate_live` selects the frozen list
  by the CURRENT context when publishing; `verify_release` passes the contexts read back off the manifest's own
  entries. The alarm the rule exists for is rebuilt in `test_signing_payload_coverage.py`, exactly as it is for
  `FIELD_LISTS`.
- **A MANIFEST ENTRY'S `payload_context` IS UNCONSTRAINED INPUT, and the verifier must never subscript a frozen
  dict with it.** `release_manifest_entry.payload_context` carries a regex CHECK and, deliberately, NO foreign
  key, so `'bogus/v9'` — or a real context belonging to the OTHER target kind — is one INSERT away. The first
  version of the C1 fix above raised `KeyError` on both, and `KeyError` is not a `RuntimeError`, so `cli.main`
  does not catch it and `drugref verify --release` printed a raw traceback: a REGRESSION, since the code C1
  replaced reported drop+add. `signing.entry_context_is_reproducible` is the single test (containment, both the
  field list and the natural-key columns, so the cross-kind case cannot reach `UndefinedColumn` one layer over),
  and an unusable entry now FAILS TO PAIR — dropped + added, never a raise. `enumerate_live` falls back to the
  current context rather than skipping the kind, deliberately: skipping would empty the live side and silently
  stop reporting genuinely unpublished rows as `added`, and **fewer findings is the wrong direction for a
  verifier** exactly as fewer rows is for a contraindication.
- **`signatures._target_kind_catalog` and `._row_content_fields` have callers OUTSIDE `signatures.py`** despite
  their leading underscore (`releases.py`, `release_verification.py`), and both docstrings now say so. A
  near-duplicate `releases._target_table` existed for a while, justified in its own docstring on the grounds that
  `_target_kind_catalog` "is private to signatures.py" — while `releases.py` was already calling it two functions
  away. Deleted. **Fifth false WHY comment of this branch**: a comment that explains a choice by asserting
  something about another module is a comment that has to be re-checked, not trusted. **The count reached SEVEN**,
  and the last two were written by the round that fixed the first five — `_render_natural_key` called
  `curated_interaction.relationship` a "CHECK vocabulary" when it is a FOREIGN KEY into `ci_axis(relationship)`,
  whose primary key is unconstrained `text` (so a slash-bearing axis is one INSERT away, not a migration away),
  and a test claimed Postgres refuses `DROP TRIGGER` on a table with pending deferred events. **Measured false:**
  `DROP TRIGGER` succeeds; `ALTER TABLE` and `TRUNCATE` are what Postgres refuses. Writing a WHY is not the same
  as checking one, and a fix round is no safer than the code it fixes.
- **`release_manifest` is a real `signature_target_kind` row but NOT a per-row target.** Its payload is built
  from `release_manifest_entry` and derived counts, so `drugref sign`/`verify --target-kind release_manifest`
  used to die with an uncaught `psycopg.errors.UndefinedColumn: column "entry_count" does not exist` — and only
  once a real release existed to name. `cli.main` catches `RuntimeError`, not `psycopg.Error`. Both commands now
  reject the kind and point at `verify --release`.
- **`signing_key_status_kind` carries no append-only floor** — now lodged as **issue 85** (deferred, matching
  the `ci_axis` / `source_tier` precedent), so `UPDATE signing_key_status_kind SET invalidates_all_signatures =
  false WHERE status = 'compromised'` silently disarms every compromise verdict. A floor here is purely additive
  later — a trigger, not a column — which is why it did not have to land in the immutable file.
  **CORRECTED by the final whole-branch review:** this note used to read "the **two** seeded vocabulary tables",
  which names the wrong remedy. The floor belongs on `signing_key_status_kind` **alone**. Its sibling
  `signature_target_kind` is *designed* to be updated — moving a target kind to a `/v2` `payload_context` is
  precisely the migration the whole read-back mechanism exists to support (`payload_fields`' override,
  `verify_target` rebuilding each signature under its own stored context, `FIELD_LISTS` keeping every retired
  version forever, and since the final review `releases.publish` reading that column instead of a literal).
  Flooring it would forbid the one migration that machinery was built for.
- **`tests/test_cli_signing*.py` cannot really commit**, because other modules assert blanket unfiltered counts on
  shared tables. Its `_NoCommit` harness therefore fakes commit with `RELEASE SAVEPOINT`, which **cannot fire
  DEFERRED constraints** — nine deferred triggers were disabled for that file until `SET CONSTRAINTS ALL
  IMMEDIATE` was added to the fake commit, and the mode is restored in `rollback()` (not `commit()`: when
  `SET CONSTRAINTS` itself raises, the transaction is aborted and only `ROLLBACK TO SAVEPOINT` can recover).
  A commit-call spy is the only thing in the repo that detects a missing `conn.commit()`.

**What it deliberately does not do**: close [issue 2](https://github.com/cairn-ehr/drugref/issues/2) — a superuser
can still drop the append-only triggers, which is arguably *more* visible now, since that is the remaining way to
remove a signature. Also no enrolment protocol or trust root beyond "an operator with database access registered
it", no threshold/quorum interpretation of counter-signatures, and `upstream_releases` is a snapshot rather than a
constraint on what a consumer loaded.

## Slice 5c.2 — the ONC high-priority DDI floor (`db/031`–`db/034`, measured 2026-08-12)

Spec: [slice-5c.2](superpowers/specs/2026-08-11-drugref-slice-5c2-onc-ddi-floor-design.md); plan:
[2026-08-11](plans/2026-08-11-slice-5c2-onc-ddi-floor.md); published record: [the ONC high-priority
floor](https://docs.drugref.org/decisions/the-onc-high-priority-floor/). Suite **1297 → 1395**, then **1409**
after the PR-review round below. **The first slice
that writes clinical content** — and the one where every large decision was reversed at least once by a
measurement.

### ⇒ THE FINDING THAT GOVERNS EVERY FUTURE CLASS-GRAIN RULE

**A class-grain rule inherits its population from the source's class boundary, and that is only safe when the
class was defined by the same mechanism the interaction runs on.**

- **Mechanism-defined classes are clinically sound populations.** `Cytochrome P450 3A4 Inhibitors [MoA]`
  genuinely *is* the right population for an irinotecan exposure interaction: the class boundary and the
  interaction boundary are the same fact. **All four shipped entries are of this kind.**
- **Therapeutic and structural classes are not.** They are taxonomy. `Opioid Agonist [EPC]` conflates two
  distinct mechanisms — serotonergic amplification (tramadol, pethidine) and opioid-action amplification — and
  includes **loperamide**, whose dominant peripheral action makes it the exception at labelled doses.
  `Central Nervous System Stimulant [EPC]` sweeps in **caffeine**, whose risk is dose-dependent and which the
  rule has no way to qualify. Statins carry one severity across 18 members although simvastatin and lovastatin
  are markedly more CYP3A4-dependent than rosuvastatin or pravastatin.

**Seven drafted class×class entries were therefore withheld from an append-only table** and deferred to
[#94](https://github.com/cairn-ehr/drugref/issues/94), with their full encodings retrievable from commit
`389a560`. **A class-grain rule is not automatically cheaper than a moiety one** — it is only cheaper when the
class was minted by the mechanism the interaction runs on. Drafting 11 and shipping 4 is the intended outcome
of a clinical review gate, not a shortfall.

### The shape changed twice, and both reversals were measured

1. **The list was first treated as curator-ORIGINATED content** needing a `basis` column and a widened read
   path — until the schema showed 5c.1 had already keyed `class_contraindication` on `(subject, object,
   relationship, SOURCE)` and had written into `curated_interaction`'s own comment that its key omits `source`
   *"however many upstream authorities asserted it"*. **The candidate tier was built for multiple authorities;
   MED-RT was merely the only one.** So ONC enters as `source = 'ONCHIGH'` and **db/029 was not touched at
   all**. Spec §2.3 keeps the rejected shape on record for the round that has genuinely source-less content.
2. **Then the list was retrieved and refuted the grain.** Spec §2.1 had measured whether *MED-RT* carried these
   pairs; it never asked what shape the *ONC list* is in. Of Phansalkar 2012's fifteen: **4 drug×class, 2
   drug×drug, 8 class×class, 1 class self-pair.** Four of fifteen is not a floor. Flattening by inverting
   orientation was costed at **~155 curated rows for the five MAOI facts alone** and rejected. Hence `db/032`'s
   class-subject grain — spec §14.

### The four migrations

- **`db/031`** — widen `class_contraindication_source` to `('MED-RT','ONCHIGH')`, widen `ingest_run`'s source
  and writer vocabularies, add `ci_axis` row **`CI_EPC → has_EPC`**, add `ingest_unresolved_onc_endpoint` +
  `gap_unresolved_onc_endpoint` + **gap kind fifteen** `unresolved_onc_endpoint`. The table is needed because
  `_GAP_SOURCES` derives every kind **from a view**, and an endpoint resolving to nothing is in no table until
  something puts it there — db/016's exact precedent.
- **`db/032`** — `class_pair_contraindication` (candidate) + `curated_class_interaction` (overlay). **Two
  tables, not a polymorphic subject column**: `forbid_multiple_live_assertions` compares natural-key columns by
  **equality**, and `NULL = NULL` is not true, so a nullable subject would have made the single-live guard
  silently stop guarding. Slice 5b's precedent — two relations, because the endpoints are different kinds of
  thing. A **class** self-pair is legal here while a **moiety** self-pair stays forbidden (db/014); the
  expansion excludes identical moieties.
- **`db/033`** — `curated_ddi_pair` `CREATE OR REPLACE`d to carry both grains, gaining `rule_grain`
  (`moiety_rule`|`class_rule`) and `via_subject_class`. **One view, not two**: fewer rows is the harm direction
  for a contraindication, so a consumer who forgets a filter must get *more* advice, never less.
- **`db/034`** — the hot-path recovery, below.

### THE PERFORMANCE ROUND — a 3.6× regression found, escalated, and fixed at its cause

`db/033` widened `ci_class_subtree`'s seed so a class subject could expand through it. That **inflated the
planner's row estimate for the recursive CTE ~5×** even when actual rows barely moved, tipping a Hash Join into
a Merge Join + Sort. Measured, then **independently reproduced by the reviewer on its own `TEMPLATE
drugref_5c4` copy**:

| state | hot path |
|---|---|
| moiety grain only (5c.4 baseline) | 1.4–1.7 ms |
| `db/033`, class overlay **EMPTY** | **4.7–5.4 ms (~3.6×)** |
| `db/033`, populated (SSRIs 73 × MAOIs 31) | ~9.0–9.3 ms (~6.5×) |

**The empty-overlay row is what made this a decision rather than a note**: the cost was *structural*, paid by
every existing consumer on every query, for content most of them do not have. `db/034` restored
`ci_class_subtree`'s original seed and gave the class grain **its own walk** (`ci_class_pair_subtree`):

| state | after `db/034` |
|---|---|
| empty class overlay | **1.50–1.68 ms** — baseline restored |
| populated class grain | **2.87–3.28 ms** |

The reviewer verified the moiety-grain half's plan is now **byte-identical** to the pre-`db/033` plan
(`cost=14.94..3886.97 rows=37414`, actual 1233 — **1235 on `drugref_db034`, and the +2 is attributed in § "The
reference-database rebuild"**) against `drugref_5c4` itself, and confirmed **no planner GUCs or
statistics tricks** — the gain is structural. A residual ~2.2× floor is disclosed rather than hidden: `UNION
ALL` still evaluates the class arm before filtering, now proportional to the class grain's own content.

### Measured with the four entries loaded (scratch DB from the real releases, 2026-08-12)

**ONCHIGH candidates 8** (4 entries × salt-form expansion) · **pairs 213** — atazanavir-PPI 12, irinotecan-CYP3A4
138, ramelteon-CYP1A2 21, tizanidine-CYP1A2 42 · **unresolved endpoints 0** ·
`gap_uncurated_interaction_rule` **593 → 591** (**on a `drugref_5c4` copy whose baseline was already 593; from a
clean baseline the same measurement is 595 → 593, same net −2 — § "The reference-database rebuild" derives the
mechanism**) · `open_question` **21,842 → 21,848**, reconciled at row level ·
hot path **1.551–1.679 ms**. **The two counts that must not move did not: `ddi_candidate_pair` MED-RT 21,664 and
`substance_moiety` 19,438.**

**Why the worklist dropped by 2 and not 4, and it is the design's payoff rather than a discrepancy:**
`curated_interaction`'s key **omits `source`**, so curating tizanidine against the CYP1A2 class also answered a
pre-existing **MED-RT-sourced** rule on the same natural key. One clinical fact, one live drugref judgement,
however many upstream authorities asserted it — demonstrated rather than asserted.

### Salt forms are expanded on the PROJECTION side

The orchestrator resolves a subject to the base moiety plus every gated-in moiety the composition tree marks as
carrying it as an active component, writing one candidate per form. **Not at read time**, for three reasons in
order of weight: issue 68 measured ~19% of moieties carrying a questionable GSRS `ACTIVE MOIETY` edge, and
inheriting clinical *advice* along that population is the wrong first use of it; a rebuildable projection
**re-derives**, so a salt form arriving later becomes a *visible ungraded candidate* rather than a silent hole;
and it costs the hot path nothing. **Not in the curated rows either** — those are immortal.

### Four ONC entries are unencodable, each for a different reason

- **#6 febuxostat–azathioprine/mercaptopurine** and **#30 tranylcypromine–procarbazine** — the object must be a
  class. `Purine Antimetabolite [EPC]` actually *excludes* mercaptopurine; the only class both share is a
  77-member grab-bag spanning antivirals and antimalarials.
- **#21 QT × QT** — **MED-RT carries no QT/torsades/prolongation class at all** (0 rows, verified twice). The one
  entry `db/032`'s self-pair shape was *designed* for, failing for want of upstream data.
  [#93](https://github.com/cairn-ehr/drugref/issues/93). Confirmed by search that **no open redistributable QT
  list exists** — neither FDA, EMA nor BfArM maintains one, and CredibleMeds is registration-gated and
  non-redistributable.
- **#27 CYP3A4 inhibitors × ergot alkaloids** — CYP3A4 inhibitors exist only as `[MoA]`, ergot alkaloids only as
  `[EPC]`. **A class-pair rule has ONE axis, so it selects ONE `class_membership.relationship`** — a mixed-kind
  rule ingests cleanly and then expands to **zero pairs forever, with no error anywhere**. That is db/006's
  failure mode one tier up, filed as [#92](https://github.com/cairn-ehr/drugref/issues/92).

### Traps and standing notes

- **`MEDRT` is not a spelling of `MED-RT`, and the difference is permanent.** An `identifier_scheme` lands
  inside the FROZEN `gap_key` (`'ONCHIGH:' || entry_id || ':' || identifier_scheme || ':' || identifier_value`)
  and `question_uuid = uuid5(gap_kind, gap_key)` is immortal and externally cited. Caught in review; the reason
  is now a comment so it is not "tidied" back.
- **The `curate` step is deliberately NOT a chain step.** `drugref ingest onchigh` writes the projection and
  joins the chain; `drugref curate onchigh` writes the append-only overlay and never does. Folding them would
  let a routine chain re-run write to the one tier where a mistake is permanent. Curate is idempotent **by
  comparison** — only graded fields, never `reviewed_at`/`reviewed_by`, which would supersede the whole file
  every run.
- **`IngestStep.packaged_defaults`** exists because the first wiring put the packaged-data default in the
  per-source parser only, so a chain run selecting `onchigh` aborted the **whole eight-step chain** with
  `InputResolutionError`. Declared on the step, read by both consumers; the review reproduced the abort by
  execution and a worktree at the pre-fix commit proved the new test fails there.
- **`curate_onchigh` counts what it skips.** It first dropped unresolved entries with no table, no counter and
  no log, while `rules_seen` counted them anyway — numbers that could not reconcile. `CurateSummary` now carries
  `entries_resolved`/`entries_unresolved` and a test asserts every entry lands in exactly one bucket. Issue 71's
  standing rule, re-learned.
- **`onchigh_run.py` was split at 490 lines** into `onchigh_resolve.py` (410) + `onchigh_run.py` (268) on the
  resolution/writing seam; the reviewer diffed the moved functions and confirmed a verbatim move.
- **Two runs of the drafting task were killed by the machine sleeping and lost everything**, twice, because work
  was composed in memory and committed at the end. The fix was incremental commits (`d669d76`, `39f2fc8`).
  Worth remembering for any long agent-driven task.

### The PR review round (PR #95), and the one pattern behind it

Six review passes over the finished branch. **The findings had a single root cause, and it is the thing to carry
forward: the class grain inherited 5c.1's WRITE path and none of its DETECTORS.** The moiety grain has a gap view
for every way a rule can fail — ungraded, unpopulated, orphaned, unreviewed-root — and `db/032`–`db/034` added a
second grain that has none of them. Individually each omission reads as a reasonable follow-up; together they
mean a class-grain contraindication can be **ingested, graded, committed and reported successful while reaching
zero patients, with `drugref status` printing health**. That is why #96–#99 are filed as one group below.

**Two defects were fixed in this round, both about a frozen or cascading identifier:**

- **The `unresolved_onc_endpoint` `gap_key` omitted `endpoint_role`.** `db/031`'s own COMMENT states the rule
  the key broke — the view's grain is `(source, entry_id, endpoint_role)` and "the grain a gap_key built from
  this view must also use". It was invisible while every entry had a moiety subject, because the two roles then
  carry *different* schemes (`UNII` vs `MED-RT`) and so differ anyway. A **class** subject records
  `OBJECT_SCHEME` on both roles, so a class **self-pair** — the shape `db/032`'s DECISION 2 deliberately permits
  for the ONC list's real QT×QT entry, and the one issue 93 says cannot resolve — folded two independently
  failing endpoints onto **one immortal `question_uuid`**, silently overwrote one role's text with the other's,
  and let closing either role retire the question for both. `counts` over-reported at the same time.
  **`identifier_value` is now canonicalised at the same moment** (`UnresolvedEndpoint.__post_init__`), because
  the raw file spelling was also reaching the frozen key — `qzu4h47a3s` and `QZU4H47A3S` minted two different
  permanent questions for one unknown identifier. **Both changed together on purpose: one break of a frozen key,
  not two.** Existing test `test_unresolved_endpoint_table_is_keyed_per_run_and_role` already used colliding
  data and stopped one step short of registration, which is how it survived four review rounds.
- **`register_from_gaps`' retention guard never learned `curated_class_interaction`.** Every curated table is
  `ON DELETE CASCADE` from `open_question` *and* carries an append-only trigger that refuses `DELETE`, so a
  citing table missing from the guard does not lose data quietly — the cascade hits `forbid_overlay_rewrite`,
  which RAISEs, which **aborts the whole ingest transaction, for every source, permanently**. Reachable through
  a public keyword argument on `curation.record_class_interaction_judgement`; latent only because `cli_curate`
  never passes it, which is precisely the state `curated_condition`'s own guard was added in. **Standing rule
  now written at the call site: whenever a table gains a `question_uuid` FK, it belongs in that list.** Fixing
  this also made `db/032`'s justification for the `curated_class_interaction_by_question` index TRUE — it
  claimed `register_from_gaps` probes the table, which until now it did not, leaving the index dead.

**Also fixed:** `_optional_str` treated a present-but-wrong-typed value as absent, so `management = ["…", "…"]`
(an easy slip when every real value is a `"""` block) silently dropped the prescriber-facing instruction — and
nothing downstream requires `mechanism`/`management`, unlike severity/evidence_grade, so it exited 0 · the chain
now **logs at WARNING when it falls back to a packaged default** (`glob` is non-recursive while the rest of the
download tree is nested, so an operator's corrected list one directory deeper was silently replaced by ours) ·
`curate_onchigh` **refuses two entries that resolve to one natural key** (`CollidingRuleError`) — unguarded, the
second superseded the first *within one run*, counted as a routine regrade, and never converged · `OncSummary`
gained `class_rules_attempted` so the class grain reconciles like the moiety grain's
`salt_forms_expanded`/`rules_written` · the ingest half now names an unresolved entry at WARNING, as
`curate onchigh` already did.

**Tests added for behaviour that was correct but unpinned** — the `ingest_onchigh` rollback path (only
`resolve_entry` had been tested, never the orchestrator around it, so dropping the re-raise would have returned
a normal-looking summary having cleared ONCHIGH and written nothing), idempotence against a **differing**
`reviewed_by` (both existing tests passed `"Dr X"` twice, so a comparison that wrongly included it would still
have reported `unchanged`), the class half's `superseded_by`/`applies` predicates, `ci_class_pair_subtree` past
one level including a diamond, and the shipped `onc_high_priority.toml` itself — which no test had ever parsed,
only referenced by path, leaving the four-entry clinical floor unasserted after `66321f3` cut it from eleven.
Suite **1395 → 1409**.

**One reported finding was investigated and rejected:** the gap view folds `identifier_scheme`/`identifier_value`
through independent `max()`, which can in principle emit a scheme/value pair no release ever asserted. It is not
reachable — `onchigh_run` clears the worklist per source before re-recording, so every view group has exactly
one row and `max()` is an identity. It was reproduced only by inserting rows directly, bypassing the orchestrator
that the architecture makes the sole writer. Worth knowing the guard is the clear step, not the view.

### Filed, not fixed

**#90 and #96–#99 are one group — the missing class-grain detectors described above.**
[#96](https://github.com/cairn-ehr/drugref/issues/96) **no worklist gap kind**, so an ungraded
`class_pair_contraindication` asks nobody to grade it — the grain's *primary* question, while `db/031` added a
kind for the lesser one · [#97](https://github.com/cairn-ehr/drugref/issues/97) **both grains can grade one pair
with different severities** and `curated_ddi_pair` states no precedence; `via_subject_class` being NULL on every
moiety row defeats the obvious consumer-side tie-break, which is where `db/032`'s NULL-comparison hazard
resurfaces — not in a trigger, but in every consumer query · [#98](https://github.com/cairn-ehr/drugref/issues/98)
**a signed release silently omits the whole class grain** (`curated_class_interaction` is not a
`signature_target_kind`, so `verify_release` PASSES on an incomplete set — worse than failing) ·
[#99](https://github.com/cairn-ehr/drugref/issues/99) **class-grain roots are outside
`gap_unreviewed_expansion_root`**, so the `allow`-by-default expansion policy is honoured but never reviewed.
Also [#100](https://github.com/cairn-ehr/drugref/issues/100) replaying `db/033` alone reinstates the 3.6×
regression, and a note on [#92](https://github.com/cairn-ehr/drugref/issues/92): **`db/032`'s own preamble cites
`statins × CYP3A4 inhibitors` as the worked example motivating the grain, and that is a `[EPC]`×`[MoA]` pair the
schema cannot express** — measured at 0 pairs. All four shipped entries are same-kind, so nothing in tree trips it.

[#90](https://github.com/cairn-ehr/drugref/issues/90) `curated_target_unresolved` does not cover the class grain
· [#91](https://github.com/cairn-ehr/drugref/issues/91) **`drugref_5c4`'s ledger checksum for `030_signing.sql`
is stale**, so the reference DB and every `TEMPLATE` copy refuse `drugref migrate` (db/030 was edited after being
applied there, during the five-reviewer round; the test suite never sees it because it drops the schema each
session) — **RESOLVED 2026-08-13 by rebuilding onto `drugref_db034`, § "The reference-database rebuild";
`drugref_5c4` keeps its stale ledger deliberately, as a kept control** ·
[#92](https://github.com/cairn-ehr/drugref/issues/92) mixed-kind class-pair rules ·
[#93](https://github.com/cairn-ehr/drugref/issues/93) no QT class ·
[#94](https://github.com/cairn-ehr/drugref/issues/94) the seven deferred entries.

**Licence-clean sources found while researching the QT gap** — OnSIDES and DrugCentral — were recorded here as
"worth evaluating"; they have since been **measured**, and one of the two hopes recorded in this paragraph was
wrong. See § "The 5c.3 source evaluation" below.

## The reference-database rebuild (issue 91, 2026-08-13) — `drugref_db034`

Issue 91: `drugref_5c4`'s ledger recorded `ef136553cc52` for `030_signing.sql` where the merged file hashes to
`914b6d0049ac`, so `apply_migrations` refused there **and on every `TEMPLATE` copy** — the documented way to
measure a slice. Option 1 of the issue was taken: **rebuild from the real releases against the merged
migrations**, which also re-verifies every count the docs quote. Nothing was patched; `drugref_5c4` is kept
as-is, exactly as the "never patch a verification database" rule says.

**The name states the checkable fact.** `drugref_db034` is named for its migration head, not its slice, because
a reader can verify the claim in one query — `SELECT max(filename) FROM drugref.schema_migration` → `034` — and
the slice names had already gone out of order (5c.4 was built before 5c.2). This file naming a database
authoritatively is an assertion; make it one the database can answer.

**What it holds** — a clean ledger (34 rows, no drift), the full chain, **and** slice 5c.2's shipped clinical
floor, in that order. `reviewed_by` on its eight curated rows is the marker `reference-rebuild (issue 91)`, not
a clinician: the *content* is the committed, clinically-reviewed `onc_high_priority.toml`, but the act of
running `curate` here was a rebuild, and an append-only row that names a physician who did not run it would be
a small lie in an immortal table. A production load passes the real curator.

**The measurement ladder, all on this one database.** Recording the intermediate states is the point — 5c.1's
figures and 5c.2's are now readable off one build, and each stage's delta is attributable:

| after | key counts |
|---|---|
| **chain** (unii 26Feb2026 → medrt 2026.07.06 → mesh 2026 → mesh-relations 2026.07.06 → gsrs 2026-02-26; **148.6 s**) | `substance_moiety` **19,438** · `ddi_candidate_pair` **21,664** · `condition_contraindication_expanded` **192,161** · `gap_uncurated_condition_contradiction` **168** · `gap_uncurated_interaction_rule` **595** · `open_question` **21,842** · `class_contraindication` (MED-RT) **635** · every curated view **0** |
| **`ingest onchigh --release ONCHigh-2015`** | ONCHIGH candidates **8**, pairs **213**, unresolved endpoints **0**; worklist **595 → 601**, `open_question` **21,842 → 21,848**; MED-RT's 21,664 and `substance_moiety` 19,438 **unmoved** |
| **`curate onchigh`** | `curated_interaction` **8** · `curated_ddi_pair` **255** · worklist **601 → 593** · `open_question` unchanged |

**Every count and ingest summary § "Slice 5c.1" records reproduced exactly**, from a clean ledger, which is the
second thing the rebuild was for — including the summaries themselves (`UniiSummary(moieties=19438,
gated_out=148608)`, MED-RT `contraindications=635`, `also_contraindicated_pairs=168`, GSRS `rows_written=8671`).
**What it does NOT reproduce, and the claim is deliberately narrow: nothing from the signing layer.** No key was
registered, no row signed, no release published here, so 5c.4's signing-specific measurements are *not*
re-verified by this build and stay readable only on `drugref_5c4`. Chain wall-clock **148.6 s** against 5c.4's
132.96 s and 5c.1's 127.5 s — and **uncontrolled**, since a 1.4 GB download was streaming on the same machine;
that is issue 81's variance, not a regression to chase.

**The two numbers that look different from § "Slice 5c.2" are the same measurement from a clean baseline, and
this is worth reading before re-quoting either.** 5c.2 recorded the worklist as **593 → 591**; here it is **595
→ 593**. Both are a net **−2**. 5c.2 measured on a `TEMPLATE drugref_5c4` copy, whose baseline was already 593
because 5c.4's end-to-end exercise had left two curated rows there. The pristine ladder also makes the
*mechanism* legible, which the net figure hides: the ONCHIGH projection adds **8** rules but only **+6** to the
worklist, because 2 of the 8 share a natural key with rules MED-RT already asserted; curating then closes **8**
— the 6 new plus those 2 — for a net −2. `curated_ddi_pair` **255 = 213 ONCHIGH + 42 MED-RT** (tizanidine and
tizanidine hydrochloride, 21 pairs each), the same fact from the other side. **One clinical fact, one live
drugref judgement, however many upstream authorities asserted it** — now visible as arithmetic.

**Hot path re-measured, and the subject is named this time.** `EXPLAIN ANALYZE SELECT * FROM
drugref.curated_ddi_pair WHERE subject_moiety = '825bbad7-3253-548c-8324-ccfae8ae3d68'` (**irinotecan** — one of
the three joint-largest curated subjects at 46 pairs each; irinotecan hydrochloride and irinotecan sucrosofate
tie with it, which is the salt-form expansion working as designed), five runs: 2.748 → 2.291 → 1.881 → 1.595 →
**1.550 ms**, so the warm band sits inside the **1.50–1.68 ms** recorded in § "Slice 5c.2"'s table above — **not
in `db/034`, which records the coarser `~1.4 ms` baseline**; the band has only ever had one home and it is this
file. The moiety grain's recursive union is **`cost=14.94..3886.97 rows=37414`** — byte-identical to the
signature the 5c.2 reviewer recorded against `drugref_5c4`. Its **actual** rows are **1235** where that reviewer
recorded 1233 (`db/034`'s own frozen `COMMENT ON VIEW` states the actual as a band, **1,233–1,238**, of which
1,233 is the narrow-seed end — so 1235 is inside it, not a contradiction of it), and the +2 is fully attributed
rather than shrugged at: of ONCHIGH's three object classes, exactly one — **`Proton Pump Inhibitor [EPC]`** — is
not already a MED-RT contraindication object, so it joins `ci_class_subtree`'s seed and contributes itself plus
one descendant. Both verified by query. **Which moiety was measured had never been written down**; a plan whose
subject is unknown cannot be re-run, so it is written down now.

**The broken workflow was re-tested, not assumed fixed:** `CREATE DATABASE drugref_tmpl_check TEMPLATE
drugref_db034` → `drugref migrate` → `migrations applied`, ledger still 34 rows, database dropped. That is the
exact sequence issue 91 reported broken.

## The class-grain detector round (2026-08-14) — `db/035`, issues 90, 96, 97, 98, 99

ROADMAP § 5c.2a. Suite **1409 → 1451**, `ruff` clean. **One migration, because the five issues are one defect
reported five times**: `db/032`–`db/034` gave the class × class grain slice 5c.1's WRITE path and none of the
moiety grain's DETECTORS, so a class-grain contraindication could be ingested, graded, committed and reported
successful **while reaching zero patients, with `drugref status` printing health**.

### Nothing on real data moved, and that is the expected result

Measured on `drugref_db035` against `drugref_db034` as control — **every count byte-identical**:
`ddi_candidate_pair` MED-RT **21,664** · `substance_moiety` **19,438** · `curated_ddi_pair` **255** ·
`gap_uncurated_interaction_rule` **593** · `gap_unreviewed_expansion_root` **0** · `curated_target_unresolved`
**0** · `open_question` **21,848**. All four new class-grain objects read **0**, because `class_pair_contraindication`
is empty: #94 withheld the seven class × class entries and nothing else writes the grain. **A detector's correct
reading on today's data is zero, and a round that changed a count would have been the surprise.**

### The hot path was measured INTERLEAVED, because the alternative is how #81 happened

A first, naive pass read ~1.5 ms before and ~1.72 ms after and looked like a **13% regression**. It was warm-up.
Re-measured by alternating the same query between a `db/034` control and the `db/035` database, 12 runs each, both
pre-warmed:

| database | mean | spread |
|---|---|---|
| `drugref_db034` (control) | **1.626 ms** | 1.518–1.857 |
| `drugref_db035` | **1.662 ms** | 1.523–1.767 |

**2.2% apart, with the control's own spread (0.34 ms) wider than the difference, and the control's slowest run
slower than anything the new schema produced.** The moiety grain's recursive union is **byte-identical** —
`cost=14.94..3886.97 rows=37414`, actual **1235** — so the plan did not move at all; the `severity_kind` join is
two hash joins against a four-row table. Query: `EXPLAIN ANALYZE SELECT * FROM drugref.curated_ddi_pair WHERE
subject_moiety = '825bbad7-3253-548c-8324-ccfae8ae3d68'` (irinotecan), the subject § "The reference-database
rebuild" wrote down for exactly this reason. **The sequential before/after is the shape that produced #81's
unexplained +13%; an interleaved control is what it costs to not repeat it.**

### The seven pieces, and the decision inside each

- **`severity_kind`** — the four grades become **ordered data**, and the five identical `CHECK (severity IN (...))`
  constraints (`db/020` ×2, `db/029` ×2, `db/032`) become five foreign keys into it. Needed because #97's answer
  must be **writable in SQL** and `severity` is text: `ORDER BY severity` sorts `'contraindicated' < 'major' <
  'minor' < 'moderate'`, putting **minor above moderate** — not merely useless but inverted. **Rank 1 is the most
  severe**, so `ORDER BY severity_rank` is most-severe-first with no `DESC` to forget. db/006's finding for the
  fifth time. **An illegal severity now raises `ForeignKeyViolation`, not `CheckViolation`** — "a different
  exception class naming the identical hazard", `cli_signing.py`'s own phrase for the same substitution; nothing
  catches either on any path, so operator-visible behaviour is unchanged.
- **`class_pair_rule_reach`** — `ci_rule_partner_reach` one grain over, and a **product** rather than a count,
  because a class × class rule expands on both sides: 4×0 and 0×4 are both dead and are fixed in different places.
  Carries subtree, direct AND **effective** counts (subtree or direct per today's `class_expansion_policy`, using
  `db/034`'s predicate verbatim) — without the effective pair, the worklist would queue a rule whose root is
  DENIED and which therefore reaches nobody, which is #36's measured mistake one grain over. `max_pair_count` is an
  **upper bound** (the read path excludes a drug pairing with itself) and is **exact about zero**, which is the only
  threshold anything tests. Walks `ci_class_pair_subtree`, never `ci_class_subtree` — re-merging them is #100.
- **`gap_uncurated_class_interaction_rule`, gap kind sixteen** — the grain's PRIMARY question, which it shipped
  without while `db/031` added a kind for the lesser one. **Grouped on the three natural-key columns WITHOUT
  `source`**: the candidate PK includes source and the overlay's key omits it, so ungrouped, one rule asserted by
  two authorities would raise two rows on one `gap_key` and `register_from_gaps` would upsert them onto **one
  immortal `question_uuid`**, silently overwriting one text with the other — the 5c.2 review's own defect, avoided
  rather than re-learned. Key `CLASS:{subject}/CLASS:{object}/CI_AXIS:{relationship}`, `CI_AXIS:` matching
  `uncurated_interaction_rule`'s existing spelling rather than inventing a second convention.
- **`gap_unreviewed_expansion_root` WIDENED IN PLACE, not copied** — the design decision of the round. The question
  is "may this class expand?", the answer is **one** `class_expansion_policy` row, and `question_uuid =
  uuid5(gap_kind, 'CLASS:' || class_uuid)` is immortal. A second gap kind over the same class would mint a **second
  permanent question one decision answers**, and a curator answering it would retire one and not the other, for
  ever. So the class arm joins under the same kind and the same key: **not one existing `question_uuid` moves**.
  `ci_rule_count` now counts expanding rules of **either** grain, which is what "ride on the answer" always meant.
  The class arm contributes **both** classes (`db/034` expands both sides), with a `DISTINCT` inside the lateral so
  a legal class **self-pair** (`db/032` DECISION 2) counts once rather than twice.
- **`curated_target_unresolved`** — third arm, plus **one trailing column** `subject_class`. Not a rename:
  `subject_moiety` cannot carry a class UUID under a name that says moiety, and `CREATE OR REPLACE VIEW` cannot
  rename or reorder anyway. `db/030`'s precedent. `target_table` was always the discriminator and still is —
  filtering on either nullable subject column silently drops the other arms.
- **`curated_ddi_pair`** — fifth `CREATE OR REPLACE`, one trailing `severity_rank`, and the precedence **stated in
  the view's own COMMENT** (below). The `severity_kind` join is **LEFT in both halves**, which looks pedantic
  against a four-row table and is not: `INNER` would let an unrankable severity **delete a row of clinical
  advice**, and fewer rows is the harm direction. The FK makes a miss unreachable; the LEFT makes it harmless if it
  ever became reachable again.
- **`curated_grain_disagreement`** — rule-PAIR grain, not drug-pair: two rules can overlap on thousands of pairs
  (SSRIs × MAOIs alone is ~2,263) and one curator decision must not be reported thousands of times. Counts
  `DISTINCT` partners, not join rows, because `ddi_candidate_pair`'s `DISTINCT ON` includes `source` and a
  two-authority rule yields two rows per pair. **An operator view, deliberately NOT a gap kind yet**
  ([#105](https://github.com/cairn-ehr/drugref/issues/105)): a `gap_key` is frozen for ever, this project has
  broken one twice and caught it in review both times, and **zero class-grain rows ship**, so the key's grain would
  be chosen against no real instance. The detector lands now; the immortal identifier waits for content.
- **`signature_target_kind` += `curated_class_interaction`** — with `signing.CURATED_CLASS_INTERACTION_V1` and its
  key tuple. **The SQL is only half the fix and the SQL is the half that fires the alarm**: the existing
  `test_every_curated_catalog_kind_is_covered_by_a_release` derives its expectation from the CATALOG, so the
  `INSERT` failed the suite until `releases._CURATED_KINDS` was widened. That is #98's actual severity — a kind
  absent from that tuple is absent from the manifest **and** from the live side of the comparison, so its rows are
  never even reported as `added` and `verify_release` calls an incomplete release intact.

### ⇒ THE PRECEDENCE, and why most-severe-wins needs the disagreement view to be defensible

**`ORDER BY severity_rank, (rule_grain = 'moiety_rule') DESC`** — most severe first, moiety grain breaking ties
(the rule naming an actual drug carries better mechanism/management text than one naming its whole class). Chosen
by the human partner from three options. Severity-first because **under-warning is the harm direction** on this
path, the same reason a signature never gates a read and a missing expansion policy expands. **It is an ORDER, not
a filter** — both rows still appear, because dropping one would make the view state less than it knows.

**The half that is easy to get wrong: over-warning is not free.** Click-through fatigue is a leading reason
prescribers stop reading alerts at all, and refusing to flood them with clinically irrelevant warnings is part of
why drugref exists (docs/essays/why_drugref.md). Most-severe-wins is defensible **only because
`curated_grain_disagreement` turns every such case into finite work somebody reconciles** — a class rule
out-ranking a curator's specific milder grade is a row that gets answered once, not permanent noise. The order and
the detector are one decision, not two.

### Traps and standing notes

- **`drugref status` gained a FIFTH block, and it is the one a gap kind could not carry.** A class rule reaching
  **zero** drug pairs is not a curator question (grading it changes nothing — #36), yet it is exactly the state
  this round is named for. A curator cannot be told; an operator must be. `_print_class_grain_block` is split out
  of `_handle_status` because it is the only block a test can drive alone — the four above it need a whole status
  run, which is why three shipped untested and two of those shipped unreached (issues 74, 76, review I7). Its
  dead-rule count is `DISTINCT` on the three natural-key columns, or a two-authority rule would print twice while
  the gap view beside it printed once.
- **Two stub connections in the test suite needed a `fetchone`.** The new block reads scalar counts;
  `tests/test_cli.py`'s `_EmptyConn` and `tests/test_curation_orphans.py`'s `_Conn` only had `fetchall`. Both now
  return `(0,)` — deliberately not real rows, since the class grain's own output is tested against a real database
  in `tests/test_class_grain_detectors.py` and those two files exist to pin *rendering*.
- **Two of the 39 new tests were written, observed PASSING, and kept anyway — and two others were rewritten
  because they passed for the wrong reason.** `test_an_unknown_severity_is_still_refused` and
  `test_both_rows_still_appear` are characterisation guards over behaviour the round must NOT change, and say so.
  But `test_one_class_named_by_both_grains_raises_ONE_question` and `test_a_ruled_class_grain_root_leaves_the_gate`
  originally asserted only "one row" and "zero rows" — **both true before the widening existed**, so neither could
  fail. Fixed by asserting `ci_rule_count = 2` (only the widened view counts both grains) and by asserting the row
  is PRESENT before the policy decision retires it. That is issues 74/66/76's shape caught inside one round rather
  than four rounds later.
- **`_UNRESOLVED_COLUMNS` being ONE list is what made #90's Python a one-line change.** The tuple drives both the
  `SELECT` and the `UnresolvedTarget` construction, so adding `subject_class` there was the whole edit. Its
  `ORDER BY` gained the column too: on the class arm `subject_moiety` is NULL for **every** row, so the first sort
  key stops discriminating there and two class rules sharing an object and an axis would tie on all four original
  columns — the same flake that ORDER BY was widened once before to prevent.
- **`UnresolvedTarget`'s docstring predicted this exact migration** ("a third UNION arm in a later migration would
  then make `drugref status` refuse a legitimate row") and is why nothing had to change beyond a field: the
  discrimination was deliberately never enforced in a `__post_init__`.
- **Editing `db/035` after applying it to `drugref_db035` invalidated that database's ledger checksum** — issue
  91's exact failure, reached deliberately, on an UNMERGED branch where editing is the documented exception. The
  fix is the documented one and it is cheap: drop and re-create from `TEMPLATE drugref_db034`, then `drugref
  migrate`. **Do that after the last edit to a migration file, never before.**

## The PR #107 review round (2026-08-14) — `db/036`, `cli_status.py`, suite 1451 → 1465

Five specialist reviewers over `db/035`'s diff. The migration's factual density held up — every measured
figure, every prior-migration attribution and the whole `severity_kind` / `ForeignKeyViolation` chain verified
clean — and the defects clustered in the layer the migration was *not* about: the Python that reads it.

**⇒ THE STANDING RULE THIS ROUND BOUGHT, and it is the one to carry forward: A MIGRATION THAT WIDENS A VIEW A
GUARDED BLOCK READS MUST WIDEN THAT BLOCK'S EXCEPTION TUPLE IN THE SAME COMMIT.** `db/035` added
`subject_class` to `curated_target_unresolved`, and `curation.unresolved_targets` selects it by name — so on a
database that HAS the view but predates `db/035` the failure is **`UndefinedColumn`, not `UndefinedTable`**, and
those are *siblings* under `ProgrammingError`, not subclasses (`issubclass(...)` is `False`). The guard written
for exactly this moment did not fire. **Reproduced on `drugref_db034`:** `drugref status` — the first command an
operator runs after pulling — exited 1 with a raw psycopg traceback *after two blocks of real answers*, which is
verbatim the failure mode `cli.py:249`'s own comment exists to prevent. Now exit **2** with one sentence.

**The other four, and what each cost:**

- **`drugref status` printed `None` for every class-grain orphan.** `subject_moiety` is NULL on that arm by
  construction, and the renderer read only that column — so issue #90's detector reported *that* a judgement was
  orphaned without saying *which*, and two class rules sharing an object and an axis rendered identically. Fixed
  with an `UnresolvedTarget.subject` property (no arm labels, so a fourth arm needs no change) rather than a
  branch at the call site. **The dataclass docstring's "nothing here had to change except a field" is what made
  it invisible** — the open-to-extension argument is sound for the *discriminator* and was silently extended to
  cover a structural XOR that does not need arm labels to state.
- **The class-grain block had no guard at all**, justified by "any database this code can reach has migrated to
  at least db/029". True premise, invalid conclusion — db/029 does not imply db/035. Fixing only the block above
  would have moved the traceback thirty lines down.
- **Frozen signing field-list ORDER was unpinned.** `test_signing_payload_coverage` compares **sets**, and the
  committed vectors carry their `fields` as literals that never consult `signing.FIELD_LISTS`. **Measured:
  permuting `CURATED_CLASS_INTERACTION_V1`'s first two entries — which changes the signed bytes for every
  class-grain row — passed all 249 signing/release/class-grain tests.** Publish and verify read the same tuple,
  so a permutation is self-consistent and breaks only signatures recorded BEFORE it, in production, as
  `BAD_SIGNATURE`, with nothing naming the cause. Now pinned against the fixture, and
  `curated_class_interaction/v1` finally has a vector case (it was the only registered context without one).
- **Three docstrings still said `CheckViolation` after the five CHECKs became foreign keys** — including
  `cli_curate.py`'s module docstring, which pointed the reader at the handler docstring *this same PR* had
  updated to say the opposite. One file, two homes, disagreeing.

**`cli.py` breached CLAUDE.md rule 4 (500 lines) and the fix was a module, not a diet.** Shaving comments to fit
sets rule 4 against rule 3, and the comments that would go are the ones recording why the guard exists — the
knowledge this round already lost once. The read moved to `curation.class_grain_counts` (curated SQL belongs
where the `pg_rewrite` sweep can see it) and the voice to **`cli_status.py`**, the sixth `cli_*` module.
`cli.py` 483 → **450**. `cli_status` joins `test_the_cli_embeds_no_sql_against_a_curated_table` from its first
commit rather than from the round somebody notices, which is how `cli_curate` came to be added late.

**`db/036` is three `COMMENT ON` statements and no schema change.** Catalog comments ship in `pg_description` —
they are what `\d+` prints, so they are the authoritative answer for a DBA on a running node with no checkout,
and `db/035` is applied and immutable. Corrected: the frozen `gap_key` was documented as `AXIS:` when the value
is **`CI_AXIS:`** (anyone reconstructing `question_uuid = uuid5(gap_kind, gap_key)` from `\d+` computed a
different, silently unmatched uuid); `max_pair_count` claimed to be "exact about ZERO" when the read path's
self-pair exclusion makes a one-member self-pair rule read **1** and reach **0**; and
`curated_grain_disagreement` enumerated one deliberate omission when it has two.

**Five issues filed rather than fixed** — [#108](https://github.com/cairn-ehr/drugref/issues/108) make
`max_pair_count` exact (it currently both queues a pointless curator question *and* hides the dead rule from the
operator — #36's mistake and db/035's own target failure, at once) ·
[#109](https://github.com/cairn-ehr/drugref/issues/109) `curated_grain_disagreement` misses mirror-oriented rule
pairs (these rows are directional per db/006; the read path stays safe, the worklist under-reports) ·
[#110](https://github.com/cairn-ehr/drugref/issues/110) the #97 precedence is stated in prose and applied by no
view — nothing in `src/` reads `severity_rank`, so no test can regress it — plus `ORDER BY ... ASC` sorting
NULLs last, which inverts the harm direction in the one path documented as safe ·
[#111](https://github.com/cairn-ehr/drugref/issues/111) the block's bare zeros carry no denominator, so
"healthy" and "a rebuild emptied the tier" render identically ·
[#112](https://github.com/cairn-ehr/drugref/issues/112) measure the disagreement self-join before class-grain
content ships (db/024's 59 s → 465 ms precedent: "a synthetic probe looked fine because its fixture had no
edges").

## The low-hanging-debt round (2026-08-14) — `db/037`, `curated_read.py`, suite 1465 → 1511

A sweep of the **51** open issues for work that is small, self-contained and needs no design decision. **Seven
FIXED** (79, 87, 100, 108, 109, 110, 111) **plus 19 and 106 answered by measurement** — nine touched. (This
read "Eight cleared" over a list of nine numbers, in this file, ROADMAP, HANDOVER and the commit message at
once. A count beside the list it counts is the same defect as one quantity in two places, and it disagreed in
four homes; the fix is to state the seven and the two and never a total.) One migration, no behaviour change on
any published count. Everything deliberately NOT taken is listed at the end, with why —
the point of a debt round is as much to record what is not fruit as to eat what is.

**`db/037` is three view corrections and one new view**, all in the class grain, all provably content-neutral
today: `class_pair_contraindication` is **EMPTY on every database in existence** (#94 withheld the seven
class×class ONC entries pending literature research and nothing else writes the grain). **Every published count
is byte-identical between `drugref_db036` and `drugref_db037`** — `ddi_candidate_pair` 21,877 ·
`curated_ddi_pair` 255 · `open_question` 21,848 · `gap_unpopulated_contraindication` 13 ·
`condition_contraindication_expanded` 192,161 · `class_expansion_policy` 14 · `loaded_release` 6.

- **#108 — `max_pair_count` is now exact.** It was `subject_effective × object_effective`, while
  `curated_ddi_pair` additionally requires `subject_moiety <> partner_moiety`. It now subtracts a published
  `shared_effective_member_count`, so reach is `|S|·|O| − |S ∩ O|`. **The self-pair rule is the special case,
  not the fix**: two different classes sharing members overstate identically, and MED-RT files one drug under
  many classes, so overlap is ordinary. **Both detectors inverted on the same wrong number** — the worklist
  `HAVING max(max_pair_count) > 0` *admitted* a one-member self-pair rule and minted it an immortal
  `question_uuid` asking about "up to 1 drug pair(s)" (#36's mistake), while `status`'s
  `WHERE max_pair_count = 0` *omitted* it (db/035's own target failure). Both are filters over the one column,
  which is why correcting the column corrects both.
- **#109 — `curated_grain_disagreement` is orientation-blind.** These rows are DIRECTIONAL (db/006), the two
  candidate tiers come from different upstreams, so a moiety rule on `(a,b)` and a class rule on `(b,a)` were
  one clinical pair the self-join never brought together. **`LEAST`/`GREATEST`, not an `OR` of two arm pairs** —
  both express the match, only one is an equi-join, and this view is read unfiltered by `drugref status` on
  every invocation.
- **#110 — the precedence is a view, `curated_ddi_pair_effective`.** db/035 shipped the *ordinal* and left the
  *ordering rule* in prose; nothing in `src/` read `severity_rank`, so no test could regress it. **`NULLS
  FIRST`, not Postgres's default**: rank 1 is most severe, so `ASC` sorted an unrankable severity *below*
  `minor` and a `LIMIT 1` client never saw it — under-warning, in the one path db/035 documented as safe.
  Unreachable while the `severity` FK stands, so it is pinned by **dropping that one FK inside the rolled-back
  fixture transaction**.

**THE NEW VIEW IS NOT A NO-OP TODAY, and that was the round's surprise.** With zero class-grain content it
still collapses **255 rows to 213** — 42 doubled pairs, **all 42 explained by `candidate_source` alone**, zero
differing in severity, `via_class` or `rule_grain`. A rule both MED-RT and ONCHIGH assert is one grade and two
rows, and every client reading `curated_ddi_pair` was seeing that duplication.

**Traps a future change can still break.**
- **`curated_read.py` is the SEVENTH module split out to hold rule 4**, and the reason it is not in
  `curation.py` (485 lines) is arithmetic, not taste. It must not move into `interactions.py` either — that
  module's first sentence is "The ONLY module that writes the interaction tables".
- **The `ORDER BY` in `curated_read.effective_grades_for` is NOT the precedence rule**, though both mention
  `severity_rank`. The precedence chooses between two rows describing ONE pair and lives in the view; the
  function orders DIFFERENT pairs so the most concerning partner reads first. Re-implementing the *tie-break*
  in Python would put db/035's own defect back — one rule, two homes.
- **`class_pair_rule_reach` now carries member ARRAYS as well as counts**, because an intersection size cannot
  be recovered from two cardinalities. The counts are still `count(DISTINCT …)` and NOT `cardinality(members)`:
  deriving one from the other puts one quantity in two shapes. `ci_rule_partner_reach` (db/018) already
  aggregates the same array for the moiety grain's one-sided version of the same exclusion.
- **The LEAST/GREATEST join is UNMEASURED in the sense that matters.** Interleaved against `drugref_db036`
  (#81's method, 6 alternating runs each) it reads 2777.9 ms → 2750.2 ms on `SELECT count(*) FROM
  curated_grain_disagreement` and 2759.6 → 2735.2 on a filtered `curated_ddi_pair` — both −1%, i.e. noise —
  **but the class-grain half of `curated_ddi_pair` is empty, so the join had nothing to join.** Both probes are
  dominated by `ddi_candidate_pair`'s ~2.7 s unfiltered scan (issue 75), inherited whole. This is a fair A/B
  and it is NOT evidence about the new arm's cost: **issue 112 still owns that measurement**, and db/024's
  59 s → 465 ms precedent ("a synthetic probe looked fine because its fixture had no edges") is why.

**Two issues answered by measurement rather than code**, both recorded on the issue itself:

- **Issue 19 — the "41 vs 13" puzzle in HANDOVER resolves, and both numbers were right.** 41 of 739 is the
  TERMINOLOGY grain; at drugref's grain `class_contraindication` holds **643** rows (635 MED-RT + 8 ONCHIGH,
  which did not exist when 19 was filed): **590** with direct members, **15** only deeper, **38** with no member
  anywhere by raw membership. The gap view reports **13 classes / 39 rules**, one more of each, and the whole
  difference is **`Urease Inhibitors [MoA]`**, whose single subtree member IS the rule's own subject —
  `ci_rule_partner_reach` subtracts it (db/018's #31/#50 finding, *"clomiphene is its own rule's subject"*), so
  **the view is right and the raw count is wrong**. Authoritative figure: **39 dead rules across 13 classes.**
  Two of the issue's three asks already shipped; the third's stated justification ("right now it is invisible")
  is false, and it now carries a scoping question — `gap_unpopulated_contraindication` is source-blind while
  `MedrtSummary`'s other detector-backed field is source-scoped.
- **Issue 106 — 46 of 21,370 candidate pairs (0.22%) are reachable on two axes, and NONE of them is graded.**
  The prediction ("probably zero today") holds, and the 46 is the number it did not have: it bounds the
  `same_pair_different_axis` arm the issue proposes, so that widening is cheap when curation scales.

**What was examined and deliberately NOT taken**, so the next sweep does not re-derive it: **65** (the issue
says do not act until curation scales) · **30** (blocked — no PBS release on disk; `downloads/` holds UNII,
MED-RT, MeSH and GSRS only) · **112 / 105** (blocked on class-grain content existing) · **89** (splitting the
security-critical `signing.py`, now **605** lines against the filed 582, is a scheduled refactor, and
`release_verification.py` went 532 → **540** here — rule 3 documentation for the #87 change, so the figure on
that issue needs re-reading, not re-deriving) · **88** (a type checker is a real ongoing cost and a decision) ·
**6 / 25 / 5** (licence deeds need the owner's sign-off) · **82 / 104** (both change the operator surface; held
back deliberately) · **86** — **DECIDED BUT NOT BUILT: add `signed_by_unknown_key` as a fourth
`signature_status` value.** That is a published-vocabulary widening with spec and consumer consequences, so it
is a round of its own; the decision is recorded on the issue so the next round does not re-litigate it.

## The PR #113 review round (2026-08-15) — suite 1511 → 1516, no new migration

Six review agents over the debt round's own diff. **Three real defects, every one SILENT** — no test failed, no
count moved, nothing raised — and all three now mutation-verified: revert any one and a named test goes red.
Four further findings were filed rather than fixed (114–117). The pattern behind all three is the one this repo
keeps paying for: **a claim stated in prose beside code that does not enforce it.**

- **`GradedPair` was built by positional splat, and five of its nine fields were asserted nowhere.**
  `curated_read.py` spelled the nine column names twice — once as dataclass fields, once in the SELECT — and
  bound them with `GradedPair(*row)`. Seven of the nine are text or nullable text, so a transposition builds a
  WELL-TYPED WRONG record: **the review swapped `mechanism` and `management` and the entire suite stayed
  green**, while drugref handed clinical management advice to a client under the label "mechanism". Fixed the
  way `keys._COLUMNS` and `curation._UNRESOLVED_COLUMNS` each already fix it — ONE list generating the SELECT
  and binding by keyword — which makes the swap **unrepresentable rather than tested**: re-running that same
  mutation against the fixed module changes nothing observable, because both halves come from one list. What
  remains testable is a *wrong column name*, and that now fails loudly (`TypeError`, plus the new
  field-by-field test).
- **`curated_ddi_pair_effective`'s determinism tail closed the moiety grain and not the class grain.** A
  class-grain row is identified by `(via_subject_class, via_class, relationship)` — `curated_class_interaction`'s
  live-unique natural key — plus `candidate_source`; `via_subject_class` was missing. Two class rules over one
  pair (one drug filed under two subject classes, which db/037's own §1 argues is ORDINARY since MED-RT files
  one drug under many classes) then tied on **every** key: `member_class` identical (same object class),
  `reviewed_at` identical because it defaults to `now()`, the TRANSACTION timestamp, so one `drugref curate` run
  stamps every ruling alike. `DISTINCT ON` fell through to **heap order** — writing X1 first yielded X1's
  mechanism, X2 first yielded X2's. Which mechanism and management text a prescribing client read was decided
  by physical row position, flippable by a per-source rebuild, a `VACUUM FULL` or a dump/restore, and **silent**:
  severity is equal, so no detector fires and `curated_grain_disagreement` never sees it (both rows are
  `class_rule`).
- **The class-grain guard did not cover `db/037`.** `cli.py` states the standing rule — *"a migration widening a
  view a guarded block reads must widen the guard in the same commit"* — and db/037 is the case it was not
  written for: it corrects `class_pair_rule_reach`'s ARITHMETIC and appends a column nobody read, while every
  name `class_grain_counts` reads still resolved under db/035. So on a db/035-or-036 database the guard stayed
  quiet, nothing raised, and the block printed counts from the OLD, OVERSTATED `max_pair_count` — `dead`
  under-reporting exactly the self-pair-over-a-one-member-class rule db/037 exists to surface, across precisely
  the window the guard's own docstring invokes ("every deployment between pulling this code and running
  `drugref migrate`"). `_RULE_COUNT` now names `shared_effective_member_count`; it cannot move the count,
  because every input to this view's arithmetic is a function of the three natural-key columns alone.
  **Verified on the real reference databases: `drugref_db036` raises the operator sentence, `drugref_db037`
  prints.** The previous round recorded `status` exiting 0 on db036 as evidence the new denominator was safe —
  it was evidence the guard was blind, and HANDOVER now says so.

**TWO TESTS PASSED FOR THE WRONG REASON, which is worth more than the fixes.** Both were over-determined
fixtures, and both had docstrings claiming the opposite:

- `test_the_moiety_grain_breaks_a_tie` said *"a view that dropped it would return an arbitrary row here and
  flake rather than fail."* It did not flake — **deleting `(rule_grain = 'moiety_rule') DESC` from db/037
  outright left the whole suite green**, because the fixture sourced the moiety rule from `MED-RT` and the class
  rule from `ONCHIGH`, and `'MED-RT' < 'ONCHIGH'` meant `candidate_source` — a LATER key — already picked the
  expected row. Fixed by sourcing both grains from `MED-RT` (legal: `class_pair_contraindication_source` admits
  exactly those two), which ties `candidate_source` and hands the decision to `via_subject_class`, non-NULL on
  the class row and NULL on the moiety row, so it favours the CLASS row and only the grain key can produce the
  expected answer.
- The caller's own `NULLS FIRST` was pinned by nothing: the unrankable-severity test drives the VIEW, never
  `effective_grades_for`, so removing `NULLS FIRST` from `curated_read`'s ORDER BY left fifteen tests green.
  The view would have sorted the unrankable row first and the Python caller re-buried it one layer up — the
  whole harm-direction argument defeated on the last hop.

**FACTUAL CORRECTIONS — comment rot shipped on day one, in a round whose own subject was comment rot.** The
`keys.py` line saying `_record` "keeps unpacking positionally" (it binds by keyword, and the block 50 lines
above argues at length that positional binding is the failure mode keyword binding removes) · **"415 lines over
88" was stale when committed** — 490 at that commit, **497** now — and it appeared in five places across two
files plus this one, in a passage arguing that a count which grows while the ceiling stands still is the
signature of an unstated convention. The ceiling is still **119** · `tests/ruff.toml`'s documented re-measure
command **produced no output at all**, because ruff resolves that very file's `line-length = 120` for a path
under `tests/`; it needs `--config 'line-length=88'`, which is the replacement for the
`--config 'lint.per-file-ignores={}'` the previous version passed for the same reason · db/037 said "~9" on
line 63 and "seven" on line 10 (issue 117) · six further errors in the new test files' own comments, including
a 378-line migration described as 200 lines, and a "cheap on this data, ~640 rules" that quoted the REFERENCE
database's figure for a test schema holding **zero** rows — which makes that test vacuous for both parametrised
views, now said plainly rather than papered over.

**Standing lesson, and it is not "write fewer comments".** Every one of these files documents its reasoning at
length and that is what let the review find the defects at all — a claim you can check is worth more than
silence. The lesson is narrower: **a comment that states a MEASUREMENT must name how to re-take it, and the
recipe must be run before it ships.** `tests/ruff.toml` now carries a working recipe, an instruction to APPEND
to the series rather than overwrite it, and an explicit warning that the override is load-bearing and its
absence has no symptom.

## The db/038 round (2026-08-15) — closing PR #113's four filed issues, suite 1516 → 1540

The four issues PR #113's review **filed rather than fixed** (114–117), taken as one round because three of
them touch the same read path and the fourth needed the migration the first one was already writing. One new
migration, **one new command**, one rename, one correction to a merged migration's prose. Suite **1516 → 1540**,
`ruff` clean, docs build clean.

### ⇒ ISSUE 114 WAS NOT OPEN WHEN THIS ROUND STARTED, AND IT SHOULD HAVE BEEN

`ed1ab5e`'s commit body reads *"Filed rather than fixed: #114 effective_grades_for has no consumer in src/,"* —
and GitHub's linker matched the literal substring **`fixed: #114`** as a closing keyword and closed it. The
sentence *declaring the issue unfixed* is what closed it. #115, #116 and #117 sit in the same sentence and
survived, because no keyword is adjacent to them: that asymmetry is what pins the mechanism rather than
inferring it.

**Fifth occurrence** (#31, #35, #40, #61, #114) — and the second using the **identical sentence template**, after
`92baaea` did it to #61 and this file documented the trap in full, named token adjacency as the mechanism, and
warned that "a colon in between does not save you". A prose rule that has failed five times is not a rule; see
the standing rule added above, and **[#118](https://github.com/cairn-ehr/drugref/issues/118)** for the
mechanical guard, which is the only intervention not yet tried.

### Issue 116 — `NULLS FIRST` fixed the sort and left the payload

**What db/037 got right and this round keeps:** an unrankable severity must sort ABOVE `contraindicated`, not
below `minor`, because under-warning is the harm direction. **What it left open:** inside a `DISTINCT ON` the
sort key does not merely SHOW that row, it makes it **WIN**, and the rankable competitor is discarded from the
view outright. The client then gets `severity_rank = NULL` with **no second row behind it**, and every form of
the threshold `GradedPair`'s own docstring tells clients to write drops it — SQL `<= 2` is UNKNOWN, Python
`<= 2` raises, `x and x <= 2` is silently False.

| competitor | NULLS LAST (pre-db/037) | NULLS FIRST (db/037) |
|---|---|---|
| `minor` (rank 4) | client sees `minor` | client sees the unrankable word — improved |
| `contraindicated` (rank 1) | client sees rank 1 | **threshold drops the pair entirely** |

**So db/037 traded one under-warning for a worse one, visible only in the case its test did not drive** — the
existing test grades the competitor `minor`, which is precisely why the suite could not see it.

**`db/038` § 1: a second column, never a changed one.** `effective_rank = COALESCE(severity_rank, 0)::smallint`
appended to both halves of `curated_ddi_pair` (CREATE OR REPLACE admits new columns only at the END, and
`curated_ddi_pair_effective` depends on it), and the effective view's ORDER BY now reads `effective_rank`
instead of `severity_rank NULLS FIRST` — the **same order**, 0 preceding 1 exactly as NULLS FIRST placed the
NULL, but ONE spelling of one rule. Two spellings is how this issue happened.

**COALESCEing `severity_rank` itself would have been the worse bug**, and the tests are written so it cannot
pass: a broken row would become indistinguishable from a genuine rank 0, destroying the only evidence the
schema is wrong. `severity_rank` stays NULLABLE; **both columns are asserted together** in every new test.

**`db/038` § 2: the fault reaches an operator.** A mitigation that hides its own trigger is how issues 74 and 76
happened, so `curated_unrankable_severity` (both curated tables, live rulings only) is read by
`curated_read.unrankable_severities` and printed as `drugref status`'s **sixth** block. **It counts RULES, not
expanded pairs** — one class rule expands to ~2,263 (db/035) and an operator fixes the rule — which also keeps
`ddi_candidate_pair`'s ~2.7 s scan (#75) out of every status run.

**`AND applies` IS LOAD-BEARING HERE FOR A NON-OBVIOUS REASON, and it is the one case reachable on a HEALTHY
database.** db/029's completeness CHECK is `(NOT applies AND severity IS NULL …)`, so a **withdrawn** ruling
carries no severity — and `NULL = anything` is NULL, so the LEFT JOIN finds nothing and `sk.severity IS NULL`
is TRUE. Without the filter the view would report **every withdrawn ruling in the overlay** as a schema fault,
a false positive growing with every correction a curator ever makes. Mutation-verified: delete that one
predicate and the withdrawn ruling appears.

### Issue 115 — a denominator that denominated three numbers, one of which was not in its population

`total` → **`rules_total`**, renamed and not aliased (a test asserts the old name is gone). `ungraded` and `dead`
are filters over the same `class_pair_rule_reach` tier, so they are bounded by it; **`disagreements` counts
PAIRS** — rows in `curated_grain_disagreement`, whose grain is the rule pair over the two-grain expansion — and
never was. Once class-grain content ships, `ClassGrainCounts(rules_total=7, …, disagreements=2263)` is the
EXPECTED shape, so `{disagreements} of {total}` would have been wrong by two orders of magnitude on the
operator surface. The three invariants are now **asserted**, not just described, and the disjointness of
`ungraded`/`dead` (via `HAVING max(max_pair_count) > 0`, #36) is stated so nobody reconstructs it as overlapping.

**COST, RECORDED RATHER THAN HIDDEN: `curation.py` went 500 → 523 lines** (520 in the db/038 round; the
PR #119 review added three), past rule 4. That is rule 3 against
rule 4, which this repo has ruled on twice (`cli_status.py`'s docstring): **move code, never shave comments.**
Measured onto [#89](https://github.com/cairn-ehr/drugref/issues/89) with the natural seam named
(`ClassGrainCounts` + `class_grain_counts` + `_RULE_COUNT`, ~90 lines, one consumer) rather than split inside a
correctness diff — db/030's own precedent for exactly this.

### Issue 117 — BOTH options, because they cover different halves

The `9` traces to issue 96's prose, quoted faithfully by db/035, never reconciled against #94's **seven**.
`db/038` § 3 re-issues the `COMMENT ON` with seven (db/027's precedent). db/035's **plain `--` comments cannot
be corrected by anything** — stripped at load, and the file is merged and immutable — so that half is the
standing rule added above.

**⚠ THE FIRST DRAFT OF THIS SECTION SHIPPED A REGRESSION, and the sentence above is how.** It read *"only the
figure changes, so a diff shows one word"* — measured against **db/035**. See § "The PR #119 review round"
below: the text being replaced was **db/036's**, and rebuilding from the wrong ancestor reverted db/036 § 1's
correction of the frozen `gap_key` spelling. The verification quoted here — `%nine ingested%` / `%seven
ingested%` — is exactly the shape of check that could not see it.

### Issue 114 — the consumer, and what building it actually taught

`drugref interactions <moiety> [--with <other>]`, in a new `cli_interactions.py` (the pattern `cli_policy`,
`cli_signing`, `cli_curate` and three more already follow; cli.py was 461 lines). No SQL in the handler.

**The issue's judgement that option 1 "would actually test the design" was correct.** The two questions a user
asks are not the same shape, and only building the command makes that concrete:

- `interactions X` is ONE lookup and can only ever return rules stated with X as SUBJECT — a genuinely partial
  answer, so it prints a note saying so. An unqualified empty list here reads as "these do not interact", which
  **drugref has not asserted**.
- `interactions X --with Y` does **TWO** lookups, which is exactly what `effective_grades_for`'s docstring
  prescribes — done in the caller, visibly, rather than folded into the library where it would hide that two
  lookups happened.

**Measured on the real ONC atazanavir/PPI entry**: `interactions <ppi> --with <atazanavir>` finds the rule
though it is stated the other way round, while `interactions <ppi>` alone correctly finds nothing and says why.
That asymmetry was a docstring paragraph until there was a command to feel it. Neither form ever says "safe" —
an absent rule is not evidence of absence — and a test screens the output for the specific verdicts drugref
must not make.

### An over-determined pin, found by mutation while changing what it pins

`test_the_callers_own_order_by_puts_an_unrankable_severity_first` — added by PR #113's review — put the
unrankable partner on the **smaller** uuid (`TESTUNIIG4` → `505e7055…`, `TESTUNIIG5` → `f06c401d…`), so
`partner_moiety` alone produced the expected order and **deleting the rank key from the caller's `ORDER BY` left
it green**. The severities are swapped now, so only the rank can produce the answer; the same mutation makes it
red. This is the third time `_a_pair_graded_by_both_grains`'s own lesson has applied — **a test whose expected
result is over-determined cannot fail** — and the only reason it was caught is that the round mutated a pin it
was editing rather than trusting it.

### Measured on `drugref_db038` (from `TEMPLATE drugref_db037` + `drugref migrate`, the SIXTH round running)

**Every published count byte-identical to `drugref_db037`** — `ddi_candidate_pair` 21,877 · `curated_ddi_pair`
255 · `curated_ddi_pair_effective` 213 · `open_question` 21,848 · `gap_unpopulated_contraindication` 13 ·
`condition_contraindication_expanded` 192,161 · `class_expansion_policy` 14 · `loaded_release` 6.

**And the new surfaces read correctly on real data**, which is what makes the migration content-neutral rather
than merely believed so: `effective_rank` differs from `severity_rank` in **0** of 255 rows and is NULL in **0**
(the COALESCE never fires on a healthy database, exactly as intended), and `curated_unrankable_severity` is
**empty**. `drugref status` prints `unrankable severities: none` as its sixth block.

**NO TIMING WAS TAKEN, and that is deliberate rather than an omission.** § 1 adds one `COALESCE` over a column
already selected and swaps one ORDER BY key for an equivalent one; § 2's view is a new read nothing else
depends on. [#112](https://github.com/cairn-ehr/drugref/issues/112) still owns the class-grain measurement, and
its precondition is unchanged — `class_pair_contraindication` is empty on every database in existence, so a
probe here would measure a join with nothing to join, which is precisely the mistake db/024's 59 s → 465 ms
precedent records.

## The PR #119 review round (2026-08-15) — suite 1540 → 1564, `db/038` edited in place

Five review agents plus hand verification against the live catalog. `db/038` was still unmerged, so every SQL
fix went into the file itself and `drugref_db038` was rebuilt — the ledger binds a *database*, not the repo.

### ⇒ THE HEADLINE: a `COMMENT ON` re-issue rebuilt from the wrong ancestor

**`COMMENT ON` OVERWRITES; IT DOES NOT MERGE.** Three migrations state a comment over
`gap_uncurated_class_interaction_rule` — db/035 § 6, db/036 § 1, db/038 § 3 — so the text a re-issue replaces is
**whichever ran last**. db/038 § 3 rebuilt from db/035 and therefore silently reverted db/036 § 1, restoring the
wrong `AXIS:` gap_key spelling and deleting the parenthetical that recorded the correction.

**WHY THAT MATTERS MORE THAN THE FIGURE IT CAME IN TO FIX.** `question_uuid = uuid5(gap_kind, gap_key)`, the key
is frozen and externally citable, and the real value is `CI_AXIS:` (`questions.py` emits `'/CI_AXIS:' ||
relationship` twice; four tests pin it literally). A consumer reconstructing the uuid from `\d+` on a running
node computes one that matches nothing **and gets no error** — db/036's own "hardest kind of wrong answer to
notice".

**⇒ THE TRANSFERABLE RULE, and it is new: A RE-ISSUED `COMMENT ON` MUST BE DIFFED *WHOLE* AGAINST THE *LIVE*
CATALOG TEXT, never against the migration file you happen to be reading.** db/038's verification grepped
`%nine ingested%` / `%seven ingested%` — scoped to the word being *changed*, and therefore structurally
incapable of seeing what else moved in the same overwrite. A check that only looks for what you set cannot
report what you dropped. `tests/test_class_grain_comment.py` now pins both halves of this comment and the
`curated_ddi_pair` precedence sentence, each with a guard test driving the text that actually shipped.

**A SECOND STALE CATALOG COMMENT, same theme.** `CREATE OR REPLACE VIEW` **preserves** comments, so db/037's
`COMMENT ON VIEW drugref.curated_ddi_pair` survived db/038 untouched — still prescribing `ORDER BY severity_rank
NULLS FIRST`, the column § 1 exists to stop clients thresholding on. That is the first thing `\d+` prints, so
the two column comments were corrected while the most-read statement of the rule still pointed at the wrong
column. Re-issued in § 1.

### Six mutations that survived the whole suite, and now do not

Verified by mutating and re-running, not by inspection:

| mutation | was | now |
|---|---|---|
| delete the **moiety arm** of `curated_unrankable_severity` | green | 3 tests fail |
| drop `AND c.applies` (moiety arm) | green | fails |
| drop `superseded_by IS NULL` (either arm) | green | fails |
| revert the **moiety half's** `COALESCE(severity_rank, 0)` | green | 2 tests fail |
| detector predicate `sk.severity_rank IS NULL` → `sk.severity IS NULL` | green | fails |
| delete the gap view's `HAVING max(max_pair_count) > 0` | green | fails |

**THE MOIETY ARM WAS THE PRODUCTION-DOMINANT ONE.** Every unrankable test in the db/038 round dropped the
*class* constraint and graded the *class* side; all 255 curated pairs on the reference database are
moiety-grain. The tell was visible in the round's own code: `test_a_withdrawn_ruling_is_not_an_unrankable_one`'s
in-test replacement view defines **only** the class arm and still passed.

**THE `COALESCE` PIN IS NOW GRAIN-AGNOSTIC** — `count(*) FROM curated_ddi_pair WHERE effective_rank IS NULL`
must be 0, with both grains graded `unrankable` so the COALESCE actually fires. A per-grain test would have to
be remembered again for a third half; the invariant kills the mutation on any half added later.

### The detector was keyed on the cause it imagined, not the condition that harms

`AND sk.severity IS NULL` tests whether the **join missed**. What does the harm is a **NULL rank** — that is
what `COALESCE` swallows, what wins the `DISTINCT ON`, and what discards the competing grade. The two coincide
only while `severity_kind.severity_rank` is `NOT NULL`. Drop that — squarely inside the fault family the view's
own COMMENT claims to cover, *"a dropped constraint"* — and you get **full harm, zero detection, and `drugref
status` printing an affirmative `none`** over a live ambiguity. Now `sk.severity_rank IS NULL`, which **strictly
widens** (a join miss makes every `sk` column NULL, rank included). § 1 wrote the ordering rule in one place for
exactly this reason and § 2 then spelled the same rule a second way.

### `rank 0` was a promise, not a rule — now a CHECK

db/038 argued the sentinel was safe because *"severity_kind's ranks start at 1"*. True, and unenforced: db/035
declared `severity_rank smallint NOT NULL UNIQUE` with no lower bound. A later migration adding a level **above**
contraindicated at rank 0 would make a real grade indistinguishable from the fault — **silently**, because
`curated_unrankable_severity` would stay empty (such a row *is* in `severity_kind`). Closed by
`CHECK (severity_rank >= 1)`, with a `COMMENT ON CONSTRAINT` saying why rank 0 is reserved.

### `severity_rank` had no Python reader at all

The whole argument for keeping it NULLABLE is that it is *"the only evidence the schema is broken"* — and
`grep -rn severity_rank src/drugref/*.py` returned docstrings, the field declaration and the column list, **and
no reader**. `cli_interactions.py` printed `effective_rank` alone, so a schema fault rendered as a bland
`rank 0` — and in every other numbering a reader has met, 0 means *least*. Here it means drugref cannot rank
this **and this row discarded a real grade for the same pair**. The line now banners `** UNRANKABLE ... **` and
names `drugref status`. Deferring it to the operator put the warning in front of everyone except the person
being under-warned.

### Two more over-determined pins (fourth and fifth occurrences)

`ClassGrainCounts`' disjointness assertion reduced to `1 + 0 <= 1`: its fixture built one rule that reached
pairs, so `dead` was always 0 and deleting the `HAVING` guard it claimed to pin left it green. Now builds a
genuinely dead rule via `_an_ungraded_class_rule(object_axis=...)` — which existed for this and said so in its
own docstring. And `test_the_command_embeds_no_sql`'s first assertion was
`"SELECT" not in source.upper() or "curated_read" in source` — the right disjunct is **always** true, because
`curated_read.effective_grades_for` is in that function's source. It could not fail whatever SQL the module
embedded.

**AND `cli_interactions` WAS MISSING FROM THE PROJECT-WIDE GUARD** (`test_curation_orphans.py`) whose own
comment states the discipline — *"covered from its first commit rather than from the round somebody notices,
which is how cli_curate came to be added late"*. Third time that paragraph has described a rule the list then
failed to follow. Added; the local substitute is now narrowed to the one thing the general guard does not check
(naming the view at all) and parses with `ast` rather than grepping, because this module's *docstring*
legitimately names `curated_ddi_pair_effective` while explaining why it must not query it.

### `GradedPair` now enforces its own identity

`effective_rank = COALESCE(severity_rank, 0)` was documented and separately assignable — a second place one
value can be written, which is the same drift db/038 diagnoses in db/037, one layer up. The harmful direction is
silent: `severity_rank=1, effective_rank=4` drops out of every `<= 2`. A `__post_init__` now raises rather than
repairs (repairing would hide a view regression). **The `UnresolvedTarget` precedent for declining one does not
transfer** — that check would restate the view's UNION *arm labels*, which a later migration legitimately
extended; `COALESCE(x, 0)` is a closed identity with no arms to grow. Stated in the docstring so the next reader
does not apply the precedent by analogy.

### Filed rather than fixed, because each needs a design call

[#120](https://github.com/cairn-ehr/drugref/issues/120) an unknown `moiety_uuid` renders identically to an
ungraded drug — **the one with a harm direction**; needs a registry-existence reader and `curated_read.py` is
scoped to the overlay, `classes.py` declares itself a writer, so placement is the open question ·
[#121](https://github.com/cairn-ehr/drugref/issues/121) an orphaned curated grade reads as "no curated grade"
(pre-existing; `curated_target_unresolved` already detects it *for the operator*) — **FIXED (2026-11-15)**:
`drugref interactions` now banners `INCOMPLETE` from `curation.orphaned_interaction_grades` ·
[#122](https://github.com/cairn-ehr/drugref/issues/122) all four `UndefinedTable` guards assert one cause as
fact, and `cli.main` prints only the outer message so `__cause__` reaches nobody — worst case is
self-referential, since a lost `severity_kind` is one of the faults this very view reports ·
[#123](https://github.com/cairn-ehr/drugref/issues/123) the detector sweeps 2 of the 5 tables carrying a
`severity_kind` FK; the status line is now labelled `(DDI grain)` so a bounded check stops reading as an
all-clear. **CLOSED (2026-11-15) by option 2**: `tests/test_unrankable_severity_reach.py` fails if any view
ranking `severity_rank` reads an FK table the sweep skips (there are SIX FK tables, not five:
`ddi_source_severity` is exempt in that test, with its reason stated).

### Re-verified after the edits

`drugref_db038` rebuilt from `TEMPLATE drugref_db037` + `drugref migrate`. **Every published count still
byte-identical** (figures unchanged from the section above). `effective_rank` differs from `severity_rank` in 0
of 255 rows and is NULL in 0; `curated_unrankable_severity` empty; the gap comment carries `CI_AXIS:` **and**
`seven ingested` **and** db/036's parenthetical; `curated_ddi_pair`'s comment prescribes `effective_rank` and no
longer prescribes `severity_rank`; `CHECK (severity_rank >= 1)` present. Suite **1564 passed**, `ruff` clean.

## The guard round (2026-08-15) — issues 118, 120, 122; suite 1564 → 1598, NO migration

**The first round since 5c.1 that touches no `db/*.sql` at all.** `db/038` merged with PR
[#119](https://github.com/cairn-ehr/drugref/pull/119) (`20c4701`) and is therefore **FROZEN**; every defect
closed here was fixable in Python, which is why they were separable from a schema round in the first place.
Three issues, three new modules (`commit_lint.py` 175, `registry_read.py` 64, `migration_guard.py` 144), one
shipped git hook. **Ten mutations were run against the new branches and all ten fail** — the list is at the end
of this section, because "an over-determined test cannot fail" has now cost this project five rounds.

### ⇒ THE HEADLINE: THE COMMIT GUARD FOUND A SIXTH OCCURRENCE ON ITS FIRST RUN, AND IT HAD GONE UNCOUNTED

Issue 118 was filed against **five** commits that closed an issue nobody meant to close — #31, #35, #40, #61,
#114. Running the finished check over the **whole history** flagged 14, and the sixth issue was **#108**:

> **CORRECTED BY THIS ROUND'S OWN REVIEW.** The split was first recorded here as *"6 accidental and 8
> deliberate"*. It is **10 accidental and 4 deliberate**: four of the fourteen re-closed an
> **already-known** issue by QUOTING the offending sentence while documenting the rule — `e3d8322`,
> `8709d98`, `180d613` (all `fixed: #61`) and `5353bbb` (`fixed: #114`). **Writing about this bug re-arms
> it**, which is the strongest single argument for the guard and was the part the first count filed under
> "deliberate". Six ISSUES, ten COMMITS. A commit count is also why `_REPORT` can say #114 was closed
> "twice" while the issue list says six — both are true, of different things.

```
293758c  Filed rather than fixed: #108 (make max_pair_count exact), #109 (mirror-oriented rule
         pairs), #110 (ship the precedence as a view), #111 (...), #112 (...).
```

`gh api repos/cairn-ehr/drugref/issues/108/timeline` names it exactly: **`closed at 2026-08-14T12:16:38Z by
commit 293758c`**, while #109–#112 in the same sentence stayed open. Same sentence as `ed1ab5e`, one round
EARLIER, and **every document in this repo said five** — this file, ROADMAP, HANDOVER and issue 118 itself.

**THE LESSON IS NOT THE ARITHMETIC, IT IS WHY THE ARITHMETIC WAS WRONG.** This failure is silent *by
construction*: nothing announces it, so the only way to count it is to go looking, and every count taken by
hand has undercounted. **The count was the evidence the prose rule was failing**, so an undercount understated
the case for fixing it — for a whole round. #108 was in fact fixed later by db/037, so unlike #114 no work was
lost; **that is luck, not a mitigation**, and it is exactly the coincidence that let the occurrence pass
unnoticed.

### What ships for 118, and the one thing that deliberately does NOT

`.githooks/commit-msg` (a short `sh` dispatch — **the line count is deliberately not written down here**; the
file said "three lines" in its own header while being six, and this section said 24, which is the two-homes
failure this repo keeps paying for) + `drugref.commit_lint` (pure), installed with
**`git config core.hooksPath .githooks`** — recorded in § "How to run / test", and **already installed in this
checkout**, so the round's own commit was the guard's first live exercise.

- **The predicate is TOKEN ADJACENCY, matched per LINE.** `[^\S\n]*` for the gap rather than `\s*`, because
  `\s` spans the newline: a body ending "... and this is fixed." above a line opening "#115 is next" would
  otherwise be rejected for a pairing GitHub never makes.
- **Both spellings.** Bare `#N` is the commoner form in this repo's prose (about 3:1 across `docs/` — an
  earlier version of this bullet claimed "every issue in `docs/`" uses the URL form, which is backwards), but
  the markdown link `[#120](https://github.com/cairn-ehr/...)` is used throughout ROADMAP and PROJECT-NOTES,
  so a body pasted from either carries URLs and GitHub closes on those too. Missing either is a false
  negative, which is the direction this module refuses.
- **⇒ ONLY GIT'S OWN TRAILING BLOCK IS STRIPPED, AND THE FIRST VERSION GOT THIS BADLY WRONG.** It dropped
  *every* line starting with `#`, justified by "git strips them before the commit exists". **That is true of
  an EDITOR commit and false for `git commit -m` and `-F`**, where cleanup is `whitespace`, not `strip`, and
  `#` lines are stored verbatim — measured with real git, `-m $'feat: x\n\n## Done\n# fixes #999'` stores the
  line and GitHub closes 999, with the guard silent. **A silent close produced by the guard's own blind
  spot.** Not a contrived shape either: this project pastes bodies out of HANDOVER and ROADMAP markdown, whose
  headings begin with `#`, and the history already holds sixteen such body lines. It now truncates at git's
  own block marker (`# Please enter…`, `# On branch `, or the scissors line) and **scans everything else** —
  so a branch named `fix/closes-118` is still safe, and `core.commentChar` set to something else now makes
  `#` lines scannable rather than invisible, which is the correct direction.
- **The escape is `--no-verify` alone. The `Closes-intentionally:` trailer the issue proposed is NOT shipped,
  and the reason is worth keeping**: that exact spelling would not close anything on GitHub — `-intentionally:`
  sits between keyword and reference, so the linker never matches — so it would have been a **second vocabulary
  whose name states the opposite of its effect**, which is the defect this repo keeps paying for.
- **The shell wrapper is exercised by a subprocess test, not just the Python.** Three pieces (pure function,
  `__main__`, `sh` script) and the first two being green says nothing about whether the third finds an
  interpreter or propagates an exit code. **A hook that exits 0 on every message is indistinguishable from no
  hook**, which is issues 74/66/76's "a gate that exists and never fires" in a new place.
- **Scope limit, and it is now its own issue**: GitHub also parses **PR descriptions**, which no commit hook
  can see — [#124](https://github.com/cairn-ehr/drugref/issues/124). It needs no new logic, only a second
  caller of `closing_references` and a workflow, plus an opt-out that is not itself a string GitHub parses as
  a close. **Its count is UNKNOWN rather than zero: nothing has measured that surface.** (**Done and measured
  2026-12-17**, § "A PR description that closes an issue by accident fails CI".)

### Issue 120 — an absence about the OVERLAY, printed as an answer about a DRUG

`drugref interactions <uuid>` printed `no curated grade` both for a drug drugref knows and has not graded (the
ordinary case — the overlay is small on purpose) and for a uuid naming **nothing in the registry**, exit 0
either way; the pair form additionally asserted "drugref holds no curated grade for this pair in either
direction" about a pair that may not exist. **Reachable with no typo at all**: `--with` is documented as "a
second moiety_uuid" and a `class_uuid` parses identically.

**The fix is a read of the IDENTITY SPINE, in a module of its own** — `registry_read.known_moieties`, one
`= ANY(%s)` against `substance_moiety`. **Neither existing candidate was right, and the argument is the
boundary itself**: `curated_read.py` opens by scoping itself to "the curated overlay", and that scope is the
whole reason the view cannot answer this; `classes.py` declares itself "the ONLY module that writes the
classification tables". `cli_interactions.py` stays SQL-free.

- **Existence is checked BEFORE the self-pair branch**, and the ordering is pinned by a test. `interactions X
  --with X` where X names nothing satisfies both conditions, and "the two moieties are the same drug" is a
  confident claim about a drug that does not exist — the same shape as 122's guards.
- **Exit 2, like the self-pair** ("nothing was asked, so nothing was answered"), so a script gets a signal
  rather than a banner a human may scroll past — #82's objection applied here.
- **No grade block is printed at all** beside the banner: an empty block would restate the ambiguity.
- **The old test asserted the DEFECT as the contract** — `== 0` and `"no curated grade" in out` — so it was
  replaced, not extended. It is the fourth test in this project found pinning the wrong thing.

### Issue 122 — a guard may not assert a cause it has not confirmed

Four blocks answered every `UndefinedTable` with one cause stated as fact ("this database predates db/0NN. Run
`drugref migrate`"). 42P01 has more causes than a pending migration: a wrong `search_path`, a role without
USAGE, a manual repair, or a **base table** of the view being gone.

**⇒ AND THE WORST CASE IS SELF-REFERENTIAL.** "A restore that lost the vocabulary table" is one of the three
faults `curated_unrankable_severity` exists to REPORT. Drop `severity_kind` and the view goes with it → the
operator is told the database predates db/038 → **migrations are ledger-backed and db/038 is recorded applied,
so `drugref migrate` is a NO-OP** → status prints the same sentence again. **A closed loop, authored by the
detector whose purpose is diagnosing that exact fault.**

**⇒ PROBING THE RELATION ALONE DOES NOT CLOSE IT, which is the finding worth carrying forward.** In the CASCADE
case the view really *is* absent, so absence-alone still reads as "behind on migrations". **THE LEDGER IS THE
ONLY DISCRIMINATOR.** Two booleans, four states, one wording (`migration_guard.guard_message`, **pure** — no
connection, so all four are tested without constructing four broken schemas):

| relation | migration in ledger | what the operator is told |
|---|---|---|
| absent | not applied | the original sentence: predates db/0NN, run `drugref migrate` |
| **absent** | **applied** | **DROPPED, not pending — `drugref migrate` is a NO-OP and will print this again** |
| present | not applied | the `UndefinedColumn` shape: right relation, older columns — run `drugref migrate` |
| present | applied | **NOT a missing migration** — look at search_path, USAGE, a dropped base table |

- **Every branch carries `exc.diag.message_primary`.** `raise ... from exc` *looks* like it preserves the
  cause, and `cli.main` prints only `f"drugref: {exc}"` — `__cause__` is never rendered, so
  `relation "drugref.severity_kind" does not exist`, the one string that resolves this in five seconds,
  reached nobody.
- **`db.missing_relations` ROLLS BACK FIRST, and that is the point of the function.** `connect` uses psycopg's
  default `autocommit=False`, so the caught error has ABORTED the transaction; without the rollback the probe
  raises `InFailedSqlTransaction` **from inside the guard** and replaces a wrong-but-readable sentence with an
  unrelated traceback — strictly worse than the defect. Pinned by a test that aborts the transaction with the
  real error first.
- **`db.migration_applied` matches `NNN\_`, never a bare substring**, and the control has teeth: substring
  matching errs in the harmful direction — it reports a migration applied when it is not, so the guard tells an
  operator **not** to run the migration that would fix them.
- **A FIFTH GUARD, on the clinician path.** `curated_read.effective_grades_for` had none, unlike all four
  status readers: on a db/035–db/037 database the view exists without `effective_rank`, so `UndefinedColumn`
  escaped as a raw traceback — exactly what `cli_interactions.register()`'s own comment says the `uuid.UUID`
  typing exists to prevent, left out at the one command a clinician runs.
- **Each guarded view name now has ONE home**, exported by the module owning its read (`curated_read.
  EFFECTIVE_VIEW` / `UNRANKABLE_VIEW`, `curation.UNRESOLVED_VIEW`, `class_grain_read.CLASS_GRAIN_VIEWS` since #177,
  `signatures.BACKDATED_VIEW`). A guard carrying its own copy would survive a rename and then probe a relation
  that no longer exists, **reporting a healthy database's view permanently absent**. This is also what keeps
  `test_the_command_reads_the_view_only_through_curated_read` passing unweakened — that test caught the second
  spelling, and the right answer was to remove the copy, not to relax the test.

### The ten mutations, all of which fail

`db.missing_relations` without its rollback · `db.migration_applied` by bare substring · `guard_message`
ignoring the ledger · the DROPPED branch prescribing the no-op anyway · the "predates" branch dropping the
Postgres detail · `cli_interactions` skipping the existence check · the clinician guard dropping
`UndefinedColumn` · `commit_lint` without the adjacency constraint · `commit_lint` scanning git's comment
lines · `registry_read` reporting an absent moiety as known.

### Traps and standing notes

- **A CRUDE AUTOMATED RE-WRAP CORRUPTED PRE-EXISTING CODE, and `git checkout` was the fix.** Two scripted
  passes at reflowing over-long comment lines merged `@dataclass` field declarations into one line and split an
  f-string mid-literal — in `db.py` it damaged `referenced_vocabulary`, which this round never touched.
  `ruff check` caught all of it as `invalid-syntax`. **Reflow prose by hand, or restore from git and re-apply**;
  a regex that cannot tell a docstring paragraph from a field list will eventually meet a field list.
- **`_Conn` (tests/test_curation_orphans.py) grew two probe answers rather than being replaced by a fixture,
  and the reason is a real constraint**: the DROPPED state is *absent WHILE its migration is applied*, and
  producing it against the session-scoped migrated database means **committing** a DROP — breaking every test
  after it. Dropping a view inside the rolled-back `conn` fixture does not work either, because
  `missing_relations`' own rollback undoes it. The pieces are each tested where they can be tested honestly:
  the four messages purely, the two probes live, the wiring on a stub.
- **`questions.py` is 568 lines and was never on issue 89's list** — measured at `HEAD`, so pre-existing.
  `curation.py` moved 523 → 534 here (the two exported constants). Both recorded on
  [#89](https://github.com/cairn-ehr/drugref/issues/89).

## The guard round's own review (2026-08-16) — suite 1598 → 1644, still no migration

Six specialist agents over the round above, on its own diff. **Two of the three guards it shipped did not
work, and one test asserted the inverse of its name while green.** Every finding below was reproduced before
it was fixed, and **thirteen mutations were run against the fixes — all thirteen fail**. The theme is uniform
and worth naming, because it is the round's own thesis turned back on it: *a guard may not assert a cause it
has not confirmed* — and the round asserted, without confirming, that its hook ran, that its fallback ran,
and that its tests could fail.

### ⇒ 1. The hook's `python3` fallback aborted every commit

`commit_lint.main` was annotated `argv: Sequence[str] | None`, a PEP 604 union **evaluated at import time**.
The fallback runs whatever `python3` the OS ships — 3.9.6 on current macOS — where that raises
`TypeError: unsupported operand type(s) for |`. Exit 1 rejects the commit, so on that path **no commit could
be made at all**, clean ones included. The branch whose entire justification is *"still gets the guard rather
than silently getting none"* delivered a hard block plus a traceback.

Reachable wherever `uv` is off the hook's `PATH`: GUI git clients (VS Code, Tower, GitHub Desktop) and many
CI images. **The existing subprocess test ran with the ambient `PATH`, so line 24 had never executed.**

Fixed with `from __future__ import annotations`, and `commit_lint` now imports stdlib only, deliberately, so
the fallback stays version-portable. **Two new tests, and the second is the one that matters**: a test that
only asserts the bad message is rejected passes on a module that cannot be imported, because a crash also
exits non-zero. *"Rejects the bad message"* and *"rejects everything"* are the same observation until
something asserts the good message survives.

### ⇒ 2. The hook was blind to `git commit -m` — see § "What ships for 118" above

Recorded at the bullet itself rather than twice.

### ⇒ 3. Two real-database guard tests were vacuous, and asserted the inverse of their names

`test_a_database_predating_db038_is_told_to_migrate` and its class-grain sibling set up a fault with
uncommitted DDL, then called a guard whose **first action is `conn.rollback()`** — which put the dropped view
straight back. The guard then probed a healthy database and answered *"this is NOT a missing migration"*,
the precise opposite of both test names and both docstrings. They passed because `match="drugref migrate"` is
a **substring of all four** of `guard_message`'s messages: two prescribe it, two say it would do nothing.

**The mechanism was already written down** — the bullet three items above says "dropping a view inside the
rolled-back `conn` fixture does not work either, because `missing_relations`' own rollback undoes it" — and
the two tests it applies to were left alone anyway. Knowing a trap and checking for it are different acts.

Both now assert a **branch-unique** string (`"predates db/NNN"`, `"is DROPPED"`, `"NOT a missing migration"`,
`"an older shape"`) and say in their docstrings which branch a rolled-back fixture can actually reach. **This
is not a production defect**: nothing restores a dropped view in the field.

### The rest, in one list

- **`db.migration_applied` read `drugref.schema_migration` unguarded, from inside the guard.** The ledger is
  created by `db.apply_migrations`, not by any `db/*.sql`, so a hand-replayed or selectively-restored database
  has every view and no ledger — and the surviving traceback then named `schema_migration`, *not* the relation
  the operator was reading, while `cli.main` (which catches only `RuntimeError`) rendered no sentence at all.
  **Both probes are now wrapped**, and a failed probe is a **fifth state** that leads with the original error.
- **`migration="38"` for `"038"` silently restored the closed loop.** The pattern `38\_%` matches no
  zero-padded row, so every caller was told its migration was unapplied. `"%"` fails the other way, reporting
  every migration applied. `db.migration_applied` now **rejects anything that is not three digits**, and a
  test checks all five call-site literals against the files in `db/`.
- **The `\_` escape had nothing holding it.** Both rows in its test failed to match with *or* without the
  backslash. `5001_a_migration_one_digit_longer.sql` is the row that makes it load-bearing.
- **Two of five call sites caught `UndefinedTable` alone**, making `guard_message`'s `UndefinedColumn` branch
  unreachable from both — the standing rule db/035 wrote in prose, lost twice in the round that quoted it.
  `migration_guard.WRONG_SHAPE` is now one tuple and `migration_guard.guarded` the one context manager;
  `import psycopg` fell out of all three CLI modules as a result.
- **`consequence.capitalize()` lower-cased the remainder**, rendering `DISCARDS` as "discards" and `NULL rank`
  as "null rank" in three of four branches — untestable by construction, since the only test asserting the
  consequence sat on the fourth. **The refuted branch also named three causes that cannot produce the state it
  describes** (schema-qualified reads make `search_path` irrelevant; missing `USAGE` raises 42501, uncaught;
  Postgres refuses to drop a base table under a live view). Both fixed; the branch now says it cannot narrow
  further and hands over Postgres's own message.
- **#120's banner repeated #122's defect in its own voice**: its three causes all blame the operator's typing,
  and on a migrated-but-never-ingested database every uuid lands there and none applies.
  `registry_read.registry_is_empty` now separates the two. The registry read itself — **the first relation
  `interactions` touches, added by #120** — was also the only unguarded one, and now uses `guarded` too.
- **`CLASS_GRAIN_VIEWS[0]/[1]/[2]`** gave one tuple two incompatible jobs; `[1]` and `[2]` are interchangeable
  at the SQL level, so swapping them silently reported the disagreement count as ungraded. Three named
  constants now, with the tuple **derived** from them, so its order stops mattering.
- **The report counted matches, not issues** — "would CLOSE 2 issues" for one issue named twice, and a
  suggestion reading "issue 114, issue 114". Deduped on `int`, displayed as written.
- **Smaller**: `errors="replace"` so an undecodable message reports instead of tracebacking; plural agreement
  (`A, B, C are missing`); `_said` collapses psycopg's `LINE 1:`/caret block so it cannot break the sentence
  it is spliced into; `raise_missing` rejects an empty `relations` **and a bare string** (a missing trailing
  comma probed the name one character at a time); the hook now triages `uv`'s exit status instead of
  forwarding it, so a stale lock no longer rejects a good commit.
- **Test coverage that did not exist**: the `signature_backdated` guard had **none** — that call site had never
  executed. Nor had `exc.diag.message_primary`: every guard test hand-builds its exception, where
  `message_primary` is `None`, so all of them were validating the `str(exc)` fallback. Nor seven of the nine
  closing keywords, the plural unknown-uuid branch, or the `\b` word boundary.
- **Comment accuracy**: the test constants were **paraphrases** of the offending commit bodies while claiming
  to be verbatim — in a file whose own comment says "a paraphrase of a token-adjacency bug is a different
  input". They are now copied byte for byte, and `ed1ab5e`'s real four-line block is a better input than the
  paraphrase was: it names five issues, closes one, and puts `#115` at the start of the line after one ending
  in a comma, which is the cross-line case the gap class exists for.

## The 5c.3 source evaluation (2026-08-13) — OnSIDES and DrugCentral, measured rather than assumed

Both sources were licence-checked during 5c.2 and recorded as "worth evaluating". They have now been retrieved
and measured, before any commitment to `5c.3`'s shape. **The headline: the paragraph above was right about
DrugCentral and wrong about OnSIDES, in the specific way a licence check cannot catch — a source can be
perfectly clean and simply not contain the data you want.**

### OnSIDES carries NO interaction content, and cannot be made to

Licence re-confirmed at the source: code **MIT**, data **CC BY 4.0** in a separate `LICENSE-DATA`, attribution
by citation (Tanaka et al., *Med* 2025, PMID 40179876). Latest code release **v3.2.1** (2026-07-20); latest
**data** release **v3.1.1** (2026-04-22), one 84.9 MB zip. So the clearance stands — and is irrelevant, because:

- **The schema has nowhere to put a second drug.** All eight shipped CSVs (seven of them tables in
  `schema/postgres.sql`; `high_confidence` ships without one): `product_label`, `product_adverse_effect`
  **(product_label_id, label_section, effect_meddra_id, match_method, pred0, pred1)**,
  `vocab_meddra_adverse_effect`, `vocab_rxnorm_{ingredient,product}`, `product_to_rxnorm`,
  `vocab_rxnorm_ingredient_to_product`, `high_confidence`. The unit is one label × one MedDRA term. **A pair has
  no representation.**
- **Measured over all 6,928,666 rows** (streamed from the release zip): sections `AR` 5,283,772 · `WP` 1,196,843
  · `BW` 59,644 · `NA` 388,407. **Exactly ONE interaction-flavoured term exists in the whole MedDRA vocabulary
  OnSIDES ships** — `10022527 "Interaction with alcohol"` (LLT) — used by **13 rows**. There is no
  `Drug interaction` PT at all. **The predicate is stated so the claim can be refuted rather than trusted:** of
  the **6,423** rows in `vocab_meddra_adverse_effect.csv`, exactly **one** contains the case-insensitive
  substring **`interact`** in any column. A weaker predicate than a curated concept list, deliberately — a
  substring this broad *over-*matches, so finding one hit is the strong form of the result.
- **The hope recorded in 5c.2 was that Warnings and Precautions is "where interaction warnings live". WP is
  parsed — 1.2M rows of it — and it yields adverse-effect terms, because that is what the model extracts.** The
  section is right; the extraction target is not. Getting a partner drug out of it is a different task (drug NER
  + relation extraction), not a threshold change.
- **OnSIDES does not read the section that does carry interactions.** Its US pipeline
  (`snakemake/us/parse/Snakefile`) enumerates seven LOINC section codes — AR `34084-4`, BW `34066-1`, WP
  `43685-7`, WA `34071-1`, PR `42232-9`, SP `43684-0`, OV `34088-5` — and **`34073-7` DRUG INTERACTIONS is not
  among them.**

**What OnSIDES is still good for is exactly what ROADMAP already said: the *method*, MIT-licensed.** The label
fetch, the section split by LOINC code, the annotation/train/threshold loop, the RxNorm bridge — all reusable.
The *data* release is not a DDI source and must stop being listed as a candidate one.

### SPL section 7 is the real material, and it is public and rich

Verified against a live DailyMed label rather than from the spec: prescription SPLs carry
**`34073-7` DRUG INTERACTIONS SECTION** alongside the 27 other sections. Tizanidine
(`8d0b2b22-e1df-4ad5-92e6-f9a369108e4b`) states, in 690 characters, exactly the ONC floor entry drugref already
ships — *"Concomitant use of tizanidine with strong cytochrome P450 1A2 (CYP1A2) inhibitors (e.g., fluvoxamine,
ciprofloxacin) is contraindicated"* — plus a distinction **drugref currently cannot express**: strong CYP1A2
inhibitors are contraindicated, **moderate or weak** ones are "avoid concomitant use". MED-RT's
`Cytochrome P450 1A2 Inhibitors [MoA]` is one undifferentiated class. **That is a finding for 5c.3's design, not
a defect to file**: the label's grain is (drug × inhibitor class × *potency band*), and a schema that cannot
carry the band will either over-warn or drop the qualifier silently.

**Scale, roughly measured — and it took THREE attempts, each wrong in a different way, which is the point.**
DailyMed holds **158,508** SPLs (`/services/v2/spls.json` → `metadata.total_elements`, re-checked 2026-08-13).

1. A first **25**-label sample said 3 carried section 7. It had landed on a run of OTC sunscreens — **sampled
   without classifying at all.**
2. A **50**-label re-sample, classified, was recorded here as *"14 of 23 prescription, 0 of 17 OTC"*. **That
   tally accounts for only 40 of its 50 labels and is superseded** — the missing 10 were never written down, so
   the sample could not be checked, only believed.
3. Re-measured 2026-08-13, and this one **closes**: five pages × 10, each label classified by its **document-type
   code** — `34391-3` prescription, `34390-5` OTC — with `34073-7` looked up among the label's own LOINC codes.
   **14 of 16 HUMAN PRESCRIPTION labels carry `34073-7`; 0 of 30 HUMAN OTC do**; the remaining 4 are neither
   (2 × `50577-6`, 2 × `81203-2`, both animal/bulk). **16 + 30 + 4 = 50.**

**The classification step has its own trap, found while fixing the arithmetic: do NOT key on `displayName`.** It
carries case variants in the same 50-label draw (`HUMAN OTC DRUG LABEL` *and* `Human OTC Drug Label`), and the
first LOINC-coded element in a document is not reliably the document type — one label in the 50 opened on
`RECENT MAJOR CHANGES SECTION`. Key on the code.

Still a small sample, indicative only — **re-measure, never re-quote.** What it supports is not a rate but a
requirement: the material is on prescription labels specifically, and **a 5c.3 that samples DailyMed without
filtering by document type will mis-measure its own corpus exactly as attempts 1 and 2 did.**

### DrugCentral DOES carry a real DDI table, and it is worth a slice

Licence re-confirmed at the source: **CC BY-SA 4.0** (`drugcentral.org/privacy` links the legalcode), no
registration, one 1.4 GB gzipped `pg_dump`. Bundle-OK *because* drugref's data layer is itself share-alike.
**Its DDI content is no longer unverified** — measured by streaming the dump and extracting the `ddi` COPY block:

- **7,621 rows**, shape `(drug_class1, drug_class2, ddi_ref_id, ddi_risk, description, source_id)`, table
  comment *"Drug-Drug and Drug class - Drug class interaction table"*. Severity vocabulary is small and
  reference-scoped: `Significant` 5,264 · `Critical` 2,307 · `Potentially significant` 26 · `Avoid combination`
  15 · `Contraindicated` 9. Every row carries a `description` (none empty).
- **Both endpoints are free text in a `varchar(500)`, mixing drugs and classes with no code at all** — the
  integration cost is a resolution problem, and it was measured against this project's own registry rather than
  guessed. Of **970 distinct endpoint names**: **860 match a `substance_moiety.display_name`** exactly
  (case-insensitive), **8 match a MED-RT class name**, **102 match neither**. **7,000 of 7,621 pairs (91.9%)
  have both endpoints keyable today**, 6,973 of them moiety × moiety.
  **⇒ THE CLASS HALF OF THAT SENTENCE IS WRONG IN BOTH ITS NUMBER AND ITS AUTHORITY, corrected by the
  2026-08-23 re-measurement — see § "The DrugCentral re-measurement" below.** It is **4**, not 8, and all
  four are **MeSH** classes, not MED-RT ones; the residue is therefore **106**, not 102, and *keyable* is
  **6,991 (91.7%)**, not 7,000. Re-measured against the db/034-era registry the original run used, so it is
  not a schema-drift artefact. The moiety half — 860, 6,973, 6,941, 604, 6,337 — reproduces EXACTLY.
  **⇒ FOUR DENOMINATORS LIVE IN THIS SECTION AND THEY ARE NOT INTERCHANGEABLE — read this before re-quoting any
  of them.** *Keyable* (**7,000**) counts moiety-**or**-class matches; *moiety × moiety* (**6,973**) is the
  subset with two moiety endpoints, and the **27**-row difference is the rows with exactly one class endpoint.
  *Unresolvable* (**648**, below) is `7,621 − 6,973` — it is the complement of the **moiety** figure, not of the
  keyable one, which is why `7,621 − 7,000 = 621` does **not** equal it. Finally those 6,973 **rows** collapse to
  **6,941 distinct unordered pairs**, and it is the 6,941 the overlap arithmetic runs on. Rows, pairs and
  distinct-pairs are three different units; quote **6,941** downstream and none of the others.
- **The 102 unmatched split into two different jobs, and conflating them would under-cost the slice.** **87** are
  INN spellings against drugref's UNII-derived (USAN) names — `ciclosporin` (100 uses), `dicoumarol` (65),
  `ethinylestradiol` (47), `acetylsalicylic acid`, `amfetamine`, `methylthioninium chloride`, `suxamethonium`:
  a synonym bridge, not new data. The other **15 are base names whose *forms* drugref carries but whose base it
  does not** — `azithromycin` (40 uses) exists only as `azithromycin dihydrate` / `anhydrous` / `monohydrate`,
  `heparin` only as `heparin sodium`, `norepinephrine` only as `norepinephrine bitartrate`. That is the
  composition tree's job (slice 3), not a synonym list. **The 15 is a prefix heuristic and reads slightly high**
  — `glycerol` "matches" `glycerol 1,3-dimethacrylate`, a different substance — so treat it as the shape of the
  problem, not a count to quote.
- **The grain is overwhelmingly the one drugref's moiety rule already handles.** Despite the table's name, only
  8 endpoint names are classes at all, so this is not a second class-grain problem.
- **It does NOT close the QT gap (issue 93).** Three rows in 7,621 mention QT or torsades, and two of them are
  a high-/moderate-risk `... QT Prolonging Agents` self-pair — **class names with no member list**: `pharma_class`
  (25,687 rows) contains the string `QT` **zero** times, so the dump names those populations and never defines
  them. Issue 93 restated, not solved. **The exact class strings were NOT recorded verbatim** — this file and
  ROADMAP quoted them with the risk words in opposite order (`High/Moderate` vs `Moderate/High`), which is proof
  that neither was transcribed rather than paraphrased, and the dump is not retained locally to settle it.
  **⇒ SETTLED 2026-08-23, and transcribed at last: `High Risk QT Prolonging Agents` and
  `Moderate Risk QT Prolonging Agents`.** The `pharma_class` zero reproduces. **And the sharper fact neither
  file recorded: all THREE QT rows are `ddi_ref_id = 3` (Lexicomp), so every one of them is already excluded
  by rule 6.** Issue 93 is not merely un-closed by DrugCentral — the QT content is in the half drugref may
  not bundle at all. **The remaining routes to a QT list are unchanged: re-derive from SPL, or
  use the owner's Holbrook-group archive — which needs WRITTEN permission first, to the standard issues 6 and 25
  are held to.** (Recorded here because it had lived only in HANDOVER, whose history is disposable.)
- **Staleness is the real cost:** the only published dump is **`drugcentral.dump.11012023.sql.gz`**, `dbversion`
  **54**, dated **2023-11-01** — approaching three years old, and the download page has offered no newer one.
  A rebuildable projection pinned to a 2023 release is honest (provenance is recorded per `ingest_run`), but it
  is a floor that does not refresh.

**⇒ THE RULE-6 QUESTION WAS THE WHOLE EVALUATION, AND IT ANSWERS CLEANLY — but only because the answer was read
rather than inferred from DrugCentral's own CC BY-SA.** Every `ddi` row cites one of **three** references, and
the `reference` table names them:

| `ddi_ref_id` | rows | what it actually is | rule 6 |
|---|---|---|---|
| **2** | **7,571** | **VHA National Drug File – Reference Terminology (NDF-RT)** | **clean** — US federal work, and **MED-RT's own predecessor** |
| 1 | 13 | *Stockley's Drug Interactions*, Karen Baxter, 2010, **ISBN 0853699143** | **copyrighted book** — out |
| 3 | 37 | **Lexicomp Online**, Wolters Kluwer Health | **commercial compendium** — out |

**Bundle `ddi_ref_id = 2` only.** A CC BY-SA licence over a compilation is not evidence of the right to
relicense a third-party compendium inside it, and two of the three references are exactly that. **The exclusion
costs nothing measurable, which is the nice part: all 50 non-NDF-RT rows are also the rows whose endpoints do
not resolve** (they are class-named — `MAOIs or RIMAs`, `Strong CYP3A4 Inhibitors`), verified by the resolution
run — 648 unresolvable rows over the whole table, 598 over the NDF-RT subset, a difference of exactly 50.
**⇒ THE 648/598/50 ARITHMETIC REPRODUCES EXACTLY. Two things in the sentence around it do not.** (a)
**`MAOIs or RIMAs` is not an ENDPOINT** — `drug_class1`/`drug_class2` carry the letters `MAOI` on **zero** of the
7,621 rows, and the endpoint string this example was reaching for is `Monoamine Oxidase Inhibitors`, so the
example above was paraphrased from memory rather than read. **It does exist in the table, though, in a column
neither this note nor the correction that first fixed it was looking at:** `ddi.source_id` carries `MAOIs or
RIMAs` on **10** rows and the shorter `MAOIs` on **3** more — **all 13 of them `ddi_ref_id = 1`**, which is every
Stockley's row and nothing else, i.e. entirely inside the half rule 6 excludes. Re-derived 2026-08-23 against the
recorded extract; the over-general first correction is § "The DrugCentral ddi ingest"'s own finding. (b) *"the rows whose endpoints are class-named"* reads as BOTH endpoints and — measured directly against
`ddi.tsv` during the PR-150 review — **21 of the 50** carry an ordinary drug name at one end; at least three
rows have an ordinary drug at one end (`fusidic acid`, `methyldopa`, `risedronic acid`, each paired with a
class). The claim is true **per row** — every excluded row has at least one class-named endpoint — and the
2026-08-23 run states it exactly: **the 50 excluded rows contribute ZERO resolvable pairs**, so whole-table and
NDF-RT-only pair counts are identical to the row.

**⇒ AND THE FOLLOW-UP QUESTION THAT ONLY BECAME ASKABLE ONCE REFERENCE 2 WAS READ: if it is NDF-RT, and drugref
already ingests MED-RT, is any of it NEW?** Measured, not assumed — resolve both endpoints to moieties and
compare unordered pairs against `ddi_candidate_pair` (MED-RT, **20,238** distinct unordered pairs):

- **6,941** distinct moiety pairs resolve · **604 (8.7%) drugref already holds** · **6,337 are NEW.**
- **Same authority, different extraction, and that is why the overlap is small**: drugref reads MED-RT's
  **class-level contraindication rules** (635 rules inheriting to 21,664 pairs), while DrugCentral's `ddi`
  carries NDF-RT's **drug-level** interaction assertions. Neither is a superset of the other.
- **This is the number that justifies a slice.** A second candidate source that is 91% new, public-domain,
  moiety-grained and 92%-resolvable is worth `source = 'DRUGCENTRAL'`; one that merely restated MED-RT would
  not have been. **Admitting that source is NOT a one-line change** — it needs two CHECKs widened *and* an
  explicit `ids._SOURCE_CANONICAL` entry, in the same migration; `ids.py` warns by name against leaning on the
  upper-case fall-through. Detail and the silent-rebuild failure mode it prevents:
  [#101](https://github.com/cairn-ehr/drugref/issues/101).
  **⇒ CORRECTED 2026-08-23 BY THE INGEST THAT ACTUALLY DID IT: this sentence named the second CHECK as
  `class_contraindication_source`, and HANDOVER then quoted it forward. Both were wrong.** DrugCentral asserts
  unordered moiety pairs carrying a severity — neither a class rule nor a directional moiety rule — so it writes
  no row into `class_contraindication` or `moiety_contraindication`, and `db/049` deliberately leaves both source
  CHECKs (`('MED-RT','ONCHIGH')` and `('MED-RT')`) exactly as they were;
  `test_class_contraindication_source_is_NOT_widened` pins that they are untouched. The second CHECK a new source
  really needs is **`ingest_run_writer`**, which no document had named at all — so the sentence was not merely
  imprecise, it pointed at the wrong constraint and hid the right one.

### Which of these figures can be RE-DERIVED, and which must be taken on trust

Stated because a future session is told to act on them, and the two halves are not equally checkable. **Nothing
in this section is backed by a committed script** — the repo had no home for one when this was written, so the
method is written out above instead, which is what makes the first two groups re-runnable at all.

**⇒ THAT EXCUSE EXPIRED ON 2026-08-16 AND THE FIGURES ABOVE DID NOT BENEFIT.** `tools/` now exists as a
committed top-level package (PR [#127](https://github.com/cairn-ehr/drugref/pull/127)) holding exactly the
kind of measurement script this paragraph says had nowhere to live — `tools/pregnancy_lactation_spike.py`
re-runs its own evaluation and *writes the results file*, which is why that spike's numbers are re-derivable
and DrugCentral's are not. **A future source evaluation puts its measurement in `tools/`**; the numbers above
stay measured-once because the dump is gone, not because the repo still lacks a home.

- **Re-derivable from this checkout, and were re-derived during PR #103's review:** every drugref-side count
  (rebuild the chain at the pinned releases, then one `SELECT count(*)`); the hot path, because the subject
  moiety's UUID is written down — that is the whole reason for writing it down.
- **Re-derivable only while the local artefact survives:** the OnSIDES figures. `downloads/eval/onsides-v3.1.1.zip`
  (84,862,297 bytes) is **gitignored** — machine-local, not repo state. Every OnSIDES number above was
  re-derived from it independently and matched exactly, including the 6,928,666 total, all four section counts
  and the single `interact` vocabulary hit.
- **~~NOT re-derivable here at all~~ — RE-DERIVABLE SINCE 2026-08-23, and six of those figures were wrong.**
  This bullet used to read *"the 1.4 GB dump is not retained on this machine and is not in the repo, so
  7,621 / 970 / 860 / 102 / 7,000 / 6,941 / 604 / 6,337 and the three-reference table rest on a single
  unrepeated run"*. The dump was re-fetched, the measurement now lives in `tools/` as this bullet's own
  paragraph demanded, and the whole thing re-runs in ~40 s from a cached extract. **The rule-6 determination —
  the load-bearing one — reproduces exactly**, read from the `reference` table rather than inferred. Full
  account, including which figures did NOT reproduce: § "The DrugCentral re-measurement" below.
- **Re-measured 2026-08-13 and now closing:** the DailyMed document-type sample (above). Its predecessor did
  not close, which is why it is the one figure in this section that was redone rather than restated.

## Two further source spikes (2026-08-16) — FDA/toxicity and pregnancy/lactation

**Both landed on `main` from a DIFFERENT AGENT while the guard round's review was the newest thing every
document described, and that is the fact to carry forward, not the sources.** PR
[#126](https://github.com/cairn-ehr/drugref/pull/126) updated ROADMAP only; PR
[#127](https://github.com/cairn-ehr/drugref/pull/127) — **2,147 lines, two new `src/drugref/ingest/` parsers, a
new top-level `tools/` package, three test files, +16 tests** — updated **no document at all**. The next
session read a HANDOVER whose suite count, ROADMAP position and code map were all one round behind, and only
running the suite showed it. **Rule 8 is not ceremony: check `git log` against HANDOVER before trusting it.**

### The FDA spike (PR #126) — the potency vocabulary 5c.3's evaluation found missing

Spec: [FDA interaction and toxicity source
spike](superpowers/specs/2026-08-16-drugref-fda-interaction-and-toxicity-source-spike.md). Four rule-6
determinations, all made against live sources with checksums recorded in the spec's §2 reproduction manifest:

- **`FDA-CYP` — bundle.** FDA's CYP/transporter examples table, public domain. **This is the answer to the
  question 5c.3's evaluation left open**: SPL section 7 qualifies interactions by potency band (*strong*
  CYP1A2 inhibitors contraindicated, *moderate or weak* "avoid"), and MED-RT's single undifferentiated
  `Cytochrome P450 1A2 Inhibitors [MoA]` cannot express it. **The page has no release identifier**, so fetch
  time + SHA-256 *are* the release identity.
- **`FDA-DICT` / `FDA-DILI` — bundle**; **`FDA-DIRIL` — bundle ONLY the narrow FDA-authored projection**
  (raw name · UNII 1 · UNII 2 · `My Findings (Toxicity)` · FDA link). The workbook also carries DrugBank
  identifiers and descriptions, ATC/DDD fields and two third-party literature classifications: **a
  public-domain FDA publication does not turn copied third-party material into federal work.** That is the
  sharpest rule-6 refinement this project has recorded — the unit of clearance is the COLUMN, not the file.
- **`DRUGCENTRAL-OMOP` — do NOT bundle, and the reason is a provenance audit rather than a licence.**
  DrugCentral's contraindication content is pre-2012 OMOP 4.4 plus later label curation, and the published row
  carries **no source kind, date, label id, citation or curator** — so the clean subset is *not selectable*.
  **A high row id is not evidence of creation date and must not be used as a proxy.** Separate from, and no
  threat to, the `ddi_ref_id = 2` decision.

**The spike's implementation order is 1) DrugCentral DDI, 2) FDA-CYP before SPL mining, 3) DIRIL first into a
non-firing toxicity projection, 4) DICTrank + DILIrank as second and third writers, 5) promotion only after
clinician review.** Its §7 verification gates are written as a checklist any source round must pass, and its
one-line invariant is worth quoting whole: **ingest preserves evidence; curation creates clinical judgement.**

**A DIRIL parser trap that will bite anyone using a generic reader:** the workbook's declared used range is
`A1:Y1048381` although data ends at row 318, and its worksheet XML is **209 MB uncompressed**. Stream rows
1–318, require the exact header, reject any non-empty cell after 318 — **do not infer the range from the
workbook's own dimension.**

**DICTrank qualifies issue 93 rather than closing it.** FDA *does* publish an open cardiotoxicity dataset
carrying QT evidence (a broad `qt|torsad` scan finds 228 rows; 149 over 133 ingredients once no-concern rows
are dropped) — but it is a **review population only**, since no-concern rows include negative phrasings like
"QT interval is not prolonged". It is still **not** a CredibleMeds-equivalent torsades list.

### The pregnancy/lactation spike (PR #127) — four sources, all still non-firing

Specs: [design](superpowers/specs/2026-08-16-drugref-pregnancy-and-lactation-source-spike.md) ·
[measured results](superpowers/specs/2026-08-16-drugref-pregnancy-and-lactation-source-spike-results.md),
run against `drugref_db038`. MED-RT stays the **candidate floor** (549 direct pregnancy rules, 66 lactation);
LactMed (1,940 evidence records, 1,702 moieties resolved, **1,679 outside the MED-RT lactation floor**), AEMPS
CIMA (20,422 authorised products) and ANSM BDPM (15,857 specialties) are all **"design next"** — which the
results doc is explicit does **not** approve normalization or any write to `curated_condition`.

- **A clinician review is PENDING and is a gate, not a formality.** The results doc ships a 23-row worklist of
  identifiers and asks a human to verify extraction boundaries, product scope, and whether normalization
  would be unsafe. Nothing downstream may treat these sources as cleared until that happens.
- **The three sources have UNLIKE GRAINS — active-substance review, Spanish product section, French product
  section — and a production design must not collapse them into one moiety recommendation.** That is the
  finding, and it is the same shape as 5c.2's class-grain lesson.
- **`tools/` is now a committed top-level package**, and `tools/pregnancy_lactation_spike.py` *writes its own
  results file*. See § "Which of these figures can be RE-DERIVED" — this is the home that section says the
  repo lacked.
- The two `src/drugref/ingest/` modules (`lactmed.py` 211 lines, `regulatory_population.py` 296) are **spike
  parsers reachable from `tools/` and the tests only** — no CLI subcommand, no orchestrator, no migration, no
  `ingest_run.source` spelling. They are pure parsers by the architecture rule, and nothing writes.

## Slice 5c.2g — FDA-CYP potency classes (`db/039`–`db/043`, measured 2026-08-17)

Spec: [slice-5c.2g](superpowers/specs/2026-08-16-drugref-slice-5c2g-fda-cyp-classes-design.md). The potency
vocabulary the 5c.3 evaluation found missing: SPL section 7 qualifies interactions by band (*strong* CYP1A2
inhibitors contraindicated, *moderate or weak* "avoid") and MED-RT's single undifferentiated class cannot
express it. **65 PK classes, `has_PK` membership, and a projection holding every parsed tuple including the
ones deliberately not promoted.** ROADMAP § 5c.2g carries the shape; this section carries the traps.

### ⇒ THE HEADLINE: SEVEN OF THE DESIGN'S OWN FIGURES WERE WRONG, AND EVERY ONE WAS FOUND BY IMPLEMENTATION

Not by review, not by re-reading — by a task running the real bytes and reporting a number that disagreed.
**They share one shape, and it is the same defect the slice exists to prevent:** something asserted a
property it had not confirmed. **Numbers 6 and 7 were found by the FINAL review, after this table said
five** — so the count of wrong figures was itself a wrong figure, in the paragraph about wrong figures. That
is not an embarrassment to bury; it is the measurement of how strong the pull is. The design round's probe was a partially-working parser, and **a
partially-working parser does not announce itself — it hands you a plausible value, and a plausible value
gets written down as a measurement.**

| # | the spec said | the truth | how the wrong value was produced |
|---|---|---|---|
| 1 | FDA prints `ritonavir 14, 15,` | `ritonavir 14, 15, 16` | the probe's `(\s+\d+)+$` ate the trailing ` 16` and left the comma. **That string appears nowhere on FDA's page.** |
| 2 | 415 tuples | **419** | the probe could not parse four tuples and *rejected* them; the round recorded the survivors of its own mis-parse as the total |
| 3 | 29 qualified cells / 22 substances | **31 / 24** | the probe saw a footnote only at a name's or cell's very END, so it missed the mid-cell markers |
| 4 | the closed vocabulary "must **reject**" three cells | it rejects **zero** | the gate was described as a *filter*; it is a **tripwire** |
| 5 | `ddi_candidate_pair` **21,664** must not move | `drugref_db038` holds **21,877** | the figure was measured on `drugref_policy` and `drugref_5c4`, two earlier databases, and quoted as an expectation for a third |
| 6 | **18** footnotes, "a re-fetch can add a nineteenth" | **21** numbered, plus one lettered `b` the page defines nowhere | counted by hand off the rendered page rather than by the parser that reads the block |
| 7 | §14: "the **8.6%** withheld could grow" | **9.2%** | §5 was corrected to 9.2% and §14 was not — **one number, two homes, inside the very document arguing against that** |

**Number 3 was in the unsafe direction and is the one to remember:** the undercounted cells were ones drugref
would have **promoted to membership while FDA had qualified them**. Number 4 is the one that changed a rule
rather than a number — the correct statement is that **the vocabulary rejects zero tokens on a correct parse,
and that is the passing state.** Its job is to fire when the *grammar* is wrong. **A round that sees it reject
something should suspect its own parser first and the data second**, because that is the way this one broke.

Number 5 generalises furthest: **an invariance claim must be checked as an invariance** — same query, same
database, either side of the change — never against a constant transcribed from somewhere else. The spec now
says so and names no absolute values.

### The source, and why a regex parse of HTML is defensible here

Retrieved 2026-08-16; **the fetch reproduced the source spike's SHA-256 exactly**
(`7400dc89…7ffa73`), which makes that manifest the first source figure in this project verified by a second
independent run rather than trusted.

**Table 1 is a MATRIX, not a list of facts:** 245 data rows × 11 columns, where the first column names the
substance and **each of the other ten IS a `(system, role, potency)` tuple**, the cell holding the pathway
list. 337 non-empty cells → **419 tuples over 65 classes**; 244 distinct substances (`aprepitant` occupies two
rows, which is why 245 ≠ 244).

The parse is guarded on both sides, and that is what makes it safe rather than reckless: **row and cell counts
are asserted** (exactly 11 in each of 245), **the pathway vocabulary is closed and partitioned by system**, and
**the column heading and the cell text state the role and potency independently, so they are cross-checked**.
A lenient parse of the same page yields **69 classes reporting zero errors**, four of them garbage minted with
real immortal UUIDs (`cyp:1a2 20`, `transporter:oatp1b1 inhibitor`).

### The cell grammar, dirty in five ways, and footnotes in two namespaces and three positions

A cell is a `;`-separated list of `pathway [footnote] [role phrase]` closed by a trailing role phrase covering
the items that state none. **Three separators for one concept** (`;`, `,`, `and`) — and rifampin's
`1A2, 2B6; 2C8; 2C9 moderate inducer` **mixes two of them**, four pathways from one cell, the only such cell in
the 337. Plus `CYP3A` beside bare `3A`; `OATP1B` where others say `OATP1B1`/`OATP1B3` (**its own class, never
expanded — that would manufacture specificity FDA declined to state**); `moderately sensitive` against the
column's `Mod SENS SUB`; and teriflunomide's `BCRP; OATP1B1 inhibitor; OAT3 inhibitor`, where **the role word
repeats per item**.

**Footnote markers are numbered AND lettered, and sit in three places:** glued to the name (`adefovir 1`, 21
rows), **as a comma-separated list** (`ritonavir 14, 15, 16`), inside a cell at the end (conivaptan's
`3A moderate inhibitor 5`), **attached to one pathway mid-cell** (ciprofloxacin's `1A2 20 ; 3A moderate
inhibitor`), and as a letter (cenobamate's `inducer b`).

**Order is load-bearing inside the per-item loop: peel the role phrase, THEN split footnotes, THEN match the
pathway.** Rifampin's `OATP1B1 13 ; OATP1B3 13 inhibitor` splits into an item where the marker sits *before*
the role phrase, so the other order silently mints `transporter:oatp1b1 13`.

### ⇒ TWO FOOTNOTES NEGATE THE ROW THEY SIT ON, AND THAT IS THE WHOLE DESIGN

| row | the row asserts | its own footnote |
|---|---|---|
| `bupropion 2` | `2B6 sensitive substrate` | *"Bupropion itself is **not** a sensitive substrate."* |
| `rolapitant 17` | `P-gp; BCRP inhibitor` | *"**Intravenously administered** rolapitant does **not** inhibit BCRP and P-gp."* |

So a footnoted cell writes **no membership** — 31 cells, 24 substances, 9.2%. It lands in `fda_cyp_assertion`
with the footnote text and raises a question. **Ingest never decides whether the footnote negates**, because
that is a clinical reading of prose: *ingest preserves evidence; curation creates clinical judgement.*

**The footnote text is PARSED from the page (21 markers), not transcribed.** The first implementation
hardcoded FDA's prose as a Python dict. `checksum` and `dateModified` exist to make a source change loud, and
**that one column escaped both**: a reworded footnote would re-ingest *green* while storing the old wording in
the column whose entire purpose is carrying FDA's words. The fixture gained the footnote block; the dict is
gone. **All 65 classes are minted even when every member is withheld**, so a withheld row can name the class
it would have joined, and a zero-member class is distinguishable from a band FDA never defined.

### Name resolution: 224 of 244, five different jobs, and nothing bridged

Exact, case-insensitive, against `substance_moiety.display_name`. **Ambiguity is unresolved, never "pick the
first"** — pinned by a test although nothing is ambiguous today, because the registry grows.

The 20-name residue splits into **five jobs, and conflating them would under-cost the next slice** (the lesson
the DrugCentral evaluation recorded when it split its own 102): **9** combination regimens, **3** non-drug
entities, **3** enantiomers, **3** apparent synonyms (`rifampin`/`rifampicin`, `glyburide`/`glibenclamide`,
`peginterferon alpha-2a`/`alfa-2a`), **1** apparent metabolite, **1** group term (`oral contraceptives`).

**⇒ A TRAP THAT INVERTS THE OBVIOUS ASSUMPTION: `curcumin` and `diosmin` — two of FDA's five declared non-drugs —
RESOLVE as ordinary moieties.** Non-drug and unresolvable are independent properties, so **the non-drug list must
be FDA's own pinned five, read from its prose, never inferred from a resolution failure.** Disposition order is
therefore stated rather than left to fall out: `non_drug_entity` → `combination_regimen` → `unresolved_substance`
→ `withheld_qualified` → `member` (#132 / `db/075` inserts `ambiguous_substance` before `unresolved_substance`),
because grapefruit juice is *both* a non-drug and footnoted. Pinned by a test, which was mutation-tested to prove
it pins the order rather than passing incidentally.

### The stored vocabulary has FIVE values, not nine — the standing rule at work

Only **`combination_regimen`** and **`non_drug_entity`** name a category, because only those two are asserted
by **FDA** (the regimen string it wrote; its own five-substance sentence). The other four recognisable
categories collapse to **`unresolved_substance`**, because calling `R-venlafaxine` an "enantiomer of a held
racemate" is a chemical relationship inferred **from a string prefix** — [#122](https://github.com/cairn-ehr/drugref/issues/122)'s
manufactured-cause defect in a new coat. See § "Standing rules": *a disposition records what was OBSERVED,
never what the round suspects it MEANS.*

### `db/040` and `db/041` — two migrations spent on the question register, and why

**`db/040`: the gap view's grain was wrong in the FINER direction.** It grouped every disposition on
`(substance, column_heading, pathway)`, so *"which drugref moiety is FDA's rifampin?"* was asked **eight
times**, once per cell mentioning it — **71 immortal `question_uuid`s where 55 belong.** Only
`withheld_qualified` is genuinely per-cell (each footnoted cell is its own adjudication); the other three are
per-substance. The view became a `UNION ALL` of two grains, and **the `COALESCE` in the key was chosen so every
`withheld_qualified` UUID stayed byte-identical** — proven by computing the old and new key sets over the same
data and diffing them, not argued. [#41](https://github.com/cairn-ehr/drugref/issues/41)'s standing rule, in
the direction it is usually not caught.

**`db/041`: splitting the view left its own silent hole.** Two halves need two `WHERE` clauses, and those
became an **allowlist** of the four known dispositions — so a future fifth or sixth value would be **dropped
from the worklist entirely**, never reaching the question `CASE`, while `questions.py`'s comment claimed it
"aborts the ingest loudly". **A gate that does not fire, with a comment saying it does** (issues 74/66/76 plus
122). The subject half now reads `NOT IN ('member', 'withheld_qualified')`, so an unknown disposition reaches
the `CASE`, matches no `WHEN`, yields `NULL` and trips `question_text`'s `NOT NULL`. Verified by widening the
CHECK with a synthetic sixth value: **before, 0 gap rows; after, 1.**

### Measured on `drugref_5c2g` (from `TEMPLATE drugref_db038` + `drugref migrate`, the seventh round running)

Ingest wall-clock **4.5 s** (second run 4.0 s), via the CLI against the pinned page.

| | |
|---|---|
| classes minted | **65** (5 of them with zero members — expected: FDA defines the band, drugref has adjudicated none of its members) |
| assertions written | **419** |
| memberships written | **348** |
| dispositions | `member` 348 · `withheld_qualified` 33 · `combination_regimen` 17 · `unresolved_substance` 16 · `non_drug_entity` 5 |
| questions raised | **55** — `withheld_qualified` 33 · `combination_regimen` 9 · `unresolved_substance` 8 · `non_drug_entity` 5 |
| substances resolved | **224 / 244** |

**Must not move, and did not** — read before and after on the same database, per § "THE HEADLINE" number 5:
`substance_moiety` 19,438 → 19,438 · `ddi_candidate_pair` 21,877 → 21,877 ·
`gap_uncurated_interaction_rule` 593 → 593 · `gap_uncurated_condition_contradiction` 168 → 168.
`class_contraindication` holds **zero** FDA-CYP rows and no DDI pair was created. A second ingest reproduces
every figure byte-for-byte, and MED-RT's and MeSH's class counts are untouched.

**⇒ ONE FIGURE MOVED THAT LOOKED LIKE A DEFECT AND WAS SOMEBODY ELSE'S: `open_question` grew by 47, not 55.**
55 questions were minted, and the same run **closed 8 stale ones belonging to a different gap kind entirely**.
Cause: `questions.register_from_gaps()` runs at the end of **every** orchestrator and re-derives **all** gap
kinds, not the one being ingested — so ingesting FDA-CYP, a classification source with no relationship to
interaction rules, healed [#104](https://github.com/cairn-ehr/drugref/issues/104)'s 8 rows
(`uncurated_interaction_rule` cached 601 against a live 593). **That issue is therefore still open two
migrations later, and its title understates it: "the next ingest" means ANY source's ingest**, so whether the
register is accurate depends on what unrelated feed happened to run last. Recorded as a comment on #104 rather
than a new issue. **The lesson for a future measured round: do not put `open_question` on a must-not-move
list** — it legitimately moves by other sources' arithmetic, and a round that pinned it would have failed on
somebody else's staleness.

### Traps and standing notes

- **`ClassConcept.code` is now `str | None`.** FDA-CYP is the first source publishing **no code at all**, and
  `substance_class.published_code` has been nullable since `db/003`. Inventing a string for a column reserved
  for "the code as published" would be a manufactured fact in a provenance field.
- **`class_name` is source-tagged** — `CYP3A strong inhibitor [FDA-CYP]`, not MED-RT's `[MoA]` shape. MED-RT's
  bracketed suffix is *published by MED-RT*; this one is drugref's own label and says so.
- **The release identity is the page's own `dateModified`** (`2026-05-29T14:00`, in JSON-LD and two meta
  tags), **not fetch time** — the source spike said the page carries no release identifier and it does.
  **Fetch time records when drugref looked; `dateModified` records when FDA changed the content**, and only
  the second distinguishes a re-fetch of unchanged material from a revision. A page without it **fails and
  names the field** rather than substituting fetch time, which would put a value with a different meaning in
  the same column.
- **`--release` on the CLI is optional, and supplying it is a CHECK, not an override**: it must match the
  page's own stamp or the ingest fails naming both values, **before `provenance.open_run`**, so a wrong
  `--release` leaves no history behind.
- **A test module exercising an orchestrator needs its own autouse cleanup fixture.** `provenance.open_run`
  commits in its own transaction, so an `ingest_run` row escapes the `conn` fixture's rollback —
  `tests/conftest.py` says so in its own docstring, and `tests/test_gsrs_run.py:13` is the model.
- **Seeding a `substance_class` row does NOT test per-source clearing.** Class rows *accumulate* and are never
  deleted; only `class_membership` edges are rebuilt. A clear-scope test must seed an **edge**. Found by an
  implementer mutation-testing its own test, which is the sharpest self-check this slice produced.

### ⇒ THE REVIEW ROUND: FOUR CRITICALS, AND EVERY ONE WAS A GATE THAT WAS REASONED ABOUT AND NOT WRITTEN

Six review agents ran over the finished slice. **The pattern is worth more than the findings**: this is a
codebase whose comments argue carefully for the guards it needs, and in four places the argument was
written and the code was not. **Three of them carried a comment asserting the guard existed** — so reading
the module would have told you it was safe.

| # | The defect | How it was found | Fix |
|---|---|---|---|
| 1 | **The parser's headline claim was false.** `fda_cyp.py`'s "why a regex parse is defensible" argument said *"the row and cell COUNTS are asserted (245 x 11 exactly)"*. Only the cell count ever existed. Truncating the real page to six `<tr>` gave **5 tuples instead of 419, no error** — and the projection is delete-and-rebuild, so that run deletes 240 substances and commits, exit 0. | Measured against the real page | Shrink guard in `fda_cyp_run` (below), and the docstring now says what it actually asserts |
| 2 | **A cross-source abort.** `questions.py` concatenated `row_footnote_markers` unguarded. db/042 shipped that column nullable with no backfill, so in its own migration window every pre-existing withheld row is NULL, `\|\|` propagates NULL, and `open_question.question_text` is NOT NULL. `register_from_gaps` runs at the end of **every ingest of every source**, so the next MeSH/GSRS/PBS run died on FDA-CYP's residue, naming neither. | Reproduced on the measurement DB: 419 rows, all `substance` NULL, 33 in the window → `NotNullViolation` | `COALESCE(row_footnote_markers, footnote_markers, '(unrecorded)')` |
| 3 | **`parse_footnotes` returned `{}` silently.** `_FOOTNOTE_ITEM` requires a bare `<p><sup>`; adding one class attribute took 21 footnotes to 0 with the `<h2>Footnotes</h2>` heading still present. Every withheld question would then read *"FDA's note: (not captured)"* with the run green — the exact inversion of that function's own "a source change made loud" argument. | Mutated the real page | Raises when the section is present but yields nothing |
| 4 | **`parse_table` raised a bare `IndexError`** on a page with no table and on an empty table, against a module that documents `FdaCypParseError` everywhere. `_column_headings` reached the table directly and runs *first*, so `extract_rows`' own guards were unreachable through the only caller. | Ran it | One `_data_table_rows` gate both callers go through |

**The grain defect, which no test could have caught.** db/042 moved the `gap_key` onto the clean `substance`
(right: keying on FDA's footnote *numbering* meant a renumbered footnote changed the identity of every open
question about that substance) but left **both halves of the view grouping by `raw_substance`** — a strictly
finer grain. Two printed forms of one name (`aprepitant 3` / `aprepitant`) therefore yield **two view rows
carrying one `gap_key`**, and `register_from_gaps` upserts `ON CONFLICT (question_uuid) DO UPDATE` over an
**unordered** view: the second silently overwrites the first's text, non-deterministically, for an immortal
externally-citable UUID. **Measured: it does not fire on the 2026-05-29 release**, which is exactly why it had
to be found by reading — and why `db/043` regroups both halves onto the clean name before the FDA release that
introduces one. Demonstrated with synthetic rows: 2 rows, 1 key, before; 1 row after.

**Two figures were wrong again, in the same direction as the seven above.** The `31 of the 33 withheld gap
rows carry a name-level marker only` claim (in `questions.py` and in db/042's header) is **30**: 31 rows
*carry* a row-level marker, but **cenobamate carries both at once**, so the figure that sizes the two arms of
the nested CASE is 30 name-level-only / 3 cell-level (ciprofloxacin, conivaptan, cenobamate). Re-measured
directly off the real page against the measurement registry.

**A stated precedent that never happened.** db/041's header and a test both justify the sixth-disposition
design with *"this project has widened the CHECK on this exact column once already"*. It never has: db/039
creates `fda_cyp_assertion_disposition` with five values, db/040 and db/041 replace views, db/042 adds
columns. The genuine precedent — db/035 adding a gap kind mid-plan — sits in the same sentence. db/041 is
frozen, so the correction is recorded in db/043's header and in the test.

**What the fixes added.** `MIN_RETAINED_FRACTION` refuses a re-ingest that would drop more than half the
stored projection, compared against **what is stored** rather than a pinned 245 — so no constant needs
bumping when FDA grows the table, and a first ingest is never blocked (it destroys nothing); `--allow-shrink`
authorises a real one. `DISPOSITIONS` is checked **before the INSERT**, not after, so a sixth value cannot be
banked uncounted. `classes_minted` became `classes_in_release` + `classes_added` (it printed 65 on every
re-ingest while minting nothing). `db/043` holds the closed `(system, pathway)` vocabulary as a table the
assertion foreign-keys to — it was enforced only in Python, and `system`/`pathway` are only meaningful as a
pair, which two independent CHECKs cannot express. FDA-CYP was also **missing from `NOTICE` and the published
sources page**, which is a rule-6 blocker rather than a documentation nicety.

**Test coverage the round exposed.** The autouse `_registry` fixture seeded only `bupropion` and `cenobamate`
and **both are footnoted**, so no row could reach `member` in any DB test: `memberships_written` was 0
everywhere, `add_membership` and `RELATIONSHIP` were executed by nothing, and one test counted `member` rows
in a table that had none — **it could not fail**. Two enantiomer tests were unfalsifiable for the same reason
(no racemate registered, so nothing to mis-map *to*). A separate opt-in `_wider_registry` fixture now seeds
the member, ambiguity and independence cases without disturbing the counts the existing tests were measured
against.

## Reviewer GUI foundation (2026-08-17) — `reviewer-app/`, no migration

Canonical design: [`2026-08-17-drugref-reviewer-gui-foundation-design.md`](superpowers/specs/2026-08-17-drugref-reviewer-gui-foundation-design.md).

**The architectural decision:** Tauri 2 with plain Svelte/TypeScript and a Rust core. The production desktop client talks to
an authenticated review service over HTTPS; it never holds a shared PostgreSQL credential. A password session authorises an
operation but is not a clinical signature. The private Ed25519 key remains on the reviewer device; the existing
`signing_key` registry remains the public-key authority. One valid signature on the live assertion is the initial sign-off
policy, with the existing detached signature shape already supporting counter-signing.

**What this round actually ships:** a compact native shell, a clearly-labelled preview login/profile, queue metrics and
filters, master-detail review records, provenance and UUID display, disabled decision/annotation/signing surfaces, a strict
CSP, and one read-only Tauri command. Both native IPC and Vite browser preview consume the same committed JSON fixture; Rust
validates the fingerprint and stable targets before returning it. The five representative rows came from the live
`gap_uncurated_interaction_rule` / `gap_uncurated_condition_contradiction` views. The dated summary is 593 interaction rules,
168 condition contradictions and 255 expanded curated DDI pairs. None is a code invariant.

**A dependency defect was removed rather than waived.** The official Svelte template selected SvelteKit and resolved an old
`cookie` with three low advisories. This app has no Node server or SSR, so SvelteKit and the static adapter were removed in
favour of plain Svelte + Vite. `npm audit` then reported 0 advisories; output is 0.63 kB HTML, 14.51 kB CSS and 58.21 kB JS
(21.45 kB gzipped). The npm lock contains only AGPL/permissive licences. The Cargo tree is permissive/Unicode/Zlib/MPL-2.0,
selecting a compatible arm wherever a package is multi-licensed. The unused opener plugin and permission were also removed.

**Verified:** `cargo fmt --check`; 2 Rust unit tests; `npm run check` with 0 errors and 0 warnings; `npm run build`; `npm audit`
with 0 advisories; debug native integration and a release macOS app bundle. The measured release is **8.3 MB** with an
**8.0 MB** executable, before code signing or installer packaging. The Codex in-app browser was unavailable (no connected
browser surface), so automated screenshot QA did not run; do the design spec's desktop/narrow visual pass when one is
available. This limitation does not weaken the compilation/accessibility result and is not represented as visual approval.

**Next:** add the reviewer-account migration and authenticated Rust service skeleton. Likely tables are stable
`reviewer_account`, append-only `reviewer_profile` and `reviewer_password_credential`, `reviewer_key` mapping into
`signing_key`, revocable sessions and append-only annotations on `question_uuid`. Exact DDL is deliberately left to that
round. The next unused migration number is **044**: `db/043` belongs to the merged FDA-CYP review round.

## Reviewer accounts and first-run administration (2026-08-17) — `db/044`

Canonical design: [`2026-08-17-drugref-reviewer-user-management-design.md`](superpowers/specs/2026-08-17-drugref-reviewer-user-management-design.md).

**The GUI now has real account writes without moving the database trust boundary into the desktop app.** `reviewer-service/`
is the Axum/SQLx service; `reviewer-domain/` owns shared request/response types and validation; the Tauri core uses an HTTPS
client and retains bearer tokens in native memory. The WebView invokes narrow commands and still has no network capability.
Debug accepts loopback HTTP; release configuration requires HTTPS. The clinical queue remained the same read-only fixture
in this account round.

**First run is a database state, not a preference.** No account is seeded. Before loading the workspace, the app calls the
bootstrap-status endpoint. With no live administrator profile it renders first-admin registration and nothing beyond it.
The write takes a PostgreSQL advisory transaction lock, rechecks under the lock, forces `administrator` regardless of the
request body, and inserts account + profile + Argon2id credential + digest-only session in one transaction. Once any live
administrator profile exists, bootstrap returns conflict — including when that administrator is disabled, because disablement
must never reopen an unauthenticated privilege grant.

**`db/044` has seven objects and no seed:** stable/immutable `reviewer_account`; append-only, single-live `reviewer_profile`;
append-only, single-live `reviewer_password_credential`; append-only `reviewer_key_enrolment` corrections linked into the
existing signing registry; insert-only `auth_session` with a 32-byte SHA-256 token digest; insert-only
`auth_session_revocation`; and the insert-only role vocabulary. Creating a user is one service transaction. The GUI exposes
list/create to administrators; hiding the navigation item is only presentation, and the service checks the live role again.

**Authentication details:** Argon2id PHC hashes, the same external failure for missing user / wrong password / disabled user,
a real Argon2 sentinel verification on the missing-user path, 12-hour random sessions, per-address process-local login
limiting, and logout as an auditable revocation insert. An edge limiter is still required in production. The next admin work is
profile correction, disable/enable, password rotation, all-session revocation and signing-key enrolment UI over the schema
already landed here.

**Verification:** 16 db/044 schema tests; full Python/PostgreSQL suite **1,779 passed**; shared-domain, service and
Tauri unit suites **3 + 4 + 3 passed**; `ruff`, `cargo fmt --check`, `npm run check` (0 diagnostics), `npm run build`, and
`npm audit` (0 vulnerabilities). A local end-to-end service run observed bootstrap true → first administrator (request role
overridden) → second bootstrap HTTP 409 → password login → authenticated reviewer create/list. Native no-bundle build also
passed. Frontend output is 0.63 kB HTML + 17.54 kB CSS + 69.14 kB JS (24.75 kB gzipped). No in-app or connected browser was
available, so the new bootstrap/admin layouts still need the same desktop/narrow visual pass the foundation was missing.

## Reviewer live queue (2026-08-17) — no migration

Canonical design: [`2026-08-17-drugref-reviewer-live-queue-design.md`](superpowers/specs/2026-08-17-drugref-reviewer-live-queue-design.md).

**The installed app now reads the clinical queue from PostgreSQL without moving the trust boundary.** Any authenticated
reviewer may call `GET /v1/review-queue`; the Tauri core attaches its native-memory bearer token and forwards structured data
to the WebView. The endpoint validates bounded `page` / `pageSize`, kind, source, relationship and literal substring search.
The browser-only Vite adapter retains representative records for layout work, is labelled as a preview, and is never a native
fallback after a service error.

**One materialised SQL union owns the response snapshot.** Its interaction half reads the existing
`ci_rule_partner_reach` aggregate and applies current expansion policy instead of enumerating every candidate pair merely to
count it; the condition half retains its inexpensive gap view. Its reviewed-pair summary also sums the exact moiety- and
class-rule reach aggregates instead of expanding `curated_ddi_pair`. It then derives current totals, filter options, filtered
count and the deterministic impact/name/UUID-ordered page. On `drugref_reviewer_dev`, the authoritative interaction gap read
took 3.02 s and spilled a 387 MB temporary sort after producing 3.8 million intermediate rows; the equivalent reach-count
projection took 34.7 ms. The replacement reviewed-pair count took 32.9 ms. Both fast paths had zero row/count mismatches
against their authoritative views; the complete unfiltered 25-row queue query then ran in 87.5 ms. Sources, releases and
condition predicates remain arrays. No queue table, cache or migration was added.

**The GUI no longer invents state the database does not have.** The fixture-only `in_review`, signature and priority fields
are gone. A gap is **Unreviewed**, not **Unsigned**, because no curated row exists to sign. Search is debounced; filter changes
reset to page one; overlapping responses are sequenced so an old response cannot replace a newer one; an inline failure keeps
the last successful page visible. A failure immediately after authentication retains the native session and **Try again**
retries the workspace directly rather than sending the reviewer back through startup. All decision, annotation and signing
controls remain disabled.

**`drugref_test` is test infrastructure, not a GUI database.** Since #153 the pytest suite runs in a per-session
copy beside it and leaves its contents alone, but it is still the DSN every test session connects to. Run
`reviewer-service` against a separate migrated database with the desired queue content; the local persistent GUI
database is `drugref_reviewer_dev`.

**Verification:** full PostgreSQL-backed Python suite **1,779 passed**; domain **6 passed**; service **5 passed + 1 populated-
database integration passed explicitly**; Tauri **1 passed**; `ruff`; Rust formatting; `npm run check` with 0 diagnostics;
production frontend build; `npm audit` with 0 vulnerabilities; native no-bundle build. The reference-database integration test
made two real queue requests (default 25-row page, then five condition rows) in **11.42 s** total, including the known expensive
interaction-gap read. No in-app or connected browser was available, so desktop/narrow visual verification is still outstanding.

## Reviewer annotations and evidence references (2026-08-17) — `db/045`

Canonical design: [`2026-08-17-drugref-reviewer-annotations-design.md`](superpowers/specs/2026-08-17-drugref-reviewer-annotations-design.md).

**The first clinical-adjacent write path records research, not a ruling.** Any authenticated reviewer can read a target's
working history and append an immutable Markdown note or a citation-only DOI/PMID/PMCID/NCT/SPL/URL reference. Authorship
comes from the native-memory bearer session, never a client-supplied reviewer field. The GUI displays attribution and history,
while question state, evidence verdicts, grades, clinical decision fields and signing remain absent or disabled.

**`db/045` adds two insert-only ledgers.** `reviewer_annotation` and `reviewer_evidence_reference` both point to the immortal
`open_question.question_uuid` and stable `reviewer_account.reviewer_uuid`. The evidence table intentionally has no verdict,
confidence, grade or applies column. `register_from_gaps` now retains a closed question carrying either kind of research row,
so a later ingest cannot erase or orphan working history.

**One canonical target key crosses the queue/write seam.** Queue items now expose the frozen registry shapes
`MOIETY:{uuid}/CLASS:{uuid}/CI_AXIS:{relationship}` and `MOIETY:{uuid}/CONDITION:{uuid}`. The service resolves that key through
the current registry row; it neither re-mints a UUID nor accepts a stale target silently. Tauri owns the three authenticated
working-record requests, and browser preview keeps isolated in-memory history solely for interaction/layout development.

**The new code stays on focused seams.** Shared working-record contracts live in `reviewer-domain/src/records.rs`, service
persistence in `reviewer-service/src/records.rs`, and GUI lifecycle/forms in `reviewer-app/src/WorkingRecords.svelte`; the
main domain and app files remain 490 and 349 lines respectively.

**Verified:** full PostgreSQL-backed Python suite **1,787 passed**; domain **8 passed**; service **8 passed + both live
queue and working-record integrations passed explicitly**; Tauri **1 passed**; Rust formatting and clippy with warnings denied; `ruff`;
`npm run check` with 0 diagnostics; production frontend build (0.63 kB HTML + 20.87 kB CSS + 78.81 kB JS, 27.77 kB JS
gzipped); `npm audit` with 0 vulnerabilities; native debug no-bundle build. Chrome desktop and 740 x 900
interaction/visual passes covered sign-in, target switching, target-scoped annotation/reference append, history rendering
and the disabled decision control. A 980 x 680 regression pass confirmed the page remains viewport-bound while queue and
detail panes independently scroll to their bottoms; the narrow pass caught and verified a compact single-column breakpoint.

**Next:** curated interaction and condition revision transactions. Local key enrolment/signing remains a separate later
slice. The administration tail is profile correction, disable/enable, password rotation, all-session revocation and
signing-key enrolment UI over `db/044`.

## Reviewer curated revisions (2026-08-18) — no migration

Canonical design: [`2026-08-18-drugref-reviewer-curated-revisions-design.md`](superpowers/specs/2026-08-18-drugref-reviewer-curated-revisions-design.md).

**The GUI can now record clinical content without conflating authentication and signing.** Interaction targets admit
`applies` / `does_not_apply`; condition targets admit `contraindicated` / `indicated` / `context_dependent` / `spurious`.
Asserting decisions require severity and evidence grade, while retiring/spurious decisions require both absent. Mechanism
and management remain bounded optional prose. The GUI previews the exact immutable revision and predecessor before recording.

**The service owns every attribution and identity field.** It resolves the frozen target key through `open_question`, parses
the natural-key UUIDs itself, writes `reviewed_by` from the authenticated current profile and derives `reviewed_against` from
candidate ingest releases. A transaction-scoped advisory target lock plus `expectedRevisionId` rejects a stale form instead
of silently superseding another reviewer's decision. The existing append-only and deferred single-live triggers remain the
floor; `db/045` stays the latest migration.

**The response is database-derived history, not a success guess.** Both overlay tables project into one typed revision model,
including predecessor links and `curated_signature_status`. Tauri retains the bearer token; browser preview uses isolated
memory. Successful writes refresh the queue, while the footer keeps detached signing disabled and newly recorded rows visible
as unsigned.

**Verified:** full Python/PostgreSQL suite **1,787 passed**; reviewer-domain **10 passed**; reviewer-service **10 passed** plus
a live PostgreSQL interaction and condition initial-write, correction/history and stale-form integration; Tauri **1 passed**;
Rust formatting and clippy with warnings denied; `ruff`; Svelte check with 0 diagnostics; production frontend build (0.63 kB
HTML + 22.51 kB CSS + 86.32 kB JS, 29.91 kB JS gzipped); `npm audit` with 0 vulnerabilities; `git diff --check`. Chrome
passes at 1,440 x 900, 980 x 680 and 740 x 900 covered sign-in, target switching, both decision vocabularies,
ruling-dependent grade controls, immutable preview, record/history/unsigned rendering and disabled signing. The
intermediate document remained viewport-bound with independent queue/detail scrolling. The narrow pass caught a flex-item
height defect that overlaid the signing footer on clinical content; the corrected footer now follows the complete detail
content without overlap.

**Next:** local signing-key enrolment and the detached sign/verify/resume flow. The administration tail remains profile
correction, disable/enable, password rotation and all-session revocation.

## Reviewer detached signing (2026-08-18) — `db/046` catalog comment only

Canonical design: [`2026-08-18-drugref-reviewer-signing-design.md`](superpowers/specs/2026-08-18-drugref-reviewer-signing-design.md).

**The private key stays behind a deliberately narrow native boundary.** The Tauri core integrates IOTA Stronghold directly,
using a per-reviewer encrypted snapshot under the application-local data directory; it does not register the generic plugin
commands that would let the WebView select vault procedures or arbitrary bytes. A separate signing-vault passphrase derives a
256-bit snapshot key with Argon2id. Only the Ed25519 public key, its SHA-256 fingerprint and confirmation metadata leave the
native core. Logout clears any prepared payload retained in native memory.

**Enrolment and clinical sign-off are separate authenticated transactions.** The service derives the fingerprint, records the
existing `reviewer_key_enrolment` against the authenticated reviewer, requires the current registry key to be active and makes
same-owner replay idempotent. Preparing a signature binds the frozen target key, current immutable revision, enrolled key,
server-issued microsecond timestamp, payload context and frozen field order. Native code independently encodes and hashes the
challenge before showing the digest; confirmation unlocks Stronghold and signs only those retained bytes. The service then
re-resolves the natural key, enforces a five-minute challenge lifetime, reconstructs the canonical payload, checks the digest,
verifies Ed25519 and appends `assertion_signature` before returning database-derived history.

**A digest is not human review.** The first confirmation surface showed only the revision heading, context, field count,
digest and key even though native code had already validated all canonical named values. The preview contract now copies
those values—not the encoded byte buffer—after validation and renders every field in frozen order. Mechanism, management and
release provenance are untruncated full-width text; every other identifier, ruling, attribution, fingerprint and timestamp is
visible, and SQL NULL is explicit. Native code still signs only the retained bytes whose recomputed digest the preview names.

**Queue retirement no longer strands an unsigned row.** Successful clinical recording still refreshes the unresolved queue,
so a separate `GET /v1/pending-signatures` union lists current interaction and condition revisions having no signature. The
GUI can resume their complete history and two-step sign-off after refresh or restart; a verified row disappears from that
list. The browser preview remains isolated in memory and is never a native fallback.

**No table shape moved.** `db/046` corrects `signing_key`'s catalog comment: `db/030` accurately said no enrolment protocol
existed then, but the reviewer service now makes an authenticated active account session the authority for initial public-key
registration and enrolment. Account-session possession and local-private-key possession are separate requirements. Key-status
administration, recovery/export, release-manifest signing, profile correction, disable/enable, password rotation and
all-session revocation remain separate work.

**Verified:** canonical Rust encoding matches every committed Python signing vector; the full Python/PostgreSQL suite is
**1,790 passed**; reviewer-domain **13 passed**; reviewer-service **12 passed + 4 ignored**, with the detached-signing live
PostgreSQL round trip passed explicitly; native **3 passed**, including Stronghold restart/wrong-passphrase/signature
verification; Rust formatting and clippy with warnings denied; `ruff`; Svelte check with 0 diagnostics; production frontend
build (0.63 kB HTML + 26.13 kB CSS + 99.11 kB JS, 33.63 kB JS gzipped); native debug no-bundle build; npm audit with 0
vulnerabilities; `git diff --check`. Chrome passed at 1,440 x 900, 980 x 680 and 740 x 900 across public key status,
resumable unsigned decisions, exact confirmation, simulated signing and pending-list retirement, with no horizontal overflow
or console warnings. The pass caught and verified browser-preview target labels that had fallen back to a generic title and
raw target key.

## Reviewer signing-key replacement (2026-08-18) — no migration

Canonical design: [`2026-08-18-drugref-reviewer-key-replacement-design.md`](superpowers/specs/2026-08-18-drugref-reviewer-key-replacement-design.md).

**A lost passphrase does not justify breaking the append-only registry.** Hard deletion is already forbidden by both
`signing_key` and `reviewer_key_enrolment` triggers. `DELETE /v1/signing-keys/current` therefore names the authenticated
resource operation, not a physical row deletion: under a fingerprint advisory lock it derives the owned current row,
counts all signatures, appends a `rotated` key correction and an unenrolled account correction, then supersedes both prior
rows in one transaction. Holder, algorithm and public bytes come from PostgreSQL, never the client. A second call reads the
already-withdrawn enrolment and returns the same count, making the database/filesystem boundary retryable.

**The WebView chooses no identity or path.** Native code reads the authenticated reviewer's fixed public fingerprint,
requests the audited rotation, then deletes that reviewer's `.hold`, `.salt` and `.fingerprint` files in that order and
clears any pending signature. The public fingerprint is last so a partial cleanup can retry. No passphrase is required:
this is specifically the recovery path when it is unavailable. The two-step GUI names the signature count before deletion;
zero means no clinical record changes, while a used key's earlier signatures remain valid under `rotated`'s time-scoped
rule. The sign confirmation field also disables account-password autocomplete rather than inviting the wrong credential.

**Verified:** full Python/PostgreSQL suite **1,790 passed**; reviewer-domain **14 passed**; reviewer-service **12 passed +
4 ignored**, with the live PostgreSQL flow explicitly covering cross-reviewer refusal, zero-signature replacement,
idempotent retry and one-signature rotation; native **5 passed** including exact-field confirmation projection, fixed-path cleanup and unrelated-file retention;
Rust formatting and clippy with warnings denied; `ruff`; Svelte check with 0 diagnostics; production frontend build; npm
audit with 0 vulnerabilities; debug macOS app bundle with strict code-sign verification; `git diff --check`. Complete
15-field signing confirmation passed at 1,440 x 900 and 740 x 900 with no horizontal clipping or console warnings.

## Reviewer account administration (2026-08-18) — no migration

Canonical design: [`2026-08-18-drugref-reviewer-account-administration-design.md`](superpowers/specs/2026-08-18-drugref-reviewer-account-administration-design.md).

**The `db/044` administration tail is complete without changing its schema.** Administrators can append a complete profile
correction, disable or re-enable access, rotate an Argon2id password, and revoke every live session. The account projection
now carries the current profile revision and live-session count; profile writes require the observed revision and return 409
on a stale form. Disablement and credential rotation append reason-specific session revocations in their own transaction.
Stable usernames, clinical records, signatures and signing-key history do not move.

**Authority is rechecked where the write occurs.** Administration mutations serialize under one transaction advisory lock,
re-read the acting account's current active-administrator profile, and refuse to disable or demote the last active
administrator. Session creation takes the same lock, rechecks enabled status and requires the credential revision whose hash
the login path verified. That last comparison closes the race where an old password could otherwise finish authentication
after a concurrent rotation committed. Re-enabling an account never revives a revoked bearer token.

**The WebView still receives no bearer token, hash or session secret.** Narrow Tauri commands forward typed profile,
password and session actions; self-disable, self-rotation and self-revocation clear the native session and prepared signing
payload before returning the GUI to sign-in. The administrator view provides selectable reviewers, immutable usernames,
complete-profile preview, separate danger confirmations and database-derived result messages. Browser preview mirrors the
flow in isolated memory only.

**Verified:** full Python/PostgreSQL suite **1,790 passed**; reviewer-domain **16 passed**; reviewer-service **12 passed +
5 ignored**, with the clean live PostgreSQL account round trip passed explicitly; native **5 passed**; Rust formatting and
clippy with warnings denied; `ruff`; Svelte check with 0 diagnostics; production frontend build (0.63 kB HTML + 30.45 kB
CSS + 114.51 kB JS, 38.01 kB JS gzipped); npm audit with 0 vulnerabilities; native debug no-bundle build; `git diff
--check`. Chrome at 1,440 x 900 and 740 x 900 covered creation, correction, disable/re-enable, last-admin refusal, password
rotation and self-session revocation with no horizontal overflow or console warnings. Next: design general reviewer/key
administration, revocation queues and counter-signing policy; the owned lost-passphrase path remains deliberately narrower.

## Reviewer key trust administration (2026-08-19) — `db/047`

Canonical design: [`2026-08-19-drugref-reviewer-key-trust-design.md`](superpowers/specs/2026-08-19-drugref-reviewer-key-trust-design.md).

**The remaining public-key trust round is complete.** Administrators can inspect every current registry key with reviewer
ownership, status boundaries, all-signature and current-revision counts, then append an explicit `retired` or `compromised`
correction. The service rechecks current administrator authority inside the transaction, serializes by fingerprint, copies
public bytes from the live registry row and withdraws a live enrolment. Retirement is allowed only from active and remains
time-scoped; compromise can escalate a rotated or retired key retrospectively and can never be downgraded.

**Pending now means no registry-unobjected signature, not no signature row.** An unsigned current GUI revision is labelled
`unsigned`; a revision carrying only compromised, expired or unknown-key attestations returns as
`needs_counter_signature`, with the number of objected rows. One independent unobjected counter-signature removes it from
the queue even when the compromised signature remains in immutable history. This reuses `curated_signature_status`'s
registry policy and does not pretend PostgreSQL verified Ed25519. Clinical rows remain served throughout.

**`db/047` closes issue #85's schema hole.** `signing_key_status_kind` is now INSERT-only, so one UPDATE cannot disarm every
historical compromise verdict. `signature_target_kind` deliberately remains mutable for `/v2` context migrations. The
WebView receives only public fingerprints, identity, timestamps and aggregate impact; bearer tokens, private bytes and
canonical payload buffers stay behind their existing native/service boundaries. General administration never deletes local
files. Administering the signed-in reviewer's own key clears any native prepared payload. A reviewer whose administrator
acted first can still run fixed-path device cleanup idempotently, and the result now reports the actual registry status
instead of misdescribing compromise as rotation.

**Verified:** full Python/PostgreSQL suite **1,792 passed**; reviewer-domain **17 passed**; reviewer-service **12 passed +
5 ignored**, with the live PostgreSQL signing lifecycle explicitly covering retirement, retrospective compromise,
counter-sign queue entry, clean counter-sign recovery and post-administration device cleanup; native **5 passed**; Rust
formatting and clippy with warnings denied; `ruff`; Svelte check with 0 diagnostics; production frontend build (0.63 kB
HTML + 33.24 kB CSS + 124.07 kB JS, 40.56 kB JS gzipped); npm audit with 0 vulnerabilities; native debug no-bundle build;
`git diff --check`. Chrome at 1,440 x 900 and 740 x 900 covered key selection, compromise confirmation/result and narrow
layout with no horizontal overflow or console warnings. Issue #86's separate compatibility round is recorded immediately
below.

## Reviewer GUI finalization (2026-08-20) - `db/048`

Canonical design: [`GUI finalization`](superpowers/specs/2026-08-20-drugref-reviewer-gui-finalization-design.md).

**Issue #86's published-vocabulary widening is built.** `curated_signature_status` now counts unknown fingerprints
separately and publishes `signed_by_unknown_key` when every signature is objected and at least one key was never
registered.
One registry-unobjected signature still wins; otherwise unknown outranks revoked. The read views continue to left-join
status, so no key event removes a clinical row, and `drugref verify` retains the six detailed verdicts.

The reviewer domain and WebView use closed four-value signature-status types. Unexpected database vocabulary fails
inside
the service instead of entering the GUI, while revision history and signing controls render readable labels and visibly
warn on objected states. The signing control now admits objected current revisions as explicit counter-signatures
instead
of listing them in Pending signatures while disabling the only completion action. The disabled global Evidence library
placeholder is gone; citations remain available in the target-scoped immutable working record that owns their clinical
context.

**Verified:** full Python/PostgreSQL suite **1,794 passed**; reviewer-domain **18 passed**; reviewer-service
**12 passed + 5 ignored**, with the live detached-signing/counter-sign lifecycle passed explicitly; native **5 passed**;
Rust formatting and clippy with warnings denied; `ruff`; Svelte check with 0 diagnostics; production frontend build
(0.63 kB HTML + 33.35 kB CSS + 124.96 kB JS, 40.82 kB JS gzipped); npm audit with 0 vulnerabilities; strict MkDocs;
`git diff --check`; debug macOS
app bundle build and strict ad-hoc signature verification. Browser preview exercised initial signing, compromise and the
resulting counter-sign state at 1,440 x 900, 740 x 900 and 520 x 900 with no horizontal overflow or console warnings.
The
native `.app` launched against the persistent reviewer service after migrations through `db/048` and remained running.

## The DrugCentral re-measurement (2026-08-23) — no migration

Canonical output, regenerated by the tool rather than transcribed:
[`drugcentral-ddi-remeasurement-results`](superpowers/specs/2026-08-23-drugref-drugcentral-ddi-remeasurement-results.md).
**This round writes no SQL, admits no source and ships no ingest.** It exists because issue #101 asked a future
session to act on figures that § "Which of these figures can be RE-DERIVED" had already classified as
un-re-derivable, and HANDOVER told this session to re-measure before designing.

### What it is, and how to re-run it

`downloads/DRUGCENTRAL/drugcentral.dump.11012023.sql.gz`, **1,400,714,190 bytes**, SHA-256
**`055904d152d6c8eef4ee872b25f6476019682df8b5f49bcdf7cc018204f3e04f`** — the anchor the 2026-08-13 run never
recorded, and the reason a later session can prove it measured the same bytes — the digest is now written into
the extract's `manifest.json` and **compared before a cached extract is trusted**, because a warm cache plus a
new `--dump` used to print the new digest above the old figures. It decompresses to **4,977,218,576 characters
over 13,570,317 lines** (counted during the pass, not quoted from a terminal) and one streaming pass takes
**~14 s**.

```bash
# ~132 s: a registry to join against. The DSN must NOT be drugref_test (the test DSN's database).
uv run drugref --dsn "$DSN" migrate && uv run drugref --dsn "$DSN" ingest chain --downloads downloads \
    --unii-release 26Feb2026 --medrt-release 2026.07.06 --mesh-release 2026 \
    --mesh-relations-release 2026.07.06 --gsrs-release 2026-02-26
uv run python -m tools.drugcentral_ddi_spike --dump downloads/DRUGCENTRAL/drugcentral.dump.11012023.sql.gz \
    --dsn "$DSN" --out docs/superpowers/specs/2026-08-23-drugref-drugcentral-ddi-remeasurement-results.md
```

Five modules, all pure except the runner: `src/drugref/ingest/drugcentral_dump.py` (a streaming COPY-block
reader), `src/drugref/ingest/drugcentral_resolve.py` (the endpoint cascade) — **both promoted out of `tools/`
by the ddi-ingest round**, because what a `ddi` row means must not live in two homes; and
`tools/drugcentral_cache.py` (the extract cache),
`tools/drugcentral_ddi_measure.py` (the arithmetic) and `tools/drugcentral_ddi_report.py` (rendering, which takes
every figure through a typed `ReportContext` so it cannot consult the dump behind the report's back).
**94 tests**, none of which need the dump or a database.

### ⇒ THE FINDING: resolve on STRUCTURE, and the slice gets bigger, not smaller

Issue #101 matched endpoints against `substance_moiety.display_name`, reached 857 of 924 NDF-RT endpoint names,
and concluded the ~87 INN spellings *"need a synonym bridge"* — a hand-maintained list someone owns forever.
**They do not.** DrugCentral resolves its own free text against its own tables (**905** of 924 names are a
`structures.name`, **13** more a `synonyms.name`, leaving **6**), and a `structures` row carries an **InChIKey**
and a **CAS** number that drugref already holds as live `identity_claim` rows (**16,046** and **19,010**). Keying
on the structure a name denotes rather than on the spelling is **principle 2 applied to the resolution step**.
The split is computed by the tool (`name_provenance`) rather than transcribed; the first published version of
this line said *17 more, leaving 2*, which is correction 7 below.

Cascade `display_name` → `inchikey` → `cas`, on the bundleable `ddi_ref_id = 2` subset (7,571 rows):

| measure | name matching (#101) | + structural cascade | delta |
|---|---:|---:|---:|
| endpoint names resolved | 857 | **914** | +57 |
| rows with an unresolvable endpoint | 598 | **37** | **−561** |
| distinct unordered moiety pairs | 6,941 | **7,501** | +560 |
| pairs drugref already holds | 604 | 635 | +31 |
| **pairs that are NEW** | **6,337** | **6,866** | **+529** |

Row accounting, which the first version of this table could not state: 7,571 rows = 37 unresolvable + **0
self-pair** + 7,534 pair-yielding, and those 7,534 rows collapse to 7,501 distinct pairs — so the 33-row
difference is **duplicate pairs, not self-pairs**. `self_pair_rows` was computed and rendered nowhere until the
review round; `Measurement` now refuses to exist unless the three buckets sum to the row count.

Routes: `display_name` 857 · `inchikey` 47 · `cas` 10 · unresolved 10. **CAS is deliberately last** — an
InChIKey denotes a structure exactly, while a CAS number is an administrative identifier upstream sources reuse
loosely across hydrates and salt forms. The 10 residual names are readable and mostly biologics, mixtures and
neuromuscular blockers with no single structure (`Vitamin E`, `heparin`-shaped cases, `atracurium`,
`mivacurium`, `doxacurium`, `sodium polystyrene sulfonate`); they are the composition tree's problem, not a
synonym list's. **A blank structural key is never looked up** — `structures` stores an empty InChIKey for
biologics, and a registry that happened to hold `""` would collapse every keyless substance onto one moiety.
That guard has its own test.

### What reproduced, what did not

**Reproduced EXACTLY**: 7,621 rows · 970 endpoint names · 860 `display_name` matches · 6,973 moiety × moiety ·
648/598 unresolvable (difference exactly 50) · 6,941 distinct pairs · 604 held (8.7%) · **6,337 new** ·
`pharma_class` 25,687 with `QT` zero times · `ddi_candidate_pair` 21,664 rows / 20,238 distinct pairs · and the
**three `reference` rows `ddi` actually cites** (the table itself holds **1,195**), re-read rather than
inferred: `2` = VHA NDF-RT (7,571, clean), `1` =
Stockley's, Karen Baxter, ISBN 0853699143, 2010 (13, out), `3` = Lexicomp Online, Wolters Kluwer (37, out).
Licence re-confirmed at `drugcentral.org/privacy`: **CC BY-SA 4.0**, legalcode linked.

**Did NOT reproduce, and are corrected in place above:**

1. **"8 match a MED-RT class name" → 4, and they are MeSH, not MED-RT** (`Monoamine Oxidase Inhibitors`,
   `Phosphodiesterase 5 Inhibitors`, `Proton Pump Inhibitors`, `Selective Serotonin Reuptake Inhibitors`).
   Wrong in its number and in its authority. **Checked against `drugref_db034` — the era the original run used —
   so it is not schema drift**; it was simply wrong.
2. **"102 match neither" → 106.** Follows from (1); 860 + 4 + 106 = 970.
3. **"7,000 of 7,621 (91.9%) keyable" → 6,991 (91.7%)**, and the *"27-row difference"* between keyable and
   moiety × moiety → **18**.
4. **`MAOIs or RIMAs` is not an ENDPOINT** — `drug_class1`/`drug_class2` carry the letters `MAOI` **zero** times
   over all 7,621 rows, and the endpoint string the original example was reaching for is
   `Monoamine Oxidase Inhibitors`.
   **⇒ AS FIRST PUBLISHED THIS CORRECTION READ "`MAOIs or RIMAs` does not exist in the table", AND THAT IS ITSELF
   WRONG.** Found by the ingest round on 2026-08-23 and corrected here in place. The string occurs on **10** rows
   in `ddi.source_id`, and the shorter `MAOIs` on **3** more — **all 13 of them `ddi_ref_id = 1`**, every
   Stockley's row and nothing else. The correction had checked the endpoint columns and then generalised to the
   whole table without checking the remaining ones. **Decision impact: none** — all 13 rows sit in the half rule 6
   excludes and none of them yields a resolvable pair, so nothing that was decided on this basis changes.
   **Credibility impact is the whole point:** this is the correction round's own results file being wrong in
   exactly the way the round exists to prevent, and the scope of a sentence is a figure like any other. Full
   account: § "The DrugCentral ddi ingest".
5. **The QT class strings, transcribed at last**: `High Risk QT Prolonging Agents` /
   `Moderate Risk QT Prolonging Agents` — and **all three QT rows are `ddi_ref_id = 3`**, already excluded.
6. **The endpoint provenance split → 905 / 13 / 6**, not 905 / 17 / 2. The `structures.name` half reproduced
   exactly; the synonym half did not, and the residue is 6 rather than 2. Now computed by
   `drugcentral_ddi_measure.name_provenance` over the bundleable 924 rather than transcribed.
7. **The staleness cost stands, re-checked at source**: `drugcentral.org/download` still offers only
   **11/01/2023**, so the dump is now ~2 years 10 months old with no successor. One discrepancy worth knowing:
   the page advertises *Postgres v14.5* while the dump's own header says **"Dumped from database version
   10.11"**.

### What the code review of this branch changed, and why it belongs in this section

The instrument was reviewed before the branch merged, and the review found that **the parser's strictness did not
survive the cache underneath it** — which is the same failure this whole round exists to prevent, one layer down.
Fixed on the branch; the results file was regenerated end to end rather than edited.

- **The cache was committed by `ddi.tsv` merely existing.** A `CopyFormatError` mid-extract left well-formed but
  truncated TSVs behind, and the natural reaction to a traceback — re-run the command — printed *"using cached
  extract"* and measured the wreckage. And nothing tied the files to the dump, so a warm cache plus a new
  `--dump` printed the new SHA-256 above the old figures: **worse than recording no digest**, because the digest
  is what invites a reader to trust the table it sits in. There is now a manifest written last and validated
  first, and `extract` builds into a sibling directory and renames it into place.
- **`csv.DictWriter` invented columns and `csv.DictReader` invented rows.** A projected column the dump did not
  declare was written blank with no error — so a renamed `structures.inchikey` would have reduced the cascade to
  name matching and reproduced #101's own 857/598 as if they were the new measurement. A short TSV row was padded
  with `None`. Both now raise.
- **The registry lookups had no `ORDER BY`, and the collisions are real: 14 InChIKeys and 29 CAS numbers are
  claimed by more than one moiety.** `identity_claim` is unique on `(moiety_uuid, scheme, value)` and
  deliberately not across moieties, so "pairs that are NEW" could have differed between two runs over the same
  bytes — in the round whose entire justification is reproducibility. `classes.py` had already written this rule
  down for the same join; the spike did not follow it. Reads are now `REPEATABLE READ` and ordered.
- **The rule-6 verdict had a second home.** The renderer decided what to PRINT with a hard-coded `ref_id == "2"`
  while `BUNDLEABLE_REF_IDS` decided which rows were COUNTED. The set is passed in now.
- **A report over no evidence rendered cleanly and exited 0**, bold bundling recommendation included. It refuses.
- **The QT descriptions are withheld for rows rule 6 excludes.** All three cite Lexicomp; reproducing a
  commercial compendium's sentences verbatim into a committed AGPL repo on every run should not be a side effect
  of that section having had no reference filter. The endpoint strings — what issue 93 actually needs — stay.
- **Five figures this section had filed under "re-derivable" were not computed by the tool.** The class residue
  and its authority, 106, 6,991, 6,973 and the provenance split are now all computed; the report prints
  keyability under **both** resolvers, because #101's 7,000 was a name-matching figure and setting it beside a
  cascade number compares two different questions.

### The three lessons, none of them new to this project

- **A figure nobody can re-derive decays silently.** Seven of these were wrong and every one had been quoted
  forward into ROADMAP, an issue and this file. The instrument cost an afternoon; the figures had stood for ten
  days across three documents. The review then found five MORE figures that this section had already relabelled
  *re-derivable* while nothing in `tools/` computed them — relabelling is not the same act as instrumenting.
- **The example strings are where paraphrase hides.** `MAOIs or RIMAs` and the `High/Moderate` token order were
  both plausible, both wrong, and both survived because nobody could open the source. This file had already
  flagged the second one as *proof that neither was transcribed* — and was right. **⇒ AND THE CORRECTION TO THE
  FIRST ONE WAS ITSELF WRONG** (correction 4 above, fixed 2026-08-23 by the ingest round): it checked the two
  endpoint columns, concluded "not in the table", and never looked at `source_id`, where the string sits on 10
  rows. A correction is a figure, and one that quietly widened its own scope on the way to being published decays
  the same way the claim it replaced did.
- **Measuring before designing changed the design.** The synonym bridge #101 planned for is not needed; the
  slice is 6,866 new pairs rather than 6,337; and the QT gap is not merely un-closed but sits in the
  licence-excluded half.

## The DrugCentral ddi ingest (2026-08-23) — `db/049` + `db/050`, issue #101

Design, approved and followed:
[`drugcentral-ddi-ingest-design`](superpowers/specs/2026-08-23-drugref-drugcentral-ddi-ingest-design.md).
Measured end to end on the real release:
[`drugcentral-ddi-ingest-measurement`](superpowers/specs/2026-08-23-drugref-drugcentral-ddi-ingest-measurement.md).
Published record of the one decision worth publishing: [the candidate tier carries an upstream
severity](https://docs.drugref.org/decisions/upstream-severity-is-data/). The re-measurement section above is
the round this one rests on — **every figure below was re-derived here rather than quoted forward from it**,
which is why §8 of the measurement can say 12 predictions and 12 matches instead of asserting agreement.

### What shipped

**`db/049_drugcentral_ddi.sql`, in six sections**, each of which is a decision rather than a step:

1. **The source vocabulary, as a TRIO in one commit.** `ingest_run_source` gains `'DRUGCENTRAL'` and
   `ingest_run_writer` gains `'drugcentral_run'`, both **copied verbatim off the live catalog and then
   extended by one** rather than retyped from the design; `src/drugref/ids.py` gains
   `"DRUGCENTRAL": "DRUGCENTRAL"` and `src/drugref/provenance.py` gains the writer. The failure mode when one
   of the three lands without the others is silent: `ids.canonical_source` folds the source to a spelling the
   CHECK does not admit, and a per-source rebuild then deletes nothing and reports success.
2. **`ddi_source_severity`** — `(source, source_label) → severity`, a seeded two-row table, FK'd into
   `severity_kind`. §"The four decisions" below is why it is a table.
3. **`drugcentral_ddi_assertion`** — every bundleable row exactly as published: `upstream_key`, both endpoint
   names, `upstream_label`, `severity_label`, two nullable moiety UUIDs and two route labels, with a severity
   FK, two route CHECKs and two completeness CHECKs.
4. **`drugcentral_ddi_pair`** — one row per unordered pair, `DISTINCT ON (moiety_lo, moiety_hi)` ordered by
   `severity_rank` then `upstream_key`. Most-severe-wins, stated once, in SQL.
5. **`exact_ddi_pair`** — the read path exact pairs have never had. Arm 1 is `moiety_contraindication`
   (MED-RT, directional, ungraded); arm 2 is `drugcentral_ddi_pair` (unordered, graded). `UNION ALL`, not
   `UNION`.
6. **`gap_unresolved_ddi_endpoint` and the EIGHTEENTH question kind**, `unresolved_ddi_endpoint` — a view over
   the assertion table, no worklist table of its own.

**Code.** `tools/drugcentral_dump.py` and `tools/drugcentral_resolve.py` were **promoted into
`src/drugref/ingest/`, with no re-export shims**, so the instrument that produced the re-measurement's figures
and the ingest that acts on them are the same code — a shim would have been a third home. `tools/` now imports
them from `drugref.ingest`. New: `ingest/drugcentral.py` (pure — the reference guard, the rule-6 filter, row →
`AssertionRecord`), `ingest/drugcentral_run.py` (the orchestrator, the only writer, owner of the transaction),
`interactions.py`'s `DRUGCENTRAL_TABLES` / `clear_source_drugcentral` / `add_drugcentral_assertion`, and
`cli_drugcentral.py` for `drugref ingest drugcentral --release 11012023 --dump …`. **A standalone subcommand,
NOT a chain step** — following FDA-CYP rather than ONCHIGH, because the dump is 1.4 GB and pinned to a single
2023 release while `chain` is the routine rebuild-everything path. The data dependency is documented on the
subcommand: the cascade needs slice-1 identity claims, so `unii` (and `chebi`, for InChIKeys) must have run.
`ingest_run.source_checksum` receives the dump's SHA-256 from the existing `ingest/checksum.py`, so the anchor
the 2026-08-13 run never recorded is now captured on every run for free.

**Fixture.** `tests/fixtures/drugcentral_ddi_subset.sql.gz`, built by
`tests/fixtures/make_drugcentral_subset.py` (where every other subset generator lives — the design spec said
`tools/` and was corrected). It carries rows from **all three** references, so the rule-6 filter and the
reference-identity guard are exercised against a dump that really contains what it excludes, and the excluded
references' `description` text is redacted. The suite grew by **71 tests** over this round, and by **3 more**
over the final whole-branch review's fix round on the same branch — deltas, not totals: the number itself has
exactly one home, § "How to run / test", and this section deliberately does not restate it.

### ⇒ TWO MEASUREMENTS THIS ROUND ADDED, AND BOTH CHANGED THE DESIGN

Neither is in the re-measurement; both were taken off the cached extract of the recorded dump before the
design was written, and each one decided a section of it.

**1. The `description` column carries no clinical content — all 7,571 of 7,571.** Every one matches
`NAME1/NAME2 [VA Drug Interaction]`: 35 characters at the shortest, 75 at the longest, mean 46, every one
containing the `/`. Issue #101's *"every row carries a description"* is **true and empty** — no mechanism, no
management, no prose of any kind. **What DrugCentral adds over a bare pair list is one severity band and
nothing else**, which is why the whole design budget went to the band and none to text extraction. The label
is stored anyway, for one reason: it names the endpoints at **product/salt** grain (`INDINAVIR SULFATE`,
`PIOGLITAZONE HCL`) while `drug_class1`/`drug_class2` carry the base, and that is the only visible explanation
for measurement 2.

**2. The source asserts an UNORDERED pair, and 4 pairs disagree with themselves.** Over the 7,571 bundleable
rows: 7,571 distinct **ordered** endpoint pairs, **0** appearing more than once; 7,538 distinct **unordered**
pairs; **33** present in both orders, all 33 with a different `description`, **4** with a different `ddi_risk`.
The two orientations are two VA entries at different salt grains folded onto one base-name pair — so
orientation carries no meaning here, and the 33 are not noise to drop but a genuine intra-source disagreement
that has to resolve **deterministically**.

**⇒ MEASUREMENT 2 IS WHAT RULES OUT THE SMALLEST MIGRATION.** Widening `moiety_contraindication` was the
obvious shape — the table already exists for exact pairs — and `db/014` documents it as *"DIRECTIONAL: the
subject is the drug the statement is ABOUT, and swapping the columns changes the meaning."* DrugCentral asserts
no subject. Storing it there would have **fabricated an orientation, 7,534 rows of it**, and that is a
different claim from the one the source makes.

### The four decisions, and what each one rejected

**1. A storage table plus views, not a widened `moiety_contraindication` and not db/031's two-table shape.**
Rejected, in order: widening `moiety_contraindication` on the directionality above *and* on severity (that
table's comment says the candidate tier carries no grade, and its `relationship` CHECK admits only
`CI_ChemClass`, a MED-RT predicate DrugCentral does not assert). Reproducing db/031's ONCHIGH shape — a
canonical pair table plus an `ingest_unresolved_ddi_endpoint` table — rejected because db/031 needed that
second table only for endpoints that were **in no table at all**, whereas here the assertion table already
holds every row; and because it would have resolved the 33 duplicates at **write** time in Python, discarding
the losing row and putting the precedence rule in code, against db/037's standing instruction that the rule
choosing between two grades is stated once, in SQL.

**2. The severity mapping is DATA, in `ddi_source_severity`, not four lines of Python.** db/006's finding one
tier up: a vocabulary written in code and in a CHECK is two lists to widen and one way to disagree. And this
one is additionally a **clinical judgement drugref makes on a consumer's behalf**, so a node operator must be
able to `SELECT` it, disagree with it, and see exactly what it did; revising it is then a migration over two
rows rather than a re-ingest of 7,571. Rejected: mapping the band in the parser and storing only drugref's
grade (the upstream label becomes unrecoverable without re-reading a 1.4 GB dump, and a clinical judgement
lives where no query can show it); and storing no severity at all, matching MED-RT exactly (it discards the
only thing this source adds, for 7,501 pairs no curator will reach in any foreseeable round). The mapping
itself follows VA/NDF-RT's own semantics — *Critical = avoid the combination* → `contraindicated`,
*Significant = may have clinical consequences; monitor or adjust* → `moderate`. **`major` deliberately carries
no DrugCentral row**: a two-band authority has two bands, and spreading them over three grades would invent a
distinction VA does not draw. The cost is stated rather than hidden — some `Significant` pairs
(`fluvoxamine + tapentadol`, `apixaban + heparin`) are arguably major and are graded a notch low, which is what
the curated overlay corrects one pair at a time and what makes the mapping's revisability load-bearing.

**3. `upstream_key` is `ddi.source_id`, not `ddi.id`.** All 7,571 bundleable rows carry a distinct `source_id`
(`'C56^4966^'`), so it is a valid key, and it is the upstream **authority's** identifier rather than an artifact
of one dump's row numbering. A dump row number inside a key a `question_uuid` could ever be built from would
not survive a re-publication.

**4. `ddi_candidate_pair` is NOT touched, and `exact_ddi_pair` is additive.** The harm-direction argument for
unioning into the view consumers already know is real — a consumer who queries it gets silence on a pair
DrugCentral grades `contraindicated`. It is outweighed by two measured facts: **db/034 measured this exact move
costing 3.6× with the new arm EMPTY**, a structural cost paid by every existing consumer on every query; and
`ddi_candidate_pair`'s columns are class-expansion-shaped (`via_class`, `member_class`, `is_direct`), all
meaningless at moiety grain, so unioning would mean 7,501 rows of NULL in three columns — not a read path, a
second vocabulary hiding in a view. The cost of the decision, stated plainly: a consumer must learn one view
name. That is why it is in the published decision record rather than only here.

### Measured on `drugref_dc049` (`TEMPLATE drugref_dc101` + `drugref migrate`, the eighth round running)

Full transcript, commands and plans: the measurement spec. **12 predictions, 12 MATCHED, 0 mismatched, no code
defects.** Two record defects were found on review of the measurement itself and fixed there (an unearned
"reconciled" claim, and a plan-shape claim that pointed at a plan instead of quoting both).

| | |
|---|---|
| dump | `drugcentral.dump.11012023.sql.gz`, 1,400,714,190 bytes, SHA-256 `0559…3e04f` — recorded on `ingest_run.source_checksum` |
| wall-clock | **20.183 s** (15.53 s user), of which the DB transaction is **~1.5 ms** — the rest is the pure streaming parser, before any connection opens |
| rows read | **7,621** · excluded by rule 6 **50** (13 Stockley's + 37 Lexicomp) · bundleable **7,571** |
| bundleable split | resolved **7,534** + self-pair **0** + unresolved **37** = 7,571, and `DrugCentralSummary` refuses to exist otherwise |
| pairs | **7,501** distinct unordered · **43** colliding registry keys (14 InChIKey + 29 CAS, already known and ordered) |
| routes (per row, endpoint 1) | `display_name` **7,233** · `inchikey` **297** · `cas` **21** · `unresolved` **20** |
| severity, PRE-collapse (`drugcentral_ddi_assertion.severity_label`) | `Critical` **2,307** · `Significant` **5,264** |
| severity, POST-collapse (`drugcentral_ddi_pair.severity`) | `contraindicated` **2,294** · `moderate` **5,207** |
| `exact_ddi_pair` | `MED-RT` **1,442** (unchanged — this ingest never writes `moiety_contraindication`) · `DRUGCENTRAL` **7,501** |
| gap kind 18 | **10** rows, `row_count` summing to **37** · `open_question` **21,842 → 21,852**, +10 and −0 at ROW level |
| must not move | `ddi_candidate_pair` **21,664** before and after · `substance_moiety` **19,438** before and after |
| hot path | `ddi_candidate_pair`'s plan on `drugref_dc049` vs `drugref_dc101` (`db/048`): **`diff` exit 0** once `actual time`/`Buffers`/`Planning Time`/`Execution Time` are blanked |

**⇒ THE 70-ROW GAP BETWEEN 7,571 AND 7,501 HAS TWO DISJOINT CAUSES, AND THE ARITHMETIC CLOSES.** 37 rows never
reach the pair view (2 `Critical` + 35 `Significant`), and 33 are the second orientation of a both-order pair,
removed by the collapse (11 `Critical`-only pairs + 18 `Significant`-only + 4 conflicting). By label:
`Critical` 2 + 11 + 0 = 13, `Significant` 35 + 18 + 4 = 57, and 13 + 57 = 70. **This is the trap that bit the
measurement's own first draft**: `severity_label` on the assertion table and `severity` on the pair view have
**different denominators**, so a figure quoted from one against the other looks like a defect and is not.

**⇒ THE HEADLINE REAL-DATA FINDING: the 4 self-disagreeing pairs, located and named for the first time.**
`db/049`'s comment predicted them; nobody had opened them. `atazanavir + atorvastatin`,
`atazanavir + rifapentine`, `gemfibrozil + pioglitazone`, `gatifloxacin + pioglitazone` — in each case one
orientation is published at the salt grain and the other at the base
(`ATAZANAVIR SO4/ATORVASTATIN CALCIUM` → `Critical` vs `ATAZANAVIR/ATORVASTATIN CALCIUM` → `Significant`), and
all four land `contraindicated` under most-severe-wins. **Real NDF-RT content disagreeing with itself across
the two directions it published the same pair in — not a drugref defect**, and the first time the rule was
observed doing what its comment says rather than what a hypothetical predicted.

The 10 unresolved endpoint names, each on route `unresolved` (DrugCentral holds a structural key and drugref
does not — so an answer could change something, which is db/012's test for whether the gate may ask at all):
`aluminium chlorohydrate` 2 · `amyl nitrite` 1 · `atracurium` 7 · `doxacurium` 7 · `glycopyrronium bromide` 2 ·
`mivacurium` 7 · `pentosan polysulfate` 1 · `phytomenadione` 4 · `sodium polystyrene sulfonate` 2 ·
`vitamin e` 4.

### ⇒ FOUR PUBLISHED FIGURES WERE WRONG, AND THREE OF THEM WERE THIS PROJECT'S OWN STATE FILES

All four are corrected in place in the sections they belong to; they are listed together here because the
pattern is the finding.

1. **The gap kind is the EIGHTEENTH, not the seventeenth.** The live `open_question_gap_kind` CHECK already held
   seventeen — `db/039` added `fda_cyp_unadjudicated` — while § "Plan A" still said SIXTEEN and listed sixteen,
   and both the design spec and the implementation plan said "kind 17". **The migration is correct**, because
   it copies the live CHECK verbatim before extending it and its comment records finding seventeen where the
   plan assumed sixteen. Fixed in § "Plan A", which is the count's one home.
2. **`MAOIs or RIMAs` DOES exist in the table.** The re-measurement's published correction 4 read *"does not
   exist in the table"*. Measured this round against the recorded extract: **10 rows carry it in
   `ddi.source_id`** (and 3 more carry the shorter `MAOIs`), **all 13 of them `ddi_ref_id = 1`** — every
   Stockley's row and nothing else. It appears as an **endpoint** zero times, which is the claim that actually
   holds; the correction checked `drug_class1`/`drug_class2` and then generalised to the whole table.
   **Decision impact: none** — all 13 sit in the half rule 6 excludes and none yields a resolvable pair.
   **Credibility impact: this is the correction round's own results file being wrong in exactly the way the
   round exists to prevent**, which is worth more than the fact it corrects. The scope of a sentence is a
   figure, and it decays the same way a number does.
3. **`class_contraindication_source` did NOT need widening.** HANDOVER said admitting this source required it,
   quoting § "The 5c.3 source evaluation" which said it first. It did not: that CHECK is `('MED-RT','ONCHIGH')`
   and DrugCentral writes no class rule, so `db/049` leaves it and `moiety_contraindication_source` alone and
   `test_class_contraindication_source_is_NOT_widened` pins that they are untouched. **The second CHECK a new
   source really needs is `ingest_run_writer`, which no document had named** — so the claim was not merely
   imprecise, it pointed at the wrong constraint and hid the right one.
4. **The suite count.** That line was stale again — the 71 tests this round added had landed in twelve commits
   without it moving. It has now drifted six times and is issue #146. This round read the collected number off
   `pytest --collect-only -q` at the START of its documentation task, wrote it in § "How to run / test", and
   **deliberately did not restate it** here, in HANDOVER, in ROADMAP or in a section heading — restating it is
   precisely the act that created the sixth occurrence, in the round that filed the issue about it.

### Traps and standing notes

- **The route vocabulary has TWO homes, deliberately, and a test is what makes that safe.**
  `drugcentral_resolve` holds `RESOLVED_ROUTES` (3), `UNRESOLVED_ROUTES` (4) and their union `ROUTES` (7); the
  two route CHECKs restate `ROUTES` in SQL and the two completeness CHECKs restate `RESOLVED_ROUTES`. That is
  the defect db/006 exists to remove, admitted on purpose and pinned by
  `test_the_route_checks_match_the_python_vocabulary`, which reads the live definitions out of `pg_constraint`
  and asserts the admitted sets equal the frozensets. A lookup table the column FKs into was considered and
  rejected: a descriptive column nothing joins on does not earn a table, and the FK would not catch the drift
  the test catches — a route removed from Python while the CHECK still admits it.
- **`missing_keys_row` is in the vocabulary on purpose.** It means a `struct_id` was found by name and is
  absent from the key index, which cannot happen on a well-formed extract. It is counted apart so **a corrupt
  extract does not pass for a difficult one**.
- **`p.upstream_key` is the final sort key of `drugcentral_ddi_pair` and it is load-bearing, not decoration.**
  29 of the 33 duplicate pairs tie on `severity_rank`, and `DISTINCT ON` keeps the first row of a group — so
  without a total order the *reported* `upstream_key` and `upstream_label` could differ between two runs over
  the same bytes. That is the exact defect the re-measurement's review found in three unordered registry
  lookups, in the round whose whole justification was reproducibility.
  `test_the_collapse_is_stable_when_the_two_orientations_tie` pins it.
- **`class_contraindication_source` is NOT widened** — see correction 3 above. Do not "fix" it.
- **Self-pairs are PERMITTED in the assertion table and excluded by the view**, and the asymmetry with db/014's
  `moiety_contraindication_not_self` is deliberate: there a self-pair is a malformed assertion, here it is a
  consequence of resolution (two endpoint names legitimately folding onto one moiety), so refusing it would
  abort an ingest over a correct reading of the source. 0 of 7,571 today, and `DrugCentralSummary` carries it
  as its own bucket so it cannot become nonzero unnoticed.
- **`gap_unresolved_ddi_endpoint`'s `WHERE e.endpoint_name <> ''` exclusion is now tested** — it was carried
  for one round as "verified by manual probe, nothing in the suite would fail if the predicate were deleted",
  and the final review closed it: `test_a_blank_endpoint_is_no_question_and_mints_no_uuid` writes a blank AND a
  whitespace-only endpoint (the guard applies to the FOLDED value) and asserts both the view and
  `open_question` stay empty. **The failure mode is what earned the three lines**: with the predicate removed,
  the register mints `DRUGCENTRAL:ENDPOINT:` with empty text, and a `question_uuid` is immortal.
- **The gap key folds the name.** `gap_key = 'DRUGCENTRAL:ENDPOINT:' || lower(btrim(name))`, matching
  `drugcentral_resolve.fold_name`, because `question_uuid` is immortal and externally cited and two spellings of
  one endpoint must never mint two questions that can then be answered differently. The view is filtered on
  `moiety_uuid IS NULL`, **never on the route vocabulary** — filtering on routes would put that list in a third
  place and force a widening every time a route is added.
- **The severity FK is what refuses a future release quietly.** A third band is refused at INSERT, loudly,
  rather than stored and silently mapped to nothing by the view's join.
- **The reference guard is not the constant.** `BUNDLEABLE_REF_IDS = frozenset({"2"})` has exactly one home,
  `src/drugref/ingest/drugcentral.py` — **and it took three rounds to actually become true.** The
  re-measurement's review found a second hard-coded `ref_id == "2"` in the renderer; the final whole-branch
  review found the spike still defining its own copy of the set and the fixture generator still deciding
  redaction on a bare literal, so the design spec's bold "exactly one home" was false in two more places. Both
  now import it. **In the generator that is a licence rule, not a style one**: that literal decides which rows'
  `description` prose is committed into an AGPL repo, so a drifted copy would keep committing text from a
  reference rule 6 no longer clears. *And* the
  orchestrator reads the `reference` row for every admitted id and **aborts** unless the recorded authors and
  title still match. `2` is a surrogate key in a dump published once; a re-publication is free to renumber it,
  and a silent renumber would bundle Lexicomp under a constant that still reads `2`. A mismatch is a hard abort
  with both strings printed — not a warning, not a skip.
- **`description` is the ONLY column redacted on the excluded rows; FOUR text columns are committed as they
  stand, and each has a recorded determination.** `NOTICE` said "one field" for a round and then argued two
  lines later from a second one — the final review caught it. What is actually kept: `drug_class1`,
  `drug_class2` (the two endpoint names), `source_id` (the compendium's own monograph heading —
  `MAOIs or RIMAs + Buspirone`, `Conivaptan: CYP3A4 Substrates`) and **`ddi_risk`**, which had no determination
  anywhere until the final review round made one. All four rest on the same two grounds: short words and
  phrases are categorically outside copyright (37 C.F.R. §202.1(a)), and what they express is fact rather than
  expression (Feist), the argument `NOTICE` already makes for ONCHIGH. `ddi_risk` is a one- or two-word band
  from the dump's own CLOSED five-value vocabulary, and on an excluded row it is the excluded compendium's
  label rather than the VHA's — which is why it needed assessing rather than waving through. The reasoning is
  in `make_drugcentral_subset.py`'s docstring; the conclusion is in `NOTICE`. **A future regeneration that
  selects an excluded row whose `source_id` is free-form prose, or whose `ddi_risk` is anything but a band from
  that vocabulary, is not covered** and needs the same redaction `description` gets.
- **The writer's own column-list-to-tuple alignment is tested, and it was NOT before.** The final review proved
  by execution that transposing `endpoint_1_name`/`endpoint_2_name` — or `route_1`/`route_2` — inside
  `interactions.add_drugcentral_assertion` left all 1959 tests passing, because every test writing through that
  function resolved BOTH endpoints or NEITHER, and a transposition is invisible on a symmetric row. **37 rows
  of the real release are MIXED.** Under the name transposition `gap_unresolved_ddi_endpoint` would publish the
  RESOLVED partner's name and mint ten wrong immortal `question_uuid`s.
  `test_a_mixed_row_keeps_every_value_beside_its_own_endpoint` writes the asymmetric shape and kills both
  mutations. The keyword-only signature protects the CALLER; only this test protects the function.
- **`DrugCentralSummary`'s identities are Python-side, so the orchestrator reads the table back.** Both
  `__post_init__` checks count records the loop MADE, never rows the table KEPT, so a skipped
  `ON CONFLICT DO NOTHING` insert would drift them silently. `ingest_drugcentral` now runs
  `SELECT count(*) … WHERE ingest_run = %s` inside the work transaction and RAISES on a disagreement, rolling
  the whole run back. The trigger the old comment named — "widening `BUNDLEABLE_REF_IDS` or `upstream_key`'s
  source column" — was too narrow: `resolve_row` falls back to `""` on a NULL `source_id`, so two blank ones in
  a release collide on the empty key with neither of those having changed.
- **The 2023 pin is honest provenance, not a defect to fix.** `upstream_release = '11012023'`;
  `drugcentral.org/download` still offers no successor as of 2026-08-23. The tier is CANDIDATE and the table
  comment says so: rows feed review and must not auto-alert.

### Filed rather than fixed

- **[#148](https://github.com/cairn-ehr/drugref/issues/148) — `exact_ddi_pair` adds a THIRD population to the
  ungraded cross-source disagreement question.** 635 of the 7,501 DrugCentral pairs are already reachable
  through MED-RT's class expansion and nothing compares them. That is #97/#106's question one tier down, over a
  population neither covers: the arms are different grains (asserted vs expanded) carrying different
  information (graded vs no grade stated), and `exact_ddi_pair` uses `UNION ALL` precisely so the disagreement
  stays visible rather than being folded away. This slice adds to the question without answering it.
- **[#149](https://github.com/cairn-ehr/drugref/issues/149) — `fda_cyp_run.FDA_CYP_TABLES` is not registered in
  `test_source_clear_contract.py`'s `EXPECTED_TABLES`**, so a table dropped from that tuple would be caught by
  nothing. Pre-existing and unrelated to this round; found while registering
  `interactions.DRUGCENTRAL_TABLES`. `interactions.py`'s comment was corrected to stop citing it as a peer with
  the same guard, and the gap was filed rather than fixed in passing. **FIXED 2026-11-06** — § "The clear-contract
  registration round", which also made any future unregistered call site fail.
- **[#151](https://github.com/cairn-ehr/drugref/issues/151) — `questions.py` is over rule 4's ~500-line
  guideline**, and **71% of it is the single `_GAP_SOURCES` literal**, which grows with every source that adds
  a gap kind (this round added the eighteenth). Pre-existing; split out of #89 the way #130 was for `cli.py`,
  because the failure mode differs — a declarative table with a visible seam, not dense prose with none. **The
  figures live on the issue.**

### The PR-150 review round — `db/050`, and the diagnosis that unified it

Five specialist agents reviewed the branch (`/pr-review-toolkit:review-pr 150`): general code, tests, silent
failures, comments, type design. **1 critical, 9 important, plus a coverage report from mutation testing.**
Every finding below was reproduced before it was believed, and the two that did not survive reproduction are
recorded here too, because a review round that only lists what it confirmed is the same genre of unfalsifiable
document this project keeps replacing.

**THE ONE DIAGNOSIS WORTH CARRYING FORWARD, because it explains four separate findings at once: every
reconciliation in this slice proved the orchestrator SELF-CONSISTENT, and none proved it PUBLISHED ANYTHING.**
`rows_read = excluded + bundleable` holds at `0 = 0 + 0`. `bundleable = resolved + self_pair + unresolved`
holds at `0 = 0 + 0 + 0`. The read-back holds because `stored (0) == len(bundleable) (0)`. So the all-zeros run
— the one run that destroys the projection — satisfied every guard the round had been proud of. A reconciliation
between two numbers the same loop computed is not a guard; it is arithmetic.

**The critical finding, measured end to end.** Renaming ONE column in the fixture — `ddi_ref_id` →
`reference_id`, exactly what a re-publication is free to do — took the projection from 4 rows to 0, printed
`0 bundleable of 8 rows (8 excluded by rule 6)`, and exited **0**. The summary line was the worst part: it
**blamed rule 6** for a loss rule 6 had no part in, because `bundleable_rows` reads a column that is no longer
there and every row fails the test for the same wrong reason. `check_reference_identity` could not see it — it
reads a different table. `db/050`'s answer is `check_dump_is_readable` and `check_something_is_bundleable`,
both **before `open_run`**, with three distinct messages: a table that decoded to nothing, a `ddi` table missing
a column this code reads, and a dump every row of which rule 6 excludes. The third is the interesting one — a
release that dropped NDF-RT is *well-formed* and is still refused, because rebuilding a source to empty is a
decision an operator makes deliberately, not one an ingest makes on their behalf while reporting success.

**What `db/050` adds, and why each was a comment rather than a constraint.**

- **`upstream_key <> ''`.** One blank `source_id` published a row keyed by the empty string and reported clean
  success; it took TWO to trip the read-back, because a count cannot tell a blank key from a real one. The
  empty string sorts before every real key, so a blank silently won every `DISTINCT ON` tie it took part in —
  in the tie-break whose entire purpose is making most-severe-wins reproducible.
- **The `blank_endpoint` route.** A blank endpoint resolved to `not_a_substance`, which the resolver documents
  as *"A CORRECT miss"* — so a malformed row was labelled a correct reading of an upstream class name, and was
  then invisible everywhere else: dropped from the pair view by the NULL-uuid filter, dropped from the question
  view by the `<> ''` filter that has to be there, and summed into `rows_unresolved` beside genuine misses. The
  argument for a route of its own is the one `missing_keys_row` already made in db/049.
- **`ddi_source_severity.source`.** db/049 wrote the rule down twelve lines below this table and did not apply
  it here. Symmetry, not a defect — the assertion FK rejects any unmapped label anyway.
- **A route-aware `gap_unresolved_ddi_endpoint`.** The view filters on a NULL uuid and **never** on the route
  vocabulary (db/006's reason), so it admits `not_a_substance` and `no_structural_key` — and the question text
  asserted the `unresolved` story about all of them: *"DrugCentral resolves it to a structure with an InChIKey
  or a CAS number"*. False for a class name, whose struct_id does not exist. `question_uuid` is IMMORTAL and
  externally cited, so that text cannot be quietly reworded once minted. It measured 0 wrong questions on this
  release **only because all 10 names happen to land on `unresolved` — the guard was the data, not the code.**
- **The fold.** db/049 said the view restated `fold_name`'s rule. One-argument `btrim()` strips SPACES ONLY;
  `str.strip()` also strips tab, newline, CR, form feed and vertical tab. Two homes, two different rules,
  feeding an immortal uuid. **Latent, not live**: all 7,621 endpoint values on this release are clean — which
  is why it is cheaper to close than to keep re-verifying.

**Code findings, all reproduced.**

- **`Registry.__post_init__` silently reversed `first_wins`.** `first_wins` de-duplicated on the RAW key and
  `Registry` re-keyed the survivors through the fold with a dict comprehension, which is **last**-wins. So
  `Warfarin` and `warfarin` were two distinct keys (collision count: **0**, and that count is what the summary
  publishes) and the fold kept the SECOND. Which one that is depends on the database's collation, so the same
  dump resolved differently on two nodes — the exact failure the caller's `ORDER BY` exists to prevent, and
  `substance_moiety.display_name` carries no uniqueness constraint. `first_wins` now takes the fold, so
  de-duplication, first-wins and the count all happen in the key space `Registry` looks up in; and it counts
  **distinct keys**, not surplus rows, so the figure can be checked against "14 InChIKeys and 29 CAS numbers".
- **REPEATABLE READ was held across the whole run.** This was the only orchestrator in the repo that raised
  isolation, and the snapshot covered `questions.register_from_gaps`, which upserts `open_question` for all
  eighteen gap kinds — most of which this run never touches. Under RR an upsert onto a row a concurrent
  transaction has updated raises `SerializationFailure` **immediately** rather than blocking; nothing here
  retries. Measured directly: the same upsert against the same concurrent update fails under RR and succeeds
  under READ COMMITTED. **The fix removed the need rather than the symptom** — `load_registry` is now ONE
  statement, and a single statement sees a single snapshot at any isolation level.
- **An autocommit connection voided every guarantee, and Postgres only whispered.** The server answers a
  mis-placed `SET TRANSACTION` with a **notice**, not an error, and psycopg discards notices unless a handler
  is installed — so the ingest reported success having silently lost its atomicity, `conn.rollback()` rolling
  back nothing. Now refused outright.
- **`resolved`/`self_pair` were two overlapping booleans whose branch ORDER was load-bearing**, defended by 21
  lines of docstring, a 4-line caller comment, three tests and a ~50-line DB fixture built solely so a swap
  would fail. Replaced by a total, disjoint `Outcome` enum — a caller cannot get an enum's branches in the
  wrong order. `tools/drugcentral_ddi_measure` had already reached the same shape by a different route.
- **The summary was built AFTER `conn.commit()`**, so a failing bucket identity would have raised with the
  projection already published — the reverse of the harm direction every other guard here chooses. It is now
  built inside the transaction, and carries the one check that is **not** tautological at its call site:
  `pairs > rows_resolved`. Both bucket identities are satisfied by construction where the summary is built, and
  an earlier comment credited `__post_init__` with catching a swapped-branch miscount it never could.
- **`BUNDLEABLE_REF_IDS` was a second frozenset** beside `EXPECTED_REFERENCE`; widening only the admitted set
  made the guard die on a bare `KeyError` instead of refusing the reference. Now **derived** from the
  identities, in the file whose stated thesis is that a rule kept in two places is a rule this repo loses.

**Three published figures were wrong again.** The decision record on docs.drugref.org said the excluded labels
included *"a further `Critical` usage"* — `ddi_risk` has six rows, `Critical` appears **once**, and the
twice-appearing label is `Potentially significant`; `make_drugcentral_subset.py` **in the same PR** stated it
correctly, so two committed files contradicted each other. `bundleable_rows` cited *"648 … against 598"*, which
are the **name-matching** column of the re-measurement — the approach the cascade replaced; the cascade
measures **87 and 37**, also exactly 50 apart, which is what made the wrong pair look right. And *"those same
50 rows are the ones whose endpoints are class-named"* reads as BOTH endpoints: **21 of the 50** carry an
ordinary drug name at one end. PROJECT-NOTES had already retired that phrasing once and it came back.

**Coverage: 17 mutants survived, all in the orchestrator's TAIL.** Everything after the insert loop —
`register_from_gaps`, `finish_run`, `conn.commit()`, the `pairs` count, the checksum, the `open_run` arguments,
the rollback — was executed by tests and asserted by none, so eight consecutive lines could be deleted or
transposed with the suite green. Two were worth more than the rest: **`superseded_by IS NULL` could be dropped
from both registry reads** (a retracted identifier resurrecting a resolution puts a WRONG MOIETY on a
contraindication pair), and **`test_two_blank_source_ids...` asserted its own setup** — its docstring credited
"the rollback" while the test itself called `conn.rollback()` before counting, so deleting the orchestrator's
rollback left the suite green. All now killed, each verified by re-running its own mutation. The
`exact_ddi_pair` **DrugCentral arm** could also transpose `moiety_lo`/`moiety_hi` while the MED-RT arm's
identical mutation was caught — asymmetric coverage on the one contract the view's `COMMENT ON` calls out.

**Two claims did NOT survive reproduction, and that is recorded deliberately.** An intermediate probe suggested
`finish_run` was not stamping `finished_at`; tracing the UPDATE showed `rowcount = 1` and a committed timestamp
— an artifact of an ad-hoc script. And one agent reported a "file changed" notice showing
`Registry(inchikey=cas, cas=inchikey)` on disk; the file never contained it. Both were **cross-talk between
review agents running concurrently against one working tree and one test database** — which is also what
produced a run of phantom `SerializationFailure` and `DeadlockDetected` failures across unrelated modules, and
is now filed as **#153**. A review that runs agents in parallel must treat its own contention as a suspect
before it treats the branch as one.

### Filed rather than fixed, this round

- **[#152](https://github.com/cairn-ehr/drugref/issues/152) — synthesise the fixture's excluded-reference rows
  rather than committing their text.** The four excluded rows ship Stockley's and Lexicomp monograph headings
  in `source_id` verbatim (`MAOIs or RIMAs + Buspirone`, `Conivaptan: CYP3A4 Substrates`). `NOTICE` argues this
  out under *Feist* and 37 C.F.R. §202.1(a), and that section was **verified accurate throughout**. It is filed
  rather than fixed because it is a licensing-POSTURE decision, not a defect — but the risk is free to
  eliminate: the rule-6 filter keys on `ddi_ref_id` and never on the text, so invented rows exercise the
  exclusion path identically, and `make_drugcentral_subset.py` never weighed that option.
- **[#153](https://github.com/cairn-ehr/drugref/issues/153) — two concurrent pytest sessions on one database
  wipe each other's schema.** `conftest.py` runs `DROP SCHEMA ... CASCADE` in a session-scoped fixture.
  Pre-existing; the failure mode is worse than a crash because it is *plausible* — it invents evidence against
  whatever branch is under review. **FIXED 2026-11-15** (branch `claude/per-session-test-db`): each session now
  migrates its own `<dbname>_pid<pid>_<token>` database and drops it at teardown (§ "How to run / test").

## The 5c.3 SPL measurement round (2026-08-24) — no migration, no ingest

Full account and every figure:
[slice 5c.3 SPL mining measurement](superpowers/specs/2026-08-24-drugref-slice-5c3-spl-mining-measurement.md).
A **measurement round only**: it commits no schema, no migration and no design spec. Three brainstorm
decisions scoped it — the slice produces **both** drug × class rules and drug × drug exemplars kept separate
with shared provenance; extraction is **deterministic entity recognition with NO relation extraction**
(deciding a sentence means "contraindicated" is a clinical reading, and *ingest preserves evidence; curation
creates clinical judgement*); and the corpus is measured **in full**, both corpora, never sampled.

### ⇒ MEASURING FIRST CHANGED THE SHAPE OF THE SLICE FOR THE THIRD ROUND RUNNING, AND THIS TIME IT CHANGED THE CORPUS

The round opened committed to DailyMed's 18 GB Human Rx release. **openFDA carries the same section and beats
it on every axis**: CC0 1.0 against NLM's explicit *"cannot guarantee the copyright status"*; 1.73 GB against
18 GB; `drug_interactions` **pre-split as a field** against nested zips → XML → LOINC splitting; and
`openfda.unii` — which resolves the subject drug for free, `moiety_uuid` being UUIDv5-on-UNII. Both were taken
in the end, DailyMed as the cross-check, and that was right: the cross-check is what turns "openFDA's field
looks correct" into a measured claim.

### ⇒ RULE 6: THE TWO PUBLISHERS OF ONE CORPUS TAKE OPPOSITE POSITIONS

**NLM asserts nothing and disclaims** (*"It is your responsibility to determine and satisfy copyright…"*;
*"NLM cannot guarantee the copyright status for any item"*), and DailyMed describes its content as labeling
*"submitted to the FDA **by companies**"* — **the exact shape of the DIRIL determination**, where a
public-domain FDA publication did not turn copied third-party material into federal work. **openFDA, FDA's own
service, dedicates the same bytes to the public domain under CC0 1.0**, carving out only GMDN.

The determination splits by what is stored, because the unit of clearance is the field: **derived facts —
entity occurrences, offsets, `set_id`/`version` — are clear under either reading** (facts are not
copyrightable, a citation is not a copy, and `db/045` already admits citation-only **SPL** references).
**Verbatim prose is the contested part**, because a CC0 dedication waives the dedicator's own rights and
cannot extinguish a third party's. **Recommendation: reference the prose, do not bundle it** — it satisfies
both readings, costs nothing that matters, and matches the reviewer tier. Filed as
**[#154](https://github.com/cairn-ehr/drugref/issues/154)**; it is a posture call for the owner, not a defect.

### The corpus, and the de-duplication factor that was assumed wrong

**262,032 records → 68,550 carry section 34073-7 → 27,406 DISTINCT WORDINGS.** The factor is **2.50 labels per
wording**, and it is far lower than expected: one UNII appears on up to **498** labels, which invited the
assumption that generic labels copy each other. Measured, **they do not — each manufacturer writes its own
section 7**. Every rate is quoted against 27,406 wordings and never against 68,550 labels.

**23 OTC labels of 68,550** independently confirm the 2026-08-13 finding that 34073-7 is a prescription
section. **40,413 labels (59%) carry no `openfda` block at all** — section present, subject unkeyable.

### ⇒ THE HEADLINE: THE POTENCY BAND IS PAIR-SCOPED, AND 7× MORE COMMON THAN drugref CAN SEE

Two findings against issue #102, and each one moves it.

**1. The band is a property of the PAIR, not of the inhibitor.** `CYP1A2 strong inhibitor [FDA-CYP]` ships with
**0 members**. FDA's only strong 1A2 inhibitor, fluvoxamine, is `withheld_qualified` on footnote 8 (which
concerns CYP3A substrates and does not negate the 1A2 claim — a conservative withhold working as designed).
Ciprofloxacin, which the tizanidine label calls *strong*, FDA files under `CYP Mod INH` — and **FDA's footnote
20 names tizanidine explicitly**: *"generally classified a moderate CYP 1A2 inhibitor… however, it can
sometimes behave like a strong inhibitor… when it interacts with certain CYP 1A2 substrates that are
considered highly sensitive (e.g., tizanidine)."* **So the label and the table never disagreed.** ⇒ This
**retires options 1 and 2 of #102** — both hang the band on the class, and a per-class band is not coarser
than the source, it is *wrong*: it would assert `strong` for ciprofloxacin against every CYP1A2 substrate.

**2. The band looked rare only because drugref spells its classes backwards.** Through the stored vocabulary,
0.8% of class occurrences carry a band (1.2% on PK axes). Against the prose directly: **`band + CYP<n> + role`
appears 15,708 times in 4,236 wordings (15.5%)**, and any band word near a role word in **6,973 wordings
(25.4%)** — against the **2,212** occurrences FDA-CYP's stored names actually matched. **Roughly 7×.** The
cause is word order: labels write *"strong CYP1A2 inhibitors"*, drugref stores *"CYP1A2 strong inhibitor"*.
⇒ **The band is not a corner to sweep into a gap view; it is in a quarter of all wordings.**

### ⇒ MED-RT's PK AXIS IS NOT A DRUG-CLASS VOCABULARY, AND USING IT MANUFACTURES FALSE POSITIVES

Splitting class yield by whether the class **has any members** — a class with none cannot be an endpoint,
however often it is named — is what makes the encouraging 93.2% honest: **32.3% of all class occurrences name
an EMPTY class.**

| axis | occurrences | of which empty |
|---|---|---|
| MED-RT (non-PK) | 265,955 | 71,944 |
| MeSH | 115,583 | **112** |
| **MED-RT PK** | 80,042 | **77,795 (97.2%)** |
| **FDA-CYP** | **2,212** | **0** |

MED-RT's 59 PK concepts are pharmacokinetic **properties** — `Absorption`, `Clearance`, `Half-Life`,
`Cytochromes`, `Hair Excretion` — and **only 6 have a single member**. Matching them recognises ordinary
pharmacokinetic English: `Clearance [PK]` scores 22,277 "mentions". **These are false positives carrying a
class UUID.** Filed as **[#155](https://github.com/cairn-ehr/drugref/issues/155)**. MeSH is the opposite and is
the quiet good news. Separately, `Diuretics` (MeSH) and `Diuretic [APC]` (MED-RT) both score 17,118 because
they fold to one string and the matcher returns **both** rather than picking one — deliberate, per FDA-CYP's
*ambiguity is unresolved, never "pick the first"*, but it means class occurrences are not distinct concepts.

### ⇒ THE ROUND ASSERTED A CAUSE IT HAD NOT MEASURED, AND GOT ONE BACKWARDS

The first pass reported the pair count as a **range** between "all names" and "all names minus the 477 in
`/usr/share/dict/words`", justified by *"`prothrombin` is a lab test, `lead` is a verb"*. **Neither half had
been checked, and the framing was wrong.** Recorded rather than quietly fixed, because it is the standing rule
at work — *a disposition records what was OBSERVED, never what the round suspects it MEANS*, which is
[#122](https://github.com/cairn-ehr/drugref/issues/122)'s manufactured-cause defect reached again.

| name | occurrences | measured reality |
|---|---|---|
| `lead` | 9,160 | **the verb** — 9,157 (100.0%) followed by `to`. False positive |
| `prothrombin` | 9,363 | **a lab test** — 81.6% `time`, 10.0% `times`. False positive |
| `serotonin` | 19,804 | **a syndrome / a class** — 50.2% `syndrome`, 23.6% `reuptake`. Mostly false |
| `alcohol` | 13,530 | **ethanol, a REAL interactant** — 0.2% excipient-qualified. **True positive, wrongly accused** |

**The dictionary endpoint was wrong in BOTH directions**: `serotonin` is not a dictionary word and survived,
while `alcohol`, `iron` and **`lithium` — the corpus's most-matched moiety at 28,368 occurrences and a
clinically critical interactant — are, and were deleted.** So it is not a lower bound; it is a
differently-wrong number, and calling it the bottom of a range implied a guarantee it never carried.

**The real mechanism is "head of a longer term naming something else", not "ordinary English"** — and
longest-match-wins already handles that *once drugref holds the longer term*. ⇒ **The fix is a negative
vocabulary, not a stop-list**, and it was tested rather than argued: nine measured terms in
`tools/spl_suppress_terms.txt`, each carrying its own distribution. A stop-list deletes a name everywhere,
including where it really is the drug — **lead the element (Pb) is a genuine moiety with a genuine interaction
through chelation therapy**, and only `lead to` is ever noise.

| | all names | dictionary-excluded | **suppression (measured)** |
|---|---|---|---|
| distinct candidate pairs | 21,201 | 17,279 | **20,554** |
| NOVEL vs everything held | 18,754 (88.5%) | 15,007 (86.9%) | **18,107 (88.1%)** |
| novel vs `exact_ddi_pair` alone | 19,339 (91.2%) | 15,558 (90.0%) | 18,692 (90.9%) |

**⇒ Quote the suppression column.** It is the only one whose exclusions were each measured.
**DrugCentral's whole slice was justified on 7,501 pairs at 91% new; SPL yields nearly three times that at the
same novelty rate** — and that conclusion holds under all three columns, which is the one virtue the range
framing did have. The counterweight is **41,056 labels (60%) discarded before a pair can form** for want of a
resolvable subject.

### The cross-check, and what it says about trusting a derived field

openFDA's `drug_interactions` is FDA's own derivation from the SPL XML, so it was **verified rather than
trusted**. All six DailyMed Rx parts scanned: **54,813 labels**, **39,743 carry section 34073-7**, and
**39,678 of those set_ids are present in openFDA — 65 missing (0.16%)**. On 2,000 labels read from both
sides, **containment is 1.0000 on all 2,000**: openFDA reproduces the section exactly, nested 7.1/7.2
subsections included.

**And the two corpora are NOT two views of one population.** openFDA carries **68,550** section-bearing labels
against DailyMed's 39,743 — **28,807 more**, because DailyMed's release is current in-use Human Rx only.
A figure from one may not be quoted against the other's denominator. *(The download page states 50,813 files;
the six parts contain 54,813. Counted, not quoted.)*

**The perfect score is evidence only because the check was shown it could fail** — re-run with each label
paired against a *different* label's text, mean containment collapses **1.0000 → 0.4276** and 1,937 of 2,000
fall below 0.80. That is db/050's lesson applied before the review round instead of during it.

### Traps and standing notes

- **The de-duplication factor must be divided out before any rate is quoted.** Labels and wordings are
  different units, and the 2026-08-13 evaluation was already burned once by quoting one as the other.
- **Key on the document-type CODE, never `displayName`** — still true, and openFDA's `product_type` values are
  `HUMAN PRESCRIPTION DRUG`, **not** DailyMed's `HUMAN PRESCRIPTION DRUG LABEL`. A query written against the
  wrong one returns "No matches found!" rather than an error.
- **`openfda.product_type` is populated on only 86,574 of 262,032 records.** Absence is a population, not a bug.
- **The matcher is CONTIGUOUS on purpose.** The tizanidine label's *"strong cytochrome P450 1A2 **(CYP1A2)**
  inhibitors"* does not match, and that miss is pinned as a passing test. A matcher that skips words produces
  spans it cannot quote back to a reader.
- **Containment, not Jaccard, is the fidelity metric** for comparing a derived field against its source. The
  question is whether anything was DROPPED, which is asymmetric; Jaccard scores a perfect short-section
  reproduction at **0.50**. Pinned as a test so it cannot be "simplified" back.
- **Folding erases stereochemistry, and that is a bounded but real cost.** The registry spells stereoisomers
  with a punctuation suffix -- `carvone, (+)-`, `carvone, (-)-`, `epinephrine,(+/-)-`, `.beta.-pinene` -- and
  the matcher's fold strips punctuation, so **24 folded keys carry more than one registry name, covering 55 of
  19,438 (0.28%)**. The matcher handles it correctly by returning EVERY colliding entry and refusing
  `Match.entry`, per FDA-CYP's *ambiguity is unresolved, never "pick the first"*. It is recorded because the
  direction matters for DDI specifically -- S- and R-warfarin take different CYP pathways -- and because it is
  [#128](https://github.com/cairn-ehr/drugref/issues/128)'s problem reached from the other side: there the
  racemate cannot carry a stereoisomer's assertion, here the label's stereoisomer folds onto the racemate's
  name. **It is also why the dictionary-collision endpoint is 477 and not the 463 a plain `lower()` finds** --
  the extra 14 are stereo-suffixed names folding onto a common word.
- **A fidelity check that scores 1.0 proves nothing until it has been shown it can score low.** The negative
  control — pairing each label with a *different* label's text — is what makes the perfect score evidence.
  That is db/050's lesson applied before the review round rather than during it.

## The 5c.3 subject-recovery round and the design spec (2026-08-24) — no migration, no ingest

Second half of the 5c.3 design round, in the same session as the branch above. **The design spec now exists**:
[slice 5c.3 SPL DDI ingest design](superpowers/specs/2026-08-24-drugref-slice-5c3-spl-ddi-ingest-design.md),
resting on [the subject-recovery measurement](superpowers/specs/2026-08-24-drugref-slice-5c3-subject-recovery-measurement.md).
Still **no migration and no ingest** — `db/051` is designed, not written.

**Four owner decisions scope it, and none of them should be re-litigated without a reason:**

1. **[#154](https://github.com/cairn-ehr/drugref/issues/154) is ANSWERED: bundle a quoted window only.** Not
   reference-only and not the full prose — the matched span plus a bounded context, with the rest cited.
2. **Drug × drug only.** The class half is deferred to its own slice; every unsolved problem lives there.
3. **Structural subject routes only.** The rank-0 name heuristic does not ship.
4. **The quote budget is proportional**: 25% of the section's characters.

### ⇒ THE COUNTERWEIGHT WAS QUOTED IN THE WRONG UNIT, AND IT WAS UNDERSTATED

The mining round published the loss as **41,056 labels (60%)** — and labels are the wrong unit, which that
same round said in a different context (*"the de-duplication factor must be divided out before any rate is
quoted"*). Split properly it cuts both ways:

- **14,455 of those labels are REDUNDANT** — another manufacturer reprinting a wording a keyed label already
  carries. Recovering them rediscovers statements drugref already has. So 60% overstates the loss.
- **But in WORDINGS the loss is 56.0%** — 15,345 of 27,406 are reachable only through unkeyed labels, and the
  published 20,554 pairs came from **just 11,939 wordings**. So 60% also understates it, on the axis that
  matters.

**⇒ MIND THE DENOMINATOR: 41,056 AND 40,856 ARE DIFFERENT POPULATIONS, 200 APART.** 41,056 is
`68,550 − 27,494`, labels with no *resolvable* subject. 40,856 is `68,550 − 27,694`, labels with no UNII at
all — and that is what the probe's classifiers actually split, because they branch on presence. The 200 in
between carry a UNII drugref does not hold. `14,455 + 26,401 = 40,856`, not 41,056, and the round's first
write-up mixed the two in one sentence.

**And the orphan half is not inferior material**: it names a known moiety in **97.2%** of wordings against the
keyed half's 97.8%, at **higher** density (49.3 moiety occurrences per wording against 44.0) and across
slightly more distinct drugs (1,862 against 1,846).

### The three subject routes, and why only two ship

| route | mechanism | wordings with a **resolved** subject | pairs | novel |
|---|---|---|---|---|
| 1. `openfda.unii` | structural | 11,939 (43.6%) | 20,554 | 88.1% |
| **2. + DailyMed XML** | **structural** | **16,610 (60.6%)** | **29,258** | **88.7%** |
| 3. + rank-0 name | heuristic | *withdrawn — see [#158](https://github.com/cairn-ehr/drugref/issues/158)* | | |

**Route 2 adds 8,704 pairs (+42.3%), 7,853 of them novel (90.2%)** — a *higher* novelty rate than the
baseline it extends, and **on its own still bigger than DrugCentral's entire slice** (7,501 pairs at 91%),
though by 1,203 rather than 3,563. Of the 26,401 labels targeted, **6,539 are in DailyMed (24.8%)**, **6,514
of those resolve (99.6%)**, zero carry no UNII and **25 carry a UNII drugref does not hold**. The limit is
the release, not the reading — and that is now measured, not inferred: all four of the scan's drop counters (there are now six, two added by the review round)
(unreadable, no `setId`, pre-filter disagreement, parse failure) are **zero**.

**⇒ THE FIRST READING OF THIS TABLE WAS WRONG, AND IT PUBLISHED 31,618 WHERE THE RULE GIVES 29,258.**
`augment_rows` fed the pair counter the recovered moiety UNII **and** the salt UNII together, and drugref
registers a salt as its own moiety with its own live UNII claim — so a salt product contributed two subjects
and paired twice, on **56.7%** of resolvable DailyMed labels, while the `openfda.unii` arm contributed one.
The delta was measured with a looser rule than its own baseline, and it contradicted the round's own route
table, where the salt route is 16 labels counted apart. Separately the "wordings with a subject" column meant
*any UNII present* here and *resolves against drugref* in the rescued-wording figure beside it — the whole of
the 22-wording gap between the published 16,754 and `12,061 + 4,671`. Corrected, **`11,939 + 4,671 = 16,610`
closes exactly.** `subject_uniis` is now the one subject rule and `spl_ddi_measure.form_candidate_pairs` the
one pair rule, both called by both arms.

**Route 3 was found this round and rejected.** `openfda` is present on 100% of unkeyed records and is simply
EMPTY, but `spl_product_data_elements` is populated on 40,633 of 40,856 (99.5%) — one flattened uppercase
string holding product name, active ingredients, active moieties and excipients with **no delimiter**.
Measured against route 2's output as ground truth (6,317 labels): the true moiety is among the names
**98.9%** of the time, but the field averages **7.69 registry matches per label**.

| positional rule | picks exactly the truth | extra is only a SALT of the truth | **genuinely wrong** |
|---|---|---|---|
| rank 0 only | 52.2% | 41.6% | **6.2%** |
| ranks 0–1 | 8.5% | 40.8% | **50.7%** |

**Splitting salt spellings out of the error is what makes it honest** — rank 0 reads 47.8% wrong or 6.2%
wrong depending on whether *right drug, wrong grain* counts as a miss, and only one of those supports a
decision. Excipients enter at rank 1 (`silicon dioxide` 421, `lactose monohydrate` 412, `magnesium stearate`
271), exactly as SPL's generation order predicts. **Route 3's pair yield is withdrawn (#158); it was rejected
on its 6.2% wrong-subject rate
and does not ship** — but the **6,317-label overlap is a permanent calibration set**, and any future
heuristic route has ground truth to be measured against before it ships.

### ⇒ A PER-OCCURRENCE QUOTED WINDOW IS NOT A QUOTE — IT IS THE SECTION, REASSEMBLED

The owner's #154 answer needed a window rule, and the obvious ones do not survive measurement. The corpus
averages **48.2 moiety occurrences per wording** over a mean section of **3,898 characters** (re-derived
from committed code — `tools/spl_quote_budget.py`, `probe quotes`, over all 26,721 wordings naming a moiety;
the round's first pass published this section with no producer at all):

| per-occurrence rule | mean % of section stored | median | ≥90% of section |
|---|---|---|---|
| the containing sentence | **82.7%** | 87.2% | 41.4% |
| ±120 characters | 89.0% | 94.0% | 64.4% |
| ±60 characters | 74.9% | 77.9% | 15.6% |

**The bound must be per WORDING**, and the shipped rule is **±60 chars around the FIRST occurrence of each
distinct moiety, in document order, until 25% of the section's characters are spent** — measured at
**20.4% of a section stored on average** (NOT the 14.7% first published — that figure's code was never
committed and cannot be audited; the per-occurrence rows re-derive to within ~1 point, this one did not),
5.1 merged windows per wording, covering 71.6% of distinct
moieties. The other 52.7% lose only the window: occurrence, offsets and citation are stored regardless,
because those are clear under either reading of rule 6. **It is a schema constraint, not a convention** — the
failure mode is silent, additive and visible only in aggregate.

### ⇒ THE ROUND'S OWN TALLY WAS WRONG BY 44, AND ITS 18 TESTS DID NOT CATCH IT

The recovery summary first reported **6,583 labels found and 6,558 resolved**, because it counted the scan's
ROWS. DailyMed ships successive **versions** of one label as separate documents sharing a `set_id`, so 44
labels were counted twice. **What caught it was cross-checking the total against an independent pass** that
computed resolution straight from the cache — not the probe's own tests, every one of which passed.
⇒ **A tally that only ever agrees with itself is not checked.** Now de-duplicated by `set_id` and pinned by
`test_one_set_id_read_TWICE_is_one_label`. The rescued-wording figure was unaffected: it was already a set.

### Traps and standing notes

- **Count wordings, not labels — and re-derive the unit every round.** The mining round wrote that rule down
  and still quoted a figure the wrong way in its own summary. 60% of labels is 56% of wordings, and the two
  say opposite things about whether the work is worth doing.
- **A perfect resolution rate and a poor coverage rate are separate facts.** DailyMed resolves 99.6% of what
  it holds and holds 24.8% of what was asked for; either alone describes a different source.
- **Split salt-grain errors out of any precision figure.** [#67](https://github.com/cairn-ehr/drugref/issues/67)
  is now wanted by three sources, and folding it into a precision number changes that number eightfold.
- **Ground truth from one route is how another route gets measured.** Route 2's output was route 3's
  validation set; a heuristic with no ground truth available is unmeasured, not unmeasurable.
- **`openfda` present ≠ `openfda` populated.** The block exists on 100% of unkeyed records and is empty, so a
  presence check reports full coverage.
- **EVERY PAIR FIGURE IS A FLOOR.** The scan targeted orphan-wording labels only, so the **14,455 redundant
  unkeyed labels were never read** — and a label's SUBJECT is its own even when its wording is shared, so
  their pairs are uncounted. The ingest must scan them; the design's floor check asserts `>=`, not `==`.

## Slice 5c.3 — the SPL ddi ingest (2026-08-27) — `db/051`, measured on the real releases

**The slice is BUILT.** [Design spec](superpowers/specs/2026-08-24-drugref-slice-5c3-spl-ddi-ingest-design.md)
· [what it actually produced](superpowers/specs/2026-08-27-drugref-slice-5c3-spl-ddi-ingest-results.md).
`drugref ingest spl --openfda <dir> --dailymed <parts...> --unii-names <UNII_Names_*.txt> --release <tag>`
(`--unii-names` required since the class pass's R19: class keys equal to a UNII official name are dropped)
reads both corpora (19.3 GB, **2 min 09 s** since
issue 160; ~12.5 min before it), resolves
each label's subject, matches the shipped resolver's rule over every wording, stores a bounded quoted window
and refuses on any of six grounds. **Read the figures in the results record, not here.**

### What shipped

`db/051_spl_ddi_evidence.sql` — the source-admission **trio**, five tables, two views, one gap view and one deferred
constraint trigger. Pure modules (`ingest/spl.py`, `spl_dailymed.py`, `spl_version.py` (split from `spl_dailymed.py`
2026-11-06), `spl_release.py`, `spl_match.py`, `spl_suppress.py` (split from `spl_match.py` 2026-10-29),
`spl_quote.py`, `spl_subject.py`, plus `spl_checks.py` for the guards, and `spl_rows.py` (the rows a run writes; split
from `spl_run.py` by #216)), the writer `spl_evidence.py` (with `spl_census.py`, db/057's census, split from it by
#216), the orchestrator `ingest/spl_run.py` and `cli_spl.py`. (`spl_release.py` — the release WALK,
`ScanResult`/`scan_release`/`iter_release_labels` — was split out of `spl_dailymed.py` on 2026-08-31 under rule 4;
`spl_dailymed.py` reads ONE label's XML and never opens a zip.)

**⇒ TWO VIEWS AT TWO GRAINS, EACH NAMED FOR ITS OWN.** The design said "two views" and named one. `spl_ddi_pair`
is PAIR grain — `count(*)` **is** the pair count, directly comparable with `drugcentral_ddi_pair` — and
`spl_ddi_evidence` is EVIDENCE grain, one row per citation (1,470,708 of them against 29,952 pairs, a factor of
49). This project has published a figure in the wrong unit in three consecutive rounds; a consumer who counts
the wrong view now gets a name that contradicts them.

**⇒ `gap_unresolved_spl_subject` IS DELIBERATELY NOT A NINETEENTH QUESTION KIND**, and `db/051` §8 is the one
place that says so, because every other `gap_*` view in this schema feeds `questions._GAP_SOURCES`. A curator
cannot answer *"not in the current DailyMed release"* — db/012's test for whether the review gate may ask at all
— and the measurement below shows that is **99.7%** of the register rather than a corner of it.

### ⇒ THE DESIGN'S `unresolved` BUCKET SAID 14,680. IT IS 92.

The design's route table filed **14,455 labels the probe had never read** into a bucket whose own definition is
*"present, read, and still unkeyable"*. Scanned for real: **30,386 of the 41,056 targets are simply absent from
the current DailyMed release**, and only **92 labels in the whole corpus are present in it and still
unkeyable**. So the recovery register is **99.7% a RELEASE gap and 0.3% a REGISTRY gap** — the opposite of what
a reader of that table would plan for, and it points a future recovery route at a fuller corpus rather than at
registry coverage.

⇒ **A population you did not read is not evidence about the population you did.** The design's own prose said
the 14,455 were unscanned, two paragraphs below the table that counted them as scanned. Nothing checked the two
against each other, because both were prose.

### ⇒ DROPPING THE CLASS VOCABULARY MOVED THE DRUG × DRUG YIELD, BY 193 PAIRS

The openFDA-only arm yields **20,747** here against the design's published **20,554**. Measured rather than
asserted (`tools/spl_class_vocabulary_delta.py`, committed — this round already recorded what happens to a
figure whose producer is not): adding the **8,534** class entries back reproduces the design's two figures
**exactly**, 20,554 pairs over 26,721 wordings, against the shipped 20,747 over 26,760. Longest-match-wins had a
class name consuming **11,169** moiety spans — `Serotonin Uptake Inhibitors` swallowing `serotonin`.

⇒ **A vocabulary is part of a measurement's definition, not its scenery.** Deferring the class half did not
merely postpone the class figures; it moved the drug × drug ones. **A future round that re-adds classes must
expect the drug × drug yield to FALL, and must not read the fall as a regression.**

### ⇒ THE INGEST DID NOT FINISH ON ITS FIRST RUN, AND THE FIRST DIAGNOSIS WAS WRONG

It sat **25 minutes at 100% CPU** in the self-pair read-back and was cancelled. The obvious cause was foreign-key
checks against a freshly bulk-loaded parent with no statistics — and that was **measured and refuted**: 20,000
child rows against an unanalyzed 68,550-row parent insert in **175 ms**, because PostgreSQL's RI triggers use a
plan pinned to the parent's primary key rather than a re-planned query.

> **⚠ THE REASON IN THAT LAST SENTENCE IS FALSE, and issue #160 cost a round to it.** The measurement was real;
> the explanation was invented and quoted forward. The plan is pinned to whatever was chosen at FIRST USE, not
> to the primary key, and the 175 ms did not generalise because that parent had no wrong plan available to pin.
> Left standing here because this section records what the round believed; corrected in § "The COPY-cost
> round", which is where the current state lives.

The real cause was the same missing statistics one table further on: **every read-back joins tables the same
transaction just `COPY`'d**, so the planner costs them as if empty and picks a nested loop over 1.3 million
occurrence rows. `spl_evidence.analyze_source_tables` now runs inside the transaction before them.

⇒ **The guard is pinned by its CAUSE, not by a timing.** A performance property cannot be asserted as a
stopwatch on a fixture, so `test_the_projection_is_ANALYZED_before_its_own_read_backs` asserts
`pg_class.reltuples >= 0` for all five tables — which is exactly the state that produced the stall. Removing the
`ANALYZE` fails it.

### ⇒ THE FIRST FIXTURE COULD NOT SEE A WRONG QUOTE BUDGET, AND THAT WAS MEASURED

With the end-to-end corpus as first written, setting `spl_quote.QUOTE_SHARE` from 0.25 to **0.95** left all 28
tests passing: every wording named two moieties over 3,700 characters, so the budget never bound and the
writer's share was unobservable. **That is db/050's "every guard in a slice passed vacuously" recurring inside
the round that quotes db/050 about it.** The corpus now carries a wording naming every fixture substance in a
short section, so the rule must SKIP windows — and the same mutation now fails **16** tests, because the writer
exceeds the budget `db/051`'s trigger computes for itself in SQL.

The same fixture was blind to raw-versus-normalised text: the synthetic wordings had no whitespace runs, so
`raw == normalised` and every offset assertion passed whichever the ingest indexed. They are now wrapped and
double-spaced, a test pins that premise, and mutating `read_corpus` to keep the raw text fails four.

### THREE EXISTING GUARDS FIRED, AND ONE CAUGHT A REAL DEFECT

`test_only_checksum_py_hashes_an_ingest_input` is the single-place pin for hashing an ingest input.
`spl_run.py`'s first draft computed its own digest-of-digests over the two corpora with a **function-local**
`import hashlib`, which the line-anchored grep could not see. It now calls the shared `checksum`, and **the test
now also refuses any indented hashlib import** — the hole it fell through. `spl.py` keeps its own hashlib for
`section_key`, which mints a content identity rather than checksumming a file; that exemption is checked with
`ast` rather than asserted in a comment. The other two — the schema inventory and `provenance.WRITERS` — are
the "exact inventory" tests doing exactly their job.

### The fixture carries NO PROSE, and that is rule 6

`tests/fixtures/spl/` holds label IDENTITY from openFDA's export and prose-free SPL **ingredient skeletons**
extracted verbatim from DailyMed — facts, not expression. The section text is synthesised by the test, because
the owner's #154 determination is a *bounded* quoted window and a section committed whole to a git repository
is 100% of it, not 25%. `tools/spl_make_fixture.py` is the extractor. Everything else is real: the archives are
zipped into both publishers' actual nested shapes at test time, so the readers, the `set_id` join, the
classCode nesting and the salt/moiety split all run against structures nobody wrote for a test.

### Traps and standing notes

- **`overlaps` is a RESERVED SQL keyword** (the period-overlap operator). A plpgsql variable of that name fails
  to parse with an error pointing at a line that is correct.
- **`python -m drugref.cli` silently does nothing and exits 0** — the module has no `__main__` guard. Use the
  `drugref` console script; `PYTHONUNBUFFERED=1` if you want to watch a long ingest through a redirect.
- **The route table's ROW count is not its LABEL count.** 73,867 rows over 68,550 labels, because a combination
  product carries several subjects on one route. Reporting rows would publish the combination rate as if it were
  the resolution rate.
- **`ingest_run.finished_at − started_at` is not a duration for ANY feed** — [#159](https://github.com/cairn-ehr/drugref/issues/159).
- **A parent must be ANALYSEd before the child that references it is loaded** — [#160](https://github.com/cairn-ehr/drugref/issues/160),
  CLOSED 2026-09-01. Without it the subject `COPY` ran 630 s; with it, ~2 s, and the whole ingest 12m51s → 2m09s.
  § "The COPY-cost round" has the cause and the census.
- **A registry is allowed to be incomplete, and narrowing one is how a route gets tested.** The salt route and
  `unresolved` have no natural example in the fixture; withholding a label's active-moiety UNII while keeping
  its salt reaches the first, withholding both reaches the second. That is what #67 and the 200 unheld-UNII
  labels actually are.

## Slice 5c.3's review round (2026-08-29) — `db/052`, and the mutants the slice's own headline predicted

The round that shipped `db/051` led with *"the end-to-end fixture could not see a wrong quote budget, and that
was measured"*. A five-agent review of PR #161 found **the same vacuity class alive in five more places** — and
the worst of them was the guard enforcing the licensing determination that headline is about. 53 tests added,
2296 → 2349; one migration, `db/052`, comments only.

### ⇒ THE QUOTE BUDGET HAD THREE HOMES, AND THE TEST NAMED FOR PINNING IT WAS THE THIRD

`test_the_budget_in_the_catalog_is_the_SAME_expression_as_the_python_one` ran `SELECT ceil(0.25 * %s)` **with
the 0.25 typed in the test**. It therefore compared Python against a literal a reviewer had retyped, never
against `db/051`'s trigger. Measured: **mutating the trigger to `ceil(0.35 * wording_length)` left all 29 tests
in that file green.** So did `ceil` → `floor` in the trigger; the same mutation in Python failed, which is
exactly the one-sided shape the name denied. The third home was `budgeted_windows`' own inline
`math.ceil(share * text_length)` — **the expression the shipped writer actually ran** — reachable through a
`share=` keyword that let a caller in the shipped module build windows this module called fine and the trigger
refused at COMMIT.

Fixed: the test reads `pg_proc.prosrc`; `share=` is gone and every rule reaches the constant through
`quote_budget`; the number now has exactly two homes. ⇒ *A test that restates the number it is checking cannot
detect the disagreement it is named for.* `spl_subject.py`'s route check — which reads `pg_get_constraintdef`
and compares both directions — was the model, and it was in the same slice the whole time.

Two boundary mutants survived alongside it and now do not: `spent > allowed` → `>=`, and
`q.char_end > wording_length` → `>=`. The second is not hypothetical — `fixed_window` clamps to the text
length, so **every quote over a moiety named within 60 characters of a section's end has
`char_end == char_length`**, and the mutated trigger would have refused in production what the suite called
fine. The budget tests bracketed 24% accepted against 39% refused and never touched the edge between.

### ⇒ `reconcile` COULD BE DELETED WITHOUT FAILING A TEST

Three mutations — `if stored != written:` → `if False:`, `if past_end:` → `if False:`, and `>` → `>=` on the
cross-table span check — each left the whole suite green. It is the **only** check in the slice comparing what
Python believes it wrote against what the database holds, and its own docstring calls the second half *"THE ONE
NO CONSTRAINT CAN EXPRESS"*. A `COPY` that silently dropped rows would have shipped. Both halves are now watched
refusing.

### ⇒ THE SCAN RAN INSIDE AN OPEN SNAPSHOT (called 12.5 minutes then; measured at ~50 s in #160)

`load_registry` is the first statement on the non-autocommit connection `ingest_spl` requires, so it opens a
transaction; `open_run` is on the far side of `scan_release` and a 19.3 GB checksum. Verified against the test
database: a bare `SELECT` leaves the backend `idle in transaction` with a live `xact_start`. On a production
node that pins `xmin` **database-wide** — autovacuum reclaims nothing in any table for the duration — and offers
the connection to `idle_in_transaction_session_timeout` at the far end of the most expensive step in the ingest.
`drugcentral_run` never had this window; 5c.3 inverted the ordering for a good reason (a run row must not sit
unfinished across the scan) and the inversion left the snapshot open. One `conn.rollback()`, pinned by a test
that asserts the CAUSE — `conn.info.transaction_status` at the moment the scan starts — because a fixture that
scans in milliseconds cannot see a cost that is duration.

### ⇒ THE READER'S SKIPS WERE UPSTREAM OF THE COUNTERS THAT EXIST TO SEE THEM

`ScanResult`'s docstring says a silently-skipped document *"is republished three stages later as
`absent_from_dailymed` — a fact about the READING sold as a fact about the RELEASE"*. Two branches in
`iter_release_labels` did exactly that with a bare `continue` **inside the generator**, before
`documents_read += 1` in `scan_release`: a member that is not a zip, and a member zip with no XML. Neither
`documents_read` nor any drop counter could see them, so `check_scan_dropped_nothing` was structurally
incapable of refusing. *"All counters measured zero"* was a measurement over the documents that reached the
counters.

`scan_release` and `iter_release_labels` had **no direct test at all**; six mutations survived them, including
never incrementing `documents_read` and dropping the `.xml` filter entirely. All eight fixture XMLs were
well-formed with exactly one matching `setId`, so the three counters were pinned at zero **by construction** —
the suite reproduced the release's measured zeros without ever showing a counter could move.

Fixed: `on_skip(member, reason)`, three new `ScanResult` fields, and a fixture that builds the shapes the real
release is not known to contain. A member zip holding SEVERAL XMLs is now **refused rather than read from
`xml_names[0]`** — member order is not a rule, which `dedupe_by_set_id` argues at length two hundred lines
away. `skipped_not_a_member_zip` is counted but is **not** a drop: a manifest was never a label container, and
calling it a lost label is the same reader-versus-release confusion running the other way.

⇒ **THE TWO NEW DROP COUNTERS ARE UNMEASURED ON A REAL RELEASE, AND THAT IS STATED WHEREVER THE ZEROS ARE
CLAIMED.** They are folded into `total_dropped`, so the first real run after this change **may refuse where the
previous one succeeded** — a member zip this reader cannot read is a lost label, and the alternative was losing
it silently, but until a release has been scanned with them in place that is an inference. This round's own
review caught the module docstring having been widened from *"all four"* to *"every one"* without the re-run
that would justify it. #162's three remaining skips are deliberately NOT folded in for the same reason.

### The numbers db/051 shipped into the DATABASE CATALOG were the design's, not the measurement's

`db/051` was written against the design round's route census and `COMMENT ON`'d it into the catalog, where
`\d+` and every consumer reads it. The measurement then contradicted it and only `docs/` was updated. The
`unresolved` comment said **14,680** where the answer is **92** — the figure this slice's own headline is
about. `db/052` corrects them, plus a `COMMENT ON COLUMN` that named `drugref.ingest.spl_run.SUBJECT_ROUTES` as
the vocabulary's second home: **that attribute does not exist** (the tuple is in `spl_subject`), so the pointer
whose entire job is naming the other home did not resolve. A catalog comment is not a schema edit, so the
correction is a new numbered file and `db/051` stays immutable.

### ⇒ AND THE FIX ROUND'S OWN REVIEW FOUND THE SAME SHAPE AGAIN, TWICE

Reviewing the fixes before committing them caught two defects **of the exact kind the fixes were written to
remove**, which is the third consecutive round in this slice where that has happened:

- **The new `Registry` type broke two committed tools, and the suite stayed green.** `spl_class_vocabulary
  _delta.py` and `spl_suppress_derive.py` both kept `names, uniis = load_registry(conn)` against a type that
  now has four fields, so both raised `ValueError: too many values to unpack` on their first line of real
  work. Neither tool has a test. One of them is the measurement `spl_match`'s own docstring cites as the
  evidence for deferring the class vocabulary — **the round added `KIND_CLASS` specifically so that tool would
  keep working, and broke it one function away.** `Registry` is now a frozen dataclass rather than a
  `NamedTuple`: a type that cannot be destructured at all fails at EVERY call site the moment its shape
  changes, instead of only at the ones whose arity stops matching.
- **The brand-new entity guard shipped an assertion that passed with the guard deleted.** `<! ENTITY` (with a
  space) is not well-formed XML, so `ET.fromstring` raises anyway and the assertion never exercised the guard.
  Worse, the guard itself was a bare byte search for `<!ENTITY`, which **matches inside a legal XML comment**:
  `<!-- <!ENTITY a "x" --><d/>` parses cleanly, so one such comment anywhere in 41,056 documents would have
  been counted as a drop and aborted the whole ingest. The guard now matches `<!DOCTYPE`, where an entity
  declaration is the only thing that can legally live, and both the refusal and the non-refusal are watched.

⇒ *A round that has just written five tests to kill five surviving mutants is not thereby immune to writing a
sixth that survives. Review the fix the way the thing being fixed was reviewed.*

### Traps and standing notes

- **A `COMMENT ON` correction is a migration, not an edit.** `db/051` is applied and immutable; `db/052` carries
  only `COMMENT ON` statements and changes no object's shape.
- **`ScanResult`'s counters take no defaults, deliberately.** A counter defaulting to zero is one a future field
  can be forgotten out of, which is precisely how two of them failed to exist for a whole slice. The
  convenience lives in the test helper `_scan(**overrides)`.
- **A schema test that drives the writer stops being a schema test once the row type validates.**
  `QuoteRow` and `SubjectRow` now refuse the states db/051's CHECKs refuse, so the tests proving those CHECKs
  work were rewritten to `INSERT` raw SQL. The CHECK's job is binding a FUTURE writer that will not use these
  types; attacking the table directly is the only faithful way to show it holds.
- **`Entry` gained a third kind, `KIND_CLASS`**, because `tools/spl_class_vocabulary_delta.py` legitimately
  builds class entries and the new `(kind == moiety) == (moiety_uuid is not None)` check would otherwise have
  refused the committed tool that measures what excluding classes bought.
- **`_ENTITY_DECL`**: `ET.fromstring` expands internal entities and SPL is third-party content. Refused in the
  bytes rather than through a parser callback — `xml.etree`'s C parser exposes no handle for it, and every
  alternative means parsing the document first, which is the thing being avoided.
- **`read_pairs` is deliberately UNSCOPED and now checks its precondition.** `spl_ddi_pair` GROUPs without
  `ingest_run`, so a scoped variant would re-derive the pair grain — a second home for the definition of a
  pair, in the one place the floors assert. It counts the published view instead, and verifies that no SPL
  label row belongs to another run.
- **Filed rather than fixed**: [#162](https://github.com/cairn-ehr/drugref/issues/162) three reader skips still
  uncounted (each needs a real-release run to know whether folding it into `total_dropped` would start refusing
  legitimate releases) · [#163](https://github.com/cairn-ehr/drugref/issues/163) the openFDA arm cannot tell
  "no section" from "section present but blank" · [#164](https://github.com/cairn-ehr/drugref/issues/164)
  db/051's unreachable NULL guard, in the comment block that forbids exactly that ·
  [#165](https://github.com/cairn-ehr/drugref/issues/165) frozen dataclasses over live dicts, and
  `Match.ambiguous` counting entries rather than moiety entries ·
  [#166](https://github.com/cairn-ehr/drugref/issues/166) no size cap on nested release zips.

## The reader-skip census round (2026-08-31) — issue #162, no migration, `spl_release.py` split out

**[Measurement record](superpowers/specs/2026-08-31-drugref-spl-reader-skip-census.md).** The round HANDOVER
called *"a measurement, not an edit"*, and it stayed one: `tools/spl_skip_census.py` reads all six DailyMed
parts in **163.6 s** with no database and no target set, and every verdict below is read off that pass.

### ⇒ THE STANDING RISK IS RETIRED, AND IT WAS ALREADY ANSWERABLE FROM TWO PUBLISHED NUMBERS

PR #161's review folded `dropped_no_xml_member` and `dropped_several_xml_members` into the total
`check_scan_dropped_nothing` aborts over, while its own docstring conceded they were **UNMEASURED on a real
release** — so `main` might have refused the very release the previous run read. **All three member-level
counters are ZERO** (`not_a_member_zip` too), so it does not.

**And the answer was already sitting in two published numbers nobody had put side by side.** The results record
of 2026-08-27 states **54,813 documents read**; the six parts' central directories hold exactly **54,813 outer
members**, every one a `.zip`. A member skipped for *any* of the three reasons yields no document, so the two
being equal already implied all three counters were zero — derivable in seconds from the zip directories,
without reading 17.6 GB. ⇒ *Before measuring, check whether the measurement has already been published in two
halves.*

### ⇒ THE FIX ISSUE #162 PROPOSED WOULD HAVE ABORTED THE INGEST ON ITS OWN CORPUS

#162's suggested shape was *"count all three; fold 2 and 3 into `total_dropped`"*. Applied literally, **case 3
refuses this release**: the release carries `COLR` **ten times**, `total_dropped` would have been 10, and the
guard aborts before the run row exists. The slice would have lost its ingest to a guard added to protect it —
which is exactly the risk #162 named when it said this needed a measurement rather than an edit, and exactly
why #161 did not fix it.

**What `COLR` is, established from the release rather than from an HL7 table.** All ten sit on three labels in
part 3, name a colour (`WHITE`, `RED`, `BLUE`, `YELLOW`), and **none carries a `<code>` element at all** — so
not one could have contributed a subject even if the code were admitted as active, because `_unii_of` requires
a `<code>` whose `codeSystem` is FDA SRS. It is now in `_DOCUMENTED_INACTIVE_CLASS_CODES`: ruled on, not merely
tolerated.

So the shipped guard is keyed on **the condition that harms** rather than the cause imagined — the same lesson
`db/038`'s detector round recorded:

- an unknown classCode **carrying a UNII** is a DROP (a future ACTIVE code looks exactly like this, and with
  only a 2.3% margin over the pair floor a small silent degradation passes every downstream check);
- an unknown classCode **carrying no UNII** is REPORTED and not refused — `COLR`'s measured shape.

### The census, in full (54,813 documents, Human Rx 2026-08-21)

| branch | count | verdict |
| --- | --- | --- |
| `not_a_member_zip` | 0 | reported, not a drop |
| `no_xml_member` · `several_xml_members` | 0 · 0 | drops — **were shipped unmeasured** |
| #162 case 1 — pre-filter setId ≠ the document's own | 0 | now a drop |
| #162 case 2 — unparseable `<versionNumber>` | 0 | now a drop |
| #162 case 3 — classCode outside the vocabulary | **`COLR` × 10** | **reported, NOT a drop** |
| `no_set_id_in_bytes` · `doctype` · `parse_error` · `no_set_id_in_tree` | 0 each | unchanged |
| labels with no `<versionNumber>` at all | 0 | — |

classCode histogram: `IACT` 635,954 · `ACTIB` 79,207 · `ACTIM` 21,075 · `ACTIR` 2,849 · `INGR` 1,827 ·
`CNTM` 556 · **`COLR` 10**.

### Case 1 is closed at its CAUSE, not only at its outcome

`set_id_in_bytes` takes the FIRST `setId` in the bytes, and SPL's `<relatedDocument>` carries a `setId` of its
own naming the label being replaced. `scan_release` compared pre-filter against tree **only for documents
already in `targets`**, so a document mis-named OUT of `targets` was skipped before any comparison — the
module's *"the pre-filter is never the authority"* held for the in-targets case alone. Both halves measured
zero: the **outcome** (pre-filter ≠ tree setId, over every document rather than only targeted ones) and the
**cause** (`<relatedDocument` before the first `<setId`). `spl_dailymed.prefilter_is_trustworthy` now tests the
cause in bytes already in memory — no tree is built — and an untrustworthy non-target is a **drop** rather than
a recovery, deliberately: recovery would be a policy invented against zero observations, while refusing
surfaces the condition to a human who can decide it with real data in hand.

### A counter nobody reports is a silent skip with extra steps

`skipped_not_a_member_zip` has been documented as *"counted and reported"* since it was added and was
**reported nowhere** — no `say()`, no summary field. `skipped_unknown_class_code` would have inherited exactly
that, which would have made admitting `COLR` to the vocabulary a way of HIDING it rather than of ruling on it.
`spl_release.describe_reported_skips` is the one line that prints them, empty when there is nothing to say
because a line of zeroes on every run is a line nobody reads.

### `spl_release.py` was split out of `spl_dailymed.py` (rule 4)

`spl_dailymed.py` was at 491 lines and this round needed ~100 more. The seam was already there: one module
reads ONE label's XML and never opens a zip; the other walks a release's nested zips and never looks at a drug.
`ScanResult`, `scan_release` and `iter_release_labels` moved **verbatim** first, with the whole suite green
before a single counter was added, so refactor risk and behaviour change were never mixed in one step.
`spl_dailymed.py` is now 411 lines and `spl_release.py` 275.

### Verified with the SHIPPED code on `drugref_spl162` (TEMPLATE `drugref_spl` → migrate → ingest spl)

A census is a probe, and the counters that refuse a run are new code — so the ingest was re-run end to end.
**10 min 43 s** against the ~12.5 min the ingest round published, so the per-document trustworthiness check
costs nothing measurable (it is bounded with `endpos` to the bytes before the selected `setId`; searching whole
documents would scan 17.6 GB a second time). **It did not abort**, so every new drop counter is zero on the
real release as measured by the code that ships. No reported-skip line printed, so both report counters are
zero for this run. Nothing that had no licence to move moved: `spl_ddi_pair` **29,952** (26,598 novel) ·
`spl_label_subject` **73,867** · `spl_wording_quote` **138,187** · `spl_entity_occurrence` **1,297,944** ·
routes `openfda_unii` 27,494 / `dailymed_active_moiety` 10,555 / `dailymed_active_substance` 23 /
`absent_from_dailymed` 30,386 / `unresolved` 92 — every one reproducing 2026-08-27 exactly.

### Traps and standing notes

- **The shipped counters and the census count DIFFERENT POPULATIONS, and the run turned that from a caveat
  into a number.** `skipped_unknown_class_code` is **0** while the census counts `COLR` **10 times**. Both are
  right: the shipped counter is scoped to the documents the scan reads a subject from — **10,670 is the
  DE-DUPLICATED label count**, and the document count behind it is higher by the labels shipping several
  versions — and `COLR`'s three labels are not among the 41,056 targeted; the census is release-wide over all
  54,813. Comparing them as
  one number finds a discrepancy that is not there — the mistake the design round made when it filed 14,455
  never-read labels into a bucket meaning *"read"*.
- The census re-parses each tree because `extract_subject_uniis` folds three situations into one `None`.
  `test_the_census_NEVER_disagrees_with_the_shipped_reader` pins that second parse as a REFINEMENT of the
  shipped one and never a rival — this project has published seven wrong figures from partially-working probes.
- Both class-code vocabularies are READ at call time, never restated, in the probe as well as the library: a
  vocabulary with two homes is the defect this slice has now found **five** times — the fifth being this
  round's own census tool, below.

### ⇒ THE REVIEW OF THIS ROUND: SIX DEFECTS, ALL IN THE CODE THE CENSUS COULD NOT CHECK

Spec §6a is the record. The measurement stood in full; every finding was in the **new code written in response
to it**, which the census had no way to test because the census was written first.

- **The vocabulary drifted into two homes inside one commit.** `COLR` went into
  `spl_dailymed._DOCUMENTED_INACTIVE_CLASS_CODES` and *not* into `tools/spl_skip_census`'s retyped copy —
  three lines beneath a comment explaining that a vocabulary with two homes is the defect this slice keeps
  finding. Re-running the census would have reported `COLR` as unruled: **the instrument contradicting the
  verdict it had produced.** Both sets are read at call time now, and
  `test_the_INACTIVE_vocabulary_is_READ_not_retyped` moves each frozenset in turn.
- **The census disagreed with the shipped reader on `<versionNumber/>`** (element present, no `value`): junk to
  the reader — a drop that aborts the run — and "absent version" to the census, a benign context line. The
  pinning test compared `version`, `None` on both sides, and never the junk verdict. Since the census's
  `junk_version = 0` is the *sole* evidence licensing that drop, the instrument certifying the guard could not
  see one of the conditions the guard refuses over.
- **`total_dropped` could exceed `documents_read`.** The three document-level counters fell through instead of
  `continue`-ing, so one document tripping two was two drops *and* stayed in `found`.
- **Three shapes lost a label with every counter clean**: an unknown `encoding=` raises `LookupError`, not
  `ET.ParseError`, and aborted the whole scan naming nothing; a corrupt member zip raised `BadZipFile` out of
  the generator, likewise unnamed; and membership was decided by a `.zip` **suffix**, so `M.ZIP` was filed under
  `not_a_member_zip` — the one member bucket that does not refuse.
- **The counters could be mis-bound undetectably.** Every counter in the fixture was seeded with exactly **1**,
  so swapping two at the construction site passed all 2402 tests. They are 1/2/3/4 now.

⇒ **A CENSUS RETIRES A RISK ABOUT THE CORPUS; ONLY A TEST RETIRES ONE ABOUT THE READER.** Four of the six are
conditions the 2026-08-21 release does not contain, so no amount of reading it could have surfaced them. This is
the sharper form of the lesson the round already carried about guards: measuring the world tells you nothing
about the code you wrote to measure it.

Also fixed while in there: `dedupe_by_set_id`'s `(row.version or -1)` collapsed **version 0** into the
no-version sentinel; the unknown classCodes are now **named** in both the refusal message and the reported-skip
line (case 3 is reported precisely so a human can rule on the code, which requires knowing which code);
`describe_reported_skips` rides on `SplSummary` rather than only through `say()`, which is a no-op whenever
`progress` is None — every library caller and every test; `on_skip` is now **required** rather than defaulting
to a silent discard; and `_scan` had been written twice, so it lives once in `tests/conftest.py`.

Deferred as issues: **#168** (three more homes of one vocabulary and a second `iter_release_labels`, all
pre-existing in `tools/`), **#169** (a `SkipReason` enum, when the 12th counter arrives), **#170** (SPL version
spelled three ways), **#171** (a census crash on the last part discards every part already counted).

## The COPY-cost round (2026-09-01) — issue #160, no migration, the ingest 12m51s → 2m09s

[Measurement record](superpowers/specs/2026-09-01-drugref-spl-copy-fk-plan.md). Two calls added to the
orchestrator and one function to the writer; **no migration, no schema change, no figure moved.**

**⇒ FIRST, THE RE-VERIFICATION THE LAST ROUND OWED.** The census round's end-to-end run predated its own
review's fixes to the reader, so the shipped code had never been run against the real releases in its current
form. It was, on `drugref_spl160`, and **every published figure reproduced exactly** — 68,550 labels of 262,032
records, 27,406 wordings, 29,952 pairs (26,598 novel), 73,867 subjects, 1,297,944 occurrences, 138,187 quoted
windows, `source_checksum` `5d6a894b30ce…`, all five route tallies. 12 min 51 s against the census round's
10 min 43 s, on a machine with other work on it.

**⇒ THE CONTROL FOR ISSUE 160 WAS ALREADY INSIDE THAT RUN, AND NOBODY HAD LOOKED.** Polling
`pg_stat_activity` once a second — which times each statement **without modifying the code under
measurement** — gave: `COPY spl_label_subject`, 73,867 rows, **630 s**; `COPY spl_entity_occurrence` +
`spl_wording_quote`, 1,436,131 rows, **35 s**; `COPY spl_label`, 68,550 rows, **6 s**. *19.4× more rows in 18×
less time, same transaction, same writer, same client.* Two of the three causes the issue listed as untried die
on that one line: not the row volume, and not `COPY`.

**⇒ THE CAUSE CAME FROM A STACK SAMPLE, NOT FROM THE HYPOTHESIS LIST.** `sample <backend> 8`:
**6,748 of 6,748 samples** under `RI_FKey_check_ins` — the foreign-key check, fired as an after-row trigger —
and inside it in heap fetches and visibility checks, with `ReleaseAndReadBuffer` walking page to page. **A
FOREIGN-KEY CHECK IS A QUERY**, and the planner may satisfy `WHERE ingest_run=$1 AND source=$2 AND set_id=$3
AND version=$4 FOR KEY SHARE` with **any** parent index whose leading columns those quals cover. `spl_label`
carries two — `spl_label_pkey` on all four, `spl_label_by_wording` on `(ingest_run, source, text_key)`. On a
freshly `COPY`d parent (`relpages = 0`, `reltuples = -1`) **both plans cost an identical `8.44`**, and the tie
landed on `spl_label_by_wording`, whose index condition matches **all 68,550 rows** — `ingest_run` and `source`
are constant for the whole load — and discards 68,549 in a filter, once per child row.

**⇒ THE FIX IS 112 ms AND BUYS 365×.** One-variable ablation, full scale, each variant in its own fresh clone
so B does not inherit the `relpages` A's rollback leaves behind: **493,539 ms** as shipped against **1,352 ms**
with `ANALYZE spl_wording; ANALYZE spl_label` (11.8 + 99.8 ms) inserted. End to end on the real releases,
`drugref_spl160fix`: the subject `COPY` **630 s → ~2 s** and the whole ingest **12 min 51 s → 2 min 09 s**,
with every count, both checksums and all five routes identical.

**⇒ THE RULE, AND IT IS NOT "ANALYZE AT THE END":** *a table is analysed as soon as it is loaded and **before
anything that references it** is loaded.* The plan is chosen at first use — inside the load — so
`analyze_source_tables` at the end of the run, which exists for the read-backs and is still needed for them,
**arrives after the `COPY` has already paid for the bad plan**. ⇒ *Not* because a plan is cached for the
session: the review round measured that an `ANALYZE` after first use DOES re-plan (4,874 ms → 15.7 ms in one
transaction), so the reason is ordering in time, not plan lifetime. `spl_evidence.analyze_loaded_table`
carries the mechanism and the numbers.

**⇒ AND THE REFUTATION THAT CLOSED THE RIGHT DOOR FOR A ROUND.** `analyze_source_tables`'s docstring said the
foreign key had been *"measured and REFUTED: 20,000 child rows against an unanalyzed 68,550-row parent insert
in 175 ms, **because PostgreSQL's RI triggers use a plan pinned to the parent's primary key rather than a
re-planned query**"*. The measurement was real; **the reason is false**, and it is the half that got quoted
forward. The plan is pinned — to whatever was chosen at FIRST USE, before any `ANALYZE`. *Pinned is not the
same as pinned to the primary key*, and the 175 ms did not generalise because a parent whose only index is its
primary key has no wrong plan available to pin. ⇒ **A REFUTATION IS A MEASUREMENT PLUS AN EXPLANATION, AND ONLY
THE MEASUREMENT WAS TAKEN** — reasoning in the voice of the measurement beside it, in a docstring, which is the
most durable place in this repo to put a wrong sentence. The same round that wrote it had caught and removed
exactly this in its own `+13%` paragraph.

**⇒ AND ALL THREE OF THE ISSUE'S OWN CANDIDATES WERE WRONG** — `COPY` vs `INSERT`, ICU collation on
`set_id`/`version`, drop-and-rebuild indexes. No amount of ablating them would have reached the fourth. **Where
a cost is concentrated in one statement, sample the process before designing an experiment about it**: eight
seconds of `sample` beat a list of three hypotheses that had stood for five days.

**The exposure is censused, not assumed.** Over all **138 foreign keys in schema `drugref`**, exactly **one**
parent carries an index whose leading columns are a proper subset of the referenced columns:
`spl_label_subject → spl_label` via `spl_label_by_wording`, 2 of 4. Every other parent in the schema has only
its primary key, which is why no other feed has shown this — and why the `ANALYZE` guarantee is made for every
parent rather than for the one that failed: **the exposure is created by adding an index to a parent, an edit
nowhere near the orchestrator.** `test_ONE_foreign_key_in_the_schema_can_be_planned_onto_a_LOOSE_index` pins
the census; `test_a_FK_PARENT_is_ANALYZED_BEFORE_THE_CHILD_THAT_REFERENCES_IT_is_loaded` pins the cause (a
fixture of three wordings cannot show a 630-second stall), and **both mutants — each `ANALYZE` deleted in turn
— were run and killed.**

### ⇒ AND ITS REVIEW ROUND, WHICH IS THE HALF WORTH READING

The fix was correct, complete and correctly ordered, and **no code defect was found**. Everything below is a
sentence that was wrong or a guard that did not guard — and the round had just finished writing down the rule
about exactly that.

**⇒ THE ROUND COMMITTED ITS OWN META-RULE'S ERROR WHILE WRITING IT DOWN.** `analyze_loaded_table`'s docstring
said the RI plan is *"CACHED for the rest of the session, so analysing afterwards cannot repair it"*. **Measured
and false.** In ONE session and ONE transaction, on a replica of `spl_label`'s shape at 68,550 parent rows:
3,000 child rows at first use against the unanalyzed parent took **4,874 ms**; then `ANALYZE` of the parent;
then the next 3,000 took **15.7 ms** and the next **14.0 ms**. RI plans are SPI plans and participate in
relcache invalidation, so `ANALYZE` invalidates them — analysing afterwards **does** repair the plan; it simply
cannot refund the rows already written. The rule stands and the ablation stands; only the mechanism sentence
bolted onto them was invented — one paragraph after the paragraph retracting an invented mechanism from the
same docstring. ⇒ **A ROUND IS MOST LIKELY TO COMMIT THE FAILURE IT IS CURRENTLY NAMING**, because the failure
is on its mind as a thing to *describe*, not as a thing to *avoid*.

**⇒ THE GUARD ADMITTED THE EXACT STATE IT EXISTED TO FORBID.** `reltuples >= 0` is satisfied by **0.0**, which
is what `ANALYZE` of a still-EMPTY table writes — and 0.0 is not a milder form of the bug, it *is* the bug: an
empty parent carries `relpages = 0` exactly as a never-analysed one does, so it pins the same catastrophic plan.
Two mutants lived under `>= 0`: analysing a parent **before** its own write, and replacing both calls with one
`analyze_source_tables` after `clear_source_spl` — the tidy-up a future reader is likeliest to attempt. It is
`> 0` now, and **four** mutants are run against it rather than two; all four are killed.
⇒ **A GUARD WRITTEN AS "HAS STATISTICS" WHEN IT MEANS "HAS STATISTICS DESCRIBING ITS ROWS" IS OFF BY THE BUG.**

**⇒ AND ITS COVERAGE WAS HAND-LISTED, SO ITS "EVERY" WAS FALSE.** The test named three writers and claimed every
in-source foreign key. There are **four** — `spl_wording_quote → spl_wording` was missing — and one of the three
watches was **inert**, because two keyed on the same parent and `setdefault` kept the first. So the headline
`assert set(seen) == …` would have passed with `write_occurrences` never called at all. The edges are now read
from `pg_constraint` at the `_copy` chokepoint, which every writer goes through, so a child table added to the
orchestrator is covered the day it is added. ⇒ **A HAND-WRITTEN LIST CANNOT SAY "EVERY"; ONLY THE CATALOG CAN.**

**Two more sentences that were measured false**, both in this round's own prose: *"a parent whose ONLY index is
its primary key -- which is every other parent in this schema"* — **26** of the schema's FK parents carry a
non-primary-key index, and the property that matters is the narrower one the census encodes; and *"the
statistics … are rolled back with it if the run is refused"* — `pg_statistic` rows do roll back, but
`pg_class.relpages`/`reltuples` **survive** (`vac_update_relstats` writes them in place), which the measurement
record itself relied on two sections earlier when it gave each ablation variant a fresh clone.

**Filed rather than fixed:** **#174** — `ANALYZE` on a table the ingest role does not own emits a **WARNING**,
skips, and **returns success**, and psycopg discards notices unless a handler is installed (which nothing in
`src/` installs, a discard `drugcentral_run.py:211` already documents from an earlier round). Under an
admin-migrates/app-role-ingests split the whole #160 fix reverts at runtime, invisibly, and the ingest still
reports success — `reconcile`, `read_pairs` and `check_floors` check counts, not plans.

**And rule 4 broke, as #172 predicted it would.** `spl_evidence.py` went 494 → **512**, because each of the three
false sentences cost more lines to correct than it did to assert. Left at 512 and recorded on #172 rather than
shaved back under the cap: trading measured content for assertion-without-evidence is the failure this whole
round is about. ⇒ **A LINE CAP IS A BUDGET FOR CODE, NOT FOR EVIDENCE.**

**One measurement trap worth keeping.** macOS `ps -o pcpu` reports a **lifetime average**, not an interval, so
a backend that burned a core an hour ago still reads high and one burning it now can read low. The attribution
here ("96% of a core, and the backend's whole lifetime CPU is this statement") came from diffing cumulative CPU
time between two `ps` samples. **`pcpu` cannot answer "who is burning the CPU right now", which is the only
question that matters here.**

## The ingest-duration round (2026-09-02) — issue #159, `db/053`

[Measurement record](superpowers/specs/2026-09-02-drugref-ingest-run-duration.md). One dataclass and one
required argument in `provenance.py`, one line at the top of each of eleven orchestrators, one migration, one
CLI column. **No projection changed and no published figure moved** — the SPL ingest reproduced all of them
from an empty database.

**⇒ WHAT WAS WRONG, AND WHY IT WAS WRONG FOR EVERY FEED AT ONCE.** `started_at DEFAULT now()` and
`finish_run`'s `now()` are both `transaction_timestamp()`, and `open_run` COMMITS (db/025's design), so the two
stamps belong to two DIFFERENT transactions. The subtraction measured **the gap between two transaction start
times** — the interval between `open_run`'s INSERT and the work transaction's first statement, which is the
time the orchestrator spent NOT touching the database. Eight of nine feeds read 1.3–24 ms; the ninth,
`mesh_rel_run` at 48.32 s, was reporting how long it takes to parse 750 MB of MeSH before its first write.

**⇒ THE ISSUE'S OWN HEADLINE EXAMPLE HAD ALREADY EVAPORATED, AND NOBODY LOOKED.** #159 was filed from
`drugref_spl051`, where `spl_run` read **49.85 s** and the issue explained it correctly. Five days later the
COPY-cost round put a `conn.rollback()` in front of the DailyMed scan — to close a ~50 s `idle in transaction`
window — which moved `open_run` to the far side of the scan and collapsed that figure to **0.0026 s**.
Measured on both databases that round built. The issue, the suite and that round's own review all read past it.
⇒ **A NUMBER IN A FILED ISSUE IS A MEASUREMENT WITH NO OWNER**: the round that moves it is not the round that
reads it, so re-measure an issue's premise before designing against it. Eight of nine figures were unchanged
here; the ninth was gone.

**⇒ WHAT SHIPPED.** `provenance.RunClock` / `start_clock()` — a frozen dataclass over `time.monotonic()`
(monotonic so an NTP step mid-ingest cannot produce a negative duration; **a TYPE rather than a `float`**
because `open_run` cannot tell `time.monotonic()` from `time.time()` by looking, Python enforces no annotation
at runtime, and the two differ by 56 years). `open_run` takes a required keyword-only `clock` and writes
`started_at = clock_timestamp() - make_interval(secs => %s)`: **only the ELAPSED INTERVAL crosses from the
client, never a client timestamp**, so both ends of the subtraction are the server's clock and an ingest driven
from a host whose clock is out still records a true duration. `finish_run` writes `clock_timestamp()`, its
no-commit contract untouched — so the duration **excludes the caller's final COMMIT**, which is 3.8 s for SPL
(the deferred quote-budget trigger over 138,187 windows) and is named in the column comment rather than left to
be found.

**⇒ THE VERIFICATION IS THE RATIO, MEASURED NINE TIMES.** A fresh `drugref_dur159` (NOT a template — a
template carries nine rows written under the old meaning), all nine feeds, `/usr/bin/time -p` against
`finished_at - started_at` read back afterwards: `ingest chain` (five feeds) **137.46 s recorded / 137.82 s
wall = 99.7%**, `drugcentral` 19.64 / 20.00, `onchigh` 3.87 / 4.26, `fda-cyp` 4.11 / 4.44, `spl` **135.86 /
140.06 = 97.0%**. The residual is the interpreter start plus argparse plus `db.connect`, **measured at
0.29–0.34 s** (two mis-quoted invocations that died in argparse), and for SPL the final COMMIT on top.
`spl_run` went **0.0026 s → 135.86 s**, a factor of 51,657.

**⇒ `mesh_rel_run` IS THE INTERNAL CROSS-CHECK.** Its old number, 48.32 s, is now a SUBSET of its new one,
56.81 s: the parse is 48 s and the writes are 9 s. Nothing about that orchestrator changed. Had the diagnosis
been wrong the two numbers would bear no such relation.

**⇒ THE CHECK FOUND TWO LIVE OCCURRENCES OF THE IDIOM THE ROUND WAS REMOVING — IN THE SUITE.** `db/053` adds
`CHECK (finished_at IS NULL OR finished_at >= started_at)`, and five tests failed the moment it existed, all
with a row that **finished 3.8 ms before it started**: two helpers (`test_ingest_observability._run`, one
INSERT in `test_releases.py`) stamped `finished_at = now()` while letting `started_at` take the default db/053
had just changed to `clock_timestamp()`. ⇒ **MIXING `now()` AND `clock_timestamp()` IN ONE TRANSACTION PRODUCES
A NEGATIVE DURATION**, and without the constraint both helpers would have gone on producing one silently. A
constraint added "for completeness" caught the round's own blind spot.

**⇒ OLD ROWS ARE REFUSED AT THE OPERATOR SURFACE, NOT ONLY IN A COMMENT.** Nothing rewrites rows written
before db/053 and nothing could — what would be needed was never recorded — so `drugref status` prints
`pre-db/053` instead of a runtime for them, reading the watershed out of the migration ledger
(`db.migration_applied_at`, which shares `migration_applied`'s three-digit prefix guard through a new
`_ledger_pattern`). Subtracting two transaction stamps still yields a number, and **a number is what an
operator believes**. Both paths verified without patching any verification database: `drugref_spl160fix` with
db/053 unapplied (unknown watershed ⇒ everything refused, the safe direction), and `drugref_dur159mixed` — a
fresh clone of it, then `migrate` — which is the production upgrade path: **db/053 applied cleanly over nine
pre-existing rows and the CHECK validated all nine**, as it had to, since `open_run`'s transaction always
commits before the work's begins.

**⇒ THE DERIVED CONTRACT AND THE MUTANT IT COULD NOT KILL — REPLACED IN THE REVIEW ROUND.**
`test_every_module_that_opens_a_run_takes_a_clock` grepped the tree for `provenance.open_run(` and required
`provenance.start_clock()` in the same module — **eleven modules, derived rather than counted by hand**, one
round after a hand-listed coverage named three writers where four edges existed. It passed unchanged against
the mutant that moves `start_clock()` down to the line above `open_run`, which measures nothing, **while its
own docstring claimed to catch exactly that**. The one behavioural killer,
`test_a_run_records_the_work_done_before_it_opened`, injects a delay into work `ingest_unii` does BEFORE
`open_run` — the CHEAPEST feed — so the mutation stayed invisible in `spl_run` (108 lines and a 17.6 GB scan
above its `open_run`) and `mesh_rel_run`, the two writers every figure in this section comes from. The grep
also matched a **comment** in `onchigh_run.py`, so a module could have satisfied it with no call at all.

Replaced by `test_every_orchestrator_starts_its_clock_on_its_very_first_line`, which **parses** each module and
asserts `start_clock()` is the first executable statement (docstring aside) of every function that starts a
clock — exact for all eleven, mutation-verified by moving `spl_run`'s call down and watching it fail. It also
retires eleven copies of a `# FIRST:` comment as the thing holding the rule.
⇒ **A DERIVED CHECK OUTLIVES A HAND-LISTED ONE ONLY FOR WHAT IT DERIVES — AND A GREP DERIVES TEXT, NOT
STRUCTURE.**

**⇒ THE REVIEW ROUND: THREE SHIPPED DEFECTS, ONE DEFERRED, AND WHAT EACH ONE TEACHES.** Full account in the
[measurement record](superpowers/specs/2026-09-02-drugref-ingest-run-duration.md) § 8.

1. **`drugref status` crashed mid-output on a ledger-less database.** The watershed read was unguarded on the
   happy path, so a database built by replaying `db/*.sql` by hand — a shape `migration_guard`'s own docstring
   names as reachable — printed one header, then a psycopg traceback, and skipped five of six blocks. ⇒ **A
   READ ADDED TO A DIAGNOSTIC COMMAND IS A NEW WAY FOR THAT COMMAND TO FAIL**, and `status` is the command an
   operator reaches for precisely when the database is the wrong shape. Fixed with `to_regclass`, deliberately
   NOT `db.missing_relations` — that helper rolls back before probing, which is right for its own callers
   (all inside `except UndefinedTable`, holding an already-aborted transaction) and would silently discard a
   caller's open transaction here.
2. **The `started_at` catalog comment refuted itself in nine words.** *"every one of the nine feeds reported
   between 1.3 ms and 24 ms … and the one that reported anything else"*, while all four documents said *eight
   of nine*. ⇒ **THE PROSE THAT SHIPS INTO `pg_description` NEEDS THE SAME REVIEW AS THE DDL AROUND IT** — it
   is the only documentation a `\d+` reader gets, and correcting it after merge costs a whole migration.
3. **`format_run_duration` printed `0m60s` / `1m60s` / `60m60s`** for any duration in `[N·60 − 0.5, N·60)`
   — 0.83 % of runs over a minute — because the `< 60` branch tested `round(seconds, 1)` while the minutes
   branch re-rounded the *unrounded* remainder. ⇒ **TWO ROUNDINGS OF ONE QUANTITY IS ONE RULE KEPT IN TWO
   PLACES**, the defect this project keeps finding, in arithmetic instead of vocabulary.
4. **Deferred as [#176](https://github.com/cairn-ehr/drugref/issues/176):** the watershed decides by **when** a
   row was written when the question is **which code** wrote it. An older client on a migrated database takes
   the new `clock_timestamp()` default for `started_at` and old `finish_run`'s `now()` for `finished_at`;
   neither the CHECK nor the refusal fires, and a two-second run publishes as `0.0s` — reproduced. ⇒ **A
   TIMESTAMP CANNOT ANSWER A QUESTION ABOUT CODE PROVENANCE.** A boolean set by `open_run` can. Not taken here
   because it rewrites the round's central mechanism after its measurements were verified; what WAS taken is
   removing every claim that the failure cannot happen. **CLOSED 2026-09-03 by `db/054`** — § "The watershed
   round".

Also in that round: `RunClock.__post_init__` (the `isinstance` check guarded the wrapper, not the value —
`RunClock(time.time())` committed a run dated 2083 and then lost the whole ingest to the CHECK); a
`COMMENT ON CONSTRAINT` naming all three causes including a **backward server clock**, which the migration had
denied outright; `gsrs_run`'s missing `except` (the only orchestrator of eleven without one, and db/053 gave
`finish_run` a new way to raise); and the loaded-release block moved to `cli_status.py`, which took `cli.py`
from 499 back to **477**.

### Traps and standing notes

- **`now()` IS NOT A CLOCK.** It is `transaction_timestamp()`. Two `now()`s in one transaction are equal by
  definition; two across a commit boundary measure the boundary. `clock_timestamp()` is the clock.
- **The clock is taken in the PUBLIC entry point**, not in the private `_ingest` body, for the five
  orchestrators that have both — the public function is where the command begins. It is threaded in as a
  parameter.
- **The window is the ORCHESTRATOR, not the command**: it starts at the orchestrator's first line (so
  `~0.3 s` of interpreter start and argparse sit outside it) and ends before the final COMMIT.
- **`cli.py` is 477 lines.** The runtime column took it to 499; the review round moved the whole loaded-release
  block to `cli_status.py` (238) rather than shave comments, which rule 3 forbids. That module exists for
  exactly this trade and this is its third block.
- **A GREP DERIVES TEXT, NOT STRUCTURE.** `test_every_orchestrator_starts_its_clock_on_its_very_first_line`
  parses each module with `ast` because the substring form matched a **comment** in `onchigh_run.py` and could
  not see a `start_clock()` moved next to `open_run`. Reach for `ast` whenever the property is about WHERE
  something is, not WHETHER it appears.
- **`db.missing_relations` ROLLS BACK before probing** — correct for its own callers, which all arrive inside
  `except UndefinedTable` holding an aborted transaction, and wrong for a happy-path probe, which would lose a
  caller's open transaction. Use `to_regclass` directly there.
- **Editing an APPLIED migration breaks every database carrying it**: `apply_migrations` is checksum-immutable
  and raises. db/053 was corrected in review while still unmerged, which is the only window in which that is
  free — after merge the same correction is a whole new migration.
- **A `COMMENT ON CONSTRAINT` is the only documentation an operator gets when a CHECK fires.** db/053 shipped
  three column comments and a view comment and forgot the constraint's, which is the one object a human meets
  BY NAME, mid-ingest, with a rolled-back run behind them.

## The notice-channel round (2026-09-02) — issues #174 and #172, no migration

**The `ANALYZE` that reported success without running, and the channel it was invisible on.**
[Measurement record](superpowers/specs/2026-09-02-drugref-analyze-notice-channel.md) ·
verification database `drugref_notice174` (built from nothing). **The suite total is NOT restated here** —
it lives once in § "How to run / test", which is where this round's delta and its breakdown landed, and
restating it in a round section is five of the nine occurrences of that number going stale (#146).

### ⇒ THE HEADLINE: POSTGRESQL SKIPS A TABLE IT WILL NOT ANALYSE, SAYS SO IN A WARNING, AND RETURNS SUCCESS

`ANALYZE` does **not** raise when the calling role may not analyse a table it names explicitly. It emits
`WARNING: permission denied to analyze "t", skipping it`, **skips that table**, and returns the `ANALYZE`
command tag. Measured on this project's PG 18.1 before a line was written; `pg_class.reltuples` stays `-1`.

And the warning went nowhere. psycopg delivers notices to registered handlers and to nothing else, and
`grep -rn add_notice_handler src/ tests/` returned **nothing** before this round. Under an
admin-migrates/app-ingests role split — an ordinary deployment, forbidden by nothing here — every `ANALYZE` in
the SPL ingest silently did nothing, issue 160's **630 s** came back, **and the run still reported success**:
`reconcile`, `read_pairs` and `check_floors` all count rows, and the row counts are identical either way.

⇒ **THE PROJECT HAD ALREADY WRITTEN THE MECHANISM DOWN — AS A COMMENT, IN ONE MODULE.**
`ingest/drugcentral_run.py` has said since db/050 that "psycopg discards notices unless a handler is installed,
so the ingest reported success having silently lost its atomicity". That paragraph is a correct diagnosis with
no mechanism attached, and it did not save the next round from the same discard. **A comment in one module is
not a channel.** This is the same shape as the four rounds lost to one rule kept in two places, one step
earlier: a rule written down but never given a home that executes.

### What shipped

- **`server_messages.py`** — the channel. All **eight** protocol severities mapped to `logging` levels in one
  place; unknown → `WARNING`, deliberately the loudest reasonable answer, because `Diagnostic.severity` is
  **localised** (a German server says `WARNUNG`) — so `read_diagnostic` prefers `severity_nonlocalized`, which
  is always English, and the unknown branch is the fallback rather than the live path.
- **`NOTICE` sits at `INFO`, and the cost was MEASURED rather than guessed**: a full fresh migrate of all 53
  `db/*.sql` emits **35** notices, every one an "… does not exist, skipping" an operator wants. (PG 18 no
  longer emits the per-table "will create implicit index" notice, which would have made it hundreds of lines
  and forced `DEBUG`.) **The channel is silent on a healthy ingest** — not one line during the chain or either
  successful SPL run.
- **`db.connect` installs it**, at the one function every orchestrator, CLI command and migration opens through.
- **`analyze.py`** — `analyze_tables` runs the statement inside `server_messages.collect` and refuses unless
  the server actually did the work.

### ⇒ THREE CHECKS, AND NO TWO ARE ONE CHECK TWICE — each kills a mutant the others cannot see

| check | fires when | blind to |
| --- | --- | --- |
| the server raised a WARNING or worse | always, incl. a **re-ingest**; the only one carrying a DIAGNOSIS | `client_min_messages` above `warning`, a pooler, a psycopg change |
| `pg_class.reltuples` is still `-1` | statistics were **never** gathered; needs no message and no counter | a re-ingest, where the last run left plausible numbers |
| `pg_stat_all_tables.analyze_count` did not move | always, incl. a **re-ingest**, with no message needed | `track_counts = off` |

⇒ **THE THIRD CHECK EXISTS BECAUSE THE FIRST IS SWITCHABLE FROM OUTSIDE DRUGREF**, which this branch's own
review measured. `client_min_messages` decides what the server SENDS, is `PGC_USERSET`, and is reachable from
`ALTER ROLE`, `ALTER DATABASE`, `postgresql.conf`, a pooler's `server_settings` or a DSN `options=` (already
flagged in HANDOVER as a live concern here). Above `warning` check 1 is silent; check 2 is blind on every run
after the first; so **the guard was a no-op on every database past its first ingest, one `ALTER ROLE` away** —
issue 174, inside the fix for issue 174. Reproduced: with `client_min_messages='error'` and statistics already
present, `analyze_tables` returned with the ANALYZE having done nothing.

⇒ **AND THE OBVIOUS WAY TO READ `analyze_count` IS BROKEN.** `stats_fetch_consistency` defaults to `cache`,
which pins a relation's stats row at its **first** read for the rest of the transaction — so a before/after
pair returns the same number twice and the delta is *always zero*. That does not fail loudly; it refuses every
healthy run. `analyze_counts` calls `SELECT pg_stat_clear_snapshot()` before each read; deleting that one line
fails **8** tests.

⇒ **NO CHECK MAY BE SILENTLY UNAVAILABLE.** Check 3 needs `track_counts`, check 1 needs `client_min_messages`
at `warning` or below. With **both** off nothing can see a skipped re-ingest, so `analyze_tables` refuses
**before running the statement**. A quiet channel *alone* is not refused — the counter still proves the work,
and refusing there would be its own wrong answer.

`-1` is the sentinel and **`0` is not a milder version of it** — a table analysed while empty has statistics
(the 160 review round already had to make this distinction when `reltuples >= 0` let two mutants live). The
postcondition is readable inside the analysing transaction because `ANALYZE` writes `relpages`/`reltuples`
through `vac_update_relstats`, a **non-transactional in-place update**: `-1` before, `500` immediately after.

⇒ **THE COLLECTOR INSTALLS ITS OWN HANDLER RATHER THAN READING `db.connect`'s.** A guard that depended on how
the connection was opened would fire on the CLI path and nowhere else — not in this suite, whose `conn` fixture
calls `psycopg.connect` directly. That is issues 74/66/76's "gate that never fires", inside the guard meant to
close 174. There is a negative-control test asserting a bare `psycopg.connect` hears nothing.

⇒ **A NOTICE HANDLER CAN NEVER BE AN ENFORCING SURFACE.** psycopg calls handlers inside its result processing
and **swallows** whatever they raise (logging the traceback to its own logger). Enforcement therefore belongs
to the caller that collected the messages, never to the handler.

⇒ **AND A HANDLER THAT RAISES IS A HANDLER THAT VANISHED**, which is why both go through
`read_diagnostic_safely`. `read_diagnostic` is duck-typed by design (six attributes off whatever psycopg hands
over), so the day psycopg or a wrapper hands over something else, the unguarded version left the collector's
list EMPTY — indistinguishable from a server that said nothing, with a green suite. The failure is now
collected AS a loud message instead of being lost.

⇒ **`serious_messages` ASKS THE SQLSTATE WHEN THE SEVERITY IS UNCLASSIFIABLE.** `UNKNOWN_SEVERITY_LEVEL` is
right for a log line — loud is free there — and wrong for a refusal, which costs a run and misdiagnoses it. A
German server sending `HINWEIS` (routine notices) aborted the ingest and blamed the role's permissions. SQLSTATE
is not localised: class `00` is `successful_completion`, and the skipped ANALYZE is `01000`. Neither field
readable is still loud. `SEVERITY_LEVEL` is a `MappingProxyType` for the same reason it gates a refusal at all:
`SEVERITY_LEVEL["WARNING"] = logging.DEBUG` from any importer must not be able to disarm it.

### Verified at full scale, on both sides of the role split (`drugref_notice174`, 2026-09-02)

| run | role | wall clock | outcome |
| --- | --- | --- | --- |
| `ingest chain` (5 feeds) | owner | 132.91 s | every published figure reproduced |
| `ingest spl` | owner | 131.77 s | every published figure reproduced |
| `ingest spl` (re-ingest) | `drugref_app`, no `MAINTAIN` | 81.76 s | **REFUSED**, exit 2 |
| `ingest spl` (re-ingest) | `drugref_app`, `MAINTAIN` granted | 150.02 s | succeeds, same figures |

⇒ **THE REFUSAL RAN AS A RE-INGEST, WHICH IS THE HALF A POSTCONDITION CANNOT SEE.** At the moment it refused,
`spl_wording.reltuples` was **27,406**, left by the successful run above — so `never_analyzed` returned empty
and **only** the collected WARNING could have fired. That is not a contrived case; it is what the second ingest
on any existing database looks like. The refusal names the server's own words, the role and the remedy; exit
code **2**; the projection **untouched** (68,550 `spl_label` rows, one `ingest_run`); the abandoned run visible
as `finished_at IS NULL`. **And the remedy the message names was applied and re-measured** — `GRANT MAINTAIN`
and the identical command completes. A message that prescribes a no-op is the misdiagnosis loop issue 122
exists because of.

### Issue 172, closed on the way past — and the cap became a sweep

`spl_evidence.py` was 512 lines and **518** after the guard landed, over rule 4's ~500 cap, in the module whose
first sentence is "the SOLE writer of drugref's SPL rows". Issue 172 had already named the seam:
`Registry`/`load_registry`, **a READ path inside the sole writer**. It moved to `registry_read.py` — "Reads of
the IDENTITY SPINE", whose own docstring invites exactly this ("the spine's other reads can land here as they
are needed") — because it reads `substance_moiety` and `identity_claim` and nothing else. Verbatim move first,
suite green, then nothing else. `spl_evidence.py` **518 → 428** by the move and **430** after the review round
corrected two of its docstrings, `registry_read.py` **91 → 219**; callers
repointed in `ingest/spl_run.py`, two `tools/` scripts and two test modules.

⇒ **`500` HAD THREE HOMES AND GUARDED THREE FILES OF 76.** `test_cli.py` and `test_cli_signing.py` each
pinned the one file its author had just written, which is how `spl_evidence.py` reached 518 with a green suite.
Both are **deleted** and folded into `tests/test_module_size_cap.py`, which owns the number once and **sweeps
every module under `src/drugref`**. Seven were already over (`questions.py` 797 … `ingest/spl_match.py` 524) and
are a **checked ledger, not an allow-list**: a second test asserts each is *still* over, so a name left behind
after a split fails rather than becoming a permanent exemption. Filed as
[#177](https://github.com/cairn-ehr/drugref/issues/177).

⇒ **AND "CHECKED IN BOTH DIRECTIONS" WAS HALF TRUE UNTIL THE REVIEW.** The ledger recorded each module's size
and then never read the number — both tests used only the keys — so the seven **largest** modules in the
package were exempt from rule 4 in the GROWING direction, permanently and by construction. A ledger whose
values are decoration is an allow-list wearing a ledger's clothes. The recorded size is now each module's
ceiling: a ledgered module may shrink and leave, and may not grow.

### Traps and standing notes

- **A server WARNING aborts no transaction.** That is why `analyze_tables` can read `current_user` and
  `pg_class` after the failing statement, and why the orchestrator's own `except` still has a live connection
  to roll back.
- **`ANALYZE`'s warning names the table WITHOUT its schema** (`"spl_wording"`, not `drugref.spl_wording`), so
  the refusal message supplies the qualified list itself.
- **`options='-c role=…'` in a DSN is how to run an ingest AS another role** without inventing an
  authentication story: the connection authenticates normally and every statement runs as that role. It is what
  made the split-role measurement above possible against a local trust-auth server.
- **`has_table_privilege(…, 'MAINTAIN')` was considered and REJECTED as a precondition**: PG 17+ only
  (`unrecognized privilege type` aborts the transaction on 16 and earlier), and it would be a *third* check for
  a condition the two above already catch in every measured case — one rule in three places to save two
  catalogue reads.
- **Only `analyze_tables` refuses on a server message.** `db.connect`'s handler reports and nothing more;
  making every unexpected warning fatal everywhere is a much larger behaviour change and would need its own
  measurement of what the ingests emit (on the evidence above: nothing).

## The suite-count gate round (2026-09-02) — issue #146, no migration, suite 2538 → 2561

**The number in § "How to run / test" is now checked by a test instead of by a paragraph.** That comment calls
itself THE ONE HOME FOR THIS NUMBER, has been rewritten three times to stop itself drifting, and drifted after
each rewrite — nine times in all, twice into a commit message, once on the very branch whose diff added the
sentence saying a commit message is not a home. This repo's own standing rule covers it: **a gate that is prose
is a gate that does not fire** (issues 74/66/76). `tests/test_suite_count.py` is the gate; `tests/suite_count.py`
holds the pure halves it rests on. **The number still lives in exactly one place** — the new files read it and
never restate it, which is the property #146 asked for out loud, because occurrence six was created by the round
that *filed* #146 writing the count into three further places.

### The three decisions that are load-bearing, and the trap each avoids

- **THE COUNT IS THE PRE-DESELECTION TOTAL, taken in-process.** `conftest.pytest_collection_finish` records
  `len(session.items)` plus everything `pytest_deselected` saw. Adding deselections back is not tidiness: CI runs
  `uv run pytest -q -m "not livepage"`, which deselects one test, so a selected-item count would be **2560 in CI
  and 2561 locally** and this line could only ever have matched one of them — a gate that fails in CI for a
  reason that is not a defect gets switched off. Both runs now measure pytest's own *"collected N items"*.
  #146 rejected a `--collect-only` subprocess as slow and fragile; the hook costs nothing and cannot disagree
  with the run it belongs to.
- **A NARROWED RUN SKIPS, AND THE SKIP IS ITSELF PINNED BY A NEGATIVE CONTROL.** `pytest tests/test_x.py`
  collects a subset on purpose and cannot be compared with a whole-suite figure. The danger is the other
  direction: a narrowing detector that is **too eager** turns the gate into a permanent skip — issues 74/66/76
  exactly, and nothing else in the suite would ever mention it again. So
  `test_the_gate_fires_on_the_two_invocations_that_actually_run_it` asserts that a bare `uv run pytest` and CI's
  `-m "not livepage"` both come back **not narrowed**, and `ci.yml`'s second step fails on any skip, which pins
  that branch shut where it matters. `-k`, `-m` and `--deselect` are deliberately **absent** from the ledger of
  narrowing options: they deselect rather than narrow, and deselections are counted back.
- **THE OPTION LEDGER REFUSES A NAME IT DOES NOT RECOGNISE.** The natural `options.get(name, neutral)` would make
  a renamed pytest dest read as *"not in use"* for ever — the ledger would go blind and say nothing. It raises
  instead, and a second test pins every name against the installed pytest's own `vars(config.option)`.

**The remaining hole is small and chosen.** A narrowing the ledger does not know about collects FEWER tests than
the line states, and the gate calls that **drift** — loud and wrong, rather than silent and right.
Under-detection is noisy; over-detection is the one that goes quiet.

**And the reader refuses ambiguity.** `stated_suite_count` requires **exactly one** line matching
`^# <count> tests (THE ONE HOME FOR THIS NUMBER`, and raises naming how many it found otherwise. A zero-match
scan that passes is `test_spl_tools_smoke.py`'s defect from the round before, and the paragraph this number
heads is full of other numerals — every past drift is recorded there as a pair.

### What the round found on the way past: a test that passed for a reason it did not state

**TWO tests were order-dependent, and had been since issue 120.** Each asserts a GLOBAL precondition — the
registry holds no moieties — that it never established:
`test_registry_read.py::test_registry_is_empty_on_a_migrated_but_uningested_database` and
`test_cli_interactions.py::test_an_empty_registry_is_not_blamed_on_the_operators_typing`. Half this suite
commits: `test_cli.py::test_ingest_unii_end_to_end` registers real moieties on its own connection with an
explicit commit (INLINE in the test body — it has no autouse fixture, and an earlier draft of this section said
it did). The only reason either assertion held was that other modules `TRUNCATE` in an autouse fixture and both
files sort after some of them. **Reproduce each in under 3 s on a tree without the fixture**:
`uv run pytest tests/test_cli.py tests/test_registry_read.py` and
`uv run pytest tests/test_cli.py tests/test_cli_interactions.py`. The first was found because `--lf` hoists the
files with cached failures to the front, a reordering the alphabetical accident does not survive; **confirmed
pre-existing by re-running it on unmodified `main`** (2537 passed, 1 failed) before anything here was written.
**THE SECOND WAS FOUND BY THE REVIEW OF THIS BRANCH**, after the first had been fixed — its docstring stated the
false reason out loud ("THE `conn` FIXTURE IS THE EMPTY CASE, which is why this test needs no setup"), one
directory listing away from the file the round had just repaired. That is the argument for the fixture living in
`conftest.py` rather than in the module that first needed it.

The fix is a fixture that TRUNCATEs **without committing**. TRUNCATE is transactional in PostgreSQL and the
`conn` fixture rolls back after every test, so every committed row the suite has accumulated survives for the
next module — unlike the autouse fixtures in `test_ingest_run.py` and its peers, which commit because the code
they exercise commits. **The CASCADE reaches 43 of the schema's 66 tables**, not the three named in the
statement, because everything FKs `ingest_run`; that is harmless only while the transaction is rolled back,
which is why the fixture's teardown asks the server `pg_xact_status()` of its own wipe and fails loudly if the
answer is `committed` rather than `aborted`. Observed firing against a test that calls `conn.commit()`. It has to be TRUNCATE and not DELETE: the append-only floor's row-level triggers
refuse a DELETE outright, and not covering TRUNCATE is the documented bypass (ROADMAP § "Floor hardening").
**The suite count is unchanged by this half** — one test moved onto a fixture, none added.

### Verified

`uv run pytest` **2561 passed in 70.72 s**; CI's own shape
(`-q --strict-markers -p no:randomly -rs -m "not livepage"`) **2560 passed, 1 deselected, 0 skipped**; the
reordered `--lf` run **2561 passed**; `uv run ruff check .` clean. The gate was also observed **failing** before
the number was updated — `states 2538 tests; this run collected 2561 (+23)` — which is the only way to know it
is not a third gate that never fires.

## The watershed round (2026-09-03) — issue #176, `db/054`, suite 2566 → 2576

**⇒ THE GUARD BUILT TO STOP A WRONG NUMBER WAS STANDING BESIDE THE WRONG NUMBER SAYING NOTHING.** `db/053`
changed what `ingest_run`'s two stamps MEAN and gave a reader nothing to tell the two meanings apart except a
clock: `format_run_duration` compared `started_at` against **when `db/053` was applied on that database**
(`db.migration_applied_at`). That asks **WHEN** a row was written; the question is **WHICH CODE** wrote it, and
nothing on the row recorded that. It is decidable only because, in the normal case, old code and an unmigrated
database coincide — and when they come apart it is silent. `db/054` puts a `duration_measured boolean NOT NULL
DEFAULT false` on the row, set by `provenance.open_run` and by nothing else.

**⇒ REPRODUCED VERBATIM FROM THE ISSUE, ON A REAL DATABASE (`drugref176`), BEFORE AND AFTER.** An older client
INSERTs without naming `started_at` (taking `db/053`'s `clock_timestamp()` DEFAULT — the real insert time,
comfortably *after* the watershed) and the old `finish_run` writes its work transaction's `now()`. Two seconds
of `pg_sleep` recorded **666 µs**; `db/053`'s CHECK does not fire (the stamps are in the right order) and the
watershed does not fire (`started_at >= applied_at`), so `drugref status` published **`0.0s`** — issue #159's
own failure mode, one round after it was fixed. It now reads **`unmeasured`**, beside a genuine `unii_run` row
recording **42.8 ms** and flagged measured. Nothing in `db.py` refuses a database whose schema is ahead of the
code, so there was no other barrier.

**⇒ AND THE MIRROR CASE, WHICH NO READER COULD HAVE SEEN.** `open_run` **backdates** `started_at` over the work
an orchestrator does before any run row exists — `spl_run` reads openFDA, scans 17.6 GB of DailyMed and
checksums 19.3 GB first — so a run whose pre-open phase began before the migration was **refused although both
its stamps were correct**, and the operator was pointed at a column comment describing a defect their row did
not have. The first real measurement the fix exists to produce, discarded. Pinned by
`test_a_run_backdated_before_the_migration_still_reports_its_runtime`, which reads the ledger to prove the
backdated row really does land on the far side of `db/053`'s `applied_at` — without that read it would pass on
any machine and prove nothing about the boundary it is there for.

**⇒ NO ROW WAS BACKFILLED, AND THE TEMPTATION IS WORTH NAMING BECAUSE IT LOOKS FREE.**
`UPDATE … SET duration_measured = true WHERE started_at >= <db/053 applied_at>` would have preserved every
runtime `drugref status` prints today — by **STORING** the exact inference this column exists to remove,
permanently, for rows an older client may have written. **Computed wrongly, a wrong answer can be corrected by
the next round; written into a column, it becomes a fact nobody can distinguish from a measured one.** The cost
of not backfilling is bounded and self-healing: each writer's next ingest records a measured duration. Project
owner's decision, taken with both options on the table.

**⇒ THE REFUSAL STOPPED NAMING A MIGRATION.** `pre-db/053` was a claim about *when* a row was written, which was
never the question and was wrong in both directions; `provenance.UNMEASURED` (`"unmeasured"`) is a claim about
the row. `cli_status` prints the explanation **only when a row actually shows it** — a note printed on every run
is a note an operator learns to skip, on the day it means something — and the two renderings are asserted to
**DIFFER**, which is issue 111's standing rule for the class-grain block one file over. Mutating the condition
to `if loaded:` was observed failing that assertion.

**⇒ `db.migration_applied_at` WENT WITH ITS ONLY CALLER (43 lines).** It existed solely to answer the question
the column now answers. Its three tests went too, and `tests/test_db.py`'s guarded-call-site ledger — where
`"053"` was carried as the one *non*-`migration_guard` entry — now carries `"054"` for the real guard below,
so **all six entries are guard sites again**.

**⇒ THE NEW READ IS GUARDED, AND THE GUARD WAS OBSERVED FIRING.** `db/054` widens a view a block reads, which is
the standing rule `cli.py` states — and the state it produces is not exotic: **every deployment between pulling
this code and running `drugref migrate`** has `loaded_release` in its `db/025` shape, present and one column
short (`UndefinedColumn`, the sibling `WRONG_SHAPE` exists for). Removing the `guarded` wrapper produced exactly
the raw psycopg traceback it prevents. Through the real CLI it reads as **one sentence** naming the column, and
the `consequence` string had to be **rephrased after reading that output** — `guard_message` appends "until it
is fixed", so a consequence ending in a relative clause rendered as *"…the first thing `drugref status` is asked
for until it is fixed"*.

**⇒ THREE CATALOG COMMENTS RE-ISSUED, AND THE VERBATIM CHECK CAUGHT ITSELF READING NOTHING.** `COMMENT ON`
overwrites rather than merges, so `db/053`'s two column comments and `db/025`'s view comment are rebuilt from
their ancestors with the edits named in the file — the trap being `db/038`, which silently reverted `db/036` by
rebuilding from the wrong one. The clause that had to **go** is `finished_at`'s *"a real duration only for rows
written since db/053"*: that is the **weaker** test, and issue 176's older client passes it while writing the
stamp the old way. ⇒ **The diff script written to prove the re-issues verbatim first reported all three
IDENTICAL — because it scanned to the first `;`, and `db/053`'s `started_at` comment contains one INSIDE the
string literal, so both sides truncated at the same place.** A reading identical on both versions is not
evidence; the quote-aware version showed the real deltas.

**⇒ AND THE HAND-LISTED TALLY IN `migration_guard.py` WAS ALREADY WRONG BEFORE THIS ROUND.** Its docstring said
*"THE WORDING LIVES HERE, ONCE, FOR ALL FIVE CALLERS. Two `cli.py` blocks, two in `cli_status.py` and the
clinician path in `cli_interactions.py`"* — there were **six** when this round started and seven now. Replaced
with the structural reason and a `grep` that cannot go stale, which is exactly what `db/053` did to `db/025`'s
view comment. **This is the same defect the project has now found repeatedly, in the file whose subject is
diagnoses that assert what they have not confirmed.**

**⇒ THE SUITE-COUNT GATE CAUGHT ITS FIRST REAL DRIFT, TWICE IN ONE ROUND**, one round after it was written:
`uv run pytest` said *"states 2566; this run collected 2569"* and later 2571, instead of a reviewer saying it a
round later. **2566 → 2571**: +10 new (six on `db/054`'s schema and reader half, the guard shown firing, the two
renderings, and two in `test_provenance` for the writer), −5 removed with the watershed they tested.

**VERIFIED.** `uv run pytest` green at **2571**; CI's own shape (`-q --strict-markers -p no:randomly -rs -m "not
livepage"`) green with **0 skipped, 1 deselected**; `uv run ruff check .` clean; and the whole thing driven
end-to-end on `drugref176` — `migrate`, a real `ingest unii`, the issue's reproduction, and the guard's sentence.

### The review round (2026-09-03) — two mechanism changes, suite 2571 → 2576

Five specialised agent reviews over the branch. Most findings were prose; **two were defects in the mechanism,
and one of them was a regression this branch introduced.**

**⇒ 1. THE NEW GUARD TOOK DOWN THE WHOLE COMMAND, AND THE MESSAGE SAID IT HAD NOT.**
`cli_status.print_loaded_release_block` is the **FIRST** of `_handle_status`' six blocks, and `cli.main` renders
a `RuntimeError` as one line and exits 2. So on every database between pulling this code and running `drugref
migrate` — which is every deployment, once — the guard added here cost the operator the unfinished runs, the
orphaned curated targets, the backdated signatures, the class grain and the unrankable severities as well. Its
`consequence` string named ONE block while six were lost. **On `main` that same database printed all six**: the
watershed read `None` and every runtime said `pre-db/053`. PROJECT-NOTES already records *"status crashed
mid-output … killing the five later blocks"* as a defect the db/053 round FIXED; this branch re-created the
outcome and called it a guard.

The four sibling guards behave the same way and are right to: they sit at blocks 3–6, where aborting costs
little. **On the first block the argument inverts** — which is why `print_unrankable_severity_block`'s own
docstring ("a traceback arriving after five blocks of real answers reads as a partial success") does not
transfer. `migration_guard.diagnose_message` was split out of `raise_missing` so this one block can PRINT the
diagnosis instead of raising it, re-read the listing from db/025's columns, mark every row `unmeasured`, and
let the other five run. **The wording still lives in one place**, which is the module's whole point: a block
that degrades must not therefore hand-roll its own sentence.

**⇒ 2. `DEFAULT false` GOVERNS INSERTs, AND `finished_at` ARRIVES BY UPDATE.** The flag claims the two stamps
are a duration — a claim about BOTH — but `open_run` wrote it at INSERT, when the second stamp did not exist.
The default therefore protected nothing on the path that matters: `open_run` commits its row so a crashed
ingest leaves a trace, and **an operator tidying that row by hand (`UPDATE … SET finished_at = now()`) got a
row claiming a measured duration it never had.** db/053's CHECK passes, the row enters `loaded_release`, and
status publishes a confident runtime of hours for a run that never finished — **#159's failure mode with
#176's own guard standing beside it saying nothing**, which is the sentence db/054's header uses about db/053,
one round later. `finish_run` now writes the flag in the same UPDATE as the stamp it vouches for; the
hand-rolled UPDATE does not name the column and the row keeps its `false`. A trigger was considered and is not
needed: the placement makes the accident impossible rather than forbidden. `test_every_module_that_OPENS_a_run_
also_FINISHES_it` is the new structural guard the placement depends on (11 orchestrators, all paired).

**⇒ THE OPERATOR NOTE ASSERTED A CAUSE IT COULD NOT CONFIRM.** It read *"the row was not written by this
version of drugref"* and offered three causes, all implying a stale writer. **On the day db/054 is applied
every row reads false, including one this code wrote minutes earlier** — db/054 backfills nothing, and the
round documents that as an accepted cost. It also contradicted the column comment it points readers at
(*"FALSE IS NOT AN ERROR. It says only that nothing on this row vouches for the subtraction"*): two spellings
of one fact, and the operator-facing one was the wrong one. It now leads with what is confirmed and offers the
rest as possibilities, commonest first.

**⇒ TWO DOCSTRINGS CLAIMED A SILENT SLIP THAT RAISES.** `format_run_duration`'s said `(started, measured,
finished)` "raises nothing either"; run, it raises `TypeError: unsupported operand type(s) for -: 'bool' and
'datetime.datetime'`. db/054 REMOVED that slip rather than relocating it — the pre-PR text had it in the past
tense as a rationale, and the rewrite moved it to the present and turned it into a false claim about current
behaviour, at the one site whose predecessor was rewritten to stop doing exactly that. **The same paragraph had
been copied into the test, whose body asserts `pytest.raises(TypeError)`** — a docstring contradicting its own
assertion. The slip that *does* survive is a keyword-VALUE transposition, reachable from the one caller whose
SELECT lists `finished_at` before `started_at`; it printed `-2.4s`, and `format_run_duration` now **refuses a
negative interval** (db/053's CHECK means one cannot have come from disk, so it is proof of caller error).

**⇒ THE TALLY DEFECT SURVIVED IN THREE MORE PLACES**, including the one this round advertised removing.
`cli.py` said `WRONG_SHAPE` was "one tuple for all five sites" (seven); `migration_guard.raise_missing` said
"Four call sites pass a singleton tuple" (six of seven); `tests/test_db.py`'s new paragraph called six dict
keys "six sites" — **`"038"` is passed by TWO sites and the dict named only one.** A key per site is impossible
(a dict cannot hold `"038"` twice), so that list is the set of migration NUMBERS, and the docstring now says
so, names both 038 sites, and states the hole: **a new guard reusing a listed number adds no key and fails
nothing**, which is exactly how the second 038 site arrived unnoticed. Both greps offered as un-stale-able were
inflated by self-hits — `db/054`'s returns **three** lines, not two, and `migration_guard`'s **eight** for seven
sites; db/053 disclaimed the same off-by-one and db/054's rewrite had dropped the disclaimer.

**⇒ THE GUARD TEST EXERCISED THE WRONG BRANCH, AND WOULD HAVE PASSED FOR ANY MIGRATION NUMBER.** It asserted
`match="NOT a missing migration"` — the assumption-REFUTED branch — because `db.missing_relations` rolls back
before probing, undoing the `ALTER VIEW`. The branch an upgrading operator actually meets ("db/054 is NOT
recorded applied … Run `drugref migrate`") had **no test at this call site**, on the branch whose subject is a
guard that was silently wrong. Worse, `migration="053"` would have kept it green, and `test_db.py`'s dict is a
hand-written copy of the same literal so it could not disagree either. `_OneMigrationShortConn` reaches that
branch honestly, in the shape `_LedgerlessConn` already set.

**⇒ FOUR SMALLER GAPS CLOSED.** `row[-1]` re-read positionally what the loop already bound by name (widening the
SELECT breaks the loop LOUDLY and this line QUIETLY, in different statements). The `loaded_release` column was
pinned by NAME but not TYPE — and `is not True` makes a text column read every non-empty value, `'false'`
included — so the type is asserted. The **mixed** database (one measured row beside one unmeasured) was never
rendered, though `_render` already took `*rows`. And the guarantee that left with the deleted ledgerless test —
that a database with every view and no ledger must not crash `status` — is restated as what now makes it safe:
**an ABSENCE**, the happy path reading no ledger at all, which no test states on its own.

**⇒ THE SUITE-COUNT GATE CAUGHT THIS ROUND'S DRIFT TOO**, twice more. **2571 → 2576**: +8 new (the writer pair,
the hand-finished crashed run, the orchestrator pairing sweep, the degrade at stub and database level, the
transposition refusal, the ledger-free happy path, the mixed rendering), −3 replaced.

**REVIEW ROUND VERIFIED.** `uv run pytest` green at **2576**; CI's shape green with **0 skipped, 1 deselected**;
`ruff` clean; every module under rule 4's cap (`cli_status.py` 341, `provenance.py` 320). **End-to-end rebuilt
from nothing** on a scratch database, since dropped: `migrate` to db/054 · a real `ingest unii` → **measured** ·
the old-client reproduction → **`unmeasured`** · a crashed run finished by hand → **`unmeasured`** (the case
this round added; it published a number before) · then the view reduced to db/025's shape with db/054
un-applied → **all six blocks printed, the correct branch named, exit 0** · then restored → the measured row
reports its runtime again, so the degrade is not sticky.

## The tools-channel round (2026-10-23) — issue #179, no migration

**⇒ THE SERVER-MESSAGE CHANNEL #174 BUILT WAS STILL DARK UNDER `tools/`, FOR TWO SEPARATE REASONS.** Three
tools opened a bare `psycopg.connect` and so installed no notice handler at all — `spl_recovery_probe.py`
(a diagnostic whose whole job is telling an operator what state the database is in), `spl_registry.py`,
`drugcentral_ddi_spike.py`. And no tool configured logging, so even through `db.connect` the root logger had
no handler and Python's last-resort handler printed only WARNING and worse: every NOTICE `SEVERITY_LEVEL`
deliberately places at INFO — "… does not exist, skipping" among them — was dropped.

**What shipped.** `server_messages.configure_logging(level="info")` is now the ONE home for the
`"%(levelname)s %(name)s: %(message)s"` format; `cli.main` calls it with `--log-level`, and each of the nine
`tools/*.py` `__main__` blocks calls it with the default (in the `__main__` block, not `main()`, so tests that
drive `main(argv)` in-process are untouched). The three bare connects go through `db.connect`;
`drugcentral_ddi_spike` keeps `import psycopg` for `IsolationLevel`. `spl_make_fixture.py`, named in the issue
"if/when it connects", does not connect — it still configures logging, because the rule is per entry point.

**The gate.** `tests/test_tools_server_channel.py` parses (`ast`) every `tools/*.py` **and every
`src/drugref/` module but `db.py`** for a direct psycopg connect, and every `tools/` `__main__` block for a
`server_messages.configure_logging()` call **before** `main()`, plus a floor on how much the scans must find
(≥ 20 tool files, ≥ 70 `src/` modules, ≥ 9 entry points, ≥ 6 `db.connect` users) so a moved directory cannot
leave it green and empty. The
behaviour itself is tested in a **subprocess**: pytest puts handlers on the root logger and `basicConfig` is a
no-op on a root that has one, so in-process the test could not tell a working helper from an empty one.

**VERIFIED.** A real `DROP TABLE IF EXISTS` through `db.connect` + `configure_logging` printed
`INFO drugref.postgres: [NOTICE 00000] table "no_such_table_179" does not exist, skipping`; every entry point
runs `--help` cleanly; the suite went **2576 → 2611** (+35, all in this file).

### The review round (2026-10-27) — four agent reviewers on PR #183, suite 2611 → 2706

No critical finding; what changed:

* **The scans were substrings, and a substring is fooled** — by `import psycopg as pg`, `from psycopg import
  connect`, `psycopg.Connection.connect(`, a `'__main__'` guard in single quotes (which dropped the tool from
  the scan entirely, floor still green), or a `configure_logging()` in a comment or after `raise
  SystemExit(main())`. Both scans now parse the source, and the scanners have tests of their own pinning each
  of those spellings (+17).
* **`src/` was unguarded.** `db.connect`'s docstring calls it "the one function every orchestrator, CLI command
  and migration opens its connection through" and nothing held `src/` to that; the bare-connect scan now
  covers all 75 other `src/drugref/` modules (+75).
* **`level` was untested**, so `cli.main`'s `--log-level` could have been ignored with the suite green; a
  subprocess test now proves `"warning"` hides INFO.
* **Tools could never show the DEBUG-mapped server messages** — no `--log-level`, default fixed at INFO.
  `configure_logging(level=None)` now falls back to **`$DRUGREF_LOG_LEVEL`**, then `"info"`; `drugref
  --log-level` defaults to None so the CLI honours the same variable. Explicit argument beats the variable;
  both tested. The three new subprocess tests are +3; the old substring scans' 24 + 9 cases became the
  parsed ones, so 75 + 17 + 3 = +95.
* **Comment rot.** The `log` comment still said `cli.main` owned the format; three tools that open no
  connection (`spl_dailymed_crosscheck`, `spl_make_fixture`, `spl_skip_census`) claimed "server NOTICEs reach
  stderr" — they now say they call it for one format per entry point; `spl_recovery_probe` credited 179 with
  #174's handler.

Not changed: startup-time notices (sent before psycopg installs any handler) should go to libpq's own stderr
printer, unformatted — visible, not lost (read from psycopg's source, not reproduced live).

## The measured-floor round (2026-10-29) — issue #182, `db/055` + `db/056`

`db/054` forbade backfilling `duration_measured` in prose only; `UPDATE … SET duration_measured = true` worked
and its result was indistinguishable from a measured row. `db/055` adds `forbid_duration_measured_rewrite()`
under two `WHEN`-gated triggers on `ingest_run`; `db/056` (the review round, below) replaces the function and the
UPDATE trigger. An UPDATE of an unmeasured row that neither sets the flag nor withdraws `finished_at` skips the
function. The rules:

1. **INSERT with `duration_measured = true` is refused** — nothing measured it.
2. **A written `finished_at` never returns to NULL** (`db/056`). Without it, rule 3's "first stamp" was only
   "NULL → value".
3. **`false → true` only where `OLD.finished_at IS NULL AND NEW.finished_at IS NOT NULL`** — with rule 2, the
   statement that writes the row's first stamp. That answers the issue's design question ("never true except in
   the statement that writes `finished_at`" IS expressible in a trigger, but needs rule 2 to mean it) and admits
   `finish_run` while refusing any backfill of finished rows, and a flag set on an open run.
4. **Once true, the flag, `started_at` and `finished_at` are frozen.** Added beyond the issue's literal ask:
   the flag vouches for those two values, so rewriting a stamp under it is the backfill by a side door. A second
   `finish_run` on the same row now raises; no orchestrator calls it twice.

**What it does NOT stop, stated in the migrations:** a hand-written `SET finished_at = now(), duration_measured =
true` on a run that really is still open is indistinguishable from `finish_run` (a forgery, not a backfill); and a
table owner can `DISABLE TRIGGER`, as `db/001` says of its own floor. An operator finishing a crashed run by hand
(`SET finished_at` alone) is untouched and still lands unmeasured.

### The review round (2026-10-29) — three agent reviewers on PR #184, `db/056`

- **The two-statement backfill.** `SET finished_at = NULL` on a finished, unmeasured row involved no true flag,
  so `db/055`'s gate never ran; the row then looked open and `SET finished_at = <old>, duration_measured = true`
  passed as `finish_run`. Reproduced on `drugref_test`. Fixed in a NEW file, `db/056`, because `db/055` was
  already in the test DB's checksummed ledger — so `db/055`'s header and the comments that say "a backfill
  cannot do this" are true only with `db/056` applied, and `db/056`'s header says so.
- **The tests could not say which rule fired**: every RAISE contained "duration_measured", and with the frozen
  rule deleted every frozen test still passed via the backfill rule. Each test now matches a phrase only its own
  rule raises.
- Added: the reopen refusal, `finished_at = NULL` and a second `finish_run` on a measured row, and a positive
  write (`upstream_release`) on a measured row so "refuse every UPDATE of a measured row" fails a test. The
  hot-path test no longer calls the committing `open_run`, which had left an unfinished UNII row in the shared
  test schema.

Tests: `tests/test_ingest_run_measured_floor.py`, +12. Suite **2706 → 2718**.

## The SPL follow-ups round (2026-10-29) — issues #163, #165, #166, #168, #171, no migration

Five of the eight small SPL follow-ups filed by the #161 and #167 reviews, plus one #177 split the work needed.

- **#166 — nested zips had no size cap.** `spl_release.iter_release_labels` now checks each member's DECLARED
  size before `read()`: `MAX_OUTER_MEMBER_BYTES` (160 MiB) for an outer member, `MAX_LABEL_XML_BYTES` (32 MiB)
  for the label XML. **Measured on the 2026-08-21 Human Rx release** (all six parts): largest outer member
  15,700,018 bytes, largest inner member — always the XML — 3,212,601; each ceiling is ≥ 10× that. The declared
  size ALONE is not a bound (corrected in the PR #185 review): `ZipFile.read` inflates up to 1 GiB per call
  before trimming to the declared size, so a 200 KB member declaring 100 bytes still put 200 MiB in memory before
  its CRC failed. `_read_bounded` therefore reads through `open(...).read(ceiling)`, which deflate honours as a
  maximum output length, and refuses bzip2/lzma members (which inflate each chunk whole) by name; the forgery
  then fails its CRC as `BadZipFile`, already a counted drop. Past a ceiling, the walker **raises `ValueError` naming the member**. It
  is not a new `SKIP_REASONS` entry: that would be the 12th counter, which #169 names as its own trigger.
  The scan runs before `open_run`, so the database is untouched.
- **#168 — duplicated vocabulary and a second walker.** `tools/spl_dailymed_crosscheck.py`'s own
  `iter_release_labels` is deleted. It and `tools/spl_recovery_probe.py` walk `spl_release`'s, pinned by
  identity. The probe AND the crosscheck now refuse on a member-level DROP, the verdict being
  `spl_release.is_member_drop` — which FAILS SAFE (PR #185 review): only a reason with a `skipped_` field on
  `ScanResult` is let through, and a test pins one field per `SKIP_REASONS` entry, since `scan_release` reads its
  tally by hard-coded name and would not notice a new reason. `tools/spl_subject_read.py` reads
  `spl_dailymed._ACTIVE_CLASS_CODES` at call time, pinned by monkeypatching the shipped set. Side effect: the
  walker yields the outer member name, not the XML stem, so the probe's JSONL key is now `release_member`
  (was `document_id`); nothing reads it back.
- **#171 — census lost finished parts.** `census_release(on_part=…)`; `main` prints one `part-census {json}`
  line to stderr per finished part, so a crash on part 6 leaves parts 1–5 on disk. Per-part catching was not
  added.
- **#165 — frozen types holding live dicts.** `Corpus.wordings`/`label_counts`, `ScanResult.found` and
  `SplSummary.labels_by_route` are copied into `MappingProxyType` in `__post_init__`. `Vocabulary` refuses a
  key with no entries, or one carrying a `suppress` entry alongside any other kind. Two names on one key are
  still admitted and flagged ambiguous, and so is class+moiety, which `tools/spl_class_vocabulary_delta.py`
  measures. `Match` refuses `entries=()`; `NextWordProfile` refuses `sum(following) > occurrences`.
- **#163 — the openFDA arm could not tell absent from blank.** `spl.field_state` splits a record carrying no
  section into `absent` (missing or null) vs `blank` (present: empty list or all-blank entries). `Corpus` and
  `SplSummary` carry `field_absent`/`field_blank` and `labels_keyed_on_document_id` (the `set_id → id` fallback).
  Both now reconcile `labels + absent + blank == records`, replacing `Corpus`'s weaker `labels <= records`.
  Neither count refuses; they are printed in `SplSummary`'s line. **Not taken: refusing a NULL `version` earlier
  and by name.** db/051's NOT NULL still refuses it loudly, inside the ingest transaction, and `read_corpus`
  also serves measurement tools that do not care about `version`.
- **The #177 split it needed.** #165 had to add lines to `spl_match.py`, which sat on the ratcheted ledger at
  524. Its suppression half (`parse_suppression_terms`, `NextWordProfile`, `SuppressionCandidate`,
  `next_word_profiles`, `suppression_candidates`, `shipped_suppression_terms`, `SUPPRESSION_DATA`) moved
  **verbatim** to `ingest/spl_suppress.py`, suite green, then the behaviour changes went in.
  `spl_match.py` 524 → 359 by the move (#165's checks then grew it) and is **off the ledger**; six modules remain on #177.

**Left open deliberately:** #164 (fix the comment when a migration next touches that function, as the issue
says), #169 (do it when the 12th counter arrives), #170 (`Version` sum type: parser, dedupe, census and tests).

## The questions.py split (2026-10-30) — issue #151, the first module of #177, no migration

`questions.py` went **797 → 230** and is **off #177's ledger**; five modules remain on it.

- **The seam.** 72% of the file was one dict literal, `_GAP_SOURCES`, with 18 gap-kind specs (`view`, `key_sql`,
  `text_sql`). That is a vocabulary, not the writer. #151 recommended moving the whole literal into one module,
  but that module would have been ~585 lines, so a new file on the ledger. Instead it is split **at slice 5c**:
  `gap_sources_registry.REGISTRY_GAP_SOURCES` (12 kinds: registry coverage, classification, conditions, Plan
  B/C, slice 3; 260 lines) and `gap_sources_interactions.INTERACTION_GAP_SOURCES` (6 kinds from
  `uncurated_condition_contradiction` on; 341 lines). `questions.py` keeps the key_sql/text_sql contract comment,
  `register_from_gaps` and the curated half, and builds `_GAP_SOURCES = {**REGISTRY…, **INTERACTION…}`. So
  `questions._GAP_SOURCES` and the five tests and comments that cite it are unchanged, and questions.py is
  still the ONLY writer of the register.
- **Verbatim, checked by diff.** The spec bodies match the old lines 36–608 byte for byte, except three comments
  that pointed across the new file boundary ("the upsert below", "precedent above", "this file's own").
  Those now name the module they mean.
- **The one new risk is the merge.** A `{**a, **b}` with a key in both halves keeps the later spec silently.
  `test_question_ids.py` pins that the halves are disjoint, and pins the merged order as a frozen list of all 18
  kinds, so a kind dropped in a later move fails too. Both new modules are on
  `test_module_size_cap`'s explicit pin list, alongside questions.py.
- **Suite 2750 → 2752**, and the +2 is not new tests. See the count line in § "How to run / test":
  `test_tools_server_channel`'s bare-connect sweep has one case per file under `src/`, so every split moves
  the count. (Earlier this round, `git stash` left the untracked new modules in place, which made main appear to
  collect 2752 too. Count main from a clean checkout.)

## The fda_cyp.py split (2026-10-30) — the second module of #177, no migration

`ingest/fda_cyp.py` went **707 → 395** and is **off #177's ledger**; four modules remain on it. The new
`ingest/fda_cyp_cell.py` is 348.

- **The seam.** The module held two vocabularies. The PAGE one stays in `fda_cyp.py`: where the data table is,
  `EXPECTED_COLUMNS`, `_clean`, the header row, `CypTuple`, `parse_table`, `parse_release` and
  `parse_footnotes`. The CELL one moved to `fda_cyp_cell.py`: `ROLE_COLUMNS`, the footnote-marker grammar
  (`split_footnotes`), the closed pathway vocabulary (`PATHWAYS`, `_PATHWAYS_BY_SYSTEM`), the role/potency
  phrases and `parse_cell` with its helpers. `fda_cyp.parse_table` is the only production caller of the cell
  half. `fda_cyp_run` and the CLI call only `parse_table`, `parse_release` and `parse_footnotes`, so neither
  changed.
- **`FdaCypParseError` is defined in `fda_cyp_cell`**, because both halves raise it and defining it in
  `fda_cyp.py` would make the two modules import each other. `fda_cyp` imports it (with `ROLE_COLUMNS`,
  `parse_cell`, `split_footnotes`, all used there), so `fda_cyp.FdaCypParseError` is the same class and every
  existing `except` and `pytest.raises` still works. A new test pins `fda_cyp.FdaCypParseError is
  fda_cyp_cell.FdaCypParseError`. If `fda_cyp` ever declared its own class again, cell failures would get past
  every handler.
- **Verbatim, checked by diff.** The sorted non-blank lines of the old file are a subset of the two new files.
  The only additions are the new module docstring and the import block. After that check, two comments that
  crossed the boundary were reworded: "justified the whole module" now says "the whole parser", and
  `fda_cyp.py`'s guard list now says which guards live in `fda_cyp_cell.parse_cell`. Tests that call moved
  names (`parse_cell`, `split_footnotes`, `ROLE_COLUMNS`, `PATHWAYS`, `_PATHWAYS_BY_SYSTEM`) and two test
  comments now name `fda_cyp_cell`. Both modules are on `test_module_size_cap`'s explicit pin list.
- **Review round (PR 190).** Six more comments that pointed across the new boundary, or were already wrong on
  main, were corrected: "parse_cell's comment above", "mid-cell in this file", "this module's strictness",
  `parse_table`'s failure list (now names all of `parse_cell`'s five), a bare `_footnote_text`
  (`fda_cyp_run`'s), and a claim that atorvastatin's `'moderate substrate'` cell is "NOT exercised by anything
  CI runs" — `test_atorvastatins_real_cell_drops_the_word_sensitive_entirely` runs it unskipped, and it is the
  ONLY test that does.
- **Stale names in applied migrations, deliberately left.** `db/042` and `db/043` (including `db/043`'s
  `COMMENT ON`) still say `fda_cyp._PATHWAYS_BY_SYSTEM` / `fda_cyp.parse_cell`. Applied migrations are
  immutable; read those names as `fda_cyp_cell.*`.
- **Suite 2752 → 2753.** +1 for the identity pin, −1 for the ledger case, +1 for the sweep case of the new file.

## The fda_cyp_run.py split (2026-10-30) — the third module of #177, no migration

`ingest/fda_cyp_run.py` went **622 → 407** and is **off #177's ledger**; three modules remain on it. The new
`ingest/fda_cyp_disposition.py` is 252.

- **The seam.** The writer held a pure decision layer that never touches the database: what each parsed tuple
  BECOMES. That moved: `NON_DRUG_ENTITIES` with `_APOSTROPHES`/`_is_non_drug_entity`, `_COMBINATION_WORD`,
  `UNDEFINED_MARKERS`, `FdaCypFootnoteError`, `DISPOSITIONS`, `_footnote_text`, `source_code`, `class_name`,
  `_fold_by_lower` and `_classify`. The run stayed in `fda_cyp_run.py`: `SOURCE`, `WRITER`, `CONCEPT_TYPE`,
  `RELATIONSHIP`, `FDA_CYP_TABLES`, `FdaCypShrinkError`, `FdaCypDispositionError`, `MIN_RETAINED_FRACTION`,
  `FdaCypSummary` and `ingest_fda_cyp`, whose body is unchanged. The "orchestrators are the only writers"
  invariant holds: the new module has no DB access.
- **Imported BY NAME, on purpose.** `fda_cyp_run` does `from fda_cyp_disposition import (DISPOSITIONS,
  _classify, ...)`, so the loop reads `_classify` from the writer's own globals.
  `test_an_unrecognised_disposition_is_counted_by_nothing_and_so_must_raise`, which does
  `monkeypatch.setattr(fda_cyp_run, "_classify", ...)`, therefore still patches what the writer calls. A
  module-qualified call (`fda_cyp_disposition._classify(...)`) would have silently made that patch a no-op.
- **`FdaCypFootnoteError` is NOT re-exported from `fda_cyp_run`.** Nothing catches it by name today. Unlike
  `FdaCypParseError` in the fda_cyp split, the writer never names it, so a re-export would be an unused import.
  If a caller ever needs to catch it, import it from `fda_cyp_disposition`.
- **Verbatim, checked by diff.** The sorted non-blank lines of the old file are a subset of the two new files,
  except two reworded docstrings that crossed the boundary (`FdaCypFootnoteError` now names
  `fda_cyp_run.FdaCypDispositionError`/`FdaCypShrinkError`; `_footnote_text`'s "an earlier round of this
  module" now says `fda_cyp_run`). Two comments elsewhere that named the defining module now say
  `fda_cyp_disposition`: `gap_sources_interactions.py` (`_classify`) and `fda_cyp_cell.py` (`_footnote_text`).
  Tests calling moved names (`source_code`, `class_name`, `NON_DRUG_ENTITIES`, `_is_non_drug_entity`) now name
  `fda_cyp_disposition`. Both modules are on `test_module_size_cap`'s explicit pin list.
- **Stale name in an applied migration, deliberately left.** `db/042`'s header says
  `fda_cyp_run._classify`. Applied migrations are immutable; read it as `fda_cyp_disposition._classify`.
- **Suite 2753 → 2754.** −1 for the ledger case, +1 for the sweep case of the new file, +1 from the PR #191
  review: `_footnote_text`'s `FdaCypFootnoteError` raise had no test, so its three outcomes (one undefined
  marker skipped, only-`'b'` → None, nothing resolving → raise) are now pinned directly. The same review
  corrected `_footnote_text`'s docstring (it said undefined markers were skipped "rather than raising") and
  `fda_cyp.parse_footnotes`'s, which still named `fda_cyp_run` as the caller deciding absent lookups.

## The signing.py and release_verification.py splits (2026-10-30) — the fourth and fifth modules of #177, no migration

`signing.py` went **605 → 394** and `release_verification.py` **540 → 369**. Both are **off #177's ledger**;
only `curation.py` (555) remains on it. The new modules are `signing_contexts.py` (230) and `release_signature.py`
(189). One PR, two commits, one per module.

- **Why two in one round: the ratchet forced it.** Moving `signing.py`'s vocabulary renames every caller from
  `signing.X` to `signing_contexts.X`. That made `release_verification.py`'s
  `context_is_usable_for(payload_context, "release_manifest")` line too long, and wrapping it put the file at
  **541**, above its 540 ceiling. No comment paragraph packed into fewer lines, and the ledger forbids raising the
  number. So `release_verification.py` was split first (commit 1, on `main`'s names), then the `signing.py` move
  was re-applied on top (commit 2). **The lesson:** a rename that lengthens a qualified name can push a module that
  sits AT its ceiling over it. Measure the ledgered callers before choosing a module name.
- **signing.py's seam is the frozen context vocabulary, not the verdict rule.** #89 named the verdict rule
  (`KeyStatus`, the six constants, `VERDICT_PRECEDENCE`, `verdict`). That is ~67 lines, which would have left
  the file at ~538 and still over, and `signing.py`'s docstring argues for keeping it there. What moved instead is
  WHICH FIELDS each context signs: `ATTESTATION_FIELDS`, the four frozen field lists, `FIELD_LISTS`, the three
  `*_KEY` tuples, `NATURAL_KEY_COLUMNS`, and `context_target_kind` / `context_is_usable_for` /
  `entry_context_is_reproducible`. `signing.py` keeps the primitives, `canonical_payload` and the verdict rule.
  The new module imports nothing.
- **release_verification.py's seam is the half its own docstring already named.** The SIGNATURE half moved:
  `MalformedManifestError` (raised only there), `_worst_verdict` and `_verify_manifest_signature`. The CONTENT
  half stayed: `ManifestVerdict`, `AmbiguousSupersessionError`, `UnknownReleaseError`,
  `_published_content_is_history` and `verify_release`. `verify_release` imports `_verify_manifest_signature`
  BY NAME, which matches the file's existing `from drugref.releases import ...`. No test monkeypatches either name.
- **Callers name the new module; nothing is re-exported.** That is the fda_cyp_run split's convention. Code and
  tests calling a moved name now say `signing_contexts.` or `release_signature.`. So do comment pointers:
  `keys.py`, `releases.py` and `signing_contexts.py` named `release_verification._verify_manifest_signature` or
  `_worst_verdict`. Comments that the longer name pushed past 88 columns were re-wrapped without changing a word.
- **Verbatim, checked by diff** (sorted non-blank lines of each old file ⊆ the two new ones). The exceptions are
  the reworded pointers across each boundary: `signing.py`'s module docstring gained a paragraph naming
  `signing_contexts.py`, and `canonical_payload`'s and `SigningError`'s docstrings now qualify the moved names.
  `context_target_kind`'s docstring now says `signing._CONTEXT`. `release_verification.py`'s module docstring
  says the signature half lives in `release_signature.py`.
- **The signed bytes did not move.** `uv run python tests/make_signing_vectors.py` still reproduces
  `tests/fixtures/signing_vectors.json` byte for byte.
- **Historical prose is left as it was.** The 5c.4 plan under `docs/superpowers/plans/` and the older sections of
  this file say `signing.FIELD_LISTS` and similar. They record what was true when written, so read them as
  `signing_contexts.`.
- **Suite 2754 → 2754.** Each module gives −1 ledger case and +1 sweep case.
- **The PR #192 review round (2754 → 2760)** fixed wording only, plus two tests for gaps that predate the
  split. `context_is_usable_for` now has a DB-free parametrized test (+5); before, only DB-gated tests reached
  it. The malformed-`upstream_releases` test now drives the scalar member `[1]` too (+1). Before, only the
  `KeyError` arm was exercised, so dropping `TypeError` from the `except` tuple passed silently. A mutation
  check confirmed the new case fails with `TypeError` removed. The docs-site decision page's *Applies to*
  line now names both new modules.

## The curation.py split (2026-10-31) — the last module of #177, closes #89, no migration

`curation.py` went **555 → 413** and **`OVER_CAP_TODAY` is gone**: every module under `src/drugref` is now under
rule 4's cap with no exemption. The new module is `class_grain_read.py` (162). One commit.

- **The seam was the one #89 named**: the class-grain block at the foot of the file (`ClassGrainCounts`,
  `RULE_REACH_VIEW` / `UNGRADED_RULE_VIEW` / `GRAIN_DISAGREEMENT_VIEW` and `CLASS_GRAIN_VIEWS`, `_rule_count_sql`,
  `class_grain_counts`). It is a read beside the overlay's writes, with one consumer,
  `cli_status.print_class_grain_block`. `curation.py` keeps the writers and `unresolved_targets`.
- **Verbatim, checked by diff** (sorted lines of the old file = the two new ones, plus the new header only). The
  exceptions are three pointers across the boundary, which now say `curation.UnresolvedTarget` /
  `curation.unresolved_targets`. One pre-existing error was fixed in passing: "cli.py owns the voice" became
  `cli_status.py`, which has owned it since the PR #107 review round (db/036). The diff check describes the move commit; the PR #193
  review commit after it then edited comments only (stale pointers, one line-count, the `_rule_count_sql` banner).
- **Callers name the new module; nothing is re-exported.** `cli_status.py` (which no longer imports `curation`),
  `tests/test_class_grain_detectors.py`, and the docstring pointers in `cli.py` and `curated_read.py`.
- **The ledger was deleted, not left empty.** An empty `OVER_CAP_TODAY` would make its parametrized test a
  permanent skip and leave an allow-list waiting for its first entry. The sweep is now strict, and its failure
  message says there is no list to add to. `curation.py` and `class_grain_read.py` joined the explicit pins.
- **Suite 2760 → 2760**: −1 ledger case, +1 `test_tools_server_channel` sweep case for the new file.

## The negative-count refusal (2026-11-05) — closes #187, no migration

Every reconciliation in the SPL summary types is a **sum**, and a sum is satisfied by a −1 on one side and a +1
on the other (`field_absent=-1, field_blank=+1` added up; a negative `dropped_*` cancelled a real one in
`total_dropped`, so the scan guard read 0 and passed).

- **One shared check, `ingest/counts.py:refuse_negative_counts`** (pure). It walks `dataclasses.fields` and
  refuses any negative `int` field **and any negative `int` value inside a mapping field** — the latter closes
  the same hole in `Corpus.label_counts` and `SplSummary.labels_by_route`, whose sums are reconciled too. A `bool`
  needs no exclusion: it is an `int` but never negative. A new counter is covered by existing, not by being listed.
- **Called first in each `__post_init__`** (`spl.Corpus`, `spl_checks.SplSummary`, `spl_release.ScanResult`),
  after the mapping freeze and before any sum check, so the refusal names the negative field rather than some
  downstream sum it happened to break.
- **`labels_keyed_on_document_id <= labels`** on both `Corpus` (as the issue asked) and `SplSummary` (same field,
  same subset relation).
- **Tests**: 8 in `tests/test_spl_type_invariants.py`, each matching the field name its refusal must carry.
- **Suite 2760 → 2769**: +8 those, +1 the `test_tools_server_channel` sweep case for `counts.py`.

## The SPL census and Version round (2026-11-06) — closes #188 and #170, no migration

Two of the SPL follow-ups that had no trigger, only cost. #164 and #169 stay on their own stated triggers.

- **#188 — the census's per-part evidence now survives a crash whole.** Each `part-census` stderr line carries
  the part's `class_code_counts` and `unknown_class_codes`, which a human needs to rule on a new classCode, not
  only the counters. `--json` is **rewritten after every part** in the final file's own shape (the running
  total plus `by_part` so far), so a crash on part 6 leaves a file that parses like a finished one. JSON Lines
  was rejected: it would change the file's shape for existing readers. An unwritable `--json` is named once, the read carries
  on, and the exit code is 2.
- **#170 — one `Version` type, in the new pure `ingest/spl_version.py`.** `VersionState` is PARSED / ABSENT /
  JUNK. `Version.__post_init__` refuses the meaningless combinations: only PARSED carries a `number`, and only
  ABSENT has no `raw`. `Version.sort_key` replaces `_tie_break`. `SubjectUniis.version` is a `Version`, and
  `version_was_unreadable` is gone. `spl_dailymed.version_of(root)` is **the one reader**, and
  `tools/spl_skip_census.py` now calls it instead of keeping its own `_version_of`. The census crosscheck test
  therefore compares whole `Version`s, so the junk-vs-absent disagreement #167 found can no longer be expressed.
  The new module was split out because `spl_dailymed.py` would have reached 508 lines with the type inline
  (460 before; 446 after).
- **A fourth spelling, found and fixed:** `tools/spl_subject_read.dedupe_by_set_id` (spike code) still ranked
  by `(row.version or -1)`, the version-0 collapse the shipped reader had already fixed. It now uses `_rank`. The
  spike keeps `int | None`, because its JSON cache stores bare ints.
- **Suite 2769 → 2786**: +4 census (#188), +11 in `test_spl_reader_skips.py` (`version_of`'s three states, five
  unbuildable combinations, `sort_key`), +1 the spike's version-0 case, +1 the sweep case for `spl_version.py`.

## The negative-count audit (2026-11-06) — closes #195, no migration

#187 fixed the three SPL summary types; #195 asked which other `__post_init__` has the same hole. **All 17
`src/` modules defining a `__post_init__` were read** (the issue's 10, the 3 SPL modules #187 had already fixed,
and `ingest/drugcentral.py`, `ingest/onchigh_resolve.py`, `registry_read.py`, `ingest/spl_version.py`).
Only **two** reconcile a sum of counts, and both now call `refuse_negative_counts(self)` before their checks:

- **`drugcentral_run.DrugCentralSummary`** — both bucket identities are sums
  (`rows_resolved=8, rows_self_pair=-1` passed both), and `pairs=-1` slipped under `pairs > rows_resolved`.
- **`spl_suppress.NextWordProfile`** — the bound `sum(following) <= occurrences` let `{"to": 5, "poisoning":
  -2}` with 3 occurrences through, so `dominance` read 5/3. Called after the mapping freeze, as in `Corpus`.
- **The rest need nothing**: route/uuid biconditionals (`Resolution`, `Subject`, `SubjectRow`, `Entry`,
  `AssertionRecord`), span checks (`Window`, `QuoteRow` already refuse negative offsets), `GradedPair`'s
  `effective_rank = COALESCE(severity_rank, 0)` identity (not a sum), key folds/freezes (`Registry` ×2,
  `Vocabulary`, `UnresolvedEndpoint`), `spl_match.Match` (refuses an empty `entries`), `RunClock`,
  `IngestStep`, `Version`. The other `*Summary`/`*Tally` types have no `__post_init__`, so no sum to fool.
- **Tests**: +2 in `tests/test_drugcentral_run.py`, +2 in `tests/test_spl_type_invariants.py`, each matching the
  refused field's name. **Suite 2786 → 2790.**

## The PR #197 review round (2026-11-06) — no migration

Five review agents read #188/#170/#195; the fixes:

- **`Version` is now fully derived from `raw`.** `version_from_element` accepted anything `int()` takes, so
  `value="-1"` was PARSED with `sort_key` -1 (tying ABSENT) and `-7` let an unversioned row displace a
  versioned one — silently, since `scan_release` only refuses JUNK. Now only plain ASCII digits are PARSED
  (`" 3 "`, `+2`, `1_0`, `٣` are JUNK too), and `__post_init__` refuses a number that is not exactly `int(raw)`,
  and a JUNK whose text parses.
- **The spike's own version reader is gone.** `tools/spl_subject_read.extract_subject_uniis` reads through
  `spl_dailymed.version_of` and returns `None` for a JUNK version (which the probe counts under "unreadable/
  setId/version") instead of keeping it as unversioned. The field stays `int | None` for the JSON cache.
- **The census `--json` rewrite is atomic** (write `.tmp`, `os.replace`): `open(path, "w")` emptied the last
  good file before a dump that could fail. **`DocumentVerdict.__post_init__`** now enforces "`version` is
  `None` exactly when unreadable", which was only a comment.
- **`refuse_negative_counts` checks every number type**, not just `int` (`Decimal` is what psycopg returns for
  `SUM()`), and the **`tools/` types that reconcile sums now call it**: `drugcentral_ddi_measure.Measurement`,
  `spl_ddi_measure.PairCount` and `BandTally`, `spl_label_extract.Census` (`spl_subject_recovery` already
  had its own check). #195's audit had stopped at `src/`.
- **Suite 2790 → 2814**: +9 `test_spl_reader_skips.py`, +3 `test_spl_subject_recovery.py`, +4
  `test_spl_skip_census.py` (`absent_version` and the new invariants; the finished-JSON test now also pins the
  class-code union across parts), +4 new `test_counts.py`, +4 new `test_tools_negative_counts.py`.

## The SPL run census (2026-11-06) — closes #186, `db/057`

#163's three counts (`records_field_absent`, `records_field_blank`, `labels_keyed_on_document_id`) must never
refuse a run, because *the ratio moving between releases is the signal*. Until now they reached only
`log.info("spl: %s", summary)`, so no release could be compared with the last.

- **`db/057` adds `drugref.spl_run_census`**: one row per SPL run, `ingest_run_id` PK/FK, the three counts plus
  `records_read` and `labels` (so the ratio needs no other table). Its CHECKs copy the two `SplSummary` identities over
  these columns (`labels + absent + blank = records_read`, `id_keyed <= labels`), and every count also has its own `>= 0`
  (#187's lesson: a −1 and a +1 satisfy a sum). **Not enforced:** that the run's `source` is `'SPL'`.
- **⇒ TRAP: IT IS HISTORY, NOT A PROJECTION.** It is deliberately **not** in `spl_evidence.SPL_TABLES`.
  Adding it there would make `clear_source_spl` delete the previous run's row, leaving nothing to compare
  against. `tests/test_spl_run_census.py` pins that two runs leave two rows.
- **The writer** is `spl_census.write_run_census` (in `spl_evidence` until #216's split) (keyword-only), called by
  `ingest_spl` after `check_floors` and before `finish_run`, inside the run's transaction: a run refused by its floors
  never writes one, and a run failing after the write (`finish_run`, the deferred quote-budget trigger at commit)
  rolls it back. **A refused run therefore leaves no census**, so `ingest_spl` also SAYS the three counts in its
  progress output before any floor can refuse (PR #198 review) — the only trace a refused, drifted release leaves.
- **Reading it**: `SELECT r.upstream_release, c.* FROM drugref.spl_run_census c JOIN drugref.ingest_run r
  USING (ingest_run_id) ORDER BY ingest_run_id`, or `drugref status`'s seventh block (#199, below).
- **#186's second option, NOT taken:** routing id-keyed labels as `unresolved` instead of
  `absent_from_dailymed`. That changes db/051's route vocabulary and what gets published. Storing the count
  makes the drift visible; whether the route should change is a separate decision.
- **Tests**: +1 assertion in `test_spl_run.py`'s absent/blank/id-keyed test (the stored row matches, unswapped);
  `tests/test_db.py`'s inventory names the table; a new `tests/test_spl_run_census.py` (+9: history kept across
  re-ingests, no row from a floor-refused run, none from a run failing after the write, five CHECK refusals
  each pinned to the one constraint it breaks, and one acceptance). **Suite 2814 → 2823.**
- **Every pre-`db/057` verification database** (`drugref_notice174` etc.) simply lacks the table until migrated.
  `db/057` is a new file, so they migrate forward cleanly. Their old SPL runs have no census row; there is no
  backfill, because those counts were never stored.

## The SPL census reader (2026-11-06) — closes #199, no migration

db/057 stored #163's counts per run, but nothing read them. **`drugref status` now has a SEVENTH block**: the
newest two `spl_run_census` rows, newest first, each with absolute counts and the three ratios over
`records_read` (one denominator, stated once in the header; a zero-record run prints `n/a`).

- **No threshold, no banner** — #163 rules these counts never refuse, and no cut-off has been measured. The
  operator diffs the two lines. **Exit code unchanged on a migrated database; on one short of db/057, `status`
  now ends with the guard's sentence and exits 2** (it exited 0 before this block existed).
- **Reader** `spl_census.recent_run_census(conn, limit=2)` (in `spl_evidence` until #216's split) → `RunCensus`
  (beside the writer; `RUN_CENSUS_TABLE` is the one home of the table name, used by writer, reader and guard).
  **"Newest" = last FINISHED** (`finished_at DESC NULLS LAST`), the order `loaded_release` uses, so block 7 cannot
  disagree with block 1. **Formatter** `cli_status.spl_census_lines` is pure; `print_spl_census_block` is guarded on
  db/057 and RAISES like the other guarded blocks (block 2, unfinished runs, has no guard) — it is last, so aborting
  costs no other block.
- **Block and guard-site counts are no longer written in docstrings.** The review found "blocks 2–7" / "guarded
  seven" wrong by one (block 2 is unguarded) in four places; every such count was replaced by wording that cannot
  drift, matching migration_guard.py's existing rule.
- **Placed LAST** rather than beside the loaded-release block, so no existing block's ordinal (which several
  docstrings state) had to change.
- **Tests**: +7 in `tests/test_spl_run_census.py` (+5 PR, +2 review: five distinct counts read back field by
  field — the corpus's 8/8/0/0/0 census could not see a column swap — and last-finished ordering), plus the
  wiring assertion in `test_curation_orphans.py`'s healthy-status test. **Suite 2823 → 2830.**

## The clear-contract registration round (2026-11-06) — closes #149, no migration

`fda_cyp_run.FDA_CYP_TABLES` (`("fda_cyp_assertion",)`) is now restated in
`tests/test_source_clear_contract.py`'s `EXPECTED_TABLES`, and `interactions.py`'s comment above
`DRUGCENTRAL_TABLES` cites it as a peer again.

- **Recurrence is now a failure.** `test_every_clear_call_site_is_registered_here` scans `src/drugref` for
  `clear_source_tables(<conn>, NAME,` and requires every `module.NAME` to be a key of `EXPECTED_TABLES`. It
  failed on exactly `fda_cyp_run.FDA_CYP_TABLES` before the entry was added: **13 call sites, 12 registered.**
  FDA-CYP was the only writer to land unregistered; ONCHIGH was registered in the commit that introduced it
  (70f2150).
- **The finalcheck review round closed the scan's own blind spot.** The first version only guarded against
  *every* call going unmatched (`assert sites`), so a fourteenth call written in another shape (module-qualified
  constant, literal tuple, keyword arguments) would have passed unseen, the #149 failure again. The scan now
  also counts every `clear_source_tables(` call (`def` excluded) and fails on any file where that count exceeds
  what it read; `test_the_scan_counts_every_call_it_cannot_read` pins the shapes. The same round corrected the
  FDA entry's comment (an emptied tuple does not multiply `gap_fda_cyp_unadjudicated`: db/043 groups across
  runs, so the real harm is open questions that never retire and a shrink guard whose stored count grows
  until it refuses a healthy ingest) and dropped the stale "seven of the eight" count from
  `db.clear_source_tables`'s docstring.
- **What the scan does not see**: a writer that clears with its own `DELETE` rather than
  `db.clear_source_tables`. None was found this round: the only other `DELETE`s in `src/` (`claims.py`'s `moiety_admission`, `questions.py`'s `open_question`) are not keyed by `ingest_run` and are not per-source clears.
- **Tests**: +3 (the scan, its shape test, and the new parametrized entry). **Suite 2830 → 2833.**

## The class-profiles round (2026-11-07) — `db/058`–`db/065`, measured on `drugref_profiles`

A class's profile is what it has — **asserted** (a source or curator states it about the class or an ancestor,
passed down) and/or **observed** (≥ 75% of ≥ 2 direct members carry it, never inherited) — and each direct
member's standing against it: `confirmed_exception` > `carries` > `inherits` > `not_confirmed`. **"Not
confirmed" means no record for that drug, never "safe"**; it raises gap kind 19 (`unconfirmed_class_property`)
on the curators' worklist. Design: `superpowers/specs/2026-11-07-drugref-class-profiles-design.md`.
**Every figure lives in [the results record](superpowers/specs/2026-11-07-drugref-class-profiles-results.md),
not here.** What the next round inherits:

- **A one-class read costs one class** ([#202](https://github.com/cairn-ehr/drugref/issues/202), `db/065`,
  2026-11-08). Up to `db/064` several of the view's CTEs were referenced more than once, so Postgres
  materialised them and applied `WHERE class_uuid = X` only at the end. `db/065` reads asserted and carried
  rows through ONE `UNION ALL` + ONE `GROUP BY`, and the #206 self-partner test LEFT JOINs
  `class_profile_member` directly instead of a shared CTE (the obvious alternative, a select-list `EXISTS`,
  is not pushable either: it becomes a hashed subplan over every member). `db/065`'s own header words both
  points more loosely ("each" CTE; "a LEFT JOIN, not an EXISTS"); it is applied, so it stays, and this bullet
  is the accurate version. **The trap for the next view: in a view
  that must be filterable, never reference a CTE twice, and never put a correlated `EXISTS` in the select
  list** — `tests/test_class_profile_db065.py` pins it by checking the filter reaches every
  `class_membership` scan in the plan. Rows identical (EXCEPT both ways over `class_property`,
  `class_property_member`, `class_member_peculiarity`, the gap view). What still runs in full on a filtered
  read: `member_property` (~30 ms) and the recursive `class_subtree` (~15 ms). Figures: results record §6
  addendum. Re-measure with `tools/class_profile_census.sql`.
- **Interaction rulings never reach the prescribing-alert path**
  ([#204](https://github.com/cairn-ehr/drugref/issues/204)): a `curated_property_ruling` *interacts_with*
  answer changes the class-profile views only. Owner design call; **curators should not work interaction
  questions until it is decided** (the question text and the view COMMENTs say answering does not change
  alerts).
- **A drug-to-drug ruling is stored lower-uuid-first** (`db/063`'s CHECK; `curation_property` swaps the
  pair). Interactions are symmetric, so this makes (X, Y) and (Y, X) one natural key: a correction recorded
  from the other side supersedes instead of standing beside the old row and losing to its `does_not_hold`.
  Don't read a ruling's `subject_uuid` as "the drug the question was about" — use `member_ruling_oriented`.
- **No member has a standing against an interaction with itself** (`db/063`). "C interacts with x" is a fair
  class property when x is in C; asking whether x interacts with x is not. The *count* side
  ([#206](https://github.com/cairn-ehr/drugref/issues/206)) is `db/064`: `class_property.members` is the
  **eligible** count for its row (direct members, less the object when it is itself a direct member), and
  both the ≥ 2 floor and the 75% bar use it. On `drugref_profiles`: observed rows 4,317 → 4,321, gap rows
  2,390 → 2,393 (questions follow on the next `register_from_gaps`); single-class read still ~0.5 s, `profile
  class` 1.6 s.
- **A curated row may cite only the question minted from its own key** (#207,
  `questions.require_question_for`, called by every Python curated writer: five since `curation_lab_effect`).
  The expected gap_key is computed by the gap kind's own frozen `key_sql` over a one-row stand-in, so the key
  format is never respelled in Python. A drug-pair ruling accepts either side's gap-19 question; a
  class-subject ruling can cite none (gap 19 asks about a member). `curated_interaction` accepts only its
  `uncurated_interaction_rule` question — **not** the gap-19 `interacts_with class` question about the same
  pair, though spec §4 counts `applies = false` there as a confirmed exception. Widen the candidate list if
  curators need that cross-citation.
- **Rows written before that guard are audited by `citation_audit.miscited`** (#210; run it as
  `uv run python -m tools.citation_census --dsn ...`, exit 1 on any LIVE finding). It reads every row, superseded
  ones too (the retention guard keeps a question alive for any citing row), and checks each with the writers'
  own candidate functions (`curation.*_questions`, and `answerable_questions` in `curation_property` and, since
  2026-12-01, `curation_lab_effect`) through `questions.cites_own_question`, the non-raising half of the guard.
  Report only: re-recording through the writer corrects a live row (never an UPDATE), but the superseded row
  keeps its pin forever, so a superseded finding is permanent, printed for awareness and does not fail the exit
  status. **2026-11-08: 0 findings on `drugref_profiles`; every other local database holds no cited row except
  `drugref_reviewer_dev`**, whose 2 findings (one live, one superseded `curated_interaction`) cite a
  hand-inserted "Test decision?" question with a random uuid4: its gap_key equals the row's own key, but its
  uuid was never minted from it. GUI test data, not a curation error. Databases older than `db/090` lack
  `curated_lab_effect` and the tool errors on them (rebuild, as with `status`).
- **Subclass-only drugs show what they inherit** (spec §4): `ClassProfile.subclass_only` is a tuple of
  `SubclassOnlyDrug` (inherits / confirmed exceptions, never an interaction with itself), and `profile class`
  prints *"inherits every asserted property above"* or *"N of the M"* plus the named exceptions and, when
  that is the shortfall, *"not with itself: interacts_with moiety X"*. The inheritance subtraction is the view
  `class_subclass_only_property` (`db/065`, #209); `class_profile_read` only groups its rows. An observed `interacts_with` a member reads *"observed in 3 of
  the 4 members other than X"*, so the eligible count under a 5-member header is explained.
- **Every object uuid in the profile views resolves to a name**: `tools/class_profile_census.sql`'s last query
  counts the ones that do not (0 on `drugref_profiles` at `db/064`). The reader still falls back to the raw
  uuid rather than raising.
- **A drug-through-a-lens is a FOUR-way split** — shared (carries / inherits), not confirmed for this drug,
  confirmed exception, peculiar (db/062's COMMENTs). A consumer that drops the not-confirmed rows makes a gap
  read as "does not apply" (spec §9); `drugref profile drug` prints all four.
- **A class-subject `does_not_hold` only withdraws that class's own earlier `holds`** — it neither suppresses
  an ancestor's assertion passing down nor an observed property (pinned in
  `tests/test_class_profile_class_property.py`). Whether an asserted pass-down should honour a
  `class_expansion_policy` deny is an open owner question.
- **The worklist is usable in size but skewed** ([#203](https://github.com/cairn-ehr/drugref/issues/203)): one
  near-universal object (`CI_with Drug Hypersensitivity`) dominates it, and MED-RT's catch-all "Unknown ..."
  MoA/PE classes act as drug classes — the PK argument of #155 again, one axis over.
- **SPL class-mention extraction (the old class half of 5c.3, #102/#155) is DONE (2026-11-08, `db/066`) and
  feeds this one** (§ "The SPL class-mentions round"): `class_profile_read.label_statements` feeds the
  "What labels say about this class" section `cli_class_profile.render_class_profile` prints. No source states a *condition* about a class, so condition class properties are still observed.

## The SPL class-mentions round (2026-11-08) — `db/066`, measured on `drugref_classmentions`

**Every figure is in the [results record](superpowers/specs/2026-11-08-drugref-spl-class-mentions-results.md)
(SPL run 17 is what ships); the [design](superpowers/specs/2026-11-08-drugref-spl-class-mentions-design.md) is
immutable and some of its calls were revised by rulings, so where they differ trust the results record.** Read the
numbers there, not here. The decision record: [evidence is not an assertion](../docs-site/docs/decisions/evidence-is-not-an-assertion.md).

**What it is.** The class pass (`spl_class_evidence.py`) runs beside the moiety pass over every wording: it matches
class names, stores one row per (span, class) in `spl_class_occurrence` with a machine-read advice level
(`spl_advice.py`), and the views `spl_class_statement_evidence` / `spl_class_statement` /
`gap_unconfirmed_label_class_statement` aggregate labelling drug × class statements for class profiles.
`drugref ingest spl` now REQUIRES `--unii-names` (R19: class keys equal to a UNII official name are dropped).

**What is withheld.** Sentence-scope `avoid` and `monitor` (`spl_advice.WITHHELD`, tested) missed the owner's 90%
gate; they ship only from a table row / heading block. `no_meaningful_interaction` ships empty. A withheld
sentence reading is skipped like an empty one and the reader falls through to the row / heading block (R21);
a withheld MIXED sentence falls through the same way, and never ships its weaker co-reading. Because a
`not_read` row may hide a withheld level, `spl_class_statement` reports `no_meaningful_interaction` only when
EVERY row for the (drug, class) is one (final review); any `not_read` row makes the statement `not_read`.

### Traps learned this round

- **Blocklists leak by construction (R6–R11).** "no meaningful interaction" is the worst error (a missed warning
  reads as an all-clear). Four rounds (R6–R9) of "refuse if the sentence contains a contrast word" each leaked. The
  answer is a CLOSED full-match template list (`NMI_TEMPLATES`): the whole sentence must match one fixed
  template whose only open slot is the mention. If a phrasing is not in the list it reads `not_read`.
- **A mention is a distinct SPAN, not a row.** A span several classes fold onto has several (span, class) rows.
  The first record counted rows as mentions (a unit error, run 10); the census now reports both and every
  distribution is per span. The same applies to the class-hygiene drop count (rows, not spans).
- **Class names match across sentence boundaries (R17).** The matcher tokenises on letters and digits and ignores
  punctuation, so "... Potassium. Salts ..." matched "Potassium Salts". The class pass drops a match whose span holds
  a sentence boundary (`spl_advice_scope.span_crosses_sentence_boundary` since #216's split) and counts the drops.
- **MED-RT APC and generic head words (R16/R19).** All APC classes are empty by construction and generic
  ("Enzyme", "Hormone"); APC is not matched. Class keys equal to a registry moiety name or a UNII official name
  are dropped (the drug pass owns those); matches on a non-drug head word are dropped; MeSH PA `Hormones` is excluded.
- **Registry names vs US label spellings (#213).** The registry has no "acetaminophen" (or "nicotinic acid")
  display name, so removing the class `Acetaminophen [EPC]` leaves 6,588 spans that NEITHER pass matches. A gap in
  the shipped drug grain, outside this round. **Fixed by the US-label-spellings round** (UNII official names are
  drug-pass keys); see that section.
- **A withheld level must fall through, not stop the reader (R21)** — otherwise a heading block that
  cross-references Contraindications is shadowed by a withheld sentence reading.
- **A mask can hide the thing it masks around (R24).** `_NOT_ADVICE` ("separate administration ... is not
  necessary") ran on masked text, so a strength word inside its gap vanished (under-read at the zero-tolerance
  level). Commas end the gap now, and a match whose gap holds any strength-rule match is not masked.
- **The reader has two conventions the owner should know:** "Reserve concomitant prescribing ..." reads `avoid`
  (4,638 spans); "separate administration" reads `adjust_dose`. Contraindicated over-reads are the safe direction
  (22 of 100 in the gate sample).
- **Rule 6:** records carry counts and class names only, never label prose; tests use synthesised text.

### Issues filed

[#213](https://github.com/cairn-ehr/drugref/issues/213) registry lacks acetaminophen / nicotinic acid display
names (high value: 6,588 acetaminophen spans missed by the drug pass) · [#214](https://github.com/cairn-ehr/drugref/issues/214)
further class-hygiene candidates (the results record's "Open, for a ruling") ·
[#215](https://github.com/cairn-ehr/drugref/issues/215) class-pass drop counts (boundary and non-drug-head) are
printed by the ingest but not stored per run (**FIXED by `db/072`**, § "The SPL census widening"; its aside, the
UNII_Names file's checksum, **FIXED by #228** — the file's *name* is still not stored) ·
[#216](https://github.com/cairn-ehr/drugref/issues/216) rule 4: `spl_run.py` / `spl_evidence.py` / `spl_advice.py`
at ~500 lines — split before the next change, and cache `read_advice`'s scope per wording (ingest ~245 s → ~304 s)
(**FIXED by the SPL split**, § "The SPL split") ·
[#217](https://github.com/cairn-ehr/drugref/issues/217) label class-statement worklist not ordered strongest
level first (design §6.4) (**FIXED by `db/073`**, § "The worklist priority rank") ·
[#218](https://github.com/cairn-ehr/drugref/issues/218) latent: `_NEG_CONTRA` can still hide "contraindicated"
when the intervening word ends another strength phrase (0 occurrences; R24's rule not yet applied to it)
(**FIXED by the SPL split**). From the final review (`/finalcheck`):
[#220](https://github.com/cairn-ehr/drugref/issues/220) withheld readings are stored as `not_read`, so they never
reach the census or a curator (owner call; tied to the gate trade-off) ·
[#221](https://github.com/cairn-ehr/drugref/issues/221) latent: a sentence NMI ships even when the NEXT sentence
qualifies it ("Exception: contraindicated ...") ·
[#222](https://github.com/cairn-ehr/drugref/issues/222) any live ruling suppresses a (drug, class) question even
after the label evidence strengthens · #214 gained the `effects` head-word candidate.
The same review FIXED in-PR: NMI no longer outvotes `not_read` in `spl_class_statement`; a measured class-row
floor (`MEASURED_CLASS_FLOOR` = 304,682, restated to 299,374 by #214; gated by `--no-pair-floor`);
`read_official_names` reads strictly (QUOTE_NONE, no `errors="replace"`) and refuses a file yielding 0 official
names.

## The allergy-groups round (2026-11-09) — `db/067`–`db/069`, measured on `drugref_allergy`

**Every figure is in the [results record](superpowers/specs/2026-11-09-drugref-allergy-groups-results.md); the
[design](superpowers/specs/2026-11-08-drugref-allergy-groups-design.md) is immutable.** The decision record:
[an allergy group is an allow-listed root](../docs-site/docs/decisions/allergy-groups-allow-list.md). It unblocks
cairn-ehr's allergy slice.

**What it is.** A MeSH-seeded penicillin allergy group (83 moieties) behind a reviewed allow-list, and the SQL read
`drugref.allergy_check(prescribed, allergen)` returning `match` / `no-match` / `unplaced` with a path. Code map:
`db/067` (`allergy_group`, `allergy_group_member`, `allergy_mesh_placement`; source `DRUGREF-ALLERGY`, rebuilt per
source, no `class_parent` edges and no `class_membership` rows; `class_subtree` does gain the group's self-row, which is inert because every view on it joins `class_membership`, so no walk reaches a member) · `db/068` (`moiety_allergy_fold`,
`allergy_check`) · `db/069` (COMMENT-only rewording of `allergy_check`) · `src/drugref/ingest/allergy_groups.py` (pure MeSH parser + allow-list loader) ·
`src/drugref/data/allergy_groups.toml` (the allow-list, `structural-seed`, not clinically reviewed) ·
`ingest/allergy_group_run.py` (orchestrator, the only writer) · `allergy_read.py` · `cli_allergy.py`
(`drugref ingest allergy-groups`, `drugref allergy check`) · `tools/allergy_group_measure.py`.

**Traps.**
- **`no-match` is not "safe" for cross-reactivity.** Case (c), cefalexin for a penicillin allergy, answers
  `no-match`: no cross-reactivity rule exists yet. Cairn must not render it as safe.
- **`unplaced` means not checked.** 2,661 of 8,861 prescribable moieties are unplaced against the penicillin group.
- **The fold ignores `is_active_component`** on purpose (clemizole penicillin marks penicillin G FALSE); the
  partner of a salt therefore also matches. `moiety_active_in_composite` is NOT the fold.
- **Allow-list entries need a reason**; the loader refuses one without. An edit is a clinical decision.
- **Every input mistake that could EMPTY or SHRINK a group is refused, not reported** (PR #225 review): a file with
  no `[[group]]`, any unknown key (a misspelt `exclude` re-admits the inhibitors), an exclude not strictly below
  its root (excluding the root empties the group; one outside the tree does nothing), an SCR whose
  `HeadingMappedTo` names a descriptor absent from desc (mixed releases; MeSH 2026 has 0), and a group that
  bridges to no moiety. An empty group would answer `no-match` for every placed drug.
- **`drugref allergy check` exits 0 = no-match, 4 = match, 3 = unplaced** (1/2 = error/usage), so
  `check && dispense` stops on a match.
- **The penicillanic-acid exclusion is a subtree:** it also removes tazobactam and piperacillin/tazobactam
  (`D000077725`); piperacillin stays in via `D010878`. Deleting that line re-admits both.
- **`db/068`'s "DISTINCT" comment on the `hits` CTE is wrong**: there is no DISTINCT; `UNION` (not `UNION ALL`)
  is what de-duplicates rows reached through several `via`s. The file is applied, so it stays as written.
- The group's ancestors (beta-Lactams, Lactams) are never groups; Sulfonamides is not listed, deliberately.
- Membership bridges by UNII, then CAS (+3 members, +807 placed); includes resolve by UNII only.

**Open.** [#223](https://github.com/cairn-ehr/drugref/issues/223): the registry's `RXNORM_IN` claims lack MED-RT's
RxCUIs for ampicillin (733), amoxicillin (723), nafcillin sodium (9893), Penicillin (70618), so a join by MED-RT
RxCUI (`has_SC`) misses them. Follow-ups (ROADMAP): case (c) at the R1 side-chain grain; a reviewer for the
allow-list so `structural-seed` can come off; MED-RT `has_SC` ingestion.

**Databases.** `drugref_test_allergy` is this branch's test DB (recreated by pytest). **`drugref_allergy`** = a
`createdb -T drugref_profiles` copy, migrated to `db/069` (a COMMENT-only wording fix; `db/068` was left untouched because the ledger refuses a changed checksum), allergy groups ingested (MeSH 2026); **never patch it**.
`drugref_profiles` was left untouched at `db/065`.

## The US-label-spellings round (#213, 2026-11-10) — no migration, measured on `drugref_usnames`

**What it is.** The SPL drug pass now also matches each moiety by its **UNII official names** (UNII_Names
`TYPE = of`, FDA public domain), so US label spellings reach the registry's INN-named moieties: *rifampin* →
rifampicin, *acetaminophen* → paracetamol, *glyburide* → glibenclamide, *albuterol* → salbutamol. Decision
record: [a drug is matched by its US label spelling too](../docs-site/docs/decisions/us-label-spellings.md).
Code map: `src/drugref/ingest/spl_official_names.py` (pure: `adopt`, `for_run`, `shipped_exclusions`) ·
`src/drugref/data/spl_official_name_exclusions.txt` (4 names, each with its measurement) ·
`spl_class_evidence.official_name_rows` / `read_official_name_rows` (UNII_Names is read ONCE per ingest, for both
passes; `class_vocabulary_for_run` now takes the names, not the path) · `spl_run` (a 4-line hook) · the
suppression file gains `secretin stimulation`.

**Figures (A/B on one database, same corpus, 2026-11-10).** `drugref_usnames` = `createdb -T drugref_allergy`
(`db/069`, no SPL), then two full SPL ingests: adoption OFF (SPL run 11, a monkeypatched `for_run`; reproduces
shipped run 17 exactly) and ON (SPL run 12, the shipped code). UNII_Names 26Feb2026: 17,208 official-name rows
for held UNIIs → **1,630 adopted**, 15,560 already the display name, 12 shadowed by another moiety's display name
(epinephrine, limonene, pantothenic acid …), 0 claimed by two moieties, 4 excluded.

| | run 11 (off) | run 12 (on) |
|---|---|---|
| drug × drug pairs | 29,952 | **30,624** (+672) |
| novel pairs | 26,598 | **27,194** (+596) |
| moiety occurrences | 1,297,944 | 1,323,992 (+26,048) |
| self-pair evidence rows excluded | 404,764 | 414,290 |
| class (span, class) rows | 304,682 | 304,682 (unchanged) |

Partners per moiety, run 17 → run 12 (they sum to exactly 2 × 672): rifampicin 143 → 500, paracetamol 97 → 203,
glibenclamide 43 → 86, salbutamol 28 → 57, gold sodium thiomalate 0 → 29, niacin 71 → 96; **down**: sodium −23,
magnesium −3 (false pairs, now consumed by *sodium aurothiomalate* / *esomeprazole magnesium*). Pre-ingest span
counts per new key (matcher, 27,406 wordings): rifampin 13,693 · acetaminophen 6,588 · glucose 5,929 (excluded) ·
glyburide 2,440 · esomeprazole magnesium 1,160 · albuterol 1,135 · carbidopa 867 · nicotinic acid 733 · sodium
aurothiomalate 543 · secretin 503 (suppressed) — 35,901 spans over 85 keys. `MEASURED_PAIR_FLOOR` /
`MEASURED_NOVEL_FLOOR` restated 29,258 / 25,960 → **30,624 / 27,194**.

**Traps.**
- **The net pair gain (+672) is small against +26,048 spans, and that is expected.** A rifampin label's own subject
  already resolved by UNII, so rifampicin's pairs from its own label existed; the gain is other labels naming it.
- **An official name equal to a class key now matters in BOTH passes**: R19/P1 drops it from the class vocabulary
  and the drug pass adopts it. `test_a_class_key_that_is_a_unii_official_name_is_dropped_and_counted` therefore no
  longer asserts unchanged pairs.
- **`spl_run.py` sat at exactly the 500-line cap** after this round's prose trims (#216's split since took it to
  436; § "The SPL split").
- **The exclusion list is not a stop-list in the suppression file's sense**: those names were never keys, so
  leaving one out keeps the old behaviour. Adding one needs a measured context distribution in the file.
- **Filed [#226](https://github.com/cairn-ehr/drugref/issues/226)**: FDA-CYP / onchigh resolve by display name
  (same gap, unmeasured), and `gate.py`'s 5-row `usan_inn_crosswalk.tsv` is a second home for this rule.
- Not checked: the 12 shadowed names' clinical meaning beyond epinephrine; the ~1,550 adopted keys with zero spans
  in this corpus (they cost nothing until a label writes them).

**Databases.** `drugref_usnames` carries SPL run 12 (the shipped measurement) and the `ingest_run` row of
superseded run 11 (adoption off); **never patch it**. `drugref_test_usnames` is this branch's test DB (recreated by pytest).

## The moiety-names round (#231, #230, 2026-11-14) — `db/070`, measured on `drugref_names`

**What it is.** Cairn's allergy pick (`cairn_drug_search`, Cairn `db/076`; Cairn's side is cairn-ehr/cairn-ehr#1065)
could match only `substance_moiety.display_name`, so typing *acetaminophen* found nothing. `db/070` adds
**`drugref.moiety_official_name`** (moiety, UNII official name, run), a delete-and-rebuild projection under source
`UNII`, writer **`moiety_name_run`** (the writer CHECK and `provenance.WRITERS` widened together), and the view
**`drugref.moiety_name(moiety_uuid, name, name_kind)`**. The view is every display name (`display`) plus every stored
official name (`unii_official`); **Cairn searches the view**. The view reads display names from `substance_moiety`
live, so the display half never goes stale. **The official half does** (see the first trap below).
Code map: `src/drugref/ingest/moiety_name_run.py` (orchestrator) · `src/drugref/cli_names.py`
(`drugref ingest moiety-names --unii-names F --release TAG`, not a chain step: run it after `ingest unii`).

**One rule, two callers.** Which names are stored is decided by `spl_official_names.for_run`, unchanged from #227.
The stored set is therefore exactly the SPL drug pass's adopted key set: a name a clinician can pick is a name a
label is matched by. `for_run` now takes the `registry_read.Registry` itself (not `names` + `by_unii`), so its
mappings cannot come from two snapshots.

**#230 fixed in the same change.** `Registry.contested_uniis` names the UNIIs more than one moiety claims (the keys
behind `unii_collisions`). `adopt(contested=...)` counts a name of such a UNII as ambiguous rather than letting it
follow `by_unii`'s first-wins winner. That applies to both callers. Zero contested UNIIs on today's registry, so
neither the SPL figures nor this round's count move.

**Figures (`drugref_names` = `createdb -T drugref_usnames`, migrated to `db/070`, one names ingest, 2026-11-14).**
UNII_Names 26Feb2026 → **1,630 stored** (= #227's adopted count), 15,560 already the display name, 12 shadowed,
0 ambiguous, 4 excluded; 1.5 s wall clock. `moiety_name` holds 21,068 rows. The issue's table, word-start match,
display name only → the view:

| typed | display only | view |
|---|---|---|
| acetaminophen / paracetamol | 0 / 1 | **1** / 1 |
| cefalexin / cephalexin | 0 / 3 | **1** (cephalexin anhydrous) / 3 |
| rifampin · glyburide · albuterol | 0 · 0 · 1 | **1 · 1 · 2** |
| adrenaline · lignocaine · frusemide · amoxycillin | 0 | **0** |

**Traps.**
- **The stored official names are a snapshot of the registry: re-run `ingest moiety-names` after every `ingest
  unii`.** Which names are adopted depends on the display names and UNII claims at names-run time. A later UNII
  ingest can rename a moiety into a stored name (one name then finds two moieties across the two halves),
  contest a UNII, or add moieties whose names never appear. `drugref status` prints a note when `UNII/unii_run`
  finished after `UNII/moiety_name_run`. The run also refuses (before opening) a `--release` other than the
  registry's `unii_run` release, and a decision adopting 0 names (which would wipe the table and exit 0). The
  db/070 table comment's "exactly the names the SPL drug pass adopts" holds only for one registry snapshot; the
  migration is applied, so it was not reworded.
- **Spelling variants that fold alike keep the first in file order** (`adopt`): the SPL pass compares folded keys,
  but Cairn searches raw text, so the other variant is not stored.
- **Official names of UNIIs the registry does not hold are dropped uncounted, by design**: UNII_Names covers every
  substance and the registry only moieties, so that count is large and carries no signal once the release matches.
- **The BAN/AAN names are NOT UNII official names.** *adrenaline*, *lignocaine*, *frusemide*, *amoxycillin* are in
  UNII_Names only as `TYPE = cn` (common name), next to impurity, salt and monograph rows (*ADRENALINE IMPURITY F
  [EP IMPURITY]*). Admitting `cn` would need its own filtering rules and measurement. They come from MeSH
  instead, search-only: § "The MeSH-synonyms round" (`db/071`).
- **The exclusion list applies here too** (the owner's call in #231), so *glucose* does not find dextrose. Those
  four names were excluded because they are ordinary words in label prose, not because they are bad pick names.
  If the pick wants them back, the two callers need two lists.
- **`moiety_name` can still return two moieties for one display name**: display names may collide
  (`registry_read` counts them). Only the official half is unique by construction.
- **`spl_run.py` was still exactly 500 lines** (the `for_run(registry, official)` call is one line shorter than the
  old one). #216's split has since taken it to 436 (§ "The SPL split").
- `test_allergy_schema.test_checks_keep_old_values` became a subset check (`old | new <= live`). Exact equality of
  the writer CHECK now lives in `test_moiety_name_run` (`set(WRITERS) == live`) and `test_provenance`.

**Databases.** `drugref_names` carries the shipped measurement (names run on top of `drugref_usnames`' SPL run 12);
**never patch it**. Branch test DB: `drugref_test_names`.

## The MeSH-synonyms round (#231, BAN/AAN, 2026-11-14) — `db/071`, measured on `drugref_synonyms`

**What it is.** The owner's decision on #231 (2026-11-14), built: MeSH entry terms as **search-only** moiety names,
so *lignocaine*, *frusemide*, *adrenaline*, *amoxycillin* find their moieties. `db/071` adds
**`drugref.moiety_mesh_synonym`** (moiety, name, `mesh_ui`, run), a delete-and-rebuild projection under source
`MeSH`, writer **`mesh_synonym_run`** (CHECK and `provenance.WRITERS` widened together), and a third branch of the
**`drugref.moiety_name`** view, `name_kind = 'mesh_synonym'`. Code map: `src/drugref/ingest/mesh_synonyms.py` (pure:
`synonym_records`, `link`) · `src/drugref/ingest/mesh_synonym_run.py` (orchestrator) · `src/drugref/cli_names.py`
(`drugref ingest mesh-synonyms --desc F --supp F --release TAG`; not a chain step: run it after `ingest unii`).

**Which terms, and how they link.** Only the record's PREFERRED concept: MeSH puts the drug's synonyms there and
brands and salts in other concepts (Furosemide: Frusemid, Fursemide, Frusemide; *Lasix* and *Furosemide Monosodium
Salt* elsewhere). Its terms are linked by **that concept's own UNII**, never the record's other UNIIs (those belong
to salts and isomers). Permuted terms (`IsPermutedTermYN="Y"`, *Trinitrate, Glyceryl*) are skipped: about half of
all terms. No CAS fallback. A name two moieties share is **kept for both** (the owner's rule for search), and the
shipped official-name exclusions apply (owner's call (a)).

**The measurement the owner asked for first** (`drugref_names`, desc2026/supp2026). New names, compared
case-insensitively with the view:

| linking by | descriptors: new names / moieties / names on >1 moiety | SCRs: same |
|---|---|---|
| every UNII on the record | 4,434 / 1,946 / **1,179** | 8,134 / 4,648 / **775** |
| the preferred concept's own UNII | 4,240 / 1,357 / **0** | 7,753 / 4,050 / **0** |

So "keep every moiety" costs nothing today: no MeSH synonym points at two moieties. The two "new names" columns
overlap (one moiety can gain a name from both a descriptor and an SCR), so they sum past the view's 10,700.

**Figures (`drugref_synonyms` = `createdb -T drugref_names`, migrated to `db/071`, one synonyms ingest, 62 s).**
18,692 stored from 8,283 linked records (337,214 records carry no UNII, 9,658 a UNII no moiety claims; excluded:
*Retinal*). The view shows **10,700** `mesh_synonym` rows on 5,348 moieties; the other 7,992 repeat the same
moiety's display or official name and are hidden. Word-start match, display name only → the view:

| typed | display only | view (MeSH name → moiety) |
|---|---|---|
| adrenaline · lignocaine · frusemide · amoxycillin | 0 | **3 · 1 · 1 · 1** (epinephrine, lidocaine, furosemide, amoxicillin) |
| noradrenaline · glyceryl trinitrate · oestradiol | 2 · 0 · 0 | **5 · 1 · 2** (norephinephrine, nitroglycerin, estradiol) |
| thyroxine · benzhexol · acetominophen · apap | 0 | **1** each (levothyroxine, trihexyphenidyl, paracetamol ×2) |

**Traps.**
- **Search only, by construction.** Nothing on the SPL side reads `moiety_mesh_synonym` or the view; the label
  keys are still `spl_official_names.for_run`'s. Keep it that way: these names include misspellings and
  abbreviations (*Acetominophen*, *APAP*).
- **The view, not the ingest, hides repeats** (a `NOT EXISTS` against the same moiety's display and official
  names, `lower()` both sides), because display names change with every `ingest unii`. The table therefore
  holds more rows than the view shows (18,692 vs 10,700).
- **Re-run after every `ingest unii`**, as for the official names: the links are a snapshot of the UNII claims.
  `drugref status`'s stale-names note now covers both runs (`_stale_names_note`).
- **13 synonyms equal ANOTHER moiety's display name**, all salt/base or isomer splits (#67): MeSH's *Codeine*
  carries the UNII the registry calls *codeine anhydrous*, while a separate moiety is displayed *codeine*. Kept
  (search shows both; **owner confirmed 2026-11-14**); a shadow rule like the official names' would hide the right
  answer as often as the wrong.
- **~1,800 synonyms are long chemical names** (*carbamic acid, N,N'-...* for daclatasvir); 5,691 contain a digit
  or parenthesis. They are correct synonyms but noise in a picker. MeSH tags them `NON` like ordinary names, so a
  filter would be a heuristic. **Owner, 2026-11-14: leave them for now** (no filter).
- *norephinephrine* (sic) is FDA's own UNII official spelling of X4W3ENH1CV, so it is the display name; MeSH now
  adds *Norepinephrine*, *Noradrenaline*, *Levarterenol* to it.
- Within one moiety, spellings differing only in case keep the first (descriptors before SCRs); punctuation
  variants (*Ro 20-1724*, *Ro 20 1724*) are both kept, since Cairn searches raw text.
- **A file holding none of its records is refused** (PR #233 review): the desc file passed as `--supp` used to
  yield nothing, and the run committed without every supplementary synonym. `synonym_records` now raises on a file
  with no `record_tag`, and on a record without its UI (`mesh_ui` is the provenance). A truncated `.gz`
  (`EOFError`) and broken XML (`ParseError`) are one-line CLI errors like a missing file.
- **`--release` is NOT checked against `mesh_run`'s**, unlike moiety-names against `unii_run` (#232): the synonyms
  link through UNII claims, not through the MeSH PA build, so the two MeSH runs may carry different releases.
- **The view comment in `db/071` says a synonym "may name several moieties"**: true by design (two moieties
  claiming one UNII both get the name), measured 0 today; the live cross-moiety case is the 13 above.

**Databases.** `drugref_synonyms` carries the shipped measurement; **never patch it**. Branch test DB:
`drugref_test_mesh`.

## The SPL split (#216, #218, 2026-11-14) — no migration, suite 3316 → 3321

**What it is.** Rule 4 for the three SPL modules that sat at the cap, so #228 / #229 / #215 have room. Every moved
block is a verified verbatim move (`diff` against `HEAD`, renames aside):

- `ingest/spl_advice.py` 499 → 351: the scope finding (`_MARKER`, `_BOUNDARY`, `_ABBREV`, `_XREF_END`, `_BULLET`,
  `_CELL_LABEL`, the sentence/heading-block/PLR-row functions) moved to **`ingest/spl_advice_scope.py`** (173).
  `block_from`, `row_block`, `span_from` lost their underscore there (`spl_advice` imports them); the two masks
  `_NEG_CONTRA` / `_NOT_ADVICE` stayed with the phrase rules. `sentence_span` and
  `span_crosses_sentence_boundary` now live in the scope module (callers repointed, no re-export).
- `ingest/spl_run.py` 500 → 436: the pure row builders moved to **`ingest/spl_rows.py`** (76) as `subject_rows` /
  `evidence_for_wording`. The writers (`_write_evidence`, `WORDING_CHUNK`) stayed: the orchestrator remains the
  only writer.
- `spl_evidence.py` 500 → 440: db/057's census (`RUN_CENSUS_TABLE`, `write_run_census`, `RunCensus`,
  `recent_run_census`) moved to **`spl_census.py`** (71); `cli_status` and `test_spl_run_census` repointed. #215 and
  #229 both widen the census, so it is the half that will grow.

**The cache (#216).** `read_advice(..., index=)` takes `spl_advice_scope.scope_index(text)` (markers + sentence
starts); `spl_class_evidence._rows_and_drops` computes it at a wording's first mention and reuses it. Measured on
the 2026-08 openFDA corpus (27,406 wordings, 326,165 class mentions, class vocabulary from `drugref_synonyms`),
the class pass's match-and-read loop went **237.4 s → 75.9 s**, readings identical. That is a loop timing on this
machine, not a re-run ingest; no ingest was re-run (nothing the ingest stores changed). Test:
`test_216_the_scope_index_is_computed_once_per_wording`.

**#218.** A `_NEG_CONTRA` mask is skipped when its span overlaps a match of another (non-contraindicated) strength
rule ("Do not use Contraindicated", "should not exceed Contraindicated": the "not" belongs to that phrase), R24's
rule. Measured: `main`'s reader and this branch's agree on **all 326,165** class mentions of the 2026-08
corpus (0 differ), so SPL run 17's figures still describe the code; the fix closes a latent path only.
Test: `test_218_a_strength_phrase_ending_in_the_word_after_not_is_never_masked`.

**Traps.**
- `test_module_size_cap` is parametrised per module, so each new file adds a test: +3 of this round's +5.
- A full run collided once with another session's pytest (#153's `UndefinedTable` / `DeadlockDetected` pattern,
  failures moving between runs); a clean re-run was green. Use a per-branch test DB (`drugref_test_split` here).

## The SPL census widening (#215, #228, #229, 2026-11-14) — `db/072`, suite 3321 → 3358

**What it is.** Two groups of SPL counts that were only ever printed are now stored per run in `spl_run_census`,
and the run's `source_checksum` covers every input that can move the pairs.

- **`db/072`** adds 11 nullable `bigint` columns to `spl_run_census` (never edit db/057): #215's four class-pass
  drops (`class_spans_dropped_at_a_boundary`, `class_spans_dropped_on_a_non_drug_head`,
  `class_keys_shadowed_by_moieties`, `class_keys_shadowed_by_official_names`) and #229's seven
  `official_names_*` adoption counts (`OfficialNameCounts`). **NULL means "not measured"**: every row from
  before db/072, and the official-name group (with `class_keys_shadowed_by_official_names`) of a run given no
  UNII_Names file. Two `num_nulls` CHECKs keep each group whole, and **the CHECK groups are 3 + 8, not 4 + 7**:
  `spl_run_census_class_drops_together` covers the three drops that always run, and
  `spl_run_census_official_names_together` the seven adoption counts plus R19/P1's drop, which runs only with a
  UNII_Names file. Each column has its own `>= 0`.
- **Column names equal `SplSummary` field names.** `spl_census.CENSUS_COLUMNS` is the one list;
  `write_run_census(conn, ingest_run_id=, summary=)` reads each column off the summary by that name, so 16
  same-typed counts cannot be swapped by position. `SplSummary` gained the seven `official_names_*` fields
  (`int | None`, filled by `OfficialNameCounts.summary_fields()`), and its logged line now says what was adopted
  even when `progress` is None (#229's failure).
- **#228.** `spl_run.checksummed_inputs` lists what the digest covers: both corpora and the UNII_Names file
  (sorted by name, as before), then the two shipped lists `spl_suppression_terms.txt` and
  `spl_official_name_exclusions.txt`. Every SPL run from now on hashes differently from the runs before it, even
  on the same corpora; that is intended, and no code in `src/` compares checksums across runs (the
  `loaded_release` view publishes them, and `tools/pregnancy_lactation_spike.py` reads one).

**#235 (FIXED, PR #237, suite 3358 → 3362).** `drugref status`'s census block (#199) prints db/072's counts on
two more lines per run (`class pass dropped: ...`, `official names: ...`), absolute only; None prints `not
measured`, and a group with nothing measured prints that once. `RunCensus` now carries every `CENSUS_COLUMNS`
field (db/072's as `int | None`), and `recent_run_census` builds its SELECT list and the field names from that
one tuple, so RunCensus's field order is free. **The block's guard now names db/072**, not db/057: on a
db/057–071 database the reader fails one column short, and a guard naming db/057 (recorded applied) would have
said "NOT a missing migration". So a pre-072 database's status now stops at this block with "run `drugref
migrate`" instead of printing db/057's five. Tests +4 (pre-072 row reads back None; the two print lines with
distinct values; `not measured` per count and per group, beside measured zeros; every db/072 column printed);
the reader-mapping test now uses all 16 distinct values. Test DB: `drugref_test_status235`. No ingest was re-run: no stored figure moved, and the 2026-08 figures
for these counts are still the printed ones in SPL run 17's record.

**Tests (+10).** `test_spl_run_census.py` +9 (end-to-end store unswapped, NULL without a names file, four CHECK
cases, the accepting case, checksum inputs, two UNII_Names releases → two checksums); `test_spl_run.py` +1 (the
summary line's official-name clause). Test DB this round: `drugref_test_census`.

**Pre-merge review (PR #236), +27.** NULL is now decided where each count is MADE, not patched in the
writer: `ClassKeyCounts.summary_fields()` returns None for R19/P1's drop when no UNII_Names file was given, so the returned
`SplSummary` and its log line agree with the stored row (the line used to print "0 class keys dropped as UNII
official names ... no UNII official names checked"). `write_run_census` passes values through unchanged, so
db/072's group CHECK, not a silent override, refuses a half-measured row. The 11 db/072 fields of `SplSummary`
(and `EvidenceCounts`' two drops) have **no defaults**, so a forgotten count is a `TypeError`, not a stored 0;
`SplSummary.__post_init__` refuses a half-measured official-name group (`spl_checks.OFFICIAL_NAME_COUNTS`)
before the census INSERT. New tests: `summary_fields()` with distinct values (both classes), the writer storing
16 distinct values, `CENSUS_COLUMNS` = the table's columns, a `>= 0` case for every db/072 column. db/072 gained
column comments for its other eight columns (it had reached only the test DBs).

## The worklist priority rank (#217, 2026-11-14) — `db/073`, suite 3362 → 3365

**What it is.** Design §6.4 asks for the unconfirmed label class-statement worklist "ordered strongest level
first". `question_worklist` (db/008) sorted within a gap kind by `question_uuid`, a hash, so run 17's 4,628
questions of kind 20 came in an order unrelated to strength.

- **`db/073`** adds `open_question.priority_rank` (nullable `integer`, `> 0`) and re-creates `question_worklist`
  with the column appended and `ORDER BY cheapest_unchecked_rank NULLS LAST, gap_kind, priority_rank NULLS
  LAST, question_uuid`. **The rank orders questions within one kind, never across kinds** (its meaning is the
  kind's own); NULL means the kind declares none.
- **It is derived, like `question_text`.** A gap spec may carry an optional `rank_sql`;
  `register_from_gaps` selects it beside `key_sql`/`text_sql` (`NULL::integer` when absent) and refreshes it on
  every upsert. Only `unconfirmed_label_class_statement` sets one: `spl_advice_level.strength_rank` of the
  row's `strongest_level` (1 = contraindicated … 4 = monitor; the view admits only strength levels, so never
  NULL). **Why on the table and not in the view:** the view would have to parse `gap_key` back into a moiety and
  a class, spelling the frozen key format a second time in SQL, and re-run the `spl_class_statement` aggregate
  on every worklist read.
- **Not done here.** No listing surface reads the worklist yet (the reviewer GUI queue covers only
  interaction/condition kinds, and no CLI lists questions), so a consumer must restate the ORDER BY, as db/008
  already requires. Curators still should not work this kind until #204 is decided. No ingest was re-run and no
  named database migrated: existing rows read NULL until their next ingest re-derives the register.

**Tests (+3).** `test_label_class_worklist.py` +2 (contraindicated listed before monitor with ranks 1 and 4; a
re-derivation refreshes the rank); `test_question_ids.py` +1 (only kind 20 declares `rank_sql`). Test DB:
`drugref_test_worklist217`.

## The FDA-CYP official-names round (#226, 2026-11-14) — no migration, measured on `drugref_fdacyp226`, suite 3365 → 3368

**What it is.** #226 asked whether the other name-resolving ingests miss US label spellings, as the SPL drug pass
did before #213, and whether `gate.py`'s 5-row crosswalk could use UNII official names instead.

- **onchigh: no gap.** `onchigh_resolve._resolve_subject` resolves a subject by its live **UNII** claim and an
  object by MED-RT NUI. The file's name is only a review aid, checked for equality, so a spelling cannot drop
  an entry; a mismatch raises.
- **FDA-CYP: fixed.** It resolved by `lower(display_name)` only. `fda_cyp_run` now folds
  `classes.moieties_by_official_name` (the stored `moiety_official_name`, i.e. `spl_official_names.for_run`'s
  set) into the same index (`fda_cyp_disposition._fold_by_lower(*indexes)`). A moiety is listed once per key,
  so a stale snapshot repeating a display name cannot fake an ambiguity. Ambiguity is still unresolved, as
  before.
- **The gate: official names cannot replace it.** The crosswalk maps the UNII PT (a US name) to the INN; official names
  give US spellings, the opposite direction. Measuring the real replacement, UNII_Names `NAME [INN]` rows, found that
  the crosswalk is **not closed**: **625 moieties store a USAN, hydrate-form or radionuclide-notation name as their
  `INN` claim** (416 are USAN spellings: acyclovir, cyclosporine, benztropine, calcipotriene). Filed **#239** for an
  owner design call; the gate's docstring says so. The issue defines the measurement (an INN is a `Name` row ending
  ` [INN]`).

**Figures.** `drugref_fdacyp226` = `createdb -T drugref_names`, migrated to `db/073`, one `ingest fda-cyp`
(`downloads/FDA/fda_cyp_2026-05-29.html`, release 2026-05-29T14:00). `unresolved_substance` **16 cells / 8
substances → 6 / 6**; `member` 348 → 356 cells; `withheld_qualified` 33 → 35. Rifampin (7 member cells, 1 withheld)
→ rifampicin; glyburide → glibenclamide. The remaining 6 are not name-fixable: oral contraceptives, oseltamivir
carboxylate, peginterferon alpha-2a, R-/S-venlafaxine and S-mephenytoin (#128).

**Trap.** **Run `ingest moiety-names` before `ingest fda-cyp`.** On an empty `moiety_official_name`, FDA-CYP falls
back to display names alone. That was silent until #243; it is now refused unless `--allow-resolution-drop` is
passed (§ "The FDA-CYP official-names guard"). FDA-CYP is not a chain step.

**Tests (+2).** `test_fda_cyp_run.py`: a stored official name resolves rifampin; the fold lists a moiety once
when two indexes name it. Test DB: `drugref_test_fdacyp226`.

## The FDA-CYP pinned-headings round (#134, 2026-11-14) — `db/074`, measured on `drugref_role134`, suite 3368 → 3375

**What it is.** `fda_cyp._column_headings` checked only how many headings there were. The heading text keyed every
withheld question's immortal `question_uuid` (through the gap view's middle key segment), so an FDA rewording would
silently retire and re-mint them. `ROLE_COLUMNS` maps positions; a real reorder (cells moving with their headings)
was already caught by `parse_cell`'s per-cell role/potency cross-check (PR #241 review: all 90 position pairs raise
on the fixture), but a heading-only swap or a column whose cells are all empty was caught by nothing. The tests
`test_two_swapped_role_headings_raise` and `test_a_reworded_heading_keeps_every_question_uuid` showed both before the
fix.

**Half 1: the pin.** `fda_cyp_cell.ROLE_COLUMN_HEADINGS` pins the ten role headings as read from the 2026-05-29
release, beside `ROLE_COLUMNS`. `_column_headings` raises `FdaCypParseError` on any mismatch and names the column.
The substance column (index 0) is not pinned because its heading keys nothing. **A legitimate FDA rewording is now a
deliberate edit of that dict.**

**Half 2: the key (owner decision: "question IDs should be functionally immutable").** The withheld-cell gap_key's
middle segment is now a **frozen label per role** (`fda_cyp_cell.ROLE_QUESTION_KEYS`, keyed by `(system, role,
potency)`), not FDA's printed heading. **The labels are byte-identical to the 2026-05-29 headings, so no existing
question_uuid changed.** A plain `CYP:inhibitor:strong` key would have re-minted all 35 withheld questions once. The
two dicts read alike today; after an FDA rewording only `ROLE_COLUMN_HEADINGS` changes. **Never edit
`ROLE_QUESTION_KEYS`**: `tests/test_fda_cyp_question_keys.py` holds a golden copy. `gap_sources_interactions`
generates the key's SQL `CASE` from the dict (one home), with no ELSE, so an unmapped role leaves `gap_key` NULL and
the ingest aborts (in `ids.mint_question_uuid`, before any INSERT). **`db/074`** regroups the view's withheld half
on the role tuple (db/043's rule: group on what the key carries), makes `column_heading` evidence via `max()`, and
appends `system`, `role` and `potency`. `column_heading` still appears in the question TEXT.

**Measured.** `drugref_role134` = `createdb -T drugref_fdacyp226`, migrated to `db/074`, one `ingest fda-cyp`
(`downloads/FDA/fda_cyp_2026-05-29.html`): **all 55 current `fda_cyp_unadjudicated` questions are identical (gap_key
and question_uuid)** before and after; 35 are withheld cells. Parse still yields 419 tuples.

**Tests (+7).** `test_fda_cyp_parser.py` +3: the pin covers exactly the role columns; a reworded heading raises; two
swapped headings raise. `test_fda_cyp_question_keys.py` +4 (new): the labels are frozen; every role has one; the
generated `CASE` runs in Postgres over all ten role tuples plus the subject half's all-NULL row (the fixture reaches
only four arms); a stored heading rewording keeps every withheld question_uuid, and the four fixture gap_keys equal a
golden literal set in the pre-db/074 format. The two `test_fda_cyp_run.py` joins that restated the old key format by
hand now evaluate the registry's own `key_sql` (`_KEYED_GAP_VIEW`). Test DB: `drugref_test_heading134`.

## The FDA-CYP resolution round (#132, #135, 2026-11-14) — `db/075`–`db/076`, measured on `drugref_ambig132`, suite 3375 → 3389

**#132: several claimants is `ambiguous_substance`.** Zero candidates and two or more both collapsed to
`unresolved_substance`, whose question text says no name matches: false for the ambiguous case (#122's shape). The
sixth disposition is decided in `fda_cyp_disposition._classify`, which now takes the candidate list rather than a
pre-collapsed `single`. Order: `non_drug_entity` → `combination_regimen` → `ambiguous_substance` →
`unresolved_substance` → `withheld_qualified` → `member`. **`db/075`** widens the CHECK, adds
`fda_cyp_assertion.candidate_moiety_uuids` (the claimants, set only for this disposition) and appends it to the gap
view; the question says how many moieties share the name and lists their UUIDs. **The question_uuid does not move:**
the gap_key omits the disposition, and both are decided from the name alone. While here, the `unresolved_substance`
text now says "display name or UNII official name" (#226 made resolution read both).

**#135: the resolution floor.** Classification moved ahead of `provenance.open_run` (step 1b), so a refusal leaves
no run row, like the shrink guard. `FdaCypResolutionError` (a RuntimeError: one line, exit 2) fires when this run's
**resolved share** of tuples is under `MIN_RETAINED_FRACTION` (half) of the stored run's share; "resolved" is exactly
what `resolved_moiety_uuid` stores. A share, not a count, so a genuine FDA shrink does not trip it; the shrink guard
already watches the row count. A first run (nothing resolved) is never blocked. `--allow-resolution-drop`
authorises it. **Consequence:** the 2-row truncated page in `test_a_deliberate_shrink_can_be_authorised_explicitly`
resolves nothing, so that test now passes both flags.

**Measured.** `drugref_ambig132` = `createdb -T drugref_role134`, migrated to `db/075`, one `ingest fda-cyp`
(release 2026-05-29T14:00): **0 ambiguous names on the real page** (as the issue predicted); all 55 current questions
keep gap_key and question_uuid; exactly 6 texts changed (the `unresolved_substance` ones). Resolved share 393 / 419
(356 members + 35 withheld + 2 resolving non-drugs), so the floor trips below about 47%. The collapse itself was not
reproduced on real data (it needs a broken registry); the tests do it by emptying the display-name index.

**Tests (+7)**, in the new `tests/test_fda_cyp_resolution.py` (`test_fda_cyp_run.py` is 1,400 lines): `_classify`'s
zero/one/several split; an ambiguous row stores its claimants and its question is honest; the unresolved text; the
floor refuses with no run row and the stored projection untouched; the override; a first run is never blocked; the
CLI threads the flag. Test DB: `drugref_test_floor135`.

**PR #242 review (+7 tests, `db/076`).** Every refusal decided from the parse and the index now fires before
`open_run`: the unknown-disposition guard and the member-without-moiety guard moved into step 1b with the floor,
and the two pre-run registry reads got their own rollback-and-log (they sat outside the writer's `try`, so a
missing table left an aborted transaction naming no feed). **`db/076`** puts db/075's claimant rule in the
database (`candidate_moiety_uuids` is non-NULL with 2+ entries iff `ambiguous_substance`), so the question CASE
dropped its `'Several' … '(unrecorded)'` COALESCEs, and it replaces the view comment db/075's `CREATE OR REPLACE`
left stale. The schema test now also asserts the CHECK equals `DISPOSITIONS`. New tests pin the floor's
arithmetic: an authorised shrink that keeps the share passes it, and a one-moiety drop does not trip it. **Not
fixed, lodged as #243:** a registry rebuilt without `ingest moiety-names` costs about 10 of 393 resolved cells,
far above the floor, so that documented trap is still silent.

## The FDA-CYP official-names guard (#243, 2026-11-15) — no migration, measured on `drugref_names243`, suite 3389 → 3391

**The trap was a FIRST ingest, not a re-ingest.** Only `ingest moiety-names` writes `moiety_official_name`, so
"a registry rebuilt without `ingest moiety-names`" means a fresh database (or a re-ingest whose stored baseline
lacked it too), and there the #135 floor has no baseline that could show the loss. So the guard is absolute:
`ingest_fda_cyp` step 1a' raises `FdaCypResolutionError` (one line, exit 2) when the official-name index is empty,
before any run row. That includes an EMPTY registry (no `ingest unii`, wrong DSN): the floor cannot catch that on
a first ingest either (PR #247 review), so the message names `ingest unii` as well as `ingest moiety-names`.
`--allow-resolution-drop` overrides it (same family: "this run resolves less than it should"), and either waiver,
#243's or #135's, is now logged as a warning naming what it waived. The issue's options 2 and 3 (report the count;
compare official-name-only resolutions) were not built: the refusal makes them moot.

**Test registries opt in by being complete.** `tests/test_fda_cyp_run.py::_registry` now also seeds one official
name (`AMFEBUTAMONE` for bupropion: differs from the display name, absent from the fixture page), so no test needs
the override.

**Measured.** `drugref_names243` = `createdb -T drugref_ambig132`: a plain re-ingest passes (393 / 419 resolved,
356 members); after `TRUNCATE moiety_official_name` the ingest exits 2 with no run row; with the override it
resolves 383 / 419 (348 members, 16 unresolved tuples: rifampin and glyburide join the six known residue names).

**Tests (+2)** in `test_fda_cyp_resolution.py`: the refusal leaves no run row; the override ingests. Test DB:
`drugref_test_names243`.

## The class-hygiene round (#214, 2026-11-15) — `db/077`, measured on `drugref_hygiene214`, suite 3391 → 3396

**Measured first, ruled by the owner, then built.** Candidates were measured on SPL run 17 (`drugref_classmentions`)
from per-span context dumped from the openFDA corpus (scratch scripts, not committed; the DB keeps no prose). The
owner ruled all four rules below in, with `Antacid [PE]` kept. All act in the class pass only; the drug pass and
drug × drug pairs are untouched (30,624 / 27,194, unchanged).

- **MED-RT PE axis excluded** (`spl_class_vocab.is_matchable`), bar `KEPT_PE_CLASSES = {"Antacid [PE]"}`. PE names
  are effects. 9,441 run-17 rows: all 7,553 `Antacid [PE]` spans also carry MeSH `Antacids`; the other 1,888 were
  effect phrases ("recovery from neuromuscular blockade", "resulted in significantly decreased blood pressure";
  27/27 in two seeded samples), 149 of them read `contraindicated`. Antacid is kept because 3 of its 6 members
  (algeldrate, aluminum carbonate, aluminum hydroxide sulfate) are not MeSH `Antacids` members.
- **`Electrolyte [EPC]` and `Ophthalmic Solutions` (MeSH PA) added to `EXCLUDED_CLASSES`.** Electrolyte is EMPTY
  (its 110 statements reached no drug); its 2,349 spans are physiology. Ophthalmic Solutions' 494 spans are product
  names ("timolol maleate ophthalmic solution"). A MeSH D26-tree rule was measured and rejected: D26 also holds
  `Contraceptives, Oral, Combined`.
- **A class span after `non-` / `non ` is dropped and counted** (`spl_class_evidence.preceded_by_non`, after the
  boundary and head checks): those words name the COMPLEMENT group ("non-depolarizing neuromuscular blockers" are
  not succinylcholine). Wrong-class attachments, not safe-direction over-reads. **#245** tracks turning them into
  complement-group statements (owner: important information, needs transforming).
- **`db/077`** adds `spl_run_census.class_spans_dropped_after_non` (NULL before it); `SplSummary`, `status` and the
  ingest line carry it. `tools/spl_class_census`'s matchable-class SQL derives the PE filter from `KEPT_PE_CLASSES`.
- **`MEASURED_CLASS_FLOOR` restated 304,682 → 299,374** (the first full re-ingest refused on the old floor, as
  designed: no rows lost).

**Measured** (`drugref_hygiene214` = `createdb -T drugref_ambig132`, `db/077`, SPL run 19, release tag
`hygiene214`; baseline run 12): rows 304,682 → 299,374, spans 227,990 → 222,683; statements 14,135 → 13,875
(contraindicated 943 → 939, avoid 979 → 968, monitor 964 → 936, adjust_dose 1,742 → 1,722);
`unconfirmed_label_class_statement` worklist 4,628 → 4,565. Drops stored: 64 at a boundary, 14,011 on a head word
(was 14,098: some head drops were on now-excluded classes), 578 after `non-`. Predicted 5,309 fewer rows, measured
5,308: one span an excluded key used to win now matches another class.

**Not built (measured, no clean mechanical rule): #246.** A class word continuing into a differently spelled longer
class ("bile acid sequestering agents" → `Bile Acid [EPC]`; "catecholamine-depleting drugs", 1,352 spans →
`Catecholamine [EPC]`). Both candidate rules also dropped real "macrolide antibiotics" mentions. **`Enzyme Inducers
[MoA]`** stays reported, not excluded: real mentions of a class with no members (38 empty classes carry statements).
**Left on #214:** "drugs with anticholinergic effects" (R19/P2 drops it; a with/having exemption, ~1,343 spans in
R19's estimate) and "consider alternative therapy" as an avoid phrasing. Both move figures: owner call.

**Tests (+5):** PE and named exclusions (`test_spl_class_vocab.py`); `preceded_by_non` and the counted drop
(`test_spl_class_evidence.py`); the forgotten-count and negative-CHECK parametrisations gained the new column.
Test DB: `drugref_test_hygiene214`.

## The class-exclusion census (#248, #249, 2026-11-15) — `db/078`, checked on `drugref_excl248`, suite 3397 → 3406

**Both are PR #247 review follow-ups. No figure moves.**

- **#248:** `EXCLUDED_CLASSES` and `KEPT_PE_CLASSES` are keyed by exact class name. If a release renames one of those
  classes, its entry matches nothing and nothing says so. `spl_class_vocab.unused_exclusions` (pure) names the
  entries that no `substance_class` row carries. `class_vocabulary_for_run` stores the result on
  `ClassKeyCounts.exclusions_unused`, the ingest's registry line prints a WARNING when it is non-empty, and
  `SplSummary.class_exclusions_unused` (no default) carries it into the census and `drugref status`. This is the
  twin of `official_name_exclusions_unused`. It counts and warns but does not refuse: a small test fixture
  carries none of the four classes, so a refusal would fire on almost every test ingest.
- **#249:** `db/078` adds the column and **`spl_run_census_class_group_whole`**, a `num_nulls(...) IN (0, 5)` over
  db/072's three class drops, db/077's `non-` drop and the new column. **It is `NOT VALID` on purpose.** The rows
  on disk are honest "not measured" history and would fail it: on `drugref_excl248`, run 19 (boundary 64,
  `non-` 578, written before `db/078`) fails `VALIDATE`. Every INSERT from `db/078` on is checked. **Never `VALIDATE
  CONSTRAINT` it.** db/043 refused `NOT VALID` for a different case (wrong rows tolerated). The name sorts after
  db/072's `class_drops_together`, and Postgres evaluates CHECKs by name, so the tests that name the refusing
  constraint still name db/072's.
- **The `status` guard now names `db/078`** (it names the newest migration the census reader selects).

**Checked** (`drugref_excl248` = `createdb -T drugref_hygiene214`, migrated to `db/078`; no ingest): the migration
applies over runs 11, 12 and 19, and `unused_exclusions` on the live registry is `()`, so today's count is 0. **Not
run:** a real SPL ingest storing the count. The end-to-end census test stores it from a fixture.

**Tests (+9):** `unused_exclusions` (`test_spl_class_vocab.py`); the run's count and WARNING
(`test_spl_class_evidence.py`); db/078's group CHECK (each half-measured shape), the new column's floor, and the
`NOT VALID` carve-out for both pre-db/078 row shapes, db/072-076's and db/077's (`test_spl_run_census.py`; since
#251 in `test_spl_run_census_groups.py`); the forgotten-count parametrisation and the WARNING reaching `progress`
(`test_spl_run.py`). Test DB: `drugref_test_excl248`. PR #250's review corrected db/078's header (it named the wrong
era of rows) before merge; the three local databases holding db/078 had its ledger checksum re-recorded, as no other
database ever applied it.

## The decision audit (#258, 2026-11-16) — `db/080`–`db/082`, tested on `drugref_test` only, suite 3436 → 3548 (#258; db/082 in #269)

**Owner ruling (2026-11-16, on #258): drugref must be able to show what information was available when a decision
was made.** Spec: [decision audit](superpowers/specs/2026-11-16-drugref-decision-audit-design.md) (and its dated
review amendments at the end); plan: `docs/superpowers/plans/2026-11-16-drugref-decision-audit.md`; living record:
`docs-site/docs/decisions/release-tag-as-the-audit-anchor.md`. The anchor is a **release tag**, not a migration id
(two nodes at one migration can hold different data). Chosen: an upstream-file archive (A) plus a per-ruling reach
snapshot (C); in-database membership history (B) was set aside, with diff-based tracking as the owner's fallback if
disk becomes a problem (**#260**).

**What shipped.**

- **`db/080` `curated_class_interaction_reach`** (insert-only, `forbid_any_rewrite`): one row per class ruling ×
  side × drug, `captured` = `at_ruling` | `backfill_db080`. `class_ruling_reach.snapshot_reach` writes it beside the
  ruling (called from `record_class_interaction_judgement`); a correction snapshots again under its own id and the
  superseded version keeps its rows. The orphan banner (`class_grain_read.class_rules_reaching`) now returns a rule
  when an asked drug is in its reach now **or was when ruled** (any version of the same natural key), so #258's
  under-warning is closed and the `shortcut:` comment is gone.
- **`db/082` `curated_class_interaction_snapshot`** (#266, 2026-11-17; insert-only): one row per SNAPSHOTTED
  ruling, written by `snapshot_reach` beside the reach rows. A side with no reach rows takes the marker's
  `captured`, so `drugref audit class-ruling` prints "snapshot taken: this side reached no one then" ("… when
  db/080 rebuilt it" for a backfilled ruling) instead of the old `captured: none`; `none` now means "never
  snapshotted" (superseded before db/080, or written by raw SQL), bar the gap below. The migration backfills a marker for every ruling with reach rows (backfill wins on a mixed ruling).
  **Gap, by design:** a ruling whose class was empty, whether live when db/080's backfill ran or written between
  db/080 and db/082, gets no marker and reads "never recorded"; no named database carries db/080, so none exists. The marker is in the curated export, so a
  replay (#259) keeps it, which a timestamp rule (`reviewed_at` vs db/080's `applied_at`) would not: replayed rulings
  keep their old `reviewed_at`. Owner chose the marker over the timestamp rule.
- **`db/081` `release_build`** (insert-only sidecar to the immutable `release_manifest`: `git_commit`,
  `ledger_head`, `run_ids`) and the view **`current_release`** (one row or none: the latest release plus its drift
  reasons — `re-ingested`, `re-curated`, `expansion policy changed`, `newer migration`, or `no build record
  (published before db/081)`). A source the release did not carry (a node's PBS run, when the publishing database
  never ingested PBS) is local data, not drift; a source it did carry reads `re-ingested`, PBS included (#265).
- **`archive.py`** — the content-addressed archive under **`DRUGREF_ARCHIVE`** (`blobs/sha256/<aa>/<hex>`,
  `runs/<source_checksum>.json`, `releases/<tag>.json`, `releases/<tag>.curated.json`). Every ingest orchestrator
  calls it through `ingest/checksum.archived_checksum`; unset means no archive I/O at all.
- **`release_archive.py`** — `publish_archived` wraps `releases.publish` (untouched): writes the `release_build`
  row and, with the archive set, the release record (runs, `git_commit`, `ledger_head`, and since #259 the
  `manifest` entries) and the curated export (every curated row, superseded included, every
  `class_expansion_policy` row, every reach row and every `db/082` snapshot marker).
- **`release_state.py`** — `current_release`, `release_line`, `release_header`. **`drugref interactions` and
  `drugref status` print the release line FIRST** (`drugref release: <tag>` / `... (DRIFTED since publication:
  ...)` / `none published` / `unknown (database predates db/081)`); it never changes an exit code.
- **`cli_audit.py`** — **`drugref audit class-ruling <id>`** (per side: reach then vs now, added / removed, the
  ingest runs loaded at `reviewed_at`; exit 2 for an unknown id), **`drugref audit archive [--release TAG]`**
  (re-hashes every blob a release needs and checks the curated export; 0 complete, 1 problems, 2 nothing to check)
  and **`drugref audit replay --release TAG`** (`release_replay.py`; 0 reproduced, 1 not reproduced, 2 refused, 3
  failed part-way: § "The release replay").
- **`drugref publish`** refuses (exit 1, naming each problem) when the archive is set and any finished run's
  record or blob is missing or the wrong size, when a release file for the tag already exists, or when the tag is
  path-like; it **warns** when the archive is unset ("NOT reconstructable") and when the recorded code version is
  `unknown` or `-dirty`.

**Traps.**

- **A `backfill_db080` reach row is membership AT MIGRATION TIME, not at ruling time.** A ruling recorded before
  `db/080` got its snapshot from `class_rule_member` as it stood when the migration ran, so a drug that had already
  left its class before `db/080` is still not bannered for it. No such rulings exist on any known database today;
  `drugref audit class-ruling` prints a note on a backfilled side.
- **`DRUGREF_ARCHIVE` unset → releases are NOT reconstructable**, and publish says so. **It must be an absolute
  path** (`archive_root` raises `ValueError` on a relative one; today that surfaces as a traceback, parked).
- **A release record lists EVERY finished `ingest_run`**, not only `loaded_release` (the registry accumulates across
  runs), **so publish refuses on any run ingested before the archive was set.** No backfill exists (a run's
  combined checksum cannot be turned back into a file list). Production must be built from nothing with the archive
  set; today's named databases can only publish unarchived (with the warning).
- **Archive files get the umask's mode** (`atomic_write` `fchmod`s mkstemp's `0600` away before writing), so a second
  account can read them; `drugref audit archive` turns any `OSError` into `drugref: <path>: <reason>`, **exit 2**
  ("could not check", not "problems found"). **#261, fixed 2026-11-17.** Never ask `is_file()` / `exists()` first:
  for an unsearchable directory they raise on Python 3.12 (local) but return False on 3.14 (CI), so read and map
  `FileNotFoundError` to "missing", or use **`archive.stat_or_none`** (None only for ENOENT / ENOTDIR; every other
  `OSError` propagates). **#268, fixed 2026-11-17:** `archive._check` (shared by publish and the audit) now does
  exactly that, so an unreadable run reads "could not check" on both versions, and **publish refuses an unreadable
  archive** with one `ArchiveIncomplete` line (`cannot read the archive: <path>: <reason>`, exit 1) instead of a
  traceback (3.12) or a "re-ingest" refusal for bytes that are there (3.14). A directory where a record or blob
  should be still reads "missing". **Test on 3.14 too**: `UV_PROJECT_ENVIRONMENT=<scratch venv> uv run --python
  3.14 pytest ...` in ONE command (a bare `uv run --python 3.14` rebuilds the project's own `.venv` on 3.14).
  Not handled: a `releases/` dir that is searchable but not writable still fails publish's write with a traceback
  (after the SAVEPOINT rolled back). Runs are verified one
  at a time, so an unreadable file skips only its own run and a problem found elsewhere still wins (exit 1); an
  unreadable curated export is exit 2 like any other unreadable file.
- **Release files are written no-clobber** (`atomic_write(..., overwrite=False)` ends in `os.link`, which needs a
  filesystem with hard links: FAT / some SMB mounts make publish fail loudly). The exists-check stays as the
  friendly early refusal; the link is the guard. On the same database the race was already serialized (the second
  publish's `release_manifest` INSERT waits on the first's uncommitted UNIQUE row, then fails before writing a
  file); the real exposure was **two databases sharing one archive root**, or a failed commit after the files were
  written. **Publish's DB writes run in a SAVEPOINT**, so a late refusal undoes them: `ArchiveIncomplete` escapes
  `_write` without a rollback and `with db.connect` would otherwise COMMIT. **#262, fixed 2026-11-17.** If the
  curated export fails after the release record was linked, publish removes that record (its own, just created),
  so no record outlives its rolled-back rows. A file with no `release_manifest` row may be ANOTHER database's real
  release, so the refusal no longer presents removal as the fix.
- **A wrong-size blob is repaired on re-ingest** by hash-verified bytes of its own name (spec amendment); a
  same-size blob with wrong content is not, but `drugref audit archive` reports it.
- **PBS:** on a database that ingested PBS with the archive set, the archive holds the encumbered PBS file and the
  release record lists the PBS run. Fine while node-local; decide before archives are shared: **#263** (under #25).
  `ingest_pbs` with a caller-supplied `source_checksum` now raises when the archive is set (the CLI never passes one).
- `tests/conftest.py` clears `DRUGREF_ARCHIVE` for every test (autouse), so a test can never write a real archive.

**Filed:** **#259** (release replay: rebuild a release into a fresh database from the archive — the spec's
non-goal; **built 2026-11-18**, § "The release replay"), **#260** (diff-based membership tracking if archive disk
grows), **#261**, **#262**, **#263**, **#265**, **#266** (fixed by `db/082`), **#268** (fixed). **#256**
got a comment: `drugref audit class-ruling` now lists added / removed members, the data its report needs.

**Tests (+99):** `test_class_ruling_reach.py`, `test_class_ruling_audit.py`, `test_archive.py`,
`test_archive_orchestrators.py`, `test_release_state.py`, `test_release_archive.py`, `test_release_header.py`,
`test_cli_audit_archive.py`, plus additions to `test_cli_interactions_orphans.py`, `test_cli_signing.py`,
`test_pbs_run.py`, `test_expansion_policy.py` and `test_db.py`. **Not run:** an archived ingest of the real
releases, or a publish on a named database; no named database carries `db/080`–`db/082` yet.

## The release replay (#259, 2026-11-18) — no migration, suite 3576 → 3611

**`drugref --dsn <empty db> audit replay --release TAG [--allow-code-mismatch]`** rebuilds a published release
from `DRUGREF_ARCHIVE` alone (`release_replay.py`; CLI in `cli_audit.py`). Exit **0** reproduced; **1** replayed
but not reproduced: differences (each printed), or none found but a check it could not make (other code allowed, a
record without `manifest`), printed as "NOT verified"; **2** refused with nothing written (or the archive env unset
/ a path-like tag); **3** failed part-way (`ReplayFailed`, any exception once migration began, an orchestrator's
own `ValueError` included): the target is half-built, drop it.

**What it does.** (1) Refuses before writing when: the release record or curated export is missing or malformed
(a run or row timestamp included); the archive fails `verify_runs`' re-hash; the target has a
migration ledger (only a freshly created database is accepted, so a production DSN typed by mistake is refused); a
run's `writer` has no adapter (`curation`, `unattributed`); a run's input files share a name; this checkout's
migrations do not end at the release's `ledger_head`; or the running code is not the release's `git_commit`
(owner's pick, 2026-11-18: refuse; `--allow-code-mismatch` turns it into a warning; a `-dirty` / `unknown` record
can never match). (2) Migrates. (3) Replays **every** run in the release record in order: its blobs are symlinked
under their original names into a temp dir (parsers read names: `.gz`, openFDA's partition glob) and
`release_replay.ADAPTERS[writer]` calls the orchestrator with the record's `upstream_release`; each run must
re-derive its recorded `source_checksum`. (4) Loads the curated export **interleaved by time**
(`release_replay.schedule`): a row goes in before the first run that FINISHED after its `reviewed_at`. Rows go in
verbatim (`OVERRIDING SYSTEM VALUE`, generated columns skipped), supersession pointers are repeated by id
(`overlay.point_rows`: the overlay contract keeps every `SET superseded_by` in `overlay.py`), identity sequences
are moved past the loaded ids. (5) Reports as differences: a class ruling whose ruling-time reach (`at_ruling`
marker) differs from what the replayed `class_rule_member` gives the moment the ruling loads, and live curated
digests that differ from the release's manifest entries.

**Publish now writes more** (`release_archive.publish_archived`): the release record carries `manifest` (every
signed entry: kind, natural key, context, digest hex), since the archive held no copy of the manifest before. A
record without `manifest` replays with a warning, so it exits 1 "NOT verified", never 0.

**Traps.**

- **Interleaving is load-bearing, twice.** Every curated assertion row except `class_expansion_policy` may cite an
  `open_question` (nullable FK), and a later ingest deletes a question with no curator work yet, so loading curated
  rows after all runs can fail the insert; and a ruling's reach would be compared with membership the curator never
  saw. The end-to-end test files a member out of its class after the ruling, so loading at the end fails it
  (mutation-checked).
- **Schedule by `finished_at`, not `started_at`** (PR #271 review). `open_run` commits the run row (backdated
  `started_at`) on its own; the run's work commits at `finished_at`. A curator writing mid-run saw the database
  WITHOUT that run, so the row loads before it — the rule `class_ruling_reach` already uses (`finished_at <=
  reviewed_at` means the run preceded the review). Scheduling by `started_at` gave a false "reach differs" for a
  ruling made during a long run, and an FK failure if the run closed a question the ruling cites. The release record
  no longer carries `started_at`. Concurrent runs (not increasing with `ingest_run_id`) are not modelled.
- **Migration-seeded rows** (`class_expansion_policy`) are already in the fresh target: the loader skips any id
  present after migration, but still points it at a later superseder.
- **Guards are passed open:** fda-cyp's `allow_shrink` / `allow_resolution_drop`, SPL's floors. The original run
  already passed them; on a replay they compare with stored counts the replay itself is rebuilding.
- **Every run replays with the release's code**, even a run first ingested by older code: a release record carries
  one `git_commit`. Packaged inputs (UNII's crosswalk and allow-list, SPL's two shipped lists) come from that
  checkout; the archived copies of SPL's two are only checked through the run's checksum.
- **Orchestrators commit**, so a replay that fails part-way leaves a half-built target (exit 3); replaying into it
  again is refused (not empty). Drop and recreate it. The `except ValueError` is around `check_release_tag` ONLY:
  orchestrators raise `ValueError` for their own refusals after migrations and earlier runs are committed.
- **The export covers the reviewer side since 2026-11-22 (#270, § "Who vouched for what").** Accounts, profiles,
  key enrolments, annotations, evidence references, public signing keys (superseded rows included) and every
  signature load interleaved like the curated rows. **Still not exported: #275**, the question bookkeeping and
  accumulation tables (no writer yet; all but `question_source_check` name an `ingest_run` id the replay
  renumbers). **Guarded since 2026-11-20:** `release_archive.NOT_EXPORTED` lists every table no rebuild touches
  that the export leaves out, with why (the #275 gaps; credentials and sessions, never exported; vocabularies the
  migrations seed; publish's and the replay's own bookkeeping). `test_release_export_coverage.py` finds such tables
  two ways — a write-once trigger named `*_append_only` / `*_insert_only` / `*_immortal`, or no foreign key to
  `ingest_run` (every source projection has one; trigger-less `question_source_check` is found this way) — and
  fails on one in neither place, so the next one forces a decision. `forbid_*` triggers are not matched: they guard
  ingest-written tables. **It does not fire for the #275 tables' first writer**: they are already in the ledger.
- A replayed database has no `release_manifest` / `release_build`, so `drugref status` reads "none published".

**Tests (+35):** 34 in `test_release_replay.py` (pure helpers, the SPL split pinned to `spl_run.checksummed_inputs`;
a stand-in writer end to end: interleave, supersession incl. a curator policy over a seeded one, sequences, reach,
run-checksum and manifest differences, every refusal, the archive left untouched, the CLI's exit codes 0–3) and
`test_release_replay_sources.py`, plus 1 from the bare-psycopg guard's parametrization over the new module
(real writers through the CLI into the origin, replayed through the adapters: every drugref table ends with the
same row count; 11 at #259). **#272 (2026-11-20): all 14 writers now go end to end**: `moiety-names` and
`mesh-synonyms` read `unii_names_subset.txt` / `mesh_synonym_*_subset.xml`, and the SPL corpus is zipped at test
time by `test_spl_run`'s helpers (its labels re-keyed to a registry UNII, or SPL refuses an empty read). The test
also asserts those writers' tables are non-empty, since equal counts of zero prove nothing. Also run on Python
3.14. **Not run:** a replay of a real-corpus release (none is archived yet).

## The registry-drift block (#104, 2026-11-21) — no migration, suite 3614 → 3624

`open_question` is re-derived only by an ingest (any source's: `register_from_gaps` re-derives every kind), and
`drugref curate` deliberately is not one, so after a curate the worklist still lists what it answered. The issue's
option 3 makes that visible rather than moving the write: `questions.registry_drift` compares the current stored
questions with a fresh read of every gap view (the same `key_sql`), and `cli_status.print_registry_drift_block`
prints `question registry: in step with the gap views` or `N stale, M unregistered` with a per-kind list.

- **Key sets, not counts.** A gap that closed and one that opened in the same kind cancel out in a count. A retired
  question (`is_current` false) whose gap has reopened counts as unregistered: it is off the worklist.
- **Cost: one read of every gap view**, 5.25 s on `drugref_hygiene214` (28,872 current questions, in step). It is
  the slowest status block; acceptable for an operator command, not for anything run per request.
- **Guarded on `db/075`**, the newest migration that (re)defines a gap view, with `questions.REGISTRY_RELATIONS`
  (`open_question` plus every gap view) as the probed relations. Naming only `open_question` told a db/034 database
  "the relations exist ... a column is missing" when five views were absent. A migration that adds or redefines a
  gap view must bump the guard's migration in the same commit.
- **It is the last status block** (after the SPL census, whose docstring no longer claims to be last), so its guard
  raising costs no other block.
- Not reproduced on #104's own `drugref_db034`: that database predates five of the gap views, so the block refuses
  there (as above). The tests drive the window instead (`test_question_registry_drift.py`, +7, plus one line in
  `test_cli.py`'s empty-database stub).

## Who vouched for what (#270, 2026-11-22) — no migration, suite 3624 → 3630

The owner ruled (2026-11-21) that the curated export, and so the replay, carries the reviewer side, so a replay
shows who vouched for what. `release_archive._EXPORT_TABLES` gained `reviewer_account`, `reviewer_profile`,
`reviewer_key_enrolment`, `reviewer_annotation`, `reviewer_evidence_reference`, `signing_key` and
`assertion_signature`. **Never exported:** `reviewer_password_credential`, `auth_session`,
`auth_session_revocation` (a test pins it). No private key is ever in the database to export.

- **`release_replay._TIMED` maps each table to (primary key, timestamp column)**: `created_at`, `recorded_at`,
  `registered_at`, `enrolled_at`, `reviewed_at`. Its ORDER is the load order for rows written at one instant (one
  transaction stamps one `now()`): accounts, profiles, keys, enrolments, curated rows, signatures, notes. Every
  table comes after the ones its foreign keys name.
- **Key-revocation history travels as superseded `signing_key` rows** (`keys.revoke` inserts and supersedes), so
  the loader's supersession pointers rebuild it. `curated_signature_status` in the replay equals the origin's.
- **The release's own signature is exported but NOT loaded** (`release_replay._signs_a_release`): publish writes
  it before the export, so the archive holds it. It points at a `manifest_id`, and the replay does not restore
  `release_manifest`. Loading it was not inert (PR #276 review): the target's manifest identity starts at 1, so the
  next publish in a replayed database reused the id and `verify --release` read the ORIGIN's signature over it
  (`unknown_key`/bad digest on a genuine release). The reviewers test now publishes in the target and verifies it.
- **Loader:** a table supersedes iff it has a `superseded_by` column (`_Loader.superseding`); on such a table a row
  missing the key is a `KeyError` (damaged export), never "live". Seeded ids are read through `to_jsonb` so a uuid
  key compares as the export spells it; `reset_sequences` skips a key with no sequence (`reviewer_account`).
  `ReplayReport.curated_rows` counts every `_TIMED` row loaded, not only rulings.
- **An export older than the code** (a table of `_EXPORT_TABLES` missing, e.g. a pre-#270 archive) is refused as
  "predates <tables>", naming the release's commit to replay from -- it used to read as a malformed timestamp.
- **`release_replay.py` was split** at 498 lines: the per-orchestrator adapters (`ADAPTERS`, `split_spl_inputs`)
  moved verbatim to `replay_adapters.py`; `release_replay` re-exports both (tests patch the same dict).
- **Not handled:** two accounts created in ONE transaction, where one created the other, tie on `created_at` and
  load by uuid order, so the child can come first (FK failure, exit 3). The reviewer-service creates one account
  per request, so this does not happen today. Filed with the review's pre-existing loader gaps (a seeded row
  skipped uncompared, `overlay.point_rows` unchecked count) and test gaps as
  **[#277](https://github.com/cairn-ehr/drugref/issues/277)**; the loader and test gaps are fixed (§ "Replay
  loader checks"), the tie is still not handled.
- **Profiles carry names, qualifications and bios into the archive.** Fine while archives are node-local; decide
  before they are shared (the same point as #263).
- The stand-in writer in `test_release_replay.py` now calls `questions.register_from_gaps`, as every real
  orchestrator does. `test_release_replay_reviewers.py` (+4) reproduces #270: a note on the class-pair question
  between runs 1 and 2 keeps the question that run 2 closes (asserted: retained, `is_current` false).
  Mutation-checked: loading the notes after every run fails the replay on the note's question FK. It also plants a
  password hash and a session and asserts neither appears in the export's bytes. `test_release_replay.py` +1: an
  export missing a table is refused as older.

## Replay loader checks (#277, 2026-11-22) — no migration, suite 3630 → 3634

The PR #276 review's pre-existing loader gaps, fixed. Neither changes a replay of a sound archive.

- **A seeded row is compared, not skipped blind** (`_Loader._compare_seeded`). A row whose id a migration already
  seeded (today only db/010's expansion policies) is still never re-inserted, but its exported copy is compared
  with the seeded one as typed values in SQL (`ROW(...) IS DISTINCT FROM ROW(...)` over `jsonb_populate_record`,
  so a time zone or JSON spelling never reads as a difference). A mismatch is a DIFFERENCE: `<table> <id>: the
  exported row differs from the one a migration seeded`. **Left out of the comparison:** the `_TIMED` timestamp
  (the migration stamps `now()` when it runs, so origin and target always differ) and `superseded_by`
  (repointed when the superseder loads). Seeded rows are still not counted in `curated_rows`.
- **`overlay.point_rows` raises `ValueError` unless every id was repointed** (`repointed N of M rows at <id>`).
  Its one caller is the loader, where it surfaces as `ReplayFailed` (exit 3).
- **What the export names but never supplies is a difference** (`_Loader.unmatched`, after the last batch; PR
  #278 review). A row whose `superseded_by` names an id the export lacks loads LIVE, though the origin has it
  superseded: nothing would ever repoint it (`<table> [<ids>]: superseded by <id>, which the export lacks`). A
  seeded row the export lacks was never compared (`<table> <id>: a migration seeded it, but the export lacks
  it`). Both need a damaged or hand-edited export; a normal publish produces neither.
- **Tests (+4; 2 from the PR #278 review: a dropped seeded policy, a dangling `superseded_by`):** `test_release_replay.py` alters a seeded policy's rationale in the export and asserts exactly
  that difference; a `point_rows` call on a missing id raises. `test_release_replay_reviewers.py`'s end-to-end
  test was reshaped, no new test: only the EVIDENCE REFERENCE cites the question before run 2 (the note comes
  after), so the reference's own scheduling keeps the question; after run 2 a role change and a disabled
  enrolment supersede rows from an earlier batch (single-live fires at two batch commits); after the replay a
  note, a key and a release signature are written into the target (each would collide on a loaded id without
  `reset_sequences`).

## Reviewed grades that no longer reach a pair (#256, 2026-11-23) — no migration, suite 3634 → 3649

#121's banner covers a class-grain grade whose CANDIDATE is gone. A grade also leaves `curated_ddi_pair` while the
candidate survives: a drug leaves the subject or partner class (membership is delete-and-rebuild), or an
expansion-policy deny cuts the descendant class it was reached through. `drugref interactions` then printed `no
curated grade` for a pair the curator graded, with nothing saying why.

- **One read covered both causes** (`class_ruling_reach.departed_reach`, since deleted by #281).
  `class_rule_member` (db/079) already applies membership and denies, so both show as a (subject, partner) pair in
  the ruling's db/080 reach snapshot that the view no longer reaches. Pair-level and directional, like
  `effective_grades_for`.
- **Left out on purpose:** superseded rulings (a correction re-snapshots, so the live version was ruled against its
  own day's membership), `applies = false` rulings (never listed, so nothing fell out), and rulings whose candidate
  is gone (#121's orphans, already bannered: one ruling, one banner).
- **Still silent here, FIXED by the next section (#281):** a drug that left *before* a correction (the correction's
  fresh snapshot lacks it), and a drug that joined after the ruling and later left (never in the snapshot). Both
  were named in `departed_reach`'s docstring; that function is gone, and the banner now reads the ever-graded
  ledger (§ "Ever-graded pairs").
- **The banner** (as #256 shipped it, `cli_interactions._report_departures`; since #281
  `cli_departures.report_departures`, see § "Ever-graded pairs"): `** CHANGED SINCE REVIEW ...`, an entry per
  ruling (its id, classes, axis, severity and reviewer; then the pairs no longer reached and a pointer to `drugref
  audit class-ruling <id>`). A ruling departing both directions of the asked pair (a class against itself) is one
  entry. #256's version said "recorded at db/080's migration, not at ruling time" for a `backfill_db080` reach
  (#281's says the same of a `backfill_db083` observation). Exit 3 (`EXIT_INCOMPLETE`), and the pair form withholds its "ABSENT RULE" sentence. The
  one-drug form asks with the drug as subject only (it lists only those grades); the pair form asks both
  directions.
- **Without db/079 or db/080** (#256's version; since #281 the probe is db/083's two tables) a stderr note says
  drugref cannot tell, and the exit code is left alone: "cannot tell"
  is not "known incomplete". The note is `migration_guard.guard_message` fed by the ledger, so a table dropped after
  db/080 ran is named DROPPED; and the pair form replaces "ABSENT RULE" with "could not check ... not a complete
  answer", since that reassurance rests on the check that did not run. The relations are probed with `to_regclass`
  first, so the transaction is never aborted.
- **Cost:** the member view is read once per `departed_reach` call (a `MATERIALIZED` CTE; the pair form makes two),
  not once per reach row. The view still walks every class; filtering to the asked subject's live rulings narrows
  only its output. The ordinary read already walks it inside `curated_ddi_pair`.
- **Not handled here, FIXED by the next section ([#279](https://github.com/cairn-ehr/drugref/issues/279)):** the
  moiety grain had the same gap and no reach snapshot to compare against. `drugref status` does not count
  departures (the banner reaches the person being under-warned; `drugref audit departures` serves the operator).
- **Tests (+15)** in `tests/test_cli_interactions_departed.py`: subject- and partner-side leavers, a deny cutting a
  subclass, a correction after the drug left, an orphan, an `applies = false` ruling, a backfilled reach, the
  one-drug form, the pair form in both argument orders, a stayer and a stranger (a leaver asked against a drug the
  ruling never paired it with), a self-pair, one ruling departing both directions, an orphan banner not hiding a
  departure, and a database without db/080 in both forms.

## Ever-graded pairs (#281, #279, 2026-11-25) — `db/083`–`db/085`, on `drugref_test`, suite 3649 → 3721

The #256 banner compared a pair against a ruling-time snapshot, so three departures stayed silent: a drug that left
before a correction (the correction re-snapshots), a drug that joined after the ruling and later left, and every
moiety-grain departure (no snapshot at all). Owner ruling on #281: option (c), **track what was ever graded**, both
grains (so it closes #279). Spec: `superpowers/specs/2026-11-24-drugref-ever-graded-design.md`; living record:
docs-site *A reviewed grade never vanishes silently*.

- **The ledger** (`db/083`): `graded_pair_observation`, insert-only (`forbid_any_rewrite`), one row per *episode*
  in which a ruling key graded a pair. Keyed on the ruling's **natural key** (`rule_grain`, `subject_key` = subject
  moiety or subject class, `object_class_uuid`, `relationship`), not its version id, so a correction inherits the
  key's history (that is what closes #281 §1). `captured` is `observed` or `backfill_db083`. R5: the index on (key,
  pair) is **plain, not UNIQUE** (an acknowledged episode and the one that re-opens after it share a (key, pair));
  the open-episode rule already bounds the rows. `graded_pair_departure_ack`: insert-only, one row per acknowledged
  *episode* (unique on `observation_id`), with `rationale`, `reviewed_by`, `reviewed_against`. Acknowledging an
  episode, not the pair, is why "graded again, then departed again" banners afresh.
- **Refresh by deferred triggers, not Python calls.** `drugref.refresh_graded_pairs()` inserts every pair
  `curated_ddi_pair` grades now that has no open (unacknowledged) episode. Four `DEFERRABLE INITIALLY DEFERRED`
  constraint triggers fire a refresh at COMMIT: `AFTER INSERT` on `curated_interaction`,
  `curated_class_interaction` and `class_expansion_policy`, and `AFTER UPDATE OF finished_at` on `ingest_run`
  (`finish_run`'s statement). That is why the Rust reviewer service (which writes moiety rulings through sqlx,
  never Python), hand-written SQL and the replay loader are covered by construction. A
  tests-run-in-a-rolled-back-transaction consequence: deferred triggers never fire there, so tests stand in for
  COMMIT with `tests/graded_pair_helpers.py::commit_point` (`SET CONSTRAINTS ... IMMEDIATE`, then `DEFERRED`).
  Class membership, parents and candidates are written only by orchestrators that end in `finish_run`, so they need
  no trigger of their own.
- **The ruling triggers refresh only their own key** (`db/084`, final review; refines spec §5.2, which is
  immutable, so this note is the record). A ruling row changes grades only for its natural key (both halves of
  `curated_ddi_pair` join rulings on exactly subject, object class, relationship), so `curated_interaction` and
  `curated_class_interaction` (same trigger names, still deferred) run `refresh_graded_pairs_for_key_at_commit`,
  which calls `drugref.refresh_graded_pairs_for_key(grain, subject_key, object_class, relationship)`: one plpgsql
  branch per grain with a literal `rule_grain` filter, so the planner prunes the other half and the key filter
  pushes down. `class_expansion_policy` and `ingest_run` keep the full refresh (any key may change). Consequence: a
  membership change with no finished ingest is not seen by a ruling's commit (pinned in
  `tests/test_graded_pairs_refresh_key.py`); membership changes only by ingest anyway.
- **TRAP for later migrations.** A migration that redefines `curated_ddi_pair` (or anything it reads:
  `ddi_candidate_pair`, `class_rule_member`) can make it grade new pairs with no trigger firing. Such a migration
  ends with `SELECT drugref.refresh_graded_pairs();` so the ledger records them at migration time. Not pinned by a
  test.
- **A departure** (`graded_pairs.departed`, directional like `effective_grades_for`, most recent ruling first) is an
  open episode whose pair `curated_ddi_pair` does not grade **under that ruling key** now, where the key's live
  version exists, `applies`, and its candidate still exists (a gone candidate is #121's orphan banner only: one
  ruling, one banner). **Per ruling, not per pair:** if a class rule stops reaching a pair a moiety rule still
  grades, that is a departure, because the clinician who saw the class rule's grade may now see only the weaker
  one. A withdrawn (`applies = false`) correction does not banner; corrected back to `applies = true` while the drug
  is still gone, it banners again (the episode was never acknowledged). A class ruling against itself: one entry.
- **A departure ends only by acknowledgement** (owner). `drugref curate acknowledge-departure --grain
  {class,moiety} RULING_ID DRUG --rationale ... --reviewed-by ... --reviewed-against ...` acknowledges every open,
  currently-departed episode of that ruling's key in which DRUG is the subject or the partner (both directions for a
  class against itself), in one transaction. It resolves a superseded ruling id to the natural key (a curator may
  paste an id from an old banner), acknowledges both of two concurrent open episodes of one pair, and refuses
  (exit 1, nothing written) when nothing departed; exit 2 for an unknown id. The library is `graded_pairs.py`
  (`refresh`, `Departure`, `departed`, `leavers`, `pairs_to_acknowledge`, `acknowledge`, `UnknownRuling`,
  `NothingDeparted`).
- **The banner and the hint (R7)** (`cli_departures.report_departures`, pure `format_departure(d, hints)`): the
  `** CHANGED SINCE REVIEW` shape, exit 3, now naming the grain, the ruling, and each entry's acknowledge command.
  The hint names **who actually left**, not whoever the displayed pairs mention: class grain, a pair's drug that is
  not in `class_rule_member` on its side for the live ruling (both missing: both named); moiety grain, the partner.
  Each hint line says how many departed pairs it closes, read unfiltered from `pairs_to_acknowledge` (a preview that
  mirrors db/087's `acknowledge_departure` selection over the same `departed_graded_pairs` read), and "N not shown
  above" when it closes pairs the display filtered out. Naming a drug from the filtered pairs could silence
  departures nobody saw. Backfilled entries say "recorded at db/083's migration, not when graded". Without db/083 the
  stderr note stays and the exit code is left alone ("cannot tell" is not "known incomplete").
- **`drugref audit departures`** (owner, 2026-11-25; `cli_departures.handle_audit_departures`): every open departure
  across all rulings and both grains, each with its acknowledge command; exit 0 empty, **3** otherwise
  (`EXIT_INCOMPLETE`, which now lives in `cli_departures`), 2 when it cannot tell. The header counts **distinct
  pairs**, not (ruling, pair) rows. Curators run it after each ingest.
- **Backfill** (`db/083`, between `backfill:begin/end` markers), both `captured = 'backfill_db083'`: every pair the
  view grades at migration time, plus every pair in any applying version's db/080 reach snapshot (minus self-pairs),
  which keeps #256's banner for drugs that left before db/083 and covers #281 §1 retroactively. The moiety grain
  has no earlier evidence: its history starts at db/083.
- **Release export and replay.** Both tables are in `release_archive._EXPORT_TABLES`. On replay the triggers
  regenerate observations as the loader inserts rulings and the runs finish, so exported observations are
  **compared as sets, not loaded**; acknowledgements are loaded (curator acts, interleaved by `acknowledged_at`) and
  attached to the replayed open episode of the same (key, pair). A replayed ack with no open episode to attach to
  is a difference. When the export holds any `backfill_db083` row the comparison is **skipped with a warning**
  ("observations predate db/083: not reproducible"), which keeps the replay short of `reproduced`; production is
  built from nothing with the archive set, so a real release never has them. A concurrent episode's second ack
  warns. `release_replay.py` was split first (498 lines): the loader is now `replay_loader.py`.
  **Known limit (Task 7 review):** the set comparison cannot see a *missing re-opened episode* (the same
  (key, pair) acknowledged and then graded again); the origin's two episodes and a replay's one compare equal as
  sets. A cheap fix would compare counts per (key, pair); not done, nothing in the audit depends on it yet.
- **Size, measured** on a scratch copy of `drugref_profiles` migrated to `db/083` (dropped afterwards;
  `drugref_profiles` itself untouched). That database has no `class_pair_contraindication` candidates, so one
  synthetic MED-RT candidate row was inserted for the measurement. One class ruling, `CI_PE`, `major`, over the two
  largest MED-RT `has_PE` classes (N0000008841, 245 direct members, against N0000178477, 222): **54,390 graded
  pairs, so 54,390 observation rows** after the ruling's own commit fired the trigger. Re-running
  `EXPLAIN (ANALYZE, BUFFERS) SELECT drugref.refresh_graded_pairs()` (a no-op: every pair already open) took
  **3,985 ms** (657,468 shared buffer hits, about 107,000 temp blocks read and written); against the same database
  before any ruling it took 4,328 ms, so the time is not the insert. **It is the view's MOIETY half**, not the
  class walk (final review, `EXPLAIN ANALYZE` on a no-ruling copy, 5.65 s): `ddi_candidate_pair` hash-joins
  class_membership x class_contraindication on relationship alone (estimated 60,655 rows, actual 3,822,329), then
  sorts and de-duplicates them to merge-join an empty `curated_interaction`; the class half never executed. About
  5 x 10^4 rows per large class ruling puts 10^6 observations at roughly twenty such rulings; the figure is the
  same order as db/080's exported reach.
- **Cost.** Under `db/083` every ruling's commit paid a full refresh (~5 s, linear: N commits cost N x ~5 s), so a
  reviewer-GUI save blocked ~5 s and a replay paid it per distinct origin timestamp. `db/084` made the ruling
  triggers per key: a GUI-style ruling commit measured **16 ms** on a scratch `drugref_profiles` copy migrated to
  `db/084` (dropped afterwards), against **3,878 ms** for the full refresh on the same copy. **What remains,
  [#285](https://github.com/cairn-ehr/drugref/issues/285) (retitled):** policy inserts (CLI only, rare) and ingest
  finishes still run the full refresh, ~5 s per commit; acceptable, revisit if ingest or replay time matters.
  Related to #260.
- **Filed, not built:** [#283](https://github.com/cairn-ehr/drugref/issues/283) acknowledging from the reviewer GUI
  (CLI-only then; built 2026-11-26, § "The GUI acknowledgement");
  [#284](https://github.com/cairn-ehr/drugref/issues/284) (built 2026-11-26, § "Signed departure
  acknowledgements") signing acknowledgements (they carry
  `reviewed_by` / `reviewed_against` but no signature; the `curated_signature_status` path could cover them). Two
  ignored Rust tests failed before this work: [#282](https://github.com/cairn-ehr/drugref/issues/282).
- **Removed:** `class_ruling_reach.departed_reach`. db/080's reach snapshot stays as the "what the curator saw when
  ruling" audit (`drugref audit class-ruling`); the banner no longer reads it.
- **Final review (`/finalcheck`, +6 tests):** (1) the orphan banner's `class_rules_reaching` gained a db/083 arm:
  a drug that joined after a class ruling (no reach snapshot holds it) and left in the ingest that also orphaned
  the ruling was in NEITHER banner, since `departed` defers orphans to #121's; its guard is now db/083's. (2)
  `audit departures` counts orphaned rulings (`curation.unresolved_targets`) and exits 3 on any, so the post-ingest
  gate cannot read "0" over them. (3) `acknowledge` raises `NothingDeparted` when its INSERT wrote nothing (a
  concurrent ack got there first) rather than reporting success. (4) The replay also compares the (key, pair)s left
  with an OPEN episode: the observed-set comparison was blind to an ack closing a different episode than the
  origin's. (5) `db/085` re-comments db/083's table and `refresh_graded_pairs` for db/084's split (comments only).
  Filed [#287](https://github.com/cairn-ehr/drugref/issues/287): two READ COMMITTED races (a ruling committing
  during an ingest's refresh; an ack racing a re-grade) can each miss an episode.
- **Tests (+72, 3649 → 3721; the last 6 from the final review):** the ledger, refresh and trigger guard (every
  trigger exists on its table; a `finish_run` and a ruling each fire it), `departed` for each Review Focus (two open
  episodes for one pair listed once and closed together; a class against itself; a pasted superseded id; withdrawn
  then reinstated; the join-then-leave and correction-after-leaving cases that were silent before), the moiety grain
  (a partner leaves, a deny cuts a subclass), `acknowledge` and its refusals, the banner and its R7 hint,
  `audit departures`, the release export and replay comparison (set differences, acks loaded, the backfill warning,
  the concurrent-episode warning), and an ignored Rust test in `reviewer-service/src/decisions.rs` that a
  GUI-recorded moiety ruling is observed at commit (it fails on db/082 and with the trigger dropped; passes on
  db/084). db/084's five (`tests/test_graded_pairs_refresh_key.py`): the per-key refresh records exactly the full
  refresh's rows for its key and nothing for another, keeps the open-episode rule, matches nothing across grains, a
  ruling's commit refreshes only its own key, and a guard that the ruling triggers run the per-key function and the
  other two the full one. No timing assertion; the figures are under "Cost".

## The ledger lock (#287, 2026-11-26) — `db/086`, on `drugref_test`, suite 3721 → 3725

Two READ COMMITTED races could each lose an episode (both found in #286's final review): **(1)** a ruling on key K
commits while an ingest's full refresh runs at COMMIT. The ruling's per-key refresh cannot see the ingest's
uncommitted new members, and the ingest's refresh ran before the ruling existed, so (K × new member) is never
observed. **(2)** An ack of departed episode E races an ingest that grades the pair again. The ingest's refresh
sees E open (ack uncommitted) and opens nothing, then the ack closes E: graded, no open episode, and the next
departure never banners.

- **The fix:** `drugref.lock_graded_pair_ledger()` takes `pg_advisory_xact_lock(hashtextextended(
  'drugref.graded_pair_observation', 0))`. `refresh_graded_pairs` and `refresh_graded_pairs_for_key` take it as
  their first statement (db/086 restates db/083's and db/084's bodies verbatim with the lock added; a
  rename-and-wrap fails because db/083's body names its parameter `refresh_graded_pairs.captured`), and so does
  `graded_pairs.acknowledge` before its first read. The later transaction waits until the earlier COMMITS (an xact
  lock is released after the commit is visible), and its next statement's fresh snapshot includes the earlier's
  rows. One lock for the whole ledger, not per key: the full refresh covers every key. Advisory locks are per
  database, so pytest's per-session copies never contend.
- **READ COMMITTED only:** under REPEATABLE READ or SERIALIZABLE the snapshot predates the wait and the races
  return silently (`INSERT ... WHERE NOT EXISTS` raises no serialisation failure), so the lock function RAISES
  at those levels. Nothing in `src/` raises isolation on a ledger-writing path.
- **Cost:** every commit that fires a refresh (ruling, expansion policy, ingest run) or acknowledges takes the lock,
  even when it inserts nothing. A ruling saved while an ingest commits waits for its ~5 s refresh (#285); two rulings
  take turns (~16 ms each). On success `acknowledge` holds the lock until its caller commits or rolls back (the CLI
  commits at once); since db/087 a refusal rolls back to a savepoint, which releases it. A session left idle in a
  transaction that took the lock stalls every later ingest COMMIT and ruling save, which wait with no bound (by
  design, #289: a timeout would fail an hours-long ingest at COMMIT). Only `acknowledge` gives up, after
  `graded_pairs.ACK_LOCK_TIMEOUT` (None = db/087's 30 s), raising `LedgerBusy` that names the holder (§ "The bounded
  ack" below). Find a holder by hand with
  `SELECT pid, state, query FROM pg_locks JOIN pg_stat_activity USING (pid) WHERE locktype = 'advisory' AND granted`.
- **TRAP:** call the refresh only by these two names. A future migration restating either body must keep the
  `PERFORM drugref.lock_graded_pair_ledger();` line; the two race tests fail without it.
- **Tests (+4)** in `tests/test_graded_pairs_races.py`: race 1, race 2 in both orders (ack holds the lock;
  ingest holds it, and the ack must wait then raise `NothingDeparted` -- the one test that pins the lock BEFORE
  `acknowledge`'s reads), and the isolation guard. The three race tests use two real connections in a fresh
  database beside the session one (`databases`; the ledger is insert-only, so committed rows cannot be cleaned
  up). Each holds one transaction at the racing moment, commits the other from a thread, and asserts that the
  thread waited on the advisory lock (`pg_stat_activity`) and the episode counts. Removing the lock from any of
  its three call sites fails at least one. The threaded connection sets `lock_timeout=20s`: without it, a wait on
  any OTHER lock deadlocks the test's teardown client-side (psycopg's connection lock) instead of failing it.
  `_fake_ingest` gained `commit=False` for them.

## The bounded ack and self-contained live Rust tests (#289, #282, 2026-11-26) — no migration, suite 3725 → 3729

- **#289:** `graded_pairs.acknowledge` took the ledger lock through `_lock_ledger_bounded` (since db/087: inside
  `acknowledge_departure`, see the note at the end of this bullet). The lock call runs in a SAVEPOINT with
  `set_config('lock_timeout', ACK_LOCK_TIMEOUT, true)`. On `LockNotAvailable` the savepoint rolls back (the caller's
  transaction stays usable and its own `lock_timeout` comes back), and `LedgerBusy` names each holder as
  `backend <pid> (<role>, <state>)` from `pg_locks`. PostgreSQL hides another role's `state` without
  `pg_read_all_stats`, so the role is always shown and a hidden state says so. The CLI exits 3 on it, not 1: 1 is
  `NothingDeparted`, which can mean another curator already acknowledged, while `LedgerBusy` recorded nothing. The
  lock survives the savepoint's RELEASE (the race tests still pass). **TRAP:** the holder query repeats db/086's key
  text (since `db/087` inside `acknowledge_departure`, no longer Python's `_LEDGER_LOCK_KEY`). If the key changes,
  change both; the idle-holder test fails if they differ. **Since #283 (`db/087`)** the lock, the wait and the holder
  message are SQL; the savepoint, `lock_timeout` restore and autocommit refusal behave as described here. The
  function's first `SELECT` opens the caller's transaction, so `conn.transaction()` is a SAVEPOINT. Under autocommit
  it would BEGIN/COMMIT and release the lock at once, so `acknowledge` refuses an autocommit connection with
  `RuntimeError`. +4 tests: the idle-holder test (connects with `_migrated`: psycopg drops the password from
  `conn.info.dsn`, which failed CI), the autocommit refusal, the CLI's exit 3, and the caller's `lock_timeout`
  restored after a successful lock.
- **#283 (done, § "The GUI acknowledgement"):** the GUI acknowledge calls the same SQL function, so it takes the
  lock with the same bound, and its transaction rolls back on every error path.
- **#282:** `queue.rs`'s live test seeds (via test-only `live_queue_seed.rs`, which keeps `queue.rs` under 500
  lines) a full default page of interaction rules (25 subjects contraindicated
  with one single-member MoA class) and a full filtered page of condition contradictions (5 drugs both
  `may_treat` and `CI_with` one condition), so it passes on a freshly migrated database. The account
  administration test and the signing test now share `live_accounts.rs` (test-only): one SESSION advisory lock
  on a dedicated connection serialises them (a pooled connection would keep the lock), and both name their
  administrators `live-admin-test-*`. The administration test first retires those with raw append-then-supersede
  SQL (demoted to inactive reviewer), because `bootstrap_admin` also counts inactive administrators and the
  API's last-admin guard refuses to demote the last active one. Its "no administrator" check counts inactive
  ones too, matching `bootstrap_admin`. Verified: three consecutive full `cargo test -- --ignored` runs, 6/6, on a
  fresh scratch database (created, migrated, dropped afterwards).
- **Also fixed:** clippy 1.98's new `chunks_exact_to_as_chunks` lint failed `-D warnings` on main
  (`signing.rs` `decode_hex`); it now uses `as_chunks::<2>()`.

## The GUI acknowledgement (#283, 2026-11-26) — `db/087`, suite 3729 → 3737

Reviewers can now close a departure from the reviewer GUI (*Departed grades*, under Workspace), not only with
`drugref curate acknowledge-departure`. Two owner rulings shaped it: **(1) one home, in SQL**, not a Rust copy of
the Python rules; **(2) the GUI derives `reviewed_against`** from the ruling's class memberships rather than
asking the reviewer to type it.

- **`db/087`** adds four functions. `drugref.departed_graded_pairs(subject, partner)` is `_DEPARTED_SQL` verbatim
  (plus `reviewed_at`, so callers can order: the function returns rows unordered). `drugref.departure_leavers(grain,
  live ruling id, subjects[], partners[])` is `leavers`. `drugref.acknowledge_departure(grain, ruling id, drug,
  rationale, reviewed_by, reviewed_against, lock_wait)` is `acknowledge` with #289's bounded lock: the wait runs
  in a plpgsql exception block (a subtransaction), restores the caller's `lock_timeout`, and raises the
  holder message itself. It returns `(acked_subject, acked_partner, acked_against)`.
  `drugref.departure_reviewed_against(grain, ruling id)` is the GUI's derived value: `SOURCE release` of every run
  holding a current membership of the ruling's classes (moiety grain: object class; class grain: both), joined by
  ` / `; a memberless class names its own `substance_class.source`'s latest FINISHED run. A NULL
  `reviewed_against` passed to `acknowledge_departure` is derived AFTER the lock, so it is the release the
  departure was read against.
- **SQLSTATEs, class `LG`** (I-Z classes are implementation-defined; A-H are reserved): `LG001` unknown ruling,
  `LG002` nothing departed, `LG003` lock busy, `LG004` nothing to derive `reviewed_against` from. Python maps the
  first three to `UnknownRuling` / `NothingDeparted` / `LedgerBusy`; the service to 404 / 409 / 503 / 409. The
  503 message hides the holder's pid and role (database internals) from the reviewer.
- **Python** (`graded_pairs.py` 329 → ~215 lines): `departed`, `leavers` and `acknowledge` are thin callers; the
  public API and every surviving test are unchanged, so the old tests check the port. `ACK_LOCK_TIMEOUT` is now
  `None` (= SQL's 30 s default); tests still shorten it. `acknowledge` keeps the autocommit refusal (its contract
  is "does not commit") and runs the function in a SAVEPOINT so a refusal leaves the caller's transaction usable.
  **TRAP, hit during this round:** psycopg's `conn.transaction()` on an IDLE non-autocommit connection is a
  BEGIN/COMMIT, not a savepoint, which released the lock before the caller committed (race test 2 caught it).
  `acknowledge` runs `SELECT 1` first to open the transaction.
- **Behaviours narrowed:** (1) the read and the INSERT are now one locked function call, so "the INSERT wrote
  nothing" and "nothing departed" are one check (`LG002`, whose message no longer says "already acknowledged by
  another curator"). `test_an_ack_that_closes_nothing_is_refused` staged the old gap by monkeypatching
  `pairs_to_acknowledge`, which `acknowledge` no longer calls; it was deleted. (2) A refusal now releases the lock
  (it rolls back to a savepoint); before, the lock stayed held until the caller ended its transaction.
- **db/087 comment gaps** (an applied migration, so noted here rather than edited): `departed_graded_pairs`' pair
  arrays hold one entry per OPEN EPISODE, so a pair with two open episodes appears twice (callers dedup: Python's
  `frozenset`, the service's sort + dedup). In `departure_reviewed_against` the membership branch counts any run that
  holds a current membership, finished or not; only the memberless fallback requires a finished run. Do not "fix" one
  branch to match the other without an owner ruling.
- **Service** (`reviewer-service/src/departures.rs`): `GET /v1/graded-pair-departures` (the unfiltered list, with
  subject / class / leaver names and, per leaver, how many listed pairs acknowledging it closes: the pure
  `reviewer_domain::closes_per_leaver` over the distinct pairs, exact because the list is unfiltered) and
  `POST /v1/graded-pair-departures/acknowledgements` (any authenticated reviewer; `reviewed_by` = the profile's full
  name, as decisions do). The acknowledgement runs in its own sqlx transaction, which rolls back when dropped on any
  error. `ensure_schema` now also requires `acknowledge_departure`, so the service refuses a pre-087 database. Domain
  types in `reviewer-domain/src/departures.rs`; Tauri commands in `src-tauri/src/departures.rs`; the view is
  `reviewer-app/src/Departures.svelte` with a browser-preview fixture in `lib/departures.ts`. A refusal is logged
  (`tracing::warn!`, with the SQLSTATE and PostgreSQL's message, so an operator sees the LG003 holder); the reviewer
  gets only the fixed message. The view's empty state ("every reviewed grade still reaches...") shows only after a
  SUCCESSFUL load, since a failed load is not an all clear; an acknowledgement error shows beside the buttons and
  reloads the list (a 409's closed departure disappears); switching rulings clears the rationale, so one ruling's
  justification cannot be recorded against another.
- **Measured** on a scratch copy of `drugref_profiles` migrated to `db/087` with 20 synthetic moiety rulings (1,868
  observations) and one membership deleted (dropped afterwards): the old Python read and the SQL function take the
  same time (one-drug ~6-77 ms either way; unfiltered ~3 s either way, the view's cost, #285). The GUI list is the
  unfiltered read, so it takes ~3 s on a full registry. `acknowledge_departure` with a derived release: 38 ms,
  recorded `MED-RT 2026.07.06`.
- **Tests:** Python +9 (`tests/test_graded_pairs_sql.py`: LG001, LG002, LG004, returned pairs, the derived release
  from memberships, from two runs joined by ` / `, its fallback, NULL derived and recorded, leavers) and -1 (above).
  Rust: domain +6 (rationale validation, a non-positive `rulingId` refused, an unknown grain refused on the wire,
  grain spelling, `closes_per_leaver` on a class against itself), service +2 unit (the SQLSTATE → status map;
  duplicate open episodes of one pair count once) and +1 live (`live_departure_is_listed_and_acknowledged`: a GUI
  ruling's partner leaves, the list names it as the one leaver closing one pair, the ack records the reviewer and
  `MED-RT <seed release>`, the departure is gone, a second ack is 409). The seeding moved to test-only
  `live_graded_seed.rs`, shared with `decisions.rs`'s observed-at-commit test. Live suite: 7/7 three consecutive runs
  on a fresh scratch database (`drugref_rust283`, created, migrated, dropped). Frontend: `svelte-check` 0 errors,
  production build, and a browser-preview pass (list, rationale, acknowledge, empty state).

## Signed departure acknowledgements (#284, 2026-11-26) — `db/088`, suite 3737 → 3752

An acknowledgement silences a CHANGED SINCE REVIEW banner, so a forged or altered one hides a departure. Acks are
now a fifth curator signature target kind, signed from the CLI (`drugref sign --target-kind
graded_pair_departure_ack`) or the reviewer GUI (*Departed grades* → *Unsigned acknowledgements*). **Owner rulings
(2026-11-26):** (1) acks are NOT release content: `releases._CURATED_KINDS` stays four, and
`test_every_curated_catalog_kind_is_covered_by_a_release` subtracts the kind by name with the reason; (2) all of
#284 in one PR.

- **`db/088`:** the target is a VIEW, `graded_pair_departure_ack_payload` (`ack_id` + the episode's
  `graded_pair_observation` key columns + the ack's own fields), not the table. **WHY:** the ack names its episode by
  `observation_id`, which a release replay renumbers (`replay_loader._ack_episode`), so a signature over it would
  break after a replay and would not say which pair was accepted. `captured` and `first_seen_at` are not signed
  (each database writes its own). **`episode_ordinal`** (the episode's 1-based position among its key and pair's
  episodes, in `observation_id` order) IS signed: the (key, pair) is not unique per episode, so without it a signed
  ack's fields and signature copied onto an ack of a LATER episode verified VALID and silenced a real second
  departure (PR #296 review). Observations are insert-only and a replay regenerates them in order, so the ordinal
  survives a replay; the one exception is the replay's "two concurrent episodes" warning, after which that pair's
  later acks read BAD_SIGNATURE (fail-safe). `test_a_signature_copied_onto_a_later_episode_does_not_verify` pins it.
  `ack_id` is kept verbatim by the replay, so signatures still point at their ack;
  `test_a_signed_ack_still_verifies_after_a_replay` pins it. `drugref.departure_ack_signature` is every ack with
  `curated_signature_status`' vocabulary plus `unsigned`: the one read the CLI audit and the service share.
- **Frozen list** `signing_contexts.GRADED_PAIR_DEPARTURE_ACK_V1` (13 fields, attestation last) and the Rust twin
  `reviewer_domain::GRADED_PAIR_DEPARTURE_ACK_V1_FIELDS`; no natural key (not in releases). New committed vector
  (purely additive: no existing vector moved). The Rust vector test now covers every row context (it skipped any
  not starting `curated_`), and the service has a test rebuilding the vector's bytes from a payload-view row.
  `test_the_ack_field_list_accounts_for_every_column` is the ack's own coverage alarm: the view is signed fields +
  `ack_id`, and a new column on the ack OR observation table fails until signed or excluded by name.
- **`drugref audit departures`** prints `acknowledgements: N (signed a, unsigned b, ...)` and names every ack not
  `signed`, with the sign command. **Exit code unchanged** (an unsigned ack is a provenance gap, not a missing
  departure). No CLI code was needed to sign or verify: both read the catalog.
- **GUI batch signing.** One acknowledgement can close many episodes (one ack row each), so the GUI signs a batch
  of up to `MAXIMUM_ACK_SIGNATURE_BATCH` (100): `POST /v1/departure-ack-signatures/challenges` returns one
  challenge per ack under one `signed_at`; the Tauri core (`src-tauri/src/ack_signing.rs`) binds each to the
  requested ack id, kind, context, key and instant, re-derives its bytes, retains the batch, and after
  confirmation unlocks the vault ONCE (`signing::sign_locally`, now shared with ruling signing) and signs each;
  `POST /v1/departure-ack-signatures` rebuilds every payload, compares digests, verifies every signature and
  inserts all in one transaction (any failure records none). `GET /v1/departure-acks/unsigned` lists them. Any
  authenticated reviewer may sign any ack, as with rulings' counter-signatures. Ack rows are insert-only, so no
  row lock. The service refuses to start on a pre-088 database (`ensure_schema`).
- **Service refactor:** `signing.rs` gained `parse_signed_at`, `ensure_fresh`, `verify_detached` and
  `insert_signature`, now used by both submit paths (the ruling path's behaviour and messages are unchanged). The
  eight signing handlers moved verbatim from `lib.rs` to `signing_routes.rs`: **`lib.rs` 532 → 423**, closing item
  3 of [#293](https://github.com/cairn-ehr/drugref/issues/293). `serde_json` became a dev-dependency of the
  service (already in its lockfile via axum; MIT/Apache).
- **Size:** `src-tauri/src/signing.rs` 745 → 779 (already over the cap): filed
  [#295](https://github.com/cairn-ehr/drugref/issues/295) (move the vault into `vault.rs`). The service's
  `reviewer-service/src/signing.rs` 1116 → 1224 (shared helpers + their review tests): filed
  [#298](https://github.com/cairn-ehr/drugref/issues/298) (split out `signing_core.rs`).
- **PR #296 review fixes:** `episode_ordinal` (above); unit tests for `verify_detached` (forged / other-key /
  malformed refused), `ensure_fresh` (stale and future → 409) and `parse_signed_at`; the live ack test now signs a
  batch of TWO and proves one stale digest or one forged signature in slot 2 records NOTHING, then that a retried
  batch is a 409 with batch wording (`insert_signature` takes its duplicate message); an ack signed only by a
  compromised key still needs signing (`test_an_ack_signed_only_by_a_compromised_key_needs_signing`). GUI: a failed
  submit drops the dead challenge and reloads (Prepare comes back), Cancel reloads, a failed acknowledge also reloads
  the unsigned list, and a recorded batch clears only the ack batch, best-effort, so it is never reported failed.
  Copy says "registry-trusted" (the status is registry policy; `drugref verify` checks the mathematics).
  **Live-test trap:** a class with no members left records `reviewed_against` from the source's latest FINISHED run
  (db/087, LG004), which a scratch database lacks; the batch test keeps a keeper member in the class.
  **Pre-existing flake** [#297](https://github.com/cairn-ehr/drugref/issues/297): the live queue test races the other
  live tests (counts off by 1–3); it fails at the PR head too and passes alone. **Fixed by PR #316** (one
  `REPEATABLE READ` snapshot for the page and its counts); confirmed and closed in § "Debt round 2".
- **Second review (PR #296, finalcheck):** the registry reads a copied, altered or replay-drifted ack as `signed`
  (it never checks the mathematics), and acks are not in a release, so nothing routinely verified them.
  `graded_pairs.ack_signature_statuses` now runs `signatures.verify_target` over every registry-`signed` ack and,
  unless one signature is VALID, reports its worst verdict (`bad_signature`), so `drugref audit departures` names
  it. The GUI's unsigned list still read registry policy: filed
  [#299](https://github.com/cairn-ehr/drugref/issues/299) (acks done 2026-12-03, § "The GUI's unsigned-ack list
  verifies signatures"; rulings 2026-12-04, § "The rulings' pending list and histories verify signatures").
  Service `submit` pairs signatures with its own rebuilt challenges (`paired`: same count, same ack ids, in order)
  rather than trusting the caller validated. The live batch test moved verbatim to `live_ack_signing.rs` (service
  `ack_signing.rs` 563 → 418); the TS ack types moved to `lib/ackTypes.ts` (`types.ts` back to 449). `UnsignedDepartureAck.signature_status` is the `SignatureStatus`
  enum in Rust and TS (drift fails loudly); the browser preview shows all 13 fields (it lacked `episode_ordinal`).
- **Tests:** Python +15 (first commit +11, first review +2, second review +2): `tests/test_ack_signing.py` 7
  (incl. CLI sign/verify, tamper → BAD_SIGNATURE, a copy onto a later episode reads `bad_signature` in the
  audit's read), audit +5 (incl. an altered signed ack needs signing), the coverage alarm +1, the replay +2 (a
  signed ack, and a signed ack of a SECOND episode, still verify after a replay). Rust: domain +3 (batch query
  bounds, submission matches the query in order, the challenge encoder's frozen list); service +5 unit (the
  vector; `verify_detached`, `ensure_fresh`, `parse_signed_at`; `paired` refuses a short, reordered or empty
  batch) and +1 live (`live_ack_is_signed_in_a_batch`: a batch of two, a stale digest 409 / a forged slot 2 400
  with nothing recorded, then signed, a retry 409); Tauri +2 (binding; substituted, unbound, wrong-digest,
  wrong-kind, wrong-context and wrong-instant challenges refused). Live suite at the second-review head: 8/8 on a
  fresh scratch database (`drugref_rust296`, created, migrated, dropped); on the long-lived `drugref_test` the
  ack tests fail identically at the base commit (database state, not code). Frontend: `svelte-check` 0 errors,
  production build.

## Drug effects on laboratory values (#294, 2026-11-27) — source evaluation (step 1), no migration, suite 3752 → 3768

Step 2 (the model, `db/089`–`db/092`) is the next section.

Step 1 of 4 (ROADMAP). The record is the
[source evaluation](superpowers/specs/2026-11-27-drugref-lab-effects-source-evaluation.md); its figures come from
`tools/lab_effect_survey.py` (grading rule, every effect pattern's true and false positives, and the per-substance
aggregation over a `tmp_path` zip, all in `tests/test_lab_effect_survey.py`; the tool reads all 14 openFDA
partitions in ~4 min and needs no database) and from `drugref_allergy` (MED-RT `CI_with`/`induces`/PE).
**+14 tests, and +2 parametrized gate cases** the new tool file picks up in `tests/test_tools_server_channel.py`
(logging entry point, no bare psycopg connection): 3752 → 3768.

- **Owner rulings:** (A) record and grade, the consumer filters; curated salience (B) later. A fourth role,
  *interferes* (false reading, or a reference range that no longer applies): ReportTriage#36.
- **Labels are the main source**: 66 of 68 test-set checks found (mention level, an upper bound), 63 in a boxed,
  warnings or precautions section. Misses: aspirin (OTC, no single-substance Rx label); trimethoprim's INR
  warning is on the co-trimoxazole combination label, and combination labels are skipped. **The grade cuts each
  effect's list to a quarter to a half, but does not make it salient** (245 substances mention low platelets in a
  boxed warning or warnings section).
- **The population is the openFDA-keyed subset**: 175,458 of 262,032 records have no `openfda` block and are
  skipped, 36,375 of them in prescription format; the tool counts each skip reason, and DailyMed resolution is
  **#301**. Both misses hold against the unkeyed labels (checked by product-name prefix). **#301 done
  2026-12-03: the aspirin miss did NOT hold** (§ "The lab survey on the resolved population"). The PR #300 review
  found the potassium patterns matching salt names ("losartan potassium") and creatinine matching "creatinine
  clearance" dosing text; fixed, which moved only the potassium, creatinine and platelet rows of the table.
- **The interference section is thin and mixed**: 161 substances; of a 41 sample, 20 method interference (2 of
  them imaging), 10 real reference-range shifts, 5 empty, 6 misfiled by openFDA. Biotin has no Rx label.
- **MED-RT `CI_with` never states the role** (Hypokalemia lists QT drugs, Hyperkalemia lists causers) and matches
  11 of 26 test pairs; `induces` none. `Decreased Renal K+ Excretion [PE]` (48 members) is a mechanism seed.
- **Licences (checked 2026-11-27):** MedDRA BLOCKED (so OnSIDES and SIDER data); LOINC, read in full from the
  owner-supplied text (record §2.1), may be distributed beside drugref under its own notice but never inside the
  AGPL tables (no-change, no-derivative, field-of-use), and its Part File carries SNOMED CT; LiverTox and DILIrank
  public domain; CTCAE uncertain (MedDRA terms). **LiverTox's page refused a second fetch: re-read it by hand.**
- **Owner rulings 2026-11-27 (record §6):** analytes are drugref's own concepts, derived from MeSH, NOT from LOINC
  (which keeps LOINC's field-of-use clause out of reach), with no LOINC codes in drugref tables, so the consumer
  maps; statements key to the MeSH `condition` registry plus a condition → (analyte, direction) map. A later
  LOINC crosswalk (separately noticed) stays open.

## Lab effects: the model (#294 step 2, 2026-11-27) — `db/089`–`db/092`, tested on `drugref_test` only, suite 3768 → 3857 → 3888 (finalcheck)

[Design spec](superpowers/specs/2026-11-27-drugref-lab-effects-design.md) ·
[plan](superpowers/plans/2026-11-27-drugref-lab-effects-model.md). The schema and views ReportTriage codes against;
**no ingest yet**, so every label table is empty and the views are tested on fixture rows.

- **Owner rulings (2026-11-27):** statements key to drugref's own **analyte + direction**, each analyte derived from
  a MeSH descriptor (never LOINC), not to a MeSH condition: *INR high* has no condition (D019934 is a test), and
  *Acute Kidney Injury* would turn trimethoprim's creatinine rise into kidney injury. The condition the label named
  is kept as what it said (`lab_effect_term`). **The role is machine-read and unconfirmed**; no rule fired is
  `not_read`, never a default `causes`. A curator table holds the exceptions and special rulings.
- **`db/089`:** `lab_analyte` (7 analytes, the test set; `analyte_code` immortal, insert-only; one per MeSH
  descriptor *and specimen*), `lab_effect_section` (the grade; the interference section ranks 5, after precautions),
  `lab_effect_term` (14 terms; `condition_mesh_ui` is a MeSH UI, deliberately not an FK into the rebuildable
  `condition` projection; `via_pathway` marks bleeding → haemoglobin).
- **`db/090`:** `curated_lab_effect`, `db/058`'s sibling (AFTER floor, deferred single-live, signed as
  `curated_lab_effect/v1` with a published vector, released, exported, replayed, in `current_release`'s
  `re-curated` probe). Seven-column key: subject, analyte, direction, role, co-medication (coalesced to a kind + the
  nil UUID). `lab_effect_class_member` = `class_subtree` × `class_profile_member` (the class profiles' rule, NOT
  `class_rule_member`). `curated_lab_effect_reach`: one row per class ruling, `members uuid[]` (empty = reached no
  one, so no `db/082`-style marker table), written by `curation_lab_effect.snapshot_reach`.
- **`db/091`:** source **`SPL_LAB`**, writer `spl_lab_run`, and five empty `spl_lab_*` tables (label, subject,
  wording, label section, occurrence). Its own source so neither SPL rebuild deletes the other's rows.
- **`db/092`:** `lab_effect_label_evidence` (evidence grain), `lab_effect_label_statement`, **`lab_effect`** (the
  read view), **`lab_effect_coverage`** (five states), `gap_unconfirmed_label_lab_effect` (gap kind 21, key
  `LABEFFECT:<moiety>:<analyte>`, ranked by section).

**Traps a later change can still break.**
- **A ruling hides only the label readings it reviewed** (spec §13, owner rulings 2026-11-28, narrowing §12.1).
  A live moiety ruling removes a label reading from `lab_effect` only with the same analyte, co-medication and
  direction (or an `unspecified` RULING; a `high` ruling answers an `unspecified` reading under `high` only), and
  only if it is a `holds` in any role (how a misread role is corrected) or is in the reading's own role (or the
  reading is `not_read`). **A live `withdrawn` row answers no reading** (`db/096`). `db/092` rule 1 is stated once,
  in `lab_effect_open_label_statement` (each statement's unanswered `open_directions`; the view's current
  definition is `db/096`'s), which both `lab_effect` and the worklist read, so the two cannot drift. It must not
  read `lab_effect` itself: that joins `current_release`, and a pre-`db/081` database must keep its worklist. The
  question is per (moiety, analyte) and stays open while any reading is listed.
- **A class ruling never hides a member's label rows** (fewer rows is the harm direction). Only a member's own
  `does_not_hold` on the same key carves it out of a class `holds`; `cannot_establish` does not.
- **`ruled_no_effect` needs a co-medication-free `does_not_hold` for ALL FOUR roles**; `ruled_out_roles` shows a
  partial ruling, which falls through. The final review found one role or one combination reading as "no effect".
  A drug's own `cannot_establish` is ranked ABOVE it (finalcheck), so a class's four rule-outs never overrule it.
- **The writer refuses a class ruling that reaches no drug** (no member, or a MED-RT PK class); the replay
  reports a class ruling exported without its reach row and a reach row whose ruling is missing.
- **Every table with a `question_uuid` FK must be in `register_from_gaps`' DELETE guard**, or the first ruling
  citing its question aborts every later ingest. `curated_lab_effect` was missed and caught by the final review;
  `tests/test_question_delete_guard.py` now derives the list from the catalog.
- **Deferred minors from that review are #302** (no withdraw path for a mis-keyed ruling; cross-direction
  conflicts unsurfaced; no quote column yet; double rows under overlapping class rulings; typed idempotence;
  `citation_audit._TABLES`). The last two were fixed on 2026-12-01 (§ "Debt round: Rust in CI, router
  authentication, two #302 items"); the quote column came with `db/094`; the conflicts are reported and the
  double rows pinned since § "Debt round 2". **The first is done too:** a class ruling has `withdrawn` since
  `db/095` and a drug ruling since `db/096` (§ "A drug lab-effect ruling can be withdrawn"). #302 is closed.
- **Finalcheck (2026-11-28, +31 tests):** the §13 rulings, the coverage order, the reach refusal and replay checks
  above, `via_pathway` as `bool_and`, and the gaps the review found untested: the single-live guard fired by hand
  (`SET CONSTRAINTS ALL IMMEDIATE`; the `conn` fixture never commits), supersession and direction isolation in
  `lab_effect_coverage`, carve-out negatives, writer idempotence for class and co-medication keys, the drift probe.
- **Filter `lab_effect` on `query_direction`, not `direction`:** an `unspecified` row is listed under both.
- **`current_release` is LEFT-joined:** it has zero rows with no published release, and an inner join empties the
  view (pinned).
- **`via_pathway` is FALSE on curated rows** (a ruling states the analyte effect itself); only label rows inherit
  it from their terms.
- **The reach snapshot is written by the Python writer, not a trigger.** The reviewer service (Rust, step 4) must
  write it too, or class rulings it records will have no reach row.
- **The `ingest_run_writer` list was last set by `db/071`, not `db/067`** (the spec said `db/067`); `db/091` copies
  `db/071`'s.

## Lab effects: the first label ingest (#294 step 3, 2026-11-28) — `db/093`, SPL_LAB run 20 on `drugref_lab294`, suite 3888 → 4001

[Results record](superpowers/specs/2026-11-28-drugref-lab-effects-ingest-results.md) (figures, the test-set
comparison, the precision sample). Owner scoped the round: the ingest without quote windows.

- **Modules.** `ingest/spl_lab_terms.py` (14 term patterns + a keyword prefilter), `ingest/spl_lab_read.py` (role,
  direction, co-medication per term, sentence scope; the co-medication rules moved to `ingest/spl_lab_comed.py` in
  § "Lab effects: a co-medication in a heading"), `ingest/spl_lab.py` (corpus over the nine graded sections,
  subject rule, `combination`), `spl_lab_evidence.py` (COPY writers, `LAB_TABLES` clear order),
  `ingest/spl_lab_run.py` (orchestrator), `ingest/spl_lab_quote.py` (which spans earn a quote window, db/094),
  `drugref ingest spl-lab` (in `cli_spl.py`: `cli.py` is at the cap), replay adapter `spl_lab_run`, `tools/lab_effect_testset.py`, `tools/lab_effect_sample.py`.
- **`db/093`:** `spl_lab_label_subject.resolution` CHECK (db/051's five routes + `combination`), the
  resolved-iff-moiety CHECK, one subject row per label, and `spl_lab_label.effective_time` as **text** (db/091 had
  `date`; the first real run aborted on openFDA's `"2009103009"`).
- **Builder's calls awaiting the owner** (results record §2): OTC labels skipped; combination labels kept with no
  moiety; the two adverse-reactions rules; precedence interferes > more_dangerous > monitoring > causes.
- **Run:** 205,678 labels, 220,448 wordings, 508,900 readings, 7,765 statements over 1,656 drugs, 4,608 worklist
  questions, 10 min 30 s, 7.7 GB peak. 75.5% of kept labels are `absent_from_dailymed` (#301's population).
  Test set: 62/68 reproduced.
- **Precision sample** (n = 100, one independent scorer, owner's clinical read still owed): effect 80%, role 80.4%,
  direction 100%, co-medication 80% (Wilson lower bounds ~71%, direction 95.4%). The errors are tuning items,
  filed as **#304** (bleeding time read as bleeding is the largest; co-medication lists and wrong attachments next).
  Scored rows committed beside the results record.

**Traps a later change can still break.**
- **The section is NOT a reader input.** Readings are keyed per wording (`text_key`), and one wording can sit in
  two sections; a section-aware rule would need the occurrence key to change. The adverse-reactions rules read the
  wording's own heading / `<table` opening instead.
- **`TERM_KEYWORDS` must stay necessary for its pattern.** A keyword the regex does not require silently drops
  real mentions; `test_each_keyword_is_necessary` strips the keywords from a matching sample and requires the match
  to vanish. Add a sample there with every new term.
- **The direction has one home, `lab_effect_term`:** the orchestrator reads it and passes it to the pure reader.
  Do not add a Python direction map.
- **The co-medication is taken only AFTER a cue**, so the label's own drug as a sentence subject is never read as
  its co-medication; and a wording's own subject drugs (`own_moieties_by_wording`, across every label carrying it)
  are excluded too. "Potentiates the effect of warfarin" is no cue yet (metronidazole's INR statement carries none).
  Since #304: the earliest drug **or** class after the cue wins, a table reads none, and `with_salt_siblings` widens
  the own set by first word (see the next section).
- **Reading happens before `open_run`** (minutes); a crash there leaves no unfinished run row.
- **`spl_evidence._copy` takes `table=`** for the lab writer; its own pairing is unchanged.
- **`tools/lab_effect_sample.py` centres its window on the term** (`marked`): a table scope runs to 130k
  characters, and the first draw's scope-start cut lost the term on six table rows.
- **Memory:** the run holds every wording's text (~8.1 GB peak after #304). Fine on the dev machine; chunk the read if it
  must run smaller.

## Lab effects: reader tuning (#304, 2026-11-29) — no migration, SPL_LAB run 20 on `drugref_lab304`, suite 4001 → 4050

[Results record](superpowers/specs/2026-11-29-drugref-lab-reader-tuning-results.md). The six #304 items are in
`spl_lab_terms` / `spl_lab_read`, plus `spl_lab_run.with_salt_siblings`. Each is pinned by a test sentence
shortened from a mis-read row of the step-3 sample.

- **Run:** 503,425 readings (5,475 "bleeding time" mentions gone), 7,739 statements over 1,655 drugs, worklist
  4,603, class co-medications 2,403 → 9,837. Test set unchanged: 62/68, the same six rows.
- **Fresh sample** (`--seed 304`, a new scorer not given the rules): effect 86%, role 90.9%, direction 100%,
  co-medication 90% (Wilson lower bounds 77.9 / 83.1 / 95.7 / 82.6). Step 3 measured 80 / 80.4 / 100 / 80. The
  remaining patterns are listed in the record §3 and on #304. The largest is a co-medication named BEFORE the term
  or as a heading.
- **Builder's calls for the owner:** no co-medication from a table (a regimen table reads as the drug alone);
  first word as the salt link until #67; the new non-claim rules read `not_read`, never `not_an_effect`.

**Traps.**
- **The `bleeding` refusal relies on the possessive `\w*+`.** With a plain `\w*`, "bleeding times" backtracks to
  "bleedin" and the lookahead passes.
- **`_CROSS_REF` / `_DEFINITION` run before the table rule**, because the CTC "Grades:" footnote sits inside a
  table. `_zero_row` reads the cells after the term's own cell up to `</tr>`. A row with no values is not zero.
- **Of the #304 rules, only the contraindication and history rules can hide a reading** (`not_an_effect` leaves the read
  view; the older rule 8 precondition can too). They beat a causal verb, so each is bounded: a reason clause ("because",
  "since", ":") stops the contraindication reach, and the history rule needs the term within two words of "history of"
  with no causal verb between (`test_304_a_precondition_rule_does_not_hide_...`). Since #308 neither the history rule
  nor rule 8 reaches across an outcome verb (§ "Lab effects: reader debt").
- **Clause, not sentence, for the animal and interference cues.** The splitter keeps ";" inside a sentence, so
  `read_role` cuts the term's clause at ";" for `_ANIMAL` and `_INTERFERES`.
- **`with_salt_siblings` is a shortcut** (first word, case-folded, from `registry.by_name` inverted; counter-ion
  and chemical-prefix words in `_NOT_A_STEM` are never stems). Replace it with the #67 link when that lands.
- **The run figures predate the PR #306 review fixes** (results record, note before §2); none is re-measured.
- **A `not_read` stores no decline rule** (db/091's CHECK forces `role_rule` NULL). Since #307 the reader names
  it and the run summary counts it (§ "Lab effects: reader debt").

## Lab effects: quote windows (#294 step 3, 2026-11-29) — `db/094`, SPL_LAB run 21 on `drugref_quote294`, suite 4050 → 4068

[Results record](superpowers/specs/2026-11-29-drugref-lab-quote-windows-results.md). `spl_lab_wording_quote`
with its own deferred trigger `spl_lab_wording_quote_budget` (db/051's three rules plus: no quote on a wording any
label of the run carries in `drug_interactions`); `lab_effect_label_evidence` appends `quote_text`, `quote_start`.
The pure chooser is `ingest/spl_lab_quote.py`; the window rule is still `spl_quote.quotes_for`, unchanged.

- **Run 21:** 181,084 windows over 73,547 wordings (9,619 effect-carrying wordings excluded as
  `drug_interactions`), 5.8% of a quoted wording stored, 13.4% of the budget used; 94.9% of 7,717 statements cite
  a quoted span (99%+ outside `drug_interactions`). Test set unchanged at 62/68.
- **Builder's calls for the owner:** windows keyed on the READING (term, direction, role, co-medication), not the
  term (term-keyed measured 82.2% of statements); `not_an_effect` earns no window, `not_read` does; a wording in
  `drug_interactions` for ANY label is never quoted.

**Traps.**
- **The quote rows are written AFTER `spl_lab_label_section`** only for readability: the trigger is deferred and
  reads the sections at COMMIT, so the order inside the transaction does not matter. It does not read the DDI
  ingest's tables, on purpose.
- **`spl_lab_wording_quote` reuses `spl_evidence.QuoteRow`** (same columns), registered in
  `spl_lab_evidence._TABLE_FOR_ROW`; `LAB_TABLES` lists it FIRST (child of the wording).
- **Run 21's readings differ from run 20's** because of PR #306's review fixes, not the quotes (`not_an_effect`
  11,191 → 8,308, statements 7,739 → 7,717). The quote join adds no evidence rows: windows never overlap, so at
  most one contains a span.
- **The fixture's own sections are ~50 characters, so they are never quoted** (a ±60 window cannot fit 25% of
  them); `test_quotes_are_written_and_never_for_a_drug_interactions_wording` uses a long wording.

## Lab effects: reviewer review and signing (#294 step 4, 2026-11-29) — no migration, schema still ends at `db/094`, suite 4068, unchanged (the new signing vector joins an existing data-driven test)

[Design](superpowers/specs/2026-11-29-drugref-lab-effect-review-design.md),
[plan](superpowers/plans/2026-11-29-drugref-lab-effect-review.md). **Owner ruling 2026-11-29: the WORKLIST and
drug-subject rulings only.** The reviewer app works the gap kind `unconfirmed_label_lab_effect` (one item per
drug and analyte): queue rows; a panel with the open label readings, quoted evidence (bounded at 200 per pair, one
flat list the client groups) and the rulings with their history; one ruling at a time into `curated_lab_effect`
(append, supersede, idempotent, 409 on a stale form, CHECK/FK failures return 400); signing under
`curated_lab_effect/v1`, and pending signatures now include lab-effect rulings. The Rust payload is
byte-identical to the Python vectors, including a null-heavy vector added through
`tests/make_signing_vectors.py`. The shared query type lives in `reviewer_domain` (`LabEffectRecordQuery`).

**Traps.**
- **A ruling takes effect when SAVED, not when signed.** That is db/092's standing rule: a signature never gates
  a read. ReportTriage sees a GUI `holds` as confirmed at once.
- **Class-subject rulings came in the next round** (§ "Lab effects: class rulings", 2026-12-01). The Rust service
  writes the `curated_lab_effect_reach` snapshot and the "class reaches no drug" refusal together, as
  `curation_lab_effect.py` does; do not add a class write path without both.
- **Unasked special rulings (biotin interference) are not in the app.** With no question there are no structured
  evidence refs. Open owner question (lab-effects design §12): may a ruling hide readings only when it cites the
  pair's question?
- **The live tests need `db/100` now (`db/094` when this round shipped); `drugref_test` is at `db/078`.** Recipe in
  § "How to run / test" and `reviewer-service/README.md`.

**Builder's calls for the owner to confirm.** Co-medication choices are "none" plus those named by the pair's labels
and rulings (no free search). The preview does not predict which readings a ruling closes. `reviewed_by` stores the
display name, so after a rename re-saving the same ruling writes a new revision that needs signing (existing
signatures stay valid). A pair with no readings left: a new key is refused, an existing ruling stays revisable.
Evidence shown is capped at 200 per pair. A `not_read` reading never pre-fills a role.

**Filed from the final review (2026-11-29):** **#310** a "revise this ruling" action (**FIXED by PR #316**: the
owner ruled to keep a "Revise this ruling" button on each live ruling, prefilled from it; a mistaken `holds` that
closes the last reading takes the pair out of the worklist at once); **#311** show class rulings that reach the
drug in the panel (**addressed by the class-rulings branch**, § "Lab effects: class rulings"); **#312** the
duplicate `gap_kind` in `records.rs` and `decision_targets.rs` (**fixed 2026-12-09**, § "Debt round 4");
**#313** the 7px quote footer and the metrics grid at narrow widths (**fixed by PR #369**: footer 8px, two
columns at 760px and below, which the desktop window's 980 `minWidth` never reaches); **#368** the other 7px
and 6px text (**fixed by PR #372**; the owner ruled that **8px is the floor for text a reviewer must read to
check a record, not for all text**, so only `.lab-quote-warning`, `.provenance-card dd` and
`.signed-field-list dt code` went to 8px, and the 7px badges, pills and field labels stay on purpose; a new rule
that carries must-read text joins `MUST_READ_SELECTORS` in `tests/test_reviewer_app_css.py`; the warning showing
grey instead of amber inside open-reading cards was **#371**, **fixed 2026-12-10**: the rule is now
`.lab-quote .lab-quote-warning`, two classes, which outranks `.decision-revision small`); **#314** three
dev-only `npm audit` advisories (production: 0; **fixed 2026-12-16**, § "The reviewer app's `npm audit` is clean
again"); **#315** the ruling form's residual wording and input edge cases (**done 2026-12-19**, § "The ruling
form's wording and a hidden draft").

## Lab effects: class rulings (#294 step 4, #311, 2026-12-01) — `db/095`, tested on `drugref_test` copies only, suite 4068 → 4074

[Design](superpowers/specs/2026-11-30-drugref-lab-effect-class-rulings-design.md),
[plan](superpowers/plans/2026-11-30-drugref-lab-effect-class-rulings.md). **Owner rulings 2026-11-30:** a class
screen of its own (not a class picker in the drug panel), evidence from the members' label readings, **`holds`
only** from the GUI, a `withdrawn` state to take a class ruling back, a typed member count above 200 members. **The
schema ended at `db/095` with this round** (`db/097` since).

**What was built.**
- **`db/095`:** `curated_lab_effect.verdict` gains `withdrawn`, **class subjects only** (a CHECK refuses a moiety
  `withdrawn`; `db/096` has since lifted that); no view changes. The Python writer `curation_lab_effect.py` skips
  its "class reaches no drug" refusal for `withdrawn`, so a class that lost every member can still be taken back.
- **Service** (`reviewer-service`): `GET /v1/lab-effect-classes?q=` (only classes in `lab_effect_class_member`, plus,
  since § "#322 service minors", a memberless one with a standing ruling, with member counts; `q` at least 2 characters,
  `%` `_` `\` matched literally, 50 shown); `GET /v1/lab-effect-class-record?classUuid=&analyteCode=` (`analyteCode`
  optional since § "The class screen's default analyte"; members with their readings, own rulings and other class
  rulings, the analyte picker with members-with-readings counts, the class's ruling history, the `reach_digest`; one
  `REPEATABLE READ` snapshot); `POST /v1/lab-effect-class-rulings` (`holds` or `withdrawn`). Refusals: class reaches no
  drug 400 and membership digest changed 409 (both for a new or revised `holds` only: a withdrawal is never refused for
  membership); no member has a reading on the analyte 409 (a new key only: a revision or withdrawal carries the live
  row's citation); stale revision 409 (the drug path's text). Each write inserts the `curated_lab_effect_reach`
  snapshot, a withdrawal included. **`create_class` validates its own request** (not the route), so no caller could
  write a class `does_not_hold` before issue 321 part 2, though the database allows one. **Since issue 321 part 2** it
  also accepts `does_not_hold` (with the membership digest, as `holds`), behind the dry-run preview and the
  `no_effect_changed` guard (§ "Issue 321: a class "does not hold" from the reviewer app").
- **Signing:** pending kind `class_lab_effect`, target key `LABCLASS:<class uuid>:<analyte code>`, signed under
  `curated_lab_effect/v1` like a drug ruling; the Rust payload reproduces two new Python vectors (a class `holds`
  with a class co-medication, a class `withdrawn`). **Signing is never gated on membership.**
- **#311:** the drug record carries the live class `holds` rulings reaching its drug on its analyte (class name,
  source, direction, role, co-medication, `carved_out`), shown read-only under "From a class ruling".
- **Reviewer app:** a "Class rulings" sidebar screen: search, analyte picker, per-member evidence with a supports /
  contradicts / neither summary, a two-step ruling form whose preview lists every member and marks carve-outs,
  **Withdraw** on a live `holds`, **Re-assert** on a live `withdrawn`, **Revise to holds** and **Withdraw** on a live
  class `does_not_hold` (written by the Python CLI) (since issue 321: the button is **Revise** and keeps the verdict,
  and the app writes class `does_not_hold` rulings itself, § "Issue 321: a class "does not hold" from the reviewer
  app"). A reload that finds a changed `reach_digest` resets the draft and says so.

**Rulings that matter.**
- **`withdrawn` was class-only in this round; `db/096` extended it to drug rulings.** Every view reads a verdict by
  exact value and class rulings never answer readings (db/092 rule 4), so a live class `withdrawn` is read by
  nothing: members lose the class row and gain no `ruled_no_effect`. A moiety `withdrawn` would have answered
  readings under rule 1 and hidden label statements nobody ruled on, which is why `db/096` changes rule 1 in the
  same migration (§ "A drug lab-effect ruling can be withdrawn").
- **A class ruling never closes a drug's own readings** (rule 4, owner-confirmed 2026-11-30): each member's
  worklist item stays open. It saves the consumer a lookup, not the curator a drug-by-drug review.
- **Holds only in the GUI, until issue 321.** A class `does_not_hold` gives `ruled_no_effect`, drugref's only "no
  effect", to every member it covers with no statement of its own, including members whose labels were never read:
  **#321**. Since `db/103` (#321 part 1) it covers only the members in its reach snapshot that are still members,
  never a joiner (§ "A class "does not hold" covers only its snapshot"). Since issue 321 part 3 the GUI records a
  class `does_not_hold` too, behind a dry-run preview that names every drug it would give "no effect" (§ "Issue 321:
  a class "does not hold" from the reviewer app").
- **The 200-member typed count** (`COUNT_CONFIRMATION_THRESHOLD` in `reviewer-app/src/lib/classLabEffects.ts`, its
  one home): strictly more than 200 members means typing the count to submit; it applies to withdrawals too. The
  service does not enforce it (a screen slip guard; the Python writer has none). No class is refused for size.
- **One member read in the write.** The digest check and the reach snapshot come from the same member read, taken
  once inside the write transaction, so the snapshot equals the membership the digest check approved (under READ
  COMMITTED, an ingest that commits after that read and before ours is not in it; Python's `snapshot_reach` has
  the same window). **The record does the same:** `load_class_in` reads membership once (`members_of`) and the
  member list, the per-member reads and `reach_digest` all come from that array (`digest_of` sorts in SQL). The
  write and signing return a record read under READ COMMITTED, where a second membership read could pair an old
  member list with a new digest, and the next `holds` would pass the digest check for members nobody previewed.
- **Absence is never contradiction.** A member's stance on a draft is "contradicts" only for its own
  `does_not_hold` on the drafted key or readings (same co-medication) all in the opposite direction; "labels read,
  nothing found" and "no label read" count as neither. So does a member whose readings are all under another
  co-medication. "Supports" counts a reading in the drafted direction in ANY role (spec §5.2). The rule's one
  home is `memberStance` in `reviewer-app/src/lib/classLabEffects.ts`.
- **A lost reply is not "nothing saved".** The service commits before it replies. When the shell reports "cannot
  reach the review service" or "returned invalid JSON" for a class write, the screen reloads the record and says
  the ruling may or may not have been recorded (`isUnconfirmed` on the shell's `CommandError` since § "Debt round
  4"; a text pattern before). The drug form has had the same branch since then too (`LabEffectRulingForm.svelte`).
- **The Python writer refuses a class `withdrawn` on a key with no live ruling** (`ValueError`): a slip in the
  direction or role would otherwise report a write and leave the real ruling live. The Rust request already
  required `expectedRevisionId` to withdraw.

**Measured** (`EXPLAIN ANALYZE`, read-only, on `drugref_quote294`): the class record for "Cellular or Molecular
Interactions [MoA]" (**3,626 members**) and potassium loads in **~1–2.3 s** (2.05–2.28 s on a colder cache,
0.94–1.01 s on a warmer one; the first version took 4.3 s, until the member list was read once and bound as a
`uuid[]`). The all-analyte picker count dominates (~1.1–1.3 s cold). The drug panel's reaching-class-rulings
query took **22.8 ms** with four live class roots, including the 3,626-member "Cellular or Molecular Interactions
[MoA]" (`EXPLAIN ANALYZE` on `drugref_quote294`, final review 2026-12-01).

**Traps.**
- **The live Rust tests need `db/103` now (`db/095` in this round):** a `drugref_test` copy migrated forward
  (`reviewer-service/README.md`; this round used `drugref_review_class_scratch`). Never a lab database.
- **No live GUI walk against a running service was done** (live mode is Tauri-only). The screens were walked in the
  browser preview with Playwright on a throwaway fixture; the service side is covered by the live Rust tests.
- **An unknown analyte on a `holds` write is a 409, not a 404** (accepted: nothing is written and the GUI only
  sends codes from a loaded record).
- Files over the cap, tracked: `reviewer-service/src/signing.rs` 1,305 and `reviewer-app/src-tauri/src/signing.rs`
  902 grew by dispatch lines only (#295); `reviewer-service/src/decisions.rs` 652 is unchanged in size.

Code map: `db/095_lab_effect_withdrawn.sql` · `reviewer-domain/src/class_lab_effects.rs` (wire types, key parse,
request validation) · `reviewer-service/src/class_lab_effects.rs` (search, record), `class_lab_effect_members.rs`
(per-member reads, `reaching_class_rulings`), `class_lab_effect_write.rs`, `class_lab_effect_signing.rs`,
`lab_effect_rows.rs` (insert, live row and supersede shared with the drug path), `live_class_seed.rs` (test seed) ·
`reviewer-app/src/ClassLabEffects.svelte`, `ClassRulingForm.svelte`, `ClassMemberTable.svelte`,
`lib/classLabEffects.ts` (stance, summary, the 200 threshold).

## Debt round: Rust in CI, router authentication, two #302 items (#317, #319, #302, 2026-12-01) — no migration, suite 4074 → 4079

Four small items that needed no owner ruling. No schema change, no ingest, no figure moved.

- **CI now runs the Rust tests (#317).** `.github/workflows/ci.yml` has a `rust` job: `cargo fmt --check`, `cargo
  clippy --all-targets --locked -- -D warnings` and `cargo test --locked`, once each for `reviewer-domain` and
  `reviewer-service`. This covers the tests that reproduce the Python signing vectors byte for byte, so a change
  to the Rust payload that `drugref verify` would reject now turns the PR's checks red. (Red, not blocked:
  `main` has no required checks.) **The toolchain is pinned in the workflow** (`RUSTUP_TOOLCHAIN`, the one home
  for that version): clippy runs with `-D warnings`, and a floating `stable` would turn an unrelated PR red on
  the day a new Rust adds a lint. Raise the pin on purpose, in a PR that fixes what the new lints find.
  **`reviewer-domain/Cargo.lock` is committed now** (it was git-ignored as a library crate's lock): `--locked`
  fails when a crate has no lock file, and that was the job's first red run. **Not in CI (#324):**
  `reviewer-app/src-tauri` (needs the Tauri system libraries and a built frontend). The `#[ignore]` live tests
  were left out here too and run in CI since § "Debt round 2". No build cache: a cold build of both crates is a
  few minutes.
- **Every authenticated route is tested through the router (#319).** `reviewer-service/src/router_auth_tests.rs`
  sends one well-formed request per authenticated route (30 of them) through `router()` with no token, a
  non-bearer scheme and an empty bearer, and expects 401 each time. It needs no database: the pool is lazy and
  points at a closed port, so a handler that skips the check and reaches the database answers 500 and fails the
  test (checked by deleting the call from `departures::list_handler`). **The requests must be well-formed**:
  axum parses the path parameters, query string and JSON body before the handler runs, so a malformed request is
  refused with 400/415/422 whether or not the handler authenticates. The bodies are built from the request
  types, so a changed field is a compile error; the query strings are written by hand, so a renamed query field
  fails the test with 400 instead. A second test counts the `get` / `post` / `put` / `delete` calls in
  `router()`'s source and compares the total with the list plus the open routes (`/health`, the two bootstrap
  routes, login; the number is `PUBLIC_HANDLERS` in the test), so **a new route must be added to the list or the
  test fails**. That count sees only those four methods inside `router()`, so the test also refuses every other
  way of adding a route (`patch`, `any`, `on`, `.merge`, `.nest`, `.route_service`, `.fallback`, ...) until it is
  taught to count it, and refuses a case listed twice. `tower` (MIT, already in the tree through axum) is a new
  dev-dependency, for `oneshot`. The `.validate()` call each handler makes after authenticating (#326 item 2) is
  tested since § "Debt round 3". The session check itself (`store::authenticate`: an unknown token, an expired or
  revoked session, an inactive reviewer; `require_admin`'s 403) needs a database and is tested since § "Debt
  round 2", which also finishes #293's router-auth item.
- **#302, typed idempotence.** `record_lab_effect_ruling` and `record_property_ruling` compare the caller's
  values with the live row to decide whether anything changed. The database returns `question_uuid` as a `UUID`,
  so a caller passing the same id as a `str` never matched and wrote a new row on every call (one more
  superseded row for every release archive to carry; a manifest lists live rows only). Both writers now convert
  the id to a `UUID` before comparing. The three writers in `curation.py` have no such comparison.
- **#302, the census.** `curated_lab_effect` was missing from `citation_audit._TABLES`, so
  `tools.citation_census` never reported a lab-effect ruling citing the wrong question. It is listed now, and
  `tests/test_citation_audit.py` compares `_TABLES` with the catalog (every `curated_*` table with a foreign key
  into `open_question`), the same way `tests/test_question_delete_guard.py` checks the delete guard. A class
  ruling can cite no question (the question asks about a drug), so the census keys on `subject_moiety_uuid`, not
  the generated `subject_uuid`; a test pins that. The census errors on a database older than `db/090` (no
  `curated_lab_effect` table), as it already did below `db/058`.

## Debt round 2: live Rust tests in CI, the session check, #302's conflicts (#297, #324, #326, #302, 2026-12-01) — no migration, suite 4079 → 4094

Items that needed no owner ruling. No schema change, no ingest, no figure moved.

- **#297 was already fixed; confirmed and closed.** PR #316 (`cc0813a`) made both queue tests read the page and its
  authoritative counts in one `REPEATABLE READ` snapshot, which is the issue's first fix option, but the issue stayed
  open and HANDOVER still listed it as blocking #324. Checked on a database that already held earlier runs' rows, the
  condition under which the issue reproduced 6 failures out of 6: six parallel `cargo test -- --ignored` runs, all
  green.
- **CI runs the live Rust tests (#324 part 1).** The `rust` job has a Postgres service and three more steps, for
  `reviewer-service` only: install `uv`, `drugref migrate` into the empty service database, then
  `cargo test --locked -- --ignored --test-threads=1`. They sit in the existing job, not a new one, so the crate is
  built once and the toolchain pin is not restated. **The live tests need no ingested data**: all of them pass on an
  empty database with every `db/*.sql` applied (checked locally before the job was written), because each seeds its
  own rows. They cannot pass by skipping: a live test panics when `DRUGREF_REVIEW_TEST_DATABASE_URL` is unset or
  unreachable. A service cannot be started for one matrix entry, so `reviewer-domain` gets an idle one. **Still not in
  CI (#324 part 2):** `reviewer-app/src-tauri`.
- **The session check is tested (#326 item 1; finishes #293 item 2).** `reviewer-service/src/router_session_tests.rs`
  is one live test through `router()`: an unknown token, an expired session, a revoked session and an inactive
  reviewer's session each get 401, and a reviewer's token on an administrator route gets 403. Each refusal is paired
  with a control that is let in, so a 401 can only come from the one thing the case changes. Sessions are inserted
  straight into `auth_session`, back-dated: the service can only issue a session that is live now. **Checked by
  removing each guard in turn** (`s.expires_at > now()`, the revocation anti-join and `p.active` in
  `store::authenticate`; `require_admin` in `list_users`): the test failed four times out of four, naming the case.
  Before this, all four removals left every test green. The `.validate()` call in each handler (#326 item 2) is
  tested since § "Debt round 3".
- **#302 item 2, cross-direction conflicts are reported.** `db/092`'s carve-out compares directions exactly, so a
  class `holds ... unspecified` and a member's `does_not_hold ... high` (or the reverse, or a drug's own two rulings)
  both stay live and the view still lists the drug under `high`. That errs toward showing more, so the view is
  unchanged. `lab_effect_audit.direction_conflicts` lists every such pair, and **`drugref audit lab-effects`** prints
  them (exit 0 none, 3 any). The query reads the `lab_effect` view itself joined to the drug's own live
  `does_not_hold` rows, so it reports exactly "the view says yes where a ruling says no" and cannot drift from the
  carve-out rule. `high` against `low` is not a conflict (two different questions), and the same direction is the
  carve-out. Nothing runs this audit automatically, and the reviewer app does not show it.
- **#302 item 4, two rows for one drug is intended and pinned.** Two class `holds` on the same key that both reach a
  drug give two `lab_effect` rows, each with its own `curated_lab_effect_id`, onset, method and
  `reached_via_class_uuid`. Merging them would drop one ruling's provenance. A consumer counting DRUGS counts
  `DISTINCT subject_uuid` (`tests/test_lab_effect_read.py` pins the two rows; the living decision record says so). The
  view's catalog comment was not changed: that needs a migration, and it already warns that one fact can have several
  rows.
- **#302 item 3 was already done** by `db/094` (`quote_text` and `quote_start` appended to
  `lab_effect_label_evidence`).
- **#302 item 1 was half done and half an owner call in this round.** A class ruling could be withdrawn (`db/095`); a
  DRUG ruling could not, so one filed under the wrong role or direction could only be revised, on that wrong key, to
  `does_not_hold` or `cannot_establish`. Either is a clinical statement about a key the curator never meant to rule
  on, and either keeps that key's label readings answered. **The owner ruled the same day: build a drug-side
  `withdrawn`** (§ "A drug lab-effect ruling can be withdrawn").

## A drug lab-effect ruling can be withdrawn (#302 item 1, 2026-12-01) — `db/096`, `db/097`, suite 4094 → 4109

**Owner ruling 2026-12-01:** "Mis-keyed rulings are likely to happen once we have multiple clinicians working on
rulings", so a drug ruling is taken back with `withdrawn`, as a class ruling is. **This closes #302** (all six of
its minors are done). **The schema now ends at `db/097`** (the final check's CHECK, below).

**What a withdrawn drug ruling means.** It is the live row on its key and it states nothing: not "no effect", not
"cannot be established". The label readings the ruling had answered are listed again by the read view and go back
on the worklist. It carves the drug out of no class ruling and counts for no coverage state. The curator then
rules on the key they meant.

**What was built.**
- **`db/096`** does two things that must not be separated. The CHECK now lets a moiety carry `withdrawn` (a class is
  unchanged: `holds`, `does_not_hold` or `withdrawn`, never `cannot_establish`). And `db/092` rule 1
  (`lab_effect_open_label_statement`) skips a `withdrawn` row, so it answers no reading. Without the second half a
  withdrawal would hide a label statement with nothing in its place, which is why `db/095` had refused it.
- **Python** (`curation_lab_effect.py`): the "nothing to withdraw" refusal covers a drug too; a drug withdrawal
  writes no reach row.
- **Domain** (`reviewer-domain`): `check_withdrawal` is the one rule for both requests: a withdrawal must name the
  revision it takes back and carries no onset or method. `lab_effects.rs`'s unit tests moved to
  `lab_effects_tests.rs`, verbatim except the one test that asserted the removed refusal (the file had reached 522
  lines; 47 tests before and after).
- **Service** (`reviewer-service`): `lab_effects::create` needed one guard (a withdrawal with no live ruling on the
  key is a 400, so the rule holds for callers that skip the route's validation). The write itself was already
  generic. The withdrawal is pending a signature like any revision (`withdrawn · role · direction`).
- **App** (`reviewer-app`): each live drug ruling has "Withdraw this ruling" next to "Revise this ruling". It opens
  the same form with the fields locked, a preview that says what a withdrawal does and does not state, and "Record
  withdrawal". A withdrawn key shows "Taken back" and "Rule on this again" (the verdict starts unchosen). After
  the write the panel lists the readings that are open again, by diffing the two records as it does for closures.

**Traps.**
- **A new reader of live moiety rulings must name the verdicts it wants.** One that takes "any live row" treats a
  withdrawn row as a ruling. `db/092`'s other readers already name them (`holds`, `does_not_hold`,
  `cannot_establish`), so only rule 1 changed. **One such reader existed in the service:** the class screen's
  "own rulings" column (`own_rulings_by_member`) listed a withdrawn drug row as the member's ruling. It now leaves
  it out; a live test pins it.
- **The harm case is pinned by mutation.** Deleting rule 1's `x.verdict <> 'withdrawn'` line from `db/096` fails
  `test_a_withdrawn_drug_ruling_answers_no_reading` for all three verdicts (2026-12-01).
- **The browser preview reopens nothing.** Its stand-in record keeps no closed readings, so after a preview
  withdrawal the panel says "It reopened no reading". Real data is diffed from the database's two answers.
- **No signing vector was added.** A drug withdrawal has the field set of any drug ruling with another verdict
  string; the class vectors differ because of the reach digest.

**Final check (2026-12-01, PR #328; suite 4102 → 4109, `reviewer-domain` 47 → 48).**
- **`db/097`: a withdrawal carries no onset and no method**, as a CHECK. Before, only the service route's
  `validate()` refused it; the Python writer and `lab_effects::create` itself did not, so a signed row could
  carry detail about an effect nobody asserts.
- **A withdrawn key cannot be withdrawn again.** Both "nothing to withdraw" guards tested only "no live row", and a
  live `withdrawn` row is live, so another reviewer (or a new label release) wrote a second withdrawal to sign.
  The Python writer now refuses it but keeps the identical repeat a no-op (a curation file is re-run). The
  service refuses any repeat with a 400 (`lab_effect_rows::refuse_empty_withdrawal`, called by the drug AND the
  class write; the class path had the same gap since `db/095`).
- **"Nothing is stated" was wrong when a class ruling holds on the same key.** A withdrawn drug row carves
  nothing out, so withdrawing a carve-out (or a wrong `holds` under a class `holds`) leaves the effect stated for
  the drug through the class. The withdraw preview, the success banner and the "Taken back" note now say "this
  drug has no ruling of its own" and name the class (`labEffectOutcome.ts` `classesRulingOnKey`, read from the
  record's `classRulings`). The browser preview's record carries one class ruling so this case can be walked.
- **A revision that reopens readings lists them** (a `holds` revised to another verdict stops answering other
  roles); before, the banner only said what the revision closed.
- **Tests added:** a drug withdrawal is signed end to end (`live_lab_effect_signing_round_trip`); each arm of
  `check_withdrawal`; a member's own `holds` withdrawn under a class ruling; a withdrawn `high` beside a live
  `low` on an `unspecified` reading; the chain after "rule again".
- **Stale statements fixed** in the decisions index ("only a class ruling can be withdrawn"), the user manual
  (the drug section had no Withdraw flow) and the rule-1 trap above.
- **Lodged:** **#329** a pin that every reader of live moiety rulings names its verdicts; the new TypeScript
  helpers were added to **#318** (no test runner).

**Verified.** `uv run pytest` 4109 passed; `cargo test` in both crates; the 50 live service tests on an empty
database migrated to `db/097` (`drugref_review_fc328`, dropped afterwards); `npm run check`; the withdraw flow
walked in the browser preview with Playwright (withdraw, preview, record, rule again; in the final check, a
carve-out withdrawn under a class ruling). **Not done:** a live GUI walk against a running service (live mode is
Tauri-only), and no lab database was migrated to `db/096` or `db/097`. The reopened-readings list is not
reachable in the browser preview (its stand-in reopens nothing), so it was type-checked only.

Code map: `db/096_lab_effect_drug_withdrawn.sql`, `db/097_lab_effect_withdrawn_no_detail.sql` ·
`src/drugref/curation_lab_effect.py` · `reviewer-domain/src/lab_effects.rs` (`check_withdrawal`) and
`lab_effects_tests.rs` · `reviewer-service/src/lab_effects.rs` (`create`), `lab_effect_rows.rs`
(`refuse_empty_withdrawal`) and `class_lab_effect_members.rs` (`own_rulings_by_member`) ·
`reviewer-app/src/LabEffectReview.svelte`, `LabEffectRulingForm.svelte`, `lib/labEffects.ts` (`withdrawRequest`),
`lib/labEffectOutcome.ts` (`reopened`, `classesRulingOnKey`).

## Debt round 3: three test pins (#329, #326 item 2, #293 item 1, 2026-12-02) — no migration, suite 4109 → 4111

Items that needed no owner ruling. Tests only: no schema change, no ingest, no figure moved, no behaviour changed.
`reviewer-service` goes from 25 to 26 database-free tests and from 50 to 52 live ones.

- **Every reader of `curated_lab_effect` is listed with the verdicts it wants (#329).**
  `tests/test_lab_effect_reader_contract.py` counts, per file, how often the table is read across `db/**/*.sql`,
  `src/drugref/**/*.py`, `tools/` and `reviewer-service/src/**/*.rs`, and compares that with a hand-written list. A read
  is the table after `FROM`, `JOIN` or a comma, a use of the Rust SQL fragment `PAYLOAD_SELECT`, or a call of the Rust
  helper `live_ruling` (the final check added the last two and the comma: each hands a caller a row of any verdict that
  the first version did not count). Each entry says which verdicts the reader names, why it takes every row on purpose,
  or that it takes one row by id. A new read changes a count, the test fails, and its message tells the author that a
  live row can be `withdrawn` (`db/096`). **It is a count, not a check that the statement mentions `verdict`:** `db/092`
  reads the table into a CTE and names its verdicts up to 40 lines later, so no window around the `FROM` can tell a
  correct reader from a wrong one. The pin cannot judge the SQL; it makes the question unavoidable. **Not seen by it**
  (the file lists each, and says which are safe and which are not): code that builds the table name from a variable (for
  example `overlay.supersede`, export, replay, `signatures.py`; all carry every row and decide nothing clinical),
  readers of the views, test files, a read swapped for another in one file, and a second shared fragment or helper until
  its name is added to the pin. `db/092`'s first rule 1 is listed too, although `db/096` replaced it: an applied
  migration's text does not change.
- **A handler that stops validating now fails a test (#326 item 2).** `reviewer-service/src/router_validation_tests.rs`
  sends the request list of `router_auth_tests.rs` again, with a live administrator session, and expects 400 **with the
  validation's own message** for each of the 19 routes that validate, plus the public bootstrap route. The messages are
  written out by hand in `REFUSALS`. A 400 alone could come from anywhere; these texts exist only in `reviewer-domain`.
  (The final check added a 20th entry, `GET /v1/lab-effect-record`: its key is parsed behind the handler and the text is
  the service's own.) **Checked by deleting each of the 20 validation statements in turn** (the 19 `.validate()` calls
  in `lib.rs`, `signing_routes.rs`, `ack_signing.rs`, `departures.rs` and `class_lab_effect_write.rs`, and
  `validate_signing_key_fingerprint`): 19 failed the test and one (`review_queue`) no longer compiled, because its
  validation changes the type. Before this, deleting one left every test green, with two exceptions: `review_queue`'s
  (the same compile error) and the one in `create_class`, which sits in the inner function and was already caught by
  `live_class_does_not_hold_is_refused`. Three requests in the shared list were valid and were made invalid (`?page=0`,
  ruling id 0, profile revision 0); the 401 test does not care, because the token check comes first. **The issue's other
  option, moving validation into each inner function, was not taken:** it rewrites the functions behind about 18
  handlers to get what one test now pins. A second, database-free test makes every AUTHENTICATED route appear in exactly
  one of three lists: `REFUSALS`, `PARSED_BEHIND_THE_HANDLER` (two routes with a query string and nothing to refuse) or
  `NO_INPUT`. It also counts the `Query<..>` extractors in the handler files against the requests that carry a query
  string, so a handler with an all-optional query cannot be filed as taking no input. The public routes are outside it
  (bootstrap is pinned by hand in the live test; login has no validation step).
- **TRAP found on the way: a live test that seeds an administrator must follow `live_accounts.rs`.** The first
  version seeded one named `s<uuid>` without the account tests' lock, and
  `live_account_administration_round_trip` then failed on every later run against that database (it needs a
  database whose only administrators are named `live-admin-test-*`, which it retires). `seed_reviewer` now names an
  administrator with `TEST_ADMIN_PREFIX`, and the validation test holds `live_accounts::serialise`. The whole
  ignored set was run twice in a row on one database to confirm.
- **The class grain of the departures list has a live test (#293 item 1).**
  `live_class_departure_lists_both_sides_leavers_by_name` (`departures.rs`) seeds a class x class ruling with two
  members on each side (`live_graded_seed::seed_class_ruling`; a plain INSERT, because only the Python CLI writes
  class rules) and removes one drug from each class. It asserts one departure, the subject shown by its class name,
  three departed pairs, and both leavers (the subject-side one too) each beside its own UUID. The two leavers'
  names sort opposite to their UUIDs, so a list that ordered one array by UUID and the other by name would fail.
  **Checked by breaking `LIST_SQL` twice** (names ordered by UUID; the class-name join disabled): the test failed
  both times.

**Verified.** `uv run pytest` 4111 passed; `cargo fmt --check`, `cargo clippy -D warnings` and `cargo test` in
`reviewer-service` (26 passed); the 52 live tests twice on a `drugref_test` copy migrated to `db/097`
(`drugref_review_debt329`, dropped afterwards). The final check (PR #330 review) changed tests and comments only
and was verified the same way (`drugref_review_fix330`, dropped). **Not done:** `reviewer-domain` and the reviewer
app were not touched and not re-run.

Code map: `tests/test_lab_effect_reader_contract.py` · `reviewer-service/src/router_validation_tests.rs`,
`router_auth_tests.rs` (the shared request list), `router_session_tests.rs` (`seed_reviewer`, `seed_session`),
`live_graded_seed.rs` (`seed_class_ruling`), `departures.rs`.

## The service `signing.rs` split (#298, #331, 2026-12-02) — no migration, no behaviour change, test count unchanged

`reviewer-service/src/signing.rs` was 1,306 lines (844 of code, a blank line, 461 of tests). It is now four files, each
under the ~500-line cap. Every function body moved unchanged; only the `use` lines, the module headers and the
visibility of two constants differ.

- **`signing.rs` (436 lines)** keeps the ruling path: the payload rows, `pending` (the unsigned queue), `challenge`,
  `submit`, `challenge_at`, the two `*_fields` builders and `named_fields`.
- **`signing_core.rs` (267)** holds what ruling signing and acknowledgement signing (`ack_signing.rs`) share:
  `insert_signature`, `parse_signed_at`, `ensure_fresh`, `verify_detached`, `ensure_active_enrolment`,
  `format_timestamp`, `decode_hex`, `encode_hex`, and their five unit tests. `ED25519_ALGORITHM` and
  `ACTIVE_KEY_STATUS` became `pub(crate)` because key enrolment uses them too.
- **`signing_keys.rs` (273)** holds key enrolment: `list_keys`, `enrol_key`, `replace_key` and their two row types.
  **This goes one step past the issue**, which proposed leaving enrolment in `signing.rs`: with only the shared
  helpers and the tests moved out, `signing.rs` was still about 690 lines.
- **`live_signing.rs` (361)** holds the one live test, `live_detached_signing_round_trip`, following
  `live_ack_signing.rs`. It is no longer inside a `mod tests`, so rustfmt re-joined eight statements that the shallower
  indent now fits on one line (three `sqlx::query` inserts, four `.any(...)` closures, one `.find(...)` closure). Its
  name is unchanged, so `cargo test live_detached_signing_round_trip -- --ignored` (`reviewer-service/README.md`) still
  finds it.
- **No re-exports.** The callers import from the module that owns the item (`ack_signing.rs`,
  `lab_effect_signing.rs`, `signing_routes.rs`, `live_ack_signing.rs`, `class_lab_effect_signing_tests.rs`).
- **How the move was checked:** the script that cut the file asserted the first and last line of every range; after
  it, every non-blank line of the old file was looked up in the four new ones ignoring indentation. Nothing was lost
  except the old `use` block, the old one-line module header, the private spelling of the two constants and the eight
  re-joined statements above.
- **`decisions.rs` got the same treatment (#331, filed and done in this round).** It was 650 lines and was noted as
  over the cap with no issue. Its two live tests (`live_decision_revision_round_trip`,
  `live_decision_is_observed_as_a_graded_pair`) moved to `live_decisions.rs` (212 lines); `decisions.rs` is 444 and
  keeps its one unit test. No code line changed; the module header gained a pointer to the live tests. **No file in
  `reviewer-service/src` is over 500 lines now.**
- **At the cap, not over it:** `reviewer-service/src/lib.rs` is 500 lines (six lines added: four `mod` lines and two
  `#[cfg(test)]` attributes) and `lab_effect_signing.rs` is 500. The next handler added to `lib.rs` must go to a routes
  module, as `signing_routes.rs` did.

**Verified.** `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --locked` in
`reviewer-service`: 26 passed, 52 ignored, 78 listed, the same three numbers as before the move. The 52 live tests
passed on a `drugref_test` copy migrated to `db/097`, once after each move (`drugref_review_split298_scratch`,
`drugref_review_split331_scratch`; both dropped). `uv run pytest` passed with the total unchanged (§ "How to run /
test"). **Not done:** `reviewer-domain` and the reviewer app were not touched and not re-run in that PR; the sibling
split of the native `signing.rs` is the next section.

Code map: `reviewer-service/src/signing.rs`, `signing_core.rs`, `signing_keys.rs`, `live_signing.rs`, `decisions.rs`,
`live_decisions.rs`.

## The native `signing.rs` split (#295, 2026-12-02) — no behaviour change, test count unchanged

`reviewer-app/src-tauri/src/signing.rs` was 905 lines. It is the device-side key-custody code, so it has its own PR.
It is now three files, each under the ~500-line cap. Every function body moved unchanged.

- **`signing.rs` (414 lines)** keeps `SigningClient`, the eight Tauri commands, the challenge checks and `encode_hex`.
- **`signing/vault.rs` (368)** holds the Stronghold vault: `VaultPaths`, `OpenVault` (the Argon2id key derivation and
  the snapshot), the salt and fingerprint files, `public_key`, `execute`, `private_key_location`, `sign_locally`, and
  the two vault tests. `stronghold_vault_survives_restart_without_exposing_private_bytes` is unchanged.
- **`signing/tests.rs` (154)** holds the other six unit tests. Without this the file was still about 575 lines.
- **The vault is a PRIVATE CHILD module of `signing`, not a sibling `src/vault.rs`** (the issue said "its own
  `vault.rs`"). Before the move every vault item except `sign_locally` was private to `signing`. A sibling module would
  have needed those items `pub(crate)`, which lets any module of the app open the vault or run a Stronghold procedure.
  As a child, its items are `pub(super)`: visible to `signing` and to nothing else, the same reach as before. The one
  item other modules use, `sign_locally`, is re-exported from `signing`, so `ack_signing.rs` is untouched.
- **What is not verbatim:** the `use` lines, the module headers, `pub(super)` added to fifteen declarations in
  `vault.rs`, and one `assert!` that rustfmt re-joined at the shallower indent. Checked the same way as the service
  split (range asserts in the script, then every old line looked up in the new files).
- `SigningClient::paths` and the four file-name constants stay in `signing.rs`: `paths` is a private method, and
  `vault.rs` may call it because a child module sees its parent's private items, so nothing needed widening.

**Verified.** In `reviewer-app/src-tauri`: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`,
`cargo test --locked` 11 passed, the same 11 as before (the two vault tests are now named `signing::vault::tests::*`).
**Not done:** CI does not build this crate (#324 part 2), so these results are from one developer machine (macOS) only;
no live GUI walk; the frontend was not rebuilt (no TypeScript changed).

Code map: `reviewer-app/src-tauri/src/signing.rs`, `signing/vault.rs`, `signing/tests.rs`.

## The lab survey on the resolved population (#301, 2026-12-03) — no migration, suite 4111 → 4125

`tools/lab_effect_survey.py` kept only openFDA-keyed labels (an `openfda` block saying prescription, one substance
name): 32,998 labels, 1,931 substances. **`--dsn` now keys every label by the subject the lab ingest already
recorded** (`spl_lab_label_subject`), so the DailyMed resolution is the ingest's, not a second 17.6 GB scan.
The run went on `drugref_lab304` (SPL_LAB run 20, same openFDA export). Without `--dsn` nothing changes.

- **The rule:** a keyed OTC label is skipped first (the ingest never read it); otherwise the label's
  `(set_id, version)` is looked up, the set_id read as `spl.extract_section` reads it. A label the ingest dropped
  for carrying none of its sections (blank text is absent, `spl.extract_section`) is `no_section`, as the ingest
  counts it; any other label the run does not hold is `not_in_ingest`, never guessed, and `main` refuses the run
  when there is one (another export). `subjects_from_rows` refuses an unknown resolution, a repeated label (two
  runs side by side), and a name — blank included — off the resolving routes or missing on one (db/093's CHECK).
  `survey` refuses a skip reason it would not print. A blank `--dsn` is refused, not read as "no `--dsn`". The
  output gains `population` and `kept_by_route`.
- **Figures** (the source evaluation's §3.1 addendum): 44,491 labels over 2,311 moieties (31,646 openFDA UNII,
  12,804 DailyMed moiety, 41 DailyMed salt). Test set 67/68 (was 66), 64 in a boxed warning or a warnings or
  precautions section (was 63). **Aspirin's miss was the filter**: one single-substance Rx label,
  DailyMed-resolved, names bleeding in warnings and cautions. **Trimethoprim and the INR still misses.** Every
  effect's mention counts grow by a fifth to a third; the grade still cuts each to a quarter to a half.
- **Traps:** 2,311 is MOIETIES at drugref's grain, salt and base apart (#67): 439 names also appear with a salt
  suffix, so at most about 1,870 distinct drugs (fewer where one base has several salts). Of the 29,132 unkeyed
  prescription-format labels still skipped, 27,823 are absent from the DailyMed release (a release gap), 1,035
  combinations, 176 unresolved, 98 `no_section` (present but blank). Overall `no_section` is 6,777, the ingest's
  own count, and `not_in_ingest` is 0, so the run and the export agree (re-run after the PR #334 review).

Code map: `tools/lab_effect_survey.py` (`subjects_from_rows`, `load_subjects`, `label_subject`),
`tests/test_lab_effect_survey.py`.

## The GUI's unsigned-ack list verifies signatures (#299 option 1, 2026-12-03) — `db/098`, suite 4125 → 4135

The reviewer service's unsigned-ack list read registry policy only (`departure_ack_signature`), so an ack whose
signature row was copied from another ack, or whose content changed under its signature, read `signed` and left the
list. **The service now verifies every registry-`signed` ack** (`ack_signing::unsigned`), as `drugref audit
departures` does: unless one of its signatures both verifies over the ack's current content and is unobjected by the
registry, the ack is listed with the new status `bad_signature` ("Signature does not verify").

- **Why `db/098`:** "verifies" and "unobjected" must hold for the SAME signature. Checked separately, a forged row by
  a trusted key beside a genuine signature by a compromised key would hide the ack. The per-signature "unobjected"
  rule lived only inside `curated_signature_status`'s FILTER (db/048's), so `db/098` moved it verbatim into a new view,
  `assertion_signature_registry` (one row per signature, with its live public key), and rebuilt
  `curated_signature_status` on top of it: same columns, same answers (`test_signature_read_path.py` unchanged and
  green). `tests/test_signature_registry_view.py` checks the per-signature flag against `signing.verdict` over the
  same nine cases as the per-target agreement test.
- **`bad_signature` is not database vocabulary.** `SignatureStatus::BadSignature` (Rust) and `"bad_signature"` (TS)
  are the service's own verdict; `SignatureStatus::try_from` still refuses it. Its spelling matches the Python
  audit's verdict, but the two can name different statuses for one ack: the audit reports the WORST verdict across
  all its signatures (`graded_pairs.ack_signature_statuses`, e.g. `unknown_key` when one row is unregistered), the
  GUI always shows `bad_signature` for a registry-`signed` ack that no unobjected signature confirms.
- **One snapshot:** the signature read and the list read run in one `REPEATABLE READ READ ONLY` transaction, so an ack
  signed between them is not briefly listed as bad. Only `graded_pair_departure_ack/v1` signatures are rebuilt (the
  only context); an ack signed under another context alone is listed, the safe direction.
- **Errors are not verdicts (review round):** `ack_signing::rejection` returns `Ok(None)` (verifies),
  `Ok(Some(reason))` (does not verify, unusable registered key, or an uncheckable context) or `Err` (the payload
  cannot be rebuilt: a code bug in the frozen field contract, which depends on no row data, so it 500s loudly instead
  of marking every ack tampered). Every rejection is logged (`tracing::warn!`, with `ack_id`, key fingerprint and
  reason): a detected copy is an insider's tampering, and the GUI label alone left the server no record.
- **Option 2 done 2026-12-04:** § "The rulings' pending list and histories verify signatures".
- **Tests:** Python +10 (`test_signature_registry_view.py`: the nine agreement cases, plus one target signed by a
  compromised AND an active key, which must give one row per signature, flagged `{compromised: false, active:
  true}`; `test_db.py`'s inventory names the view). Rust: domain vocabulary test pins all four spellings; service
  unit test `a_recorded_signature_verifies_only_over_the_content_it_signed` (the published vector verifies; an
  altered rationale, a backdated `signed_at`, another fingerprint, another public key, a short signature and a v2
  context are each rejected); the live batch test copies one ack's signature row onto the other and expects
  `bad_signature` (fails with verification disabled: checked), then compromises the signing key (both acks read
  `signed_by_revoked_key`) and adds a forged row under a second, ACTIVE key: the ack must read `bad_signature`
  (fails with `AND r.unobjected` dropped from `SIGNED_SQL`: checked). 52 live tests pass on a scratch database
  migrated to `db/098`. The service unit tests moved verbatim to `ack_signing_tests.rs` (a
  `#[path]` child module, so `lib.rs` stays at 500); `ack_signing.rs` 412 → 387 (416 after the review round).

Code map: `db/098_signature_registry_per_signature.sql` · `reviewer-service/src/ack_signing.rs` (`SIGNED_SQL`,
`rejection`, `unsigned`), `ack_signing_tests.rs`, `live_ack_signing.rs` · `reviewer-domain/src/decisions.rs` ·
`reviewer-app/src/lib/types.ts`, `presentation.ts` · `tests/test_signature_registry_view.py`.

## The rulings' pending list and histories verify signatures (#299 option 2, 2026-12-04) — no migration

Option 1's check, applied to curated rulings (interaction, condition, drug and class lab effect). A ruling revision
the registry reads `signed` is trusted only when one of its registry-unobjected signatures (db/098's
`assertion_signature_registry`) **verifies over the revision's current content**; otherwise it reads
`bad_signature` ("Signature does not verify").

- **Two surfaces, not one.** The pending list alone would have left a dead end: the GUI's signing panel decides
  whether to offer "Prepare signature" from the record's history, which also read registry policy, so a tampered
  ruling would be listed but its panel would say "Signed" and offer nothing. Both now verify: `signing::pending`
  (in one `REPEATABLE READ READ ONLY` snapshot, as the ack list) and the histories (`decisions::load` / `load_in` /
  `create`, and `lab_effects::ruling_history`, which drug and class records share). The panel offers "Prepare
  signature" for `unsigned` and `bad_signature`, "Prepare counter-signature" only for registry-objected ones.
- **New pending reason `bad_signature`** (`PendingSignatureReason::BadSignature`, TS `"bad_signature"`): the list
  shows **Re-sign** and a notice that no recorded signature verifies over the current content.
  `objected_signature_count` is now `signature_count − unobjected_count` (unchanged for the old two reasons).
  Signing such a ruling is the ordinary challenge/submit: one genuine signature confirms it, and the forged row
  beside it stays (insert-only) but is moot.
- **One check, shared.** `reviewer-service/src/signing/verification.rs`: `confirmed(connection, target_kind,
  revision_ids)` reads every unobjected signature of those revisions joined to the ruling row, rebuilds the payload
  with the same pure renderer the signing challenge uses (`interaction_payload_fields`, `condition_payload_fields`,
  extracted from `signing.rs` for this; `lab_effect_payload_fields`), and verifies. `relabel_unverified` turns a
  `Signed` status no signature confirmed into `BadSignature`; the registry's other verdicts are left alone. The
  verify-a-recorded-signature tail is `signing_core::recorded_rejection`, which `ack_signing::rejection` now uses
  too. Every rejection is logged (`tracing::warn!`, target kind, revision id, fingerprint, reason), as for acks.
  The context checked is `<target_kind>/v1` (every ruling kind's only context); another context is a rejection with
  a reason, never trusted unchecked.
- **Cost:** the pending list now reads every live GUI ruling (the registry filter moved into Rust, after the check)
  and verifies every registry-`signed` one per request: one query per kind plus one Ed25519 check per signature.
  Rulings are human-made, so this is small; measure if the curated overlay reaches tens of thousands.
- **Layout (~500-line caps):** `lib.rs` is at 500, so the new code is a child of `signing`: `src/signing/
  verification.rs` (+ `verification_tests.rs`) and `src/signing/pending.rs` (the pending list, moved out of
  `signing.rs` and reworked to verify; `signing.rs` went 436 → 381). `lab_effect_signing.rs`'s `PAYLOAD_SELECT`
  became `PAYLOAD_COLUMNS` (alias `c`) so the check can join it; the file stays at 500.
- **The lab-effect reader contract (#329) moved with it.** The check reads `curated_lab_effect` (rows by id, any
  verdict on purpose: it asks only whether a signature verifies), so its join is spelled out per kind rather than
  built from `target_kind`, which the pin could not see; `signing/verification.rs: 1` is listed. `PAYLOAD_SELECT`
  became the column list `PAYLOAD_COLUMNS`, so its users now spell out their own `FROM` (counted as such):
  `lab_effect_signing.rs` 3 → 2, and the fragment's spelling left `_READS`.
- **Not changed:** `trust.rs`'s key-impact counts (`affected_current_revision_count`) still count registry policy;
  they answer "what does retiring this key affect", not "is this verified". The browser preview never produces
  `bad_signature`.
- **Tests:** domain +1 (`pending_reason_vocabulary_is_exact`); service unit +3 (`signing::verification::tests`:
  each kind's published vector verifies; altered content, a flipped `applies`, a backdated instant, another key and
  a `v2` context are each rejected; only an unconfirmed `Signed` is relabelled); live: `live_detached_signing_
  round_trip` inserts a row by the ACTIVE key over other bytes and expects `BadSignature` in the pending list and
  the history, then `Signed` after a genuine signature (its later counts went 1 → 2: both rows are that key's);
  new `live_class_ruling_with_a_forged_signature_reads_bad_signature` does the same through the class record.
  Both live tests fail before the change, and fail at the history assertions with `relabel` made a no-op (checked).
  53 live tests pass on a scratch database migrated to `db/098`. Python suite unchanged in size (the contract's
  self-test swapped one assertion).
- **Review round (PR #336).** Every history read now runs in ONE `REPEATABLE READ, READ ONLY` snapshot with its
  check (`verification::read_snapshot`, shared by `pending`, `decisions::load`, `lab_effects::load` and
  `load_class`): two READ COMMITTED reads could straddle a key revocation and show a `signed_by_revoked_key`
  revision as `bad_signature`. `decisions::load` now goes through `load_in` (the pool-only `load_history` and
  `read_target` were deleted). `pending` parses every row before filtering, and `ruling_target_kind` matches
  `ReviewKind` exhaustively (no catch-all arm). The GUI no longer asserts the cause ("copied or altered" became an
  example: an uncheckable context or a bad registered key also reads `bad_signature`); the preview maps
  `bad_signature` to Re-sign (`presentation.pendingReasonFor`). Tests (no new test functions):
  `live_detached_signing_round_trip` now covers db/098's threat for rulings, a genuine signature by a COMPROMISED
  key plus a forged row by an ACTIVE key (`BadSignature`, `objected_signature_count` 2, then `Signed` after the
  counter-signature; fails with `AND r.unobjected` dropped: checked); `live_decision_revision_round_trip` signs its
  condition ruling (the condition SQL arm and kind mapping had no live run); the lab-effect round trip pins that a
  superseded signed revision still reads `Signed`; the unit tests add truncated signature bytes, an empty public key
  and `SignedByUnknownKey`.

Code map: `reviewer-service/src/signing/verification.rs`, `verification_tests.rs`, `signing/pending.rs` ·
`signing.rs` (`INTERACTION_PAYLOAD_COLUMNS`, `CONDITION_PAYLOAD_COLUMNS`, the two renderers) · `signing_core.rs`
(`recorded_rejection`) · `decisions.rs` (`verified`) · `lab_effects.rs` (`ruling_history`) · `live_signing.rs`,
`class_lab_effect_signing_tests.rs` · `reviewer-domain/src/signing.rs` · `reviewer-app/src/PendingSignatures.svelte`,
`ReviewSigning.svelte`, `lib/types.ts`.

## CI builds the desktop app's Rust crate (#324 part 2, 2026-12-04) — no migration, suite unchanged

`.github/workflows/ci.yml` has a fourth job, `reviewer-app`: `cargo fmt --check`, `cargo clippy --all-targets
--locked -- -D warnings` and `cargo test --locked` in `reviewer-app/src-tauri`, the crate holding the device-side
signing code. Its 11 tests had only ever run on one developer machine (macOS); PR #337's CI ran them on Linux, 11
passed. Closes #324.

- **The toolchain pin moved to the workflow's top-level `env`** (`RUSTUP_TOOLCHAIN`), so both Rust jobs read one
  value. It is still the one home for that version.
- **apt installs Tauri v2's documented Linux prerequisites** (`libwebkit2gtk-4.1-dev`, `libxdo-dev`,
  `libssl-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`).
- **No npm build. The issue guessed one would be needed; measured, it is not.** A debug build (all clippy and
  `cargo test` make) points the webview at `devUrl` and never embeds `frontendDist` (`../dist`, gitignored).
  With `reviewer-app/dist` removed, clippy exited 0 and the 11 tests passed. Only a release build (`tauri
  build`) needs the frontend. The frontend itself (`npm run check`) was not in CI then; **it is since #318
  (2026-12-10), with the vitest suite, in job `reviewer-app-frontend`** (§ "Reviewer-app TypeScript tests").
- No database: the crate has no `#[ignore]` tests. No build cache, as in `rust`.

Code map: `.github/workflows/ci.yml` (`env`, job `reviewer-app`).

## Lab effects: reader debt (#307, #308, 2026-12-05) — no migration, no ingest run, suite 4135 → 4176

Three changes to the pure lab-effect reader, and the fixes from the PR #338 review. **No database was written**: the
lab databases still hold runs 20 and 21 from the old reader. The figures below are a role-only read of the 14 openFDA
partitions (220,448 wordings, no vocabulary, so no co-medication) with the old and the new reader. The old reader
reproduced run 21's 503,425 readings and its role counts exactly.

- **#307, a `not_read` says why.** `spl_lab_read.NOT_READ_REASONS`: `cross_reference`, `definition`, `zero_row`,
  `negated`, `animal`, `other_cause`, `no_rule`. `read_role` returns `(role, why)`; `read_wording` files `why` as
  `Reading.role_rule` or, for `not_read`, as `Reading.not_read_reason`. `occurrence_rows` returns the rows and the
  counts; `LabSummary.not_read_by_reason` prints them. **The reason is not stored** (db/091's CHECK keeps
  `role_rule` NULL), so only a run's summary carries it. New reader: `no_rule` 43,692 · `negated` 10,706 ·
  `cross_reference` 2,894 · `animal` 842 · `definition` 681 · `other_cause` 580 · `zero_row` 64 (total 59,459).
- **#308 item 1, a term never spans a sentence end.** `find_terms` runs each pattern inside one sentence at a time
  (`spl_lab_terms.sentence_starts`, `finditer(text, s0, s1)`), so neither a word-gap join nor a refusal lookahead
  reaches into the next sentence. 1,130 readings went (every one held a sentence start inside its span) and 612 came
  in their place (every one overlaps a span that went): "prolongs INR. Achieve stable INR" is now "prolongs INR".
- **An HTML entity's ";" ends no sentence for this reader** (PR #338 review). Table wordings keep raw entities, and
  `_BOUNDARY` took the ";" of "&gt; 33" for a sentence end, which cut 36 adverse-reaction table rows ("Serum
  creatinine (&gt; 33% increase from baseline ...") out of their term. The splitter skips it (first for this reader
  only; **for every reader since #339**, § "Lab effects: reader debt round 2"). It brought back 37 readings, all
  `causes.adverse_reactions_table`: the 36 rows and one join across "creatinine (&lt; 1%), glucose increased" that
  the old reader also made.
- **#308 item 2, no precondition reaches across an outcome verb.** `_OUTCOME_VERB` was `had`, `has`, `showed`,
  `exhibited`, `suffered` in this round (round 2 widened it; the constant is the one home of the list). Rule 8 refuses
  it in the gap of every cue, and rule 6 in the two words after "history of". "who have had" is part of the cue, so a
  history is still a precondition. **It moved 2 readings in the whole corpus** (abciximab: "patients with major
  bleeding had bleeding at the arterial access site", now `causes.adverse_reactions_section`); the review's extension
  to rule 6 and to the "pre-existing / underlying / baseline / uncorrected" and "correct ..." cues moved none. The
  issue's own sentence reads `not_read` (`no_rule`): the reader has no causal cue for "had", so it declines.
- **Found by the measurement and fixed: "creatinine phosphokinase" is not serum creatinine.** The refusal held
  "creatinine kinase" only. 672 `serum_creatinine_increased` readings went (242 `causes`, 430 `not_read`), 7 came.

**The next SPL_LAB run will differ from run 21 by this much (before round 2, which moves the total to 503,223):**
readings 503,425 → 502,242; `causes` 406,776 → 406,427; `not_read` 60,029 → 59,459; `monitoring` 26,178 → 25,917;
`not_an_effect` 8,308 → 8,306; `interferes` 820 → 819; `more_dangerous` 1,314, unchanged. Statements, the worklist
and the precision sample were NOT re-measured (they need a run on a new database).

**Traps.**
- **The sentences are split once per wording.** `spl_lab_terms.sentence_starts` is the one call to the splitter and
  caches the wording in hand, because `find_terms` and `read_wording` both ask. The role-only read took 296 s with
  the old reader, 357 s with the split done twice, and 290 s with the cache (one run each, other work on the machine,
  so not a precise figure). The split is paid only by a wording holding a term keyword.
- **`Reading.scope_end` is the sentence end again.** The old `max(scope[1], end)` covered a term running past its
  sentence; that cannot happen now, **as long as the term and the scope come from the same starts**. Starts from any
  other splitter would break db/091's `scope_contains_span` CHECK and fail the run.
- **A term split by the splitter is lost, not shortened.** A sentence starts after ". " or "; " before a capital or
  a digit, at a bullet, after a cross-reference "(5.2)" and at a heading number. "serum potassium conc. Increased"
  (an abbreviation the splitter does not know) finds nothing; the list is `spl_advice_scope._ABBREV`. Three
  "Decreased platelets 41 4.0 Decreased hemoglobin" table rows were read only by a join into the next row and now
  give nothing: the term had no "decreased platelets" form (#341, added in round 2).
- **The outcome-verb list is short on purpose.** In this round "have", "demonstrated" and "presented with" still let a
  precondition cue reach; round 2 measured and added them (#340). Its cost in the safe direction: "patients with renal
  failure who have had hyperkalemia" is a history but reads `not_read`, because an outcome verb ("had" in this round,
  "have" since round 2) stops the "patients with" reach.
- **Not done from #307:** co-medication candidates dropped by reason (own drug, salt sibling, inside a term or
  class span, class head, table). The issue offered it as an option; no counter exists.

Code map: `ingest/spl_lab_terms.py` (`sentence_starts`, `find_terms`, `_CREATININE`), `ingest/spl_lab_read.py`
(`NOT_READ_REASONS`, `_OUTCOME_VERB`, `_NO_OUTCOME`, `read_role`, `Reading.not_read_reason`),
`ingest/spl_lab_run.py` (`occurrence_rows`, `LabSummary.not_read_by_reason`), `ingest/spl_advice_scope.py`
(`_ENTITY`; `scope_index(entity_ends=)` was removed by round 2).

## Lab effects: reader debt round 2 (#339, #340, #341, 2026-12-06) — no migration, no ingest run, suite 4176 → 4240

The three issues the PR #338 review filed, each measured on the corpus before the code changed, and one defect the
measurement found. **No database was written**: the lab databases still hold runs 20 and 21 from older readers. The
lab figures are a role-only read of the 14 openFDA partitions (220,448 wordings, no vocabulary, so no co-medication);
the reader before this round reproduced the previous section's 502,242 readings and role counts exactly.

- **#339, an HTML entity's ";" ends no sentence, for every reader.** `spl_advice_scope._ends_a_sentence` is the one
  home of the two exceptions (an abbreviation, an entity); `_sentence_starts` and `span_crosses_sentence_boundary`
  both ask it, and `scope_index` lost its `entity_ends` flag. **Measured on the DDI class pass: nothing moves.** The
  class pass reads only the openFDA `drug_interactions` prose (27,406 wordings). That corpus holds 3 entities in all
  (`&frac12;` twice, `&#43;` once), none before a capital or a digit, and no table. Today's code reproduced stored SPL
  run 19 on `drugref_hygiene214` (299,374 class rows) except 177 rows, every one "non–potassium-sparing diuretics"
  with a typeset dash: the PR #247 review dropped those after run 19 was written.
- **#340, the outcome-verb list is measured.** Each candidate word was added alone and the 8,306
  `not_an_effect.precondition` readings re-read. `_OUTCOME_VERB` gained `have`, `demonstrated`, `presented`,
  `sustained`, `are`, `may`. **15 readings moved, every one a claim about the drug that had left the read view:** 12 ×
  "Patients with cardiac disease may be more susceptible to the effects of hyperkalemia" (potassium labels, now
  `not_read`) and 3 × "The most common adverse reactions in patients with <disease> are <term>, ..." (the first item
  of the list, now `causes.adverse_reactions_section`). `have`, `demonstrated` and `presented` moved none. `sustained`
  alone moved 39 true preconditions ("patients who have sustained an acute cerebral infarction or hemorrhage"), so
  "who have sustained" joined "who have had" in the cue. **Measured and kept out, because every reading they move is a
  true precondition:** `is` (4), `should` (1), `treated` (1), `received` (1). **Decided: "who have had" after another
  condition stays `not_read`** (the safe direction; no such reading in the corpus). The same now holds for a condition
  in a relative clause after another one: "patients with diabetes who have / who are prone to / who may have
  hyperkalemia" (0 in the corpus, pinned by a test). Only "who have" right after "patients" is part of the cue.
- **#341, `platelet_count_decreased` has a direction-first form without "count".** "decreased / low / reduced
  platelets" (any `_DOWN` word), with "in", "of" or "blood" allowed between. **Plural only**: after a direction word
  the singular names the mechanism in the corpus ("decrease platelet aggregation" 576, "reduction in platelet
  inhibition" 393, also "platelet activity" and "platelet adhesiveness"). **Spaces only between its words**: across a
  comma it took the previous item's direction word ("hemoglobin decreased, platelets decreased"; found by the hand
  read, one reading had changed its role). **No down word right after** (PR #343 review): flattened table cells do the
  same with spaces ("Neutrophils decreased Platelets decreased Hemoglobin decreased", 14 readings), so those stay with
  the analyte-first form and keep the span they had. Refusing an up word after as well was measured and dropped: it
  loses 9 true "Decreased platelets Increased bilirubin" rows. No free word gap, so "increased/decreased/abnormal
  platelets" (107) is not read; "low number of platelets" has no reading in the sections read. **1,027 new mentions**:
  "decreased platelets" 513, "decrease in platelets" 276, "decreased blood platelets" 188, "low platelets" 32,
  "decrease of platelets" 10, "reduction in platelets" 6, "decreases in platelets" 2. By rule: `causes.verb` 327,
  `causes.adverse_reactions_section` 297, `negated` 216, `causes.adverse_reactions_table` 161, `no_rule` 15,
  `not_an_effect.precondition` 10, `monitoring.instruction` 1. Another 104 old readings kept their rule and got a
  better span ("platelets, decreased" joined into the next item is now "decreased platelets").
- **Found by the measurement and fixed: a direction word must start at a word start.** `_UP` and `_DOWN` had no `\b`,
  so the direction-first forms matched inside a word. 55 readings started mid-word. **40 were wrong and are gone:**
  "the fol-LOW-ing table: Serum Potassium Data" read `serum_potassium_decreased` (21, `causes`); "infuse s-LOW-ly and
  monitor serum potassium" (11, `monitoring`); "fol-LOW-ed with daily platelet counts" and "fol-LOW-ing therapy:
  platelet count" (6); "T-RISE-NOX therapy, maintain potassium concentrations" read `serum_potassium_increased` (2). 3
  kept their reading with a correct span ("crisis, increased blood creatinine"). **6 true readings were found only
  through glued text and are lost:** "RenalElevations of serum creatinine" (3), "mayincrease serum potassium" (1),
  "alkalinephosphataseincreased, ... creatinine" (2); pinned by a test and **filed as #344**. The last 6 are
  analyte-first forms and are unchanged ("6.7Creatinine increased" is still read).

**The next SPL_LAB run will differ from run 21 by this much (both rounds):** readings 503,425 → 503,223. This round
alone: 502,242 → 503,223 (153 gone, 1,134 came, 15 changed rule); `causes` 406,427 → 407,186; `not_read` 59,459 →
59,696 (`negated` 10,706 → 10,922, `no_rule` 43,692 → 43,713); `monitoring` 25,917 → 25,907; `not_an_effect` 8,306 →
8,301; `more_dangerous` 1,314 and `interferes` 819, unchanged. Statements, the worklist and the precision sample
were NOT re-measured (they need a run on a new database).

**Traps.**
- **Add a verb to `_OUTCOME_VERB` only after measuring it.** One word can hide in a true precondition: "sustained"
  looked like the issue's own example and moved 39 true ones. The measurement is cheap: only a reading that is a
  precondition today can move, so re-read those (8,306 before this round, 8,301 after) with the candidate added.
- **"may" and "are" are not outcome verbs; they start the predicate.** What follows them is said about the patients,
  not brought by them. The list's name is kept; its comment says so.
- **The `\b` sits inside `_UP` and `_DOWN`.** In an analyte-first form the direction word follows `\W+`, so the
  `\b` is always true there and only the direction-first forms changed.
- **A reading of the new platelet form can still be hidden.** "The percentage of patients with a decrease of
  platelets to < 90,000/mm 3 was 1.5%" (tirofiban, 10 readings) reads `not_an_effect.precondition`: rule 8 takes a
  counting phrase for a condition. 100 older readings have the same shape ("the number of patients with
  hypokalemia", "the percent of patients with hyperkalemia was 18.6%"). **Filed #342**; not fixed here. **Done
  2026-12-06** (§ "Lab effects: counted patients").
- **"X decreased Platelets increased" would read as a decrease** (a flattened row of mixed directions; 0 in the
  corpus). The code comment marks it as a shortcut. Measure before refusing an up word after "platelets".
- **"platelet count falls below 100,000" is not a term form.** Adding "below" brings 341 readings, most of them
  stopping rules and contraindication thresholds. **Filed #345** with the measurement; not added.
- **A negation inside a parenthetical declines a whole list.** About 210 of the 216 `negated` platelet mentions are
  one postmarketing sentence ("... creatine phosphokinase (not associated with NMS), ..., decreased platelets,
  ..."). They stay in the read view as `not_read`. Noted on #304 as a tuning candidate. **Done 2026-12-07** (§ "Lab
  effects: negation in another bracket": its 192 `platelet_count_decreased` readings now read `causes`; the ~210
  above was an older reader's count).

Code map: `ingest/spl_advice_scope.py` (`_ends_a_sentence`, `scope_index`), `ingest/spl_lab_terms.py` (`_UP`,
`_DOWN`, `TERM_PATTERNS["platelet_count_decreased"]`), `ingest/spl_lab_read.py` (`_OUTCOME_VERB`,
`_PRECONDITION_BEFORE`).

## Lab effects: counted patients (#342, 2026-12-06) — no migration, no ingest run, suite 4240 → 4252

**A count of patients with a term is a claim about the drug, not a condition the patient brings.** Rule 8 read
"the percent of patients with hyperkalemia was 18.6% in the irbesartan group versus 6.0% in the placebo group" as
`not_an_effect.precondition`, which took the reading out of the read view (the harm direction). A counting noun before
"of patients with" is now a causal cue in `_CAUSES`, like "incidence": rule 7 runs before rule 8, so the sentence
reads `causes.verb`. The cue is `_COUNTED_PATIENTS`: number(s), percent, percentage(s) or proportion(s), then an
optional "(%)", then "of patients with". **No database was written.** Measured the same way as round 2 (a role-only
read of the 14 openFDA partitions); the reader before this round reproduced round 2's 503,223 readings and every
count by rule.

**Measured: 229 hidden readings came back, 228 of them claims.** The issue estimated about 110; it had not counted
the "(%)" form.

| phrase before "of patients with" | readings | what they are |
|---|---:|---|
| number (%) | 122 | deferasirox: "Number (%) of Patients with (NTDT with) Increases in Serum Creatinine", prose and flattened table titles |
| number | 74 | 69 × "Tables 5 to 7 show the number of patients with hypokalemia and ..."; 3 × "serum creatinine elevations ... shown in Table 1"; 2 × an abciximab table title ("Number of Patients with Bleeds (%)") |
| percent | 18 | irbesartan: hyperkalemia 18.6% against 6.0% on placebo |
| percentage | 11 | tirofiban's "decrease of platelets" (10, the #341 term form); one bleeding table caption |
| proportion | 3 | abciximab and gemtuzumab thrombocytopenia |
| numbers | 1 | clopidogrel: "the numbers of patients with thrombocytopenia (19 ... vs. 24 placebo ...) ... were similar" |

- **The one that is not a claim is the clopidogrel sentence**: "were similar" reports no difference from placebo. It
  now reads `causes.verb`. This is the safe misreading: the reading stays in the read view, and no machine reading is
  ever confirmed. Pinned by a test that says so.
- **The cue is searched over the whole sentence, as every `_CAUSES` cue is.** So two more groups moved, neither of
  them out of the read view. 12 `not_read` (`no_rule`) readings now read `causes.verb`, all of them true: the
  irbesartan heading "Hyperkalemia:" before its own sentence (8), a bortezomib table title "Severity of
  Thrombocytopenia ... Number (%) of Patients with Platelet Count <10,000" (2), a flattened donepezil adverse-reaction
  table (2). 343 readings kept the role `causes` and changed rule name, `causes.adverse_reactions_section` →
  `causes.verb` (other terms in the same flattened table or sentence).
- **A figure is not a counting noun.** "in 2% of patients with pre-existing severe thrombocytopenia" (pacritinib, 2
  readings) is a true precondition and stays one; the issue asked for this. So "N% of patients with" is out of the
  cue.
- **Two claims are still hidden, noted on #304:** "Includes % of patients with vaginal bleeding" (a table footnote)
  and "discontinued due to adverse reactions in 18% of patients with neutropenia being the most common adverse
  reaction" (a missing comma). One reading each; a rule for either would be the "N% of" form that hides the two
  pacritinib preconditions.
- **Left as true preconditions** (the same "of patients with" shape, no counting noun): "an uncontrolled trial of
  patients with hyponatremia" (8), "clinical studies of patients with subarachnoid hemorrhage" (2), "the treatment
  of patients with hypokalemia" (1). Each names the people studied or treated.

**The next SPL_LAB run will differ from run 21 by this much (all three rounds):** readings 503,425 → 503,223, the
same total as after round 2. This round alone moves no reading in or out: `not_an_effect` 8,301 → 8,072; `causes`
407,186 → 407,427 (`causes.verb` 271,749 → 272,333, `causes.adverse_reactions_section` 93,326 → 92,983); `not_read`
59,696 → 59,684 (`no_rule` 43,713 → 43,701); `monitoring` 25,907, `more_dangerous` 1,314 and `interferes` 819,
unchanged. Statements, the worklist and the precision sample were NOT re-measured (they need a run on a new
database).

**Traps.**
- **Add a counting noun only after measuring it**, as with `_OUTCOME_VERB`. Only a reading that is a precondition
  today can be un-hidden, so re-read those (8,072 after this round) with the candidate added, and read what moves.
- **Only "of patients with" was measured.** Other ways to count ("19 patients with thrombocytopenia", "subjects
  with", "of patients who had") were not looked for: `_PRECONDITION_BEFORE` knows only "patients", and an outcome
  verb already stops it.
- **A negated count is still declined**: rule 5 runs before rule 7 ("no difference was observed in the number of
  patients with hyperkalemia" reads `not_read`, `negated`). Pinned by a test.
- **The tests are in their own file**, `tests/test_spl_lab_read_counting.py`: `tests/test_spl_lab_read.py` is at 564
  lines. It imports that file's `DIRECTIONS`.

Code map: `ingest/spl_lab_read.py` (`_COUNTED_PATIENTS`, `_CAUSES`), `tests/test_spl_lab_read_counting.py`.

## Lab effects: glued text (#344, 2026-12-06) — no migration, no ingest run, suite 4252 → 4256

Round 2's word-start rule lost 6 true readings that were found only because the label text was glued, with no space
before the direction word. **The glue is in openFDA's own fields, not in our normalisation**: the raw JSON strings read
"RenalElevations of serum creatinine", "drugs that mayincrease serum potassiummay lead to hyperkalemia" and
"MetabolicandNutritionalSystem: Infrequent: weightloss, alkalinephosphataseincreased". `spl.normalise_text` only
collapses whitespace, so no change there could split them (and none would move `text_key`).

**A capital right after a lower-case letter is a word start** for a direction word (`spl_lab_terms._WORD_START`, the
one home now of `_UP`, `_DOWN` and `_PROLONG`). The join is case-sensitive (`(?-i:...)` inside the case-insensitive
patterns), so a letter inside an all-capitals word ("TRISENOX", "FOLLOWING") still starts nothing. **No database was
written.** Measured the same way as the rounds before (a role-only read of the 14 openFDA partitions, 220,448
wordings); the reader before this round reproduced round 3's 503,223 readings and every count by role.

- **3 readings came, none went, nothing else moved**: the three "RenalElevations of serum creatinine"
  (`serum_creatinine_increased`, `causes.verb`; three wordings, one per label, of the same adverse-reactions text).
  Readings 503,223 → 503,226; `causes` 407,427 → 407,430; every other role unchanged.
- **The whole corpus has only 103 lower-then-capital joins before a direction word** ("casesDecreases Compared to
  Placebo", "mellitusIncreased requirements for insulin", ...). Only the three above sit next to a lab term.
- **Still lost, a decision pinned by a test (3 readings):** "mayincrease serum potassium" (1) and
  "alkalinephosphataseincreased, ... creatinine" (2) carry no mark of a word start. Reading mid-word again would bring
  back round 2's 40 wrong readings.
- **The "prolong" of the INR-first form had no `\b`.** Harmless (a `\W` always comes before it there), but it now uses
  `_PROLONG` like the direction-first form, so the rule has one home.
- **Left as it is: `tools/lab_effect_survey.py`** still matches direction words mid-word. It is step 1's source
  evaluation and its figures are quoted in that round's immutable records; its docstring already names the
  difference. Re-stating its figures would rewrite a historical measurement, not fix the reader.

**The next SPL_LAB run will differ from run 21 by this much (all four rounds):** readings 503,425 → 503,226;
`causes` 406,776 → 407,430; `not_an_effect` 8,308 → 8,072; `not_read` 60,029 → 59,684; `monitoring` 26,178 →
25,907; `interferes` 820 → 819; `more_dangerous` 1,314.

Code map: `ingest/spl_lab_terms.py` (`_WORD_START`, `_UP`, `_DOWN`, `_PROLONG`), `tests/test_spl_lab_terms.py`
(`test_344_*`, which pin the join for `_UP`, `_DOWN` and `_PROLONG` each;
`test_glued_text_with_no_case_mark_is_a_known_loss_of_the_word_start_rule`).

## Lab effects: "below" is not a direction word (#345, 2026-12-06) — no migration, no ingest run, suite 4256 → 4259

**Decided by the owner, measured first: the reader does not read "platelet count falls below N".** The issue asked for
a hand read of the 341 readings "below" would bring before adding it. **No code path changed**; a test pins the
decision (`test_345_below_is_not_a_direction_word`, which fails with "below" added to `_DOWN`) and a comment at
`TERM_PATTERNS["platelet_count_decreased"]` names it. Measured the same way as the rounds before (a role-only read of
the 14 openFDA partitions, "below" added to the platelet term only): **346 readings came, 7 changed only their span**
(the issue's 341 predates #344). All 95 distinct sentences were read.

| what the sentence is | readings | how it would read |
|---|---:|---|
| a stopping or dose rule ("If the platelet count falls below 100,000/mm 3, discontinue heparin"; fondaparinux, enoxaparin, penicillamine, melphalan, "an indication to withhold further therapy") | 188 | `causes.verb` 111, `no_rule` 77 |
| a contraindication or caution threshold (deferasirox, ifosfamide, TEGSEDI, strontium-89; tocilizumab's "not recommended to initiate") | 69 | `not_an_effect.precondition` 59, `negated` 6, `no_rule` 4 |
| an observed effect ("Twenty percent of the patients experienced a drop in their platelet count below 100,000", "Thrombocytopenia with platelet counts below 50,000/mm 3 occurs in 25%") | 86 | `causes.verb` 77, `causes.adverse_reactions_section` 3, `no_rule` 6 |
| other: "were all less than 1% and similar in both placebo and PLEGRIDY groups" (would be the clopidogrel-type misread), a "baseline platelet count below 200" subgroup | 3 | `causes.verb` 1, precondition 1, `no_rule` 1 |

- **THE DECIDING FIGURE: no drug-level statement would change.** `thrombocytopenia` and `platelet_count_decreased`
  share an analyte and a direction (`platelets`, `low`; `db/089`). All 247 labels holding a new `causes` reading
  already hold a platelets-low `causes` reading elsewhere. Of the 426 labels holding any new reading, 423 do; the
  other 3 carry only the 2 strontium-89 caution thresholds (a wording is shared by labels), true preconditions. So
  "below" would add evidence rows, most of them a stopping rule read as an observed effect, and no statement.
- **Accepted loss:** 80 extra `causes` readings (evidence quotes) of observed effects, for an effect each of those
  labels already states another way.
- **The PR #348 review re-ran the measurement** (346 came, 7 span-only, 95 sentences: reproduced) and corrected the
  first draft's row figures (189, "about 60", "about 50", "423 labels with a new `causes` reading"). The
  `monitoring` figures in the next item were not re-measured.
- **Not done, filed nowhere:** reading a stopping rule as `monitoring`. 265 labels carry such a sentence; 200 of them
  already read a platelets-low `monitoring` instruction. It would be a new rule, measured first; nobody asked for it.
- **`serum_potassium_decreased` was not measured with "below"** (issue item 3): moot, since `_DOWN` is unchanged.

Code map: `ingest/spl_lab_terms.py` (the comment at `TERM_PATTERNS["platelet_count_decreased"]`),
`tests/test_spl_lab_terms.py` (`test_345_below_is_not_a_direction_word`).

## Lab effects: negation in another bracket (#304, 2026-12-07) — no migration, no ingest run, suite 4259 → 4277

**A negation inside a bracket that does not hold the term declines nothing.** Rule 5 (`_NEGATED`) was searched over the
whole sentence, so one bracketed hedge in a long adverse-reaction list declined every lab term in it: "creatine
phosphokinase (not associated with NMS), ..., decreased platelets", "temporally (but not necessarily causally) related
to Olanzapine therapy include ... neutropenia". `spl_lab_read._negated` now sets aside a `_NEGATED` match whose negation
word ("no", "not", "without", "never") sits inside a CLOSED round or square bracket that does not hold the term. A
negation outside every bracket, or in a bracket around the term, still declines it; an unclosed bracket sets nothing
aside. **No database was written.** Measured the same way as the rounds before (a role-only read of the 14 openFDA
partitions, 220,448 wordings); the reader before this round reproduced #344's 503,226 readings and every count by role
and reason.

**Measured: 2,086 readings leave `negated` (10,922 → 8,836); none came in, none went.** 2,070 now read `causes.verb`,
14 `causes.adverse_reactions_section`, 2 `no_rule` (a "(with and without associated hypersensitivity)" inside a
flattened list with no cue). Every distinct negation context was read (69, over 864 distinct sentences); each
un-declined term is a reported or observed effect of the drug:

| the negation, inside a bracket | readings | what it qualifies |
|---|---:|---|
| "(causality not evaluated) occurred" | 1,119 | celecoxib: "The following serious adverse events (causality not evaluated) occurred in < 0.1% of patients: ... Thrombocytopenia ... hypokalemia" (the bracket's negation reached "occurred" outside it) |
| "without any associated" | 290 | mirtazapine: "a third patient developed severe neutropenia (ANC < 500/mm 3 without any associated symptoms)" |
| "not necessarily causally" | 225 | olanzapine: postmarketing reactions "temporally (but not necessarily causally) related" |
| "not associated" | 192 | quetiapine: "(not associated with NMS)", another item of the list (round 2's note) |
| "without evidence" | 81 | "Hyperkalemia is more likely to occur in patients with renal impairment, diabetes (even without evidence of renal impairment), ..." |
| "without associated" | 74 | "a crude incidence of severe neutropenia (with or without associated infection)" |
| "not necessarily drug related" | 60 | cholestyramine: "Other events (not necessarily drug related) reported in patients taking ..." |
| "Error! Hyperlink reference not valid." | 11 | broken link text in a bracket |
| "not seen" | 10 | "(Adverse reactions reported only in worldwide postmarketing experience, not seen in clinical trials, ...)" |
| "(With or Without Thrombosis)" | 9 | heparin: "Heparin-induced Thrombocytopenia (with or without thrombosis) can occur" |
| "No causal relationship ... established" | 8 | pentamidine: the <1% adverse-event list's hedge |
| "no placebo-controlled results" | 5 | adefovir: "had increases in serum creatinine ... (no placebo-controlled results were available ...)" |
| "no Grade 4 occurred" | 2 | a table footnote |

- **A hedge is not a negation.** "not necessarily causally related", "causality not evaluated" and "No causal
  relationship to treatment has been established" (1,352 readings) qualify a list of REPORTED events. A reading is
  machine-read evidence that the label names the effect, never a confirmed causal claim, so `causes` is right; the
  curator sees the quote with its hedge.
- **The first form blanked the brackets and was dropped.** It moved 2,092: the same 2,086, and 6 the wrong way. With
  "(GUSTO: ...)" blanked, "without hemodynamic compromise. ... The results" came within `_NEGATED`'s three-word reach
  and declined 6 bleeding readings that no negation was about. The text is now left alone and each match is tried
  from its own negation word, so the rule only removes declines. Pinned
  (`test_304_setting_a_bracket_aside_invents_no_negation`).
- **Only brackets.** A comma or list-item scope was not tried: "No cases of hyperkalemia, hyponatremia, or bleeding
  were reported" negates the whole list, so a comma scope would read a true negation as `causes`.
- **The PR #349 review added 7 tests (4270 → 4277), wording only otherwise.** Seven of eight mutants of the bracket
  code survived the non-DB suite: a term offset counted from the wording not the sentence, round brackets only, a
  set-aside match swallowing a real one, a stray closer raising, a bracket after the negation word, outermost pairs
  only, same-kind pairs only. Each now has a written-for-the-test sentence in `tests/test_spl_lab_read_negation.py`,
  and all eight mutants fail it.

**The next SPL_LAB run will differ from run 21 by this much (all six rounds):** readings 503,425 → 503,226; `causes`
406,776 → 409,514; `not_read` 60,029 → 57,600 (`negated` 8,836, `no_rule` 43,703); `not_an_effect` 8,308 → 8,072;
`monitoring` 26,178 → 25,907; `interferes` 820 → 819; `more_dangerous` 1,314. This round alone: `causes` 407,430 →
409,514; `not_read` 59,684 → 57,600 (`negated` 10,922 → 8,836, `no_rule` 43,701 → 43,703); every other role
unchanged. By term: bleeding 538, neutropenia 335, agranulocytosis 224, platelet_count_decreased 192, thrombocytopenia
176, serum_creatinine_increased 165, hypokalemia 154, acute_kidney_injury 143, hyperkalemia 76, siadh 55, hyponatremia
28. Statements, the worklist and the precision sample were NOT re-measured (they need a run on a new database).

**Traps.**
- **A closer pairs with the last open bracket of either kind** (`_closed_brackets`). Labels mix them ("[absolute
  neutrophil count (ANC) < 500/mm 3 ...]"); a mismatched pair is still taken as a bracket. Not measured separately.
- **`_NEGATED.match(sentence, pos)` still sees the text before `pos`** for its `\b`, so trying each negation word in
  turn, with no bracket in the sentence, answers exactly what `_NEGATED.search(sentence)` did.

Code map: `ingest/spl_lab_read.py` (`_NEGATION_WORD`, `_closed_brackets`, `_negated`, rule 5 in `read_role`),
`tests/test_spl_lab_read_negation.py`.

## Lab effects: a term negated by "non" (#304, 2026-12-07) — no migration, no ingest run, suite 4277 → 4293

**"non" right before a term negates it, so the term finder drops the match.** `\b` takes a hyphen for a word start,
so every term pattern matched inside its own negation: "Table 4: Non-Hemorrhagic Treatment Emergent Adverse Events"
read as bleeding `causes` (the tuned sample's row 91, prasugrel; residual 3 of the tuning results §3), and so did
"non-bleeding adverse reactions", "non-neutropenic patients" and "non thrombocytopenic purpura".
`spl_lab_terms.find_terms` now refuses a match that `_NEGATED_BY_NON` ("non" then "-", " ", " -" or "- ") ends right
before. It looks back only within the term's sentence. **No database was written.** Measured the same way as the
rounds before (a role-only read of the 14 openFDA partitions, 220,448 wordings). The reader before this round
reproduced the previous section's 503,226 readings and every count by role and reason.

**Measured: 607 readings go; none came in, none moved role.** Every distinct context was read (182 "non-hemorrhagic",
34 "non-bleeding", 3 "non-neutropenic", 10 "non-thrombocytopenic"); each is a non-mention:

| form | readings | what it names |
|---|---:|---|
| "non-hemorrhagic" | 445 | a table caption or an event group of the anticoagulant / antiplatelet labels ("Adverse events are separated into hemorrhagic and non-hemorrhagic events") |
| "non-bleeding" | 78 | the same for rivaroxaban, cangrelor, tirofiban ("Non-bleeding adverse reactions reported in ≥5% ...") |
| "non-neutropenic" | 71 | a population ("patients with hematological malignancy or HIV and non-neutropenic patients"), read `not_an_effect` |
| "non-thrombocytopenic" | 13 | "thrombocytopenic or non-thrombocytopenic purpura": the first item stays |

By role: 538 `causes` (318 `causes.verb`, 116 `causes.adverse_reactions_section`, 104
`causes.adverse_reactions_table`), 67 `not_an_effect.precondition`, 2 `not_read` (`cross_reference`). By term:
bleeding 523, neutropenia 71, thrombocytopenia 13. **Of the 323 wording-term pairs touched, 2 wordings lose
`bleeding` from the read view**, both desirudin's "(See ADVERSE REACTIONS, Non-hemorrhagic Events, ...)", a
cross-reference. Every other wording still names the term truly ("hemorrhagic and non-hemorrhagic events").
The change therefore cleans the occurrence rows a curator reads as evidence; it should move no drug-level statement
(not measured: that needs a run on a new database).

- **Only "non" directly before.** A word between ("clinically relevant non-major bleeding") is bleeding and stays;
  pinned (`test_304_non_refuses_only_the_word_it_negates`). The corpus holds no en dash between "non" and a term.
- **A refusal in `find_terms`, not in each pattern**: one rule for every term, as the four corpus forms span three
  terms and the others ("non-hyperkalemic", "non-acute renal failure") read the same way. Pinned by test sentences
  written for the test, as the corpus holds none.
- **The PR #350 review added 2 tests (4291 → 4293), wording only otherwise.** Mutants that dropped `\b` before
  "non" and shortened `_NON_REACH` to `len("non -")` both survived; "Raynaud phenomenon hemorrhage" (kept) and
  "non - hemorrhagic events" (refused) now kill them. The sentence-start clip in `find_terms` cannot be reached:
  every splitter rule leaves a character the separator does not take ("non; Bleeding", "non • Bleeding"). It stays
  as a guard and its docstring says so. Not done: a heading glued to "Non" ("Adverse ReactionsNon-Hemorrhagic")
  still reads, since `\bnon` ignores #344's capital-glue word start; 0 such cases in the 14 partitions.

**The next SPL_LAB run will differ from run 21 by this much (all seven rounds):** readings 503,425 → 502,619; `causes`
406,776 → 408,976; `not_read` 60,029 → 57,598 (`negated` 8,836, `no_rule` 43,703, `cross_reference` 2,892);
`not_an_effect` 8,308 → 8,005; `monitoring` 26,178 → 25,907; `interferes` 820 → 819; `more_dangerous` 1,314.
Statements, the worklist and the precision sample were NOT re-measured.

**Also measured this round and NOT changed** (tuning results §3 and #342's comment on #304):
- **"potentiat…" as a causal cue** (residual 2, gemfibrozil "potentiates the anticoagulant"): 765 `no_rule`
  readings sit in a sentence holding the word. Not read through; a candidate for its own round.
- **"artificially / artifactually" as an interference cue** (residual 5, telavancin): 26 readings in all, and
  dalbavancin's "does not artificially prolong PT" shows that rule 2 (interference) would fire before rule 5 (negation).
  A rule needs a negation guard first.
- **#342's two footnote forms**: "Includes % of patients with" has 0 corpus readings in that exact form, and
  "... with neutropenia being the most common" has 1. Not worth a rule.

Code map: `ingest/spl_lab_terms.py` (`_NEGATED_BY_NON`, `_NON_REACH`, `find_terms`), `tests/test_spl_lab_terms.py`.

## Lab effects: potentiation is a causal cue (#304, 2026-12-07) — no migration, no ingest run, suite 4293 → 4310

**"potentiat…" is a causal cue (rule 7), and "artificially" right before a term is assay interference (rule 2).**
Residual 2 of the tuning results §3 (gemfibrozil-style "potentiates the anticoagulant") and the "artificially" half of
residual 5 (oritavancin; telavancin's own "artifactually raises PT/INR" is NOT matched, so residual 5 stays open for
"artifactual…"; corrected by the #352 section: the corpus has no such telavancin wording). `_CAUSES` now holds
`potentiat\w*(?!\s+by\b)`; `_ARTIFICIALLY` (`\bartificially\s+$`, searched in the text before the term, refused by
`_NOT_ARTIFICIALLY`) joins `_INTERFERES` in rule 2. **No database was written.** Measured the same way as the rounds
before (a role-only read of the 14 openFDA partitions, 220,448 wordings); the reader before this round reproduced the
previous section's 502,619 readings and every count by role and reason.

**Measured: 752 readings move role (746 → `causes`, 6 → `interferes`); none came in, none went.** 762 `not_read` (`no_rule`) → `causes.verb` (INR 318,
bleeding 262, hypokalemia 182), of which the owner's ruling below declines 16 again (`negated`); 6 INR → `interferes.assay` (3 from `no_rule`, 3 from `monitoring.instruction`). A
further 18 keep `causes` and change rule only (`adverse_reactions_section` → `verb`: "Potentiation of Radiation
Toxicity" in an AE list). No precondition moved, although rule 7 runs before rule 8. Every one of the 171 distinct
"potentiat…" sentences behind the 765 `no_rule` readings was read:

| form | readings | what it says |
|---|---:|---|
| the drug potentiates a coumarin's INR effect | 353 (318 INR, 35 bleeding in the "Increased Bleeding Risk with Coumarin Anticoagulants" heading) | fenofibrate / fenofibric acid / rosuvastatin: "because of the potentiation of coumarin-type anticoagulant effects in prolonging the PT/INR"; simvastatin "may potentiate the effect of coumarin anticoagulants and increase the INR" |
| a partner potentiates the drug's own hypokalaemia | 182 | β-agonists and epinephrine: "xanthine derivatives, steroids, or diuretics may potentiate any hypokalemic effect of adrenergic agonists"; amphotericin B with corticosteroids |
| bleeding potentiated | 186 | SSRIs: "there is reason to believe that bleeding at other sites may be similarly potentiated"; desirudin, trazodone "coadministration may potentiate bleeding"; a salicylate label's interaction table ("Oral Anticoagulants Increased bleeding" beside "Hypoglycemia potentiated") |
| "with the potential for hemorrhagic stroke" | 41 | phenylephrine: "Oxytocic drugs potentiate the pressor effect of ... phenylephrine" |
| "potentiated BY ... hemorrhage" | 3 | mecamylamine: the term potentiates the drug. **Kept out** (`(?!\s+by\b)`, which drops every "potentiated by" in the sentence, wherever the term is); still `no_rule` |

- **A co-medication's potentiation is still the label drug's effect.** In the hypokalaemia and haemorrhagic-stroke
  forms the partner worsens what the label's drug does, so `causes` (with the partner as co-medication where the
  vocabulary finds it) is the reading a curator should see.
- **Owner ruling (2026-12-07): "there is NO reason to believe that bleeding at other sites may be similarly
  potentiated" declines** (16 readings, a variant of the SSRI class sentence). The cue made it `causes`; `_NEGATED`
  now takes "reason to believe / expect / suspect" as a negated object, so rule 5 reads both bleeding terms of the
  sentence `not_read` (`negated`). Re-measured: exactly those 16 moved, nothing else in the corpus. Pinned
  (`test_304_no_reason_to_believe_declines_the_sentence`).
- **"artificially" only right before the term.** oritavancin's "5.5 Potential Risk of Bleeding with Concomitant Use
  of Warfarin ORBACTIV has been shown to artificially prolong prothrombin time" keeps bleeding at `monitoring` (the
  risk is real: warfarin's monitoring is unreliable) and moves only the INR term. Searching the clause would have
  moved bleeding too. Pinned (`test_304_artificially_before_the_term_is_assay_interference`).
- **"does not artificially prolong PT" (dalbavancin, 8 readings) is refused by `_NOT_ARTIFICIALLY`**: "not",
  "never" or "n't" up to two words before "artificially" ("does not appear to artificially"), across any whitespace.
  Rule 2 runs before rule 5, so the guard sits in rule 2. Pinned for each spelling.
- **Left alone: "artifactual elevations" of plasma potassium** (4 readings, potassium labels: "after improper
  venipuncture technique"). It is a sampling artefact, not the drug, so `interferes` would be as wrong as the
  `causes` it reads today; `other_cause` would fit, but its pattern is "may result from". Also left: oritavancin's
  "artificially prolong aPTT ..., and may prolong PT and INR" (the INR term is not right after the cue; 3 `no_rule`).

**The next SPL_LAB run will differ from run 21 by this much (all eight rounds):** readings 503,425 → 502,619; `causes`
406,776 → 409,722; `not_read` 60,029 → 56,849 (`negated` 8,852, `no_rule` 42,938, `cross_reference` 2,892);
`not_an_effect` 8,308 → 8,005; `monitoring` 26,178 → 25,904; `interferes` 820 → 825; `more_dangerous` 1,314.
Statements, the worklist and the precision sample were NOT re-measured.

**PR #351 review round.** The first `_ARTIFICIALLY` refused only "not" and one space (`(?<!\bnot )`): "not" and a line
break, "doesn't", "never" and "does not appear to" read `interferes`, a denial read as an interference. It is now
the separate `_NOT_ARTIFICIALLY`. "reason to believe / expect / suspect" sat inside `_NEGATED`'s three-word reach, so
an unrelated "not" ("Although not studied, there is reason to believe ...") declined a positive claim. Only "no
reason to ..." declines now, as its own alternative. Re-measured on the corpus (old and new reader, every reading
compared): **0 readings moved**, so both are guards for future labels. The figures above stand. **Left open, #352:**
a term that is the subject of an active "potentiate" ("hypokalemia may potentiate X") reads `causes`. No corpus
reading has this shape (done by the next section).

Code map: `ingest/spl_lab_read.py` (`_CAUSES`, `_NEGATED`, `_ARTIFICIALLY`, `_NOT_ARTIFICIALLY`, rule 2 in
`read_role`), `tests/test_spl_lab_read_potentiation.py`.

## Lab effects: a term that potentiates (#352, 2026-12-08) — no migration, no ingest run, suite 4310 → 4317

**An active "potentiate" after the term, in the term's clause, is no causal cue for that term.** "Hypokalemia may
potentiate the effects of neuromuscular blocking agents" names a condition the patient brings; since #351 it read
`causes.verb`. Rule 7 now asks `_causal` instead of `_CAUSES.search`: every `_CAUSES` match counts, except one that
`_ACTIVE_POTENTIATE` (`potentiat(?:es?|ing)`) matches in full, starts at or after the term's end, and has no ";"
between. Only that cue is set aside, so "Drug X causes hypokalemia, which may potentiate ..." still reads by
"causes". A passive form ("bleeding ... may be similarly potentiated", the SSRI sentence) and a term after the verb
("diuretics may potentiate hypokalemia") keep the cue. Without the cue the sentence falls through to the later rules
(an adverse-reactions heading still reads `causes`, "In patients with" `not_an_effect`); with none it reads
`not_read` (`no_rule`), the safe side. **No database was written.**

**Known limit: "has potentiated" (active perfect) keeps the cue.** `_ACTIVE_POTENTIATE` leaves "potentiated" out,
because "hypokalemia has potentiated X" cannot be told from the passive "bleeding may be potentiated" (which must
keep it) without reading the auxiliary. No corpus reading has either the active-perfect shape or the #352 shape.

**Measured: 0 readings moved** (old and new reader over the 14 openFDA partitions, 220,448 wordings, every reading
compared; none came, none went). The old reader reproduced the previous section's 502,619 readings and every count
by role and reason. So this is a guard for future labels, as #352 said. The SSRI epidemiology sentence ("... upper
gastrointestinal bleeding ... may potentiate this risk of bleeding", 1,280 readings) has its first term before an
active "potentiate", but "occurrence" and "risk of" still carry it. Six mutants (each condition of `_causal`
dropped, `\w*` for the active forms, no "-ing" form, and offsets in the text, not the sentence) each fail a test.

**Also measured this round and NOT changed** (tuning results §3):
- **Residual 5, telavancin, is not an "artifactual" wording.** The corpus holds "artifactual" only in the potassium
  labels' sampling-artefact sentence (4 readings, left alone by the previous section). Telavancin's INR reading
  (4 readings) is "Thus, when measured shortly after completion of an infusion of VIBATIV, increases in the PT,
  INR, aPTT, and ACT have been observed": the assay explanation is in the sentence before. A sentence-local reader
  cannot reach it. Left as `causes`; a curator sees it under the lab-test-interactions section.
- **Residual 3, definition footnotes** (dasatinib's CTC grade threshold, dabigatran's "fatal bleed" endpoint). "fatal
  bleeding" sits mostly inside endpoint-criteria lists of anticoagulant trials ("classified as major bleeding events if
  at least one of the following criteria applied: fatal bleeding, ...", 176 + 108 readings; GUSTO and TIMI definitions).
  **Owner ruling (2026-12-08): a definition footnote is NOT a drug effect**, which confirms the precision sample's
  scoring (tuning results §3 scored definition footnotes as non-effects, rows 80 and 99), so the reader's `causes` on
  them stays scored wrong. **And no rule is written for them:** whether a sentence defines an endpoint or reports one
  cannot be told by pattern ("fatal bleeding (0.2%)" reports, "criteria applied: fatal bleeding" defines), and the owner
  judged that it would need at least a competent LLM. This is a standing limit of the regex reader, not a residual to
  tune: the existing `definition` reason ("defined as" / "Grades:" right before the term) stays as it is.
- **Residual 1, co-medication before the term**, needs the vocabulary (a role-only read finds no co-medication), so
  it was not measured here.

Code map: `ingest/spl_lab_read.py` (`_ACTIVE_POTENTIATE`, `_causal`, rule 7 in `read_role`),
`tests/test_spl_lab_read_potentiation.py`.

## Lab effects: a co-medication in a heading (#304 item 1, 2026-12-08) — no migration, no ingest run, suite 4317 → 4343

**When no cue names a co-medication, the sentence's heading does.** "Corticosteroids, ACTH: Intensified electrolyte
depletion, particularly hypokalemia, may occur." has no co-administration cue, so the reader read no co-medication.
Now, if the cue finds none (or there is no cue), the text before the sentence's FIRST colon is read the same way as
the text after a cue (same skips: ambiguous names, the label's own drugs, a drug inside a term or a class phrase;
the earliest wins). The cue still wins, so a heading only fills a reading that had none. **A heading must be short
and verb-free** (`_is_heading`, now `_heading_end`): at most 6 words after stripping a section number and every bracket ("(e.g.,
NSAIDs, Aspirin, Warfarin)": its names are still read), and none of `_NOT_A_HEADING`'s verb or lab words. The
matcher now also runs on a wording with a ":" and no cue. Tables still read no co-medication. **No database was
written.**

**The co-medication code moved to `ingest/spl_lab_comed.py`** (`CO_MED_CUE`, `_CLASS_HEAD`, `co_medication`,
`_first_named`, the heading bound): `spl_lab_read.py` reached 509 lines. A verbatim move apart from the split into
`_first_named`, the heading fallback, and two renames (`_CO_MED_CUE` → `CO_MED_CUE`, `_co_medication` →
`co_medication`, which takes the term's start `at`).

**Measured with the vocabulary** (the first co-medication measurement since the tuning round): a scratch read of the
14 openFDA partitions with the drug and class vocabularies built from `drugref_quote294` (registry, UNII official
names, class keys) and each wording's subjects from that database's run 21 (so no DailyMed scan). The reader before
this round: 502,619 readings, 34,071 with a drug and 9,837 with a class co-medication (run 20 stored 34,019 · 9,837).

- **Unbounded first cut: 11,703 readings gained one; rejected.** The colon lead-ins were mostly adverse-reaction
  lists naming the label's own drug or a component of a combination ("Voluntary reports of adverse reactions
  temporally associated with fluoxetine ...:", "Other adverse reactions ... with hydrochlorothiazide:") and lab-test
  headings whose analyte the registry holds as a drug ("Clinical Laboratory Test Findings Serum Potassium:" →
  potassium; also creatinine, alanine, phosphorus).
- **With the bound: 3,172 readings over 2,459 wordings gain one (2,437 drug, 735 class); none changed or lost one, and
  no role moved.** 1,333 of them sit on a wording carried by a label with a resolved subject; the rest are on
  combination or unresolved labels ("Acetaminophen:", "Tenofovir DF:"), which state nothing. Top headings: "Warfarin"
  (593), "Drugs that Interfere with Hemostasis (e.g. warfarin, aspirin, SSRIs/SNRIs)" (NSAID and SSRI labels, 589 over its
  spellings), "Corticosteroids, ACTH" (158), "Diuretics", "Coumarin anticoagulants", "Anticholinergic".
- **Precision: 47 of 50** (a random 50 of the 1,333, `random.seed(352)`, read by the builder; Wilson 95% lower bound
  ≈ 84%). Every one of the 50 names a partner, so each was a wrong null before. The three misses: a glued heading
  ("Diuretics eplerenone Eplerenone:" reads the class, the partner is eplerenone), "Hypertension Potassium:"
  (eplerenone; an analyte with no lab word beside it), and "Digoxin and Warfarin:" on an INR reading (the earliest
  name wins; the INR belongs to warfarin).
- **The `--seed 304` sample:** rows 13 (venetoclax), 51 (corticosteroids) and 69 (aspirin) are now right, so its
  co-medication score would be 93/100 instead of 90 (not re-scored). Row 48 (spironolactone's 17-word "Angiotensin II
  antagonists, ..., and other drugs known to cause hyperkalemia:") stayed null here: it is past the word limit AND
  holds a verb word ("cause"). **Read since § "Lab effects: long headings"** (a partner list's ", and other drugs"
  tail). The other six misses are not this pattern: vocabulary gaps (39 "digitalis
  glycosides", 76 "ACE inhibitors or ARBs" and the label's own "NSAID", 75 "NSAIDs"), 43 a cue-less "effects of
  warfarin and NSAIDs ... are synergistic" (its other wordings have a "Warfarin:" heading and are now read), 47 the
  anticoagulant named in the previous sentence, and 35 a clause-scope call.

**Traps.**
- **The heading is the text before the FIRST colon, and only when that colon precedes the term.** A colon between
  digits (a ratio "1:1", a time "8:00") is skipped, and a heading with a bracket left open ("Warfarin (see 7.2:") is
  none (PR #354 review; neither occurred in the measured sentences, so the figures above stand). A term in the
  heading itself ("... drugs known to cause hyperkalemia:") gets no heading co-medication.
- **A bare analyte heading was read as the partner: #355, fixed 2026-12-17** (§ "Lab effects: three owner rulings").
  "Potassium: Hyperkalemia occurred ..." read potassium (the registry holds the analyte as a drug). A heading that is
  ONLY the term's analyte is now no heading; "Potassium supplements:" keeps its partner, and "Hypertension Potassium:"
  (a glued title, one of the 3 sampled misses) is still read wrongly.
- **No bullet strip.** The sentence starts at a section number even after a bullet, and a bullet is no `\w` word,
  so `_HEADING_LEAD` strips only the number (the bullet part was dead code, removed in the PR #354 final check).
- **The bound's words are a measured list, not a grammar.** `_NOT_A_HEADING` holds the verb words of the rejected
  lead-ins and the lab-section words; a new lead-in form will need its word. Each part of the bound (the bracket and
  lead strips, the word limit, the word list, the fallback order) fails a test when removed.

**Next SPL_LAB run vs run 21:** the role figures of § "Lab effects: potentiation is a causal cue" are unchanged; the
co-medication counts rise by 2,437 drug and 735 class readings over the pre-round reader's (figures above, from the
harness, not a run). Statements, the worklist and the precision sample were NOT re-measured.

Code map: `ingest/spl_lab_comed.py` (`co_medication`, `_first_named`, `_is_heading`, now `_heading_end`, `_NOT_A_HEADING`),
`ingest/spl_lab_read.py` (`read_wording`'s matcher gate), `tests/test_spl_lab_read_heading.py`.

## Lab effects: class aliases (#304, 2026-12-08) — `db/099`, SPL run 22 on `drugref_alias304`, suite 4343 → 4368

**Labels name classes by abbreviation, and the class vocabulary had none.** Class keys come from stored names
(stored, other number, FDA-CYP label order), so "NSAIDs" (15,396 of the 220,448 lab wordings), "SSRIs", "MAOIs",
"ACE inhibitors", "SNRIs", "ARBs", "PPIs", "non-steroidal", "angiotensin II receptor blockers" (MED-RT writes
"Angiotensin 2") and "digitalis glycosides" never matched. Owner's call (2026-12-08): the wide alias table, shared by
both readers. Living record: docs-site *Design decisions* → "A drug class is matched by its label abbreviation too".

- **`spl_class_vocab.CLASS_ALIASES`**: 14 `(alias, spelled-out phrase)` pairs, singular (the plural is derived).
  `alias_entries` gives an alias every class its phrase matches WHOLE among the kept class keys, so no class is
  chosen by hand: "MAOIs" reaches MED-RT EPC, MED-RT MoA and MeSH, exactly as "monoamine oxidase inhibitors" does.
  `class_vocabulary_for_run` adds them (counted in `kept`); an alias reaching no class is named in a progress-line
  WARNING (`ClassKeyCounts.aliases_unmatched`, not stored). Left out: "TCA" (TCA cycle, trichloroacetic acid), a bare
  "digitalis" (the plant, "digitalis toxicity").
- **`spl_match.FORM_ALIAS = "alias"`**, last in `MATCH_FORMS`, so a class reached both ways records the more direct
  form. **`db/099`** widens `spl_class_occurrence_match_form` to it (the schema pin test fails without it).
- **A wrong class fixed on the way:** "serotonin norepinephrine reuptake inhibitors" (no "and") matched only its last
  three words, the NRI class. The alias is longer and starts earlier, so it wins: all 51 NRI statements of run 19
  were this misreading, and run 22 has none.

**The SPL class pass** (`drugref_alias304` = `createdb -T drugref_quote294`, migrated to `db/099`, SPL run 22, release
tag `alias304`; against run 19 on the same corpus): class rows 299,374 → 430,491 (the scratch harness predicted
430,491), spans 222,683 → 303,874, 1,171 NRI spans gone, none changed. Gained spans' readings: 59,809 `not_read`,
10,106 monitor, 5,629 avoid, 4,892 contraindicated, 2,103 adjust_dose; 24,963 of 82,539 are ambiguous (ACE
inhibitors, MAOIs and PPIs reach three classes each). **Mention precision 50/50** (random 50 gained spans,
`random.seed(304)`, read by the builder: each names its class; the advice reading itself was not re-sampled).
Statements 13,875 → 14,908 (contraindicated 939 → 1,099, avoid 968 → 990, monitor 936 → 1,105, adjust_dose
1,722 → 1,772, not_read 9,310 → 9,942); ARB statements 0 → 99, NSAID 125 → 292, ACE 39 → 205;
`unconfirmed_label_class_statement` worklist 4,565 → 4,966. Drug pairs unchanged (30,624 / 27,194). "non-" drops
755 → 896: all 141 "non-NSAID analgesics", the complement group, dropped as #214 intends.
**`MEASURED_CLASS_FLOOR` restated 299,374 → 430,491.** The code just before this round wrote 299,197, which the
old floor would have REFUSED: the 177 "non–" spans with a typeset dash the PR #247 review dropped after run 19
(§ "Lab effects: reader debt round 2" saw the 177 but nobody restated the floor).

**The lab reader needed a second fix first: the label's own CLASS is not its co-medication.** With the aliases
alone, a 12-row sample of changed readings was 6/12 wrong and of gained ones about 9/12: on an NSAID label
"Concomitant use of NSAIDs and methotrexate ... thrombocytopenia" and "patients on long-term NSAID treatment" name
the label's own drug by its class. The reader skipped the own DRUG (`own_moieties`), never its class; the spelled-out
"nonsteroidal anti-inflammatory drugs" had the same fault, the aliases multiplied it.
- `spl_lab_run.own_classes_by_wording(own, membership)`: every class holding one of a wording's own drugs (after
  `with_salt_siblings`), from `class_membership`, any relationship or run, as db/066's `subject_in_class` reads it.
  `read_wording(own_classes=)` → `co_medication` → `_first_named` skip them; an own class still hides the drugs
  inside its span.
- **Except "other" right BEFORE the class, after any cue but a patient cue** (`_OTHER`, searched to the class's
  start; and in a heading, "Other NSAIDs:"): spironolactone's "administered in combination with other diuretics"
  names a partner (42 readings; skipping it made the reader take "water" further on). After a PATIENT cue ("in
  patients taking other NSAIDs", 56 adverse-reaction readings on NSAID labels) it is the class taken instead, so the
  exception does not apply (`_PATIENT_CUE`). Measured both ways on the corpus. **The final review (PR #357) moved
  the test from "right after the cue" to "right before the class"**: the old anchor lost "concomitant use of
  diclofenac potassium tablets with other NSAIDs" and every such phrase naming the own drug first (~500 label
  phrases, lab-term share not counted). It only turns skips into partners; the harness figures below predate it.

**Measured on the lab reader** (scratch harness, as § "a co-medication in a heading": the 14 openFDA partitions,
vocabularies from `drugref_quote294`, own drugs from its run 21; **no SPL_LAB run, no database written**). Against
the reader before this round (502,619 readings, co-medication drug 36,508, class 10,572, which reproduces that
section's figures): **3,219 readings gain a class, 6,544 change partner, 268 lose one; no role or direction moves.**
After: drug 30,822, class 19,343. 4,066 of the changes sit on wordings carried by a label with a resolved subject.
- The own-class skip alone moves 338: 270 lose an own class (GLP-1 Receptor Agonist 71 on GLP-1 labels,
  Anticoagulants 44, Psychotropic Drugs 14, ...) and 68 change.
- Changes are "earliest named wins" meeting a newly matched name: aspirin → NSAID 3,735 (SSRI/SNRI labels: "the
  concomitant use of duloxetine and NSAIDs, aspirin, or other drugs": both right, the reading holds one), corticosteroid
  → NSAID 752, methotrexate → NSAID 668, ACE inhibitors/ARBs → NSAID on ARB and ACE labels' "coadministration of
  NSAIDs with ...".
- **Precision 49/50** (random 50 of the 4,107 changed readings on resolved-subject wordings before the
  combination-cue rule, `random.seed(355)`, read by the builder; Wilson 95% lower bound ≈ 89.5%). The one miss was
  spironolactone's "other diuretics", which that rule then fixed.
- **Not reached:** ACE inhibitors, MAOIs and PPIs reach three classes each, so the reader skips them as ambiguous,
  exactly as it already skipped their spelled-out forms: **#356** (ruled 2026-12-17: they read the MeSH class, §
  "Lab effects: three owner rulings"). Residual wrong partners measured and left: 13
  "oral bisphosphonates including alendronate sodium" (the own class skipped, its example drug read instead; the class
  was just as wrong), 8 flurbiprofen table rows (NSAID → iron, both wrong).

**Traps.**
- **An alias changes BOTH readers.** Add an entry only with its corpus count beside it (the exclusions' rule), and
  re-measure the class floor: it has no headroom.
- **The expansion must match whole.** `alias_entries` keeps only a match spanning the whole phrase; the SNRI test
  fails if a partial match is taken (the NRI tail).
- **`own_classes` is per wording, from every label carrying it**, like `own_moieties`: on a shared wording, one NSAID
  label makes "NSAIDs" own for all its labels.
- **Own classes come from ANY membership, MeSH `has_PA` included: #358.** The SSRI alias reaches only MeSH's SSRI
  class, whose PA members include clomipramine and olanzapine, so "SSRIs" is never a partner on their labels. Every
  skip is now counted: `Reading.own_class_skipped` (the class's display name, when the skip changed what was read)
  → `LabSummary.own_class_skips`, printed on the run line. **Ranked on SPL_LAB run 23** (§ "Lab effects: three owner
  rulings"): 23 of 5,460 skips come from MeSH, and the SSRI case did not occur.
- **The alias keys pass R16(b) and R19/P1 too** (PR #357 review): `class_vocabulary_for_run` drops an alias key
  equal to a moiety or official name and counts it with the other shadowed keys. None collides today.
- **SPL_LAB prints its `ClassKeyCounts`** (`classes: ...`), so its unmatched-alias and exclusion WARNINGs show as on
  the SPL ingest; before the review it discarded them.

**Next SPL_LAB run vs run 21:** co-medication drug 36,508 → 30,822 and class 10,572 → 19,343 over the pre-round
reader (harness figures). Statements, the worklist and the precision sample were NOT re-measured.

Code map: `ingest/spl_class_vocab.py` (`CLASS_ALIASES`, `alias_entries`), `spl_class_evidence.py`
(`class_vocabulary_for_run`), `ingest/spl_match.py` (`FORM_ALIAS`), `ingest/spl_checks.py`
(`MEASURED_CLASS_FLOOR`), `ingest/spl_lab_comed.py` (`_first_named`'s own classes, `_OTHER`, `_PATIENT_CUE`),
`ingest/spl_lab_run.py` (`own_classes_by_wording`), `db/099`; tests in `test_spl_class_vocab.py`,
`test_spl_class_evidence.py`, `test_spl_lab_read.py`, `test_spl_lab_run.py`.

## Lab effects: long headings (#304, 2026-12-09) — no migration, no ingest run, suite 4368 → 4383

**Two heading forms the bound of § "a co-medication in a heading" rejected are partner headings, and one class-head
gap read a drug inside a class.** All in `ingest/spl_lab_comed.py`; **no database was written.**
- **A glued section title does not count** (`_HEADING_LEAD`): "7 DRUG INTERACTIONS Drugs that Interfere with
  Hemostasis (e.g., warfarin, ...):" and "Drug Interactions Potassium Supplements and Potassium-Sparing Diuretics:"
  were 7+ words only because the section title ran into the heading. "drug interactions" is stripped after the
  section number, at the heading's start only.
- **A partner list ending in ", and other drugs ..." is a heading** (`_OTHER_DRUGS_TAIL`): the tail is dropped before
  the verb-word search, and the list has no word limit. Spironolactone's "Angiotensin II antagonists, aldosterone
  blockers, heparin, low molecular weight heparin, and other drugs known to cause hyperkalemia:" (the `--seed 304`
  sample's row 48) now reads Low Molecular Weight Heparin: "Angiotensin II" and "aldosterone" head class phrases,
  heparin is ambiguous, so the LMWH class is the earliest name. **The comma is required**: without it, "The known
  effects of indomethacin and other drugs of this class on the human fetus ... include:" (45 readings) was accepted
  and read a wrong partner.
- **"system" may stand between a drug and a class head** (`_CLASS_HEAD`): "Renin-angiotensin-aldosterone system
  inhibitors:" read the drug aldosterone (6 readings today, 5 more once the title strip let more headings in).

**Measured** (scratch harness, as the rounds before: the 14 openFDA partitions, vocabularies, own drugs and
memberships from `drugref_alias304`, subjects from its SPL_LAB run 21; only wordings where the old and new rules
decide a heading differently, or holding "system <class head>", were re-read; a no-change run over all 454,008
colon-wording readings reproduced every reading): **156 readings gain a partner, 6 lose one (all aldosterone), none
change, no role moves.** Every distinct sentence was read by the builder (not a sample):
- **On wordings carried by a label with a resolved subject: 39 gains, all right** (warfarin from the hemostasis
  heading 26, LMWH from row 48's heading 12, NSAIDs 1), and the 5 aldosterone losses there were wrong readings.
- **28 gains are wrong, all on combination labels** (resolved: none, so no statement): benazepril / fosinopril /
  quinapril / moexipril with hydrochlorothiazide, "Drug Interactions Potassium Supplements and Potassium-Sparing
  Diuretics: As noted above, the net effect of ... may be to elevate a patient's serum potassium, to reduce it ...":
  the sentence is about the drug alone, under a heading naming the partner. The same fault exists for any short
  heading over such a sentence; telling them apart needs more than a heading rule.
- The rest (on unresolved or combination labels): potassium from "Potassium supplements/potassium-sparing
  diuretics: hyperkalemia" 44, the potassium-sparing diuretic class 2, warfarin 25, ARBs from "Drug interactions ACE
  inhibitors, Angiotensin II receptor antagonists, ..., and other drugs known to cause hyperkalemia" 2 (ACE
  inhibitors are ambiguous: #356), LMWH 15, NSAIDs 1. All right.

**Not done on #304: partners in the previous sentence** (the sample's row 47, gemfibrozil: "potentiates the
anticoagulant", the anticoagulant named a sentence earlier). Out of a sentence-local reader's reach, as the telavancin
artefact was (§ "Lab effects: a term that potentiates"); a standing limit, like the definition footnotes.

**Traps.**
- **The tail regex lists the head nouns it knows** (drugs, agents, medications, medicines, up to 3 words after
  "other", hyphenated ones too since the PR #359 review): "and other potassium-sparing products:" is not a tail. A
  new form needs a corpus count first.
- **A list with a tail has no word limit as a whole, only 5 words per comma-separated item** (`_LIST_ITEM_MAX_WORDS`,
  owner ruling #360 item 1: § "Two owner rulings: an acknowledgement's release, a list item's length"). The verb and
  lab words are still searched in the list, and a bracket left open still rejects it. Item 2 ("<drug> system" alone)
  was ruled the same day: § "Lab effects: three owner rulings".
- **No name is read from the tail** (PR #359 review): it is not searched for verb words, so "Lisinopril, and other
  drugs that interact with warfarin:" read warfarin before the fix. `_heading_end` returns where the tail starts and
  the partner search stops there, so a name in a bracket inside the tail is not read either. Neither this nor the
  hyphenated modifiers were re-measured on the harness: the tail-carrying gains above name their partner before
  the tail, but hyphenated tails may add readings the next SPL_LAB run will count.

**Next SPL_LAB run vs run 21:** co-medication counts rise by the 156 and fall by the 6 above over § "Lab effects:
class aliases"' harness figures. Statements, the worklist and the precision sample were NOT re-measured.

Code map: `ingest/spl_lab_comed.py` (`_HEADING_LEAD`, `_OTHER_DRUGS_TAIL`, `_heading_end`, `_CLASS_HEAD`); tests in
`tests/test_spl_lab_read_heading.py`.

## Debt round 4: one `gap_kind`, a stale form by code (#312, #320, 2026-12-09) — no migration, suite unchanged

Two reviewer-side items that needed no owner ruling. No schema change, no Python change, no figure moved. Rust test
counts: `reviewer-domain` 49 → 50, `reviewer-service` 30 → 31 database-free (the 53 live ones unchanged in number, run
on a `drugref_test` copy migrated to `db/099`), `reviewer-app/src-tauri` 11 → 18.

- **One `gap_kind` (#312).** The GUI-kind → `open_question.gap_kind` mapping lived in `records.rs` and
  `decision_targets.rs`, one returning `Option`, the other `Result`. Now `decision_targets.rs` holds it once
  (`gap_kind`, `None` for a class lab-effect ruling) plus `required_gap_kind`, the 400 for a caller that must name a
  question; `records.rs` and `decision_targets::resolve_question` both use the latter. A new `ReviewKind` is added in
  one place.
- **A stale form is a code, not a wording (#320).** `reviewer_domain::ApiErrorBody` gained an optional `code`
  (`ApiErrorCode`, wire form `"stale_form"`; absent otherwise, and an old body without it still decodes).
  `AppError::stale(message)` is the 409 that sets it, used at every "changed since this form/record was loaded"
  refusal: the drug ruling's live-revision check (`lab_effects.rs`) and the supersede race (`lab_effect_rows.rs`), the
  class ruling's membership digest and live-revision checks (`class_lab_effect_write.rs`), and the curated decision
  (`decisions.rs`; its GUI does not branch on it yet). **Other 409s carry no code**: "no label readings left" and
  "no member has a label reading" were told apart from a stale form only by their wording, and the live tests now pin
  `code() == None` on them (the curated decision's stale `code()` is pinned too).
- **The shell passes the code through.** `reviewer-app/src-tauri/src/command_error.rs`:
  `CommandError { message, code, unconfirmed }`. `unconfirmed` is set when the request or its reply was lost, or a 2xx
  reply could not be decoded: the service commits before it replies, so the write may be live. A non-2xx in the
  service's envelope is a refusal; one whose body is not that envelope came from something in front of the service, so a
  5xx (a proxy's 502/504, which can follow a commit) is unconfirmed and a 4xx (axum's plain-text extractor rejection) is
  a refusal. `code` is decoded leniently: a code this build does not know (a newer service) is dropped, never the
  message. Only `create_lab_effect_ruling` and `create_class_lab_effect_ruling` return it; every other command still
  returns a `String` (`response_json` / `send_json` wrap the new functions and keep only the message), because no other
  screen branches on why a request failed. **A screen that starts to branch moves its command to `send_json_checked`
  rather than matching text.**
- **The GUI.** `reviewer-app/src/lib/commandError.ts` mirrors the Rust type: `invokeChecked` rethrows a rejection as a
  `CommandError`; the forms call `isStaleForm` / `isUnconfirmed` and show `errorText(error)` (`String(error)` on an
  `Error` would prefix its name). The browser preview's stale refusal throws a `CommandError` with the code, so the
  preview walks the same path. `STALE_FORM_MESSAGE`, `STALE_PATTERN` and `UNCONFIRMED_PATTERN` are gone. The
  TypeScript helpers had no test then (#318, since done: § "Reviewer-app TypeScript tests"); the Rust decode is
  tested on canned responses.

## Reviewer-app TypeScript tests (#318, 2026-12-10) — no migration, no Python change, suite unchanged

The reviewer app had no TypeScript test runner, so the pure helpers that decide what a ruling sends, and which label
words are highlighted, were tested by nothing. Python suite and Rust counts unchanged; **vitest 69** (new).

- **`vitest` 5.1.2, a dev dependency** (`npm test` = `vitest run`; it reads `vite.config.js`, so no config of its
  own). It accepts the installed vite 6.4.3 (`^6.4.0`), so **vite did not move**. Licence check before adding (rule
  6): 16 new lockfile packages including vitest, 15 MIT + 1 Apache-2.0 (`expect-type`); two existing MIT packages
  were bumped (`@jridgewell/sourcemap-codec` 1.5.5 → 1.6.0 minor, `picomatch` 4.0.5 → 4.0.7 patch). Needs Node
  ^22.12, ^24 or ≥ 26 (vitest's `engines`: 23 and 25 are refused).
- **Three test files beside their modules** (`src/lib/*.test.ts`), sharing builders in `labEffectTestData.ts`
  (test-only; each builder returns a complete wire object, a test overrides only its subject):
  `labEffectEvidence.test.ts` (`quoteParts`: offsets in code points, a span past the code-point end refused;
  `groupEvidence`), `labEffects.test.ts` (`rulingFormFromReading` / `rulingFormFromRuling` / `onsetProblem` /
  `formToRequest` / `withdrawRequest` / `repeatsLiveRuling` / `liveRevisionFor` / `rulingGroups` / `onsetLabel`),
  `labEffectOutcome.test.ts` (`closedReadings`, `classesRulingOnKey`, `rulingOutcome`: no change claimed when the
  expected revision is still live, a withdrawal's reopened readings and stating classes). The PR #374 review added
  the helpers after `formToRequest` and the key-only-differs-by-co-medication/role cases (51 → 69 tests).
- **Not tested, by choice**: `coMedicationChoices` / `coMedicationName` (display text only).
- **Checked by mutation, not only by passing**: slicing `quoteParts` by UTF-16 unit, defaulting a `not_read` role to
  `causes`, and dropping the i32 onset bound each fail tests (7 in all); reverted.
- **CI job `reviewer-app-frontend`**: Node 24, `npm ci`, `npm run check` (0 diagnostics today, test files included),
  `npm test`. It is the first CI job to run anything on the frontend.
- **#315 item 3 was already done**: `onsetProblem` bounds onsets to i32 (`MAX_ONSET_DAYS`); now pinned by a test.

Code map: `reviewer-app/package.json` (`test`), `reviewer-app/src/lib/*.test.ts`, `labEffectTestData.ts`,
`.github/workflows/ci.yml` (job `reviewer-app-frontend`).

## #322 reviewer-app minors (2026-12-10) — no migration, no Python or Rust change

The reviewer-app items of the #322 epic (deferred review minors from the class-rulings round). Python suite and Rust
counts unchanged; **vitest 69 → 92** (three new files: `classLabEffects.test.ts`, `presentation.test.ts` and
`commandError.test.ts`).

- **A preview no longer offers a write the service refuses.** With no label reading left, the service cites the
  live ruling's release, and refuses a FIRST ruling on the key (409). `reviewedAgainstText`
  (`src/lib/presentation.ts`) returns null in exactly that case: both ruling forms then say so on the "Reviewed
  against" line and disable Record. Before, the copy promised "the live ruling's release" when there was none.
- **A class revision or withdrawal shows its own co-medication.** `classCoMedicationChoices` reads the class's
  rulings as well as the members' readings, so a key no reading carries any more no longer shows "None".
- **The class screen's loads cannot overtake each other.** `load()` counts its calls (`loadSeq`); only the newest
  sets the record, `loading` and `loadError`, and a write's reply bumps the count, so a load started before the
  write cannot replace the record it returned. The members-changed reset now also clears the old status line.
- **Nothing remounts the class form while its write is in flight.** The form's `saving` is bound to the screen,
  which disables Revise / Re-assert / Withdraw, the class rows and the analyte picker meanwhile. A member's drug
  panel stays usable, so its reload waits (`reloadAfterWrite`) until the class write settles: a mid-write reload
  could otherwise fail and unmount the form (losing the write's refusal) or swap in a new membership digest under
  a draft nobody re-checked. The form records the request it SENT, not the one re-derived from a reloaded record.
  The stale / lost-reply warning is dropped if the reviewer opened another class or analyte, or recorded, first.
- **One wording helper each**: `wireLabel` (every component's local `label()`; it says "role not read" for
  `not_read` everywhere, including the class member table), `coMedicationText` (the member table keeps its own
  one-argument version, which names a co-medication from the screen's choices), and `errorText` for every
  `String(error)` (an `Error` no longer shows its "Error: " / "CommandError: " prefix).
- Smaller: "Open drug panel" buttons carry the member's name as `aria-label`; Pending signatures points at the
  error beside the queue instead of "Choose a revision" when a revision is not shown; `classKeyParts` runs only for class rows; the preview's
  unreachable class-signing entries say why they exist; the sidebar's Class rulings button has a named handler.
- **Tests**: the 200-member typed-count rule (it had none), co-medication choices without duplicates (the form's
  `<select>` is keyed on them), and `errorText`.
- **Already done before this round**: the drug form's "may or may not have been recorded" branch (§ "Debt round 4").
- **Left in #322**: the class screen's default analyte (since done, with no second load: § "The class screen's
  default analyte"); the service, database and router-test items; the `classRulings` `serde(default)` owner call.

Code map: `reviewer-app/src/lib/presentation.ts`, `classLabEffects.ts`, `ClassLabEffects.svelte`,
`ClassRulingForm.svelte`, `LabEffectRulingForm.svelte`, `PendingSignatures.svelte`.

## #322 service minors (2026-12-11) — no migration, Python suite unchanged

The service items of the #322 epic. Rust counts: `reviewer-domain` 50 → 51; `reviewer-service` 31 database-free
(unchanged), **53 → 60 live**. No figure moved and no reviewer-app code changed.

- **A ruling that loses a race to the Python CLI is a stale form, not a 500.** `lock_target` serialises only the
  service's own writes. On a key with no live ruling, the CLI and the service could both read "nothing is live" and
  insert; the deferred single-live trigger then refused the second COMMIT, and the reviewer saw "review service error".
  `decision_targets::commit_ruling` now maps that function's refusals to the 409 `stale_form` the forms reload on,
  logging each at `warn`. **All three ruling writes use it**: drug and class lab effects, and the generic decision
  (`decisions::create`), which the issue did not name. The trigger raises a plain `P0001` with no constraint name, so it
  is recognised by its function's name in the error context; any other commit failure stays a 500 (pinned by a live
  test). The same function also refuses a NULL key column, which no current table can hit; the `warn` log is what tells
  that apart from a real race.
- **The generic decision had a second 500 on the same race:** when the CLI revised the live row first,
  `decisions::supersede` found nothing to supersede and answered "internal". The lab-effect writes already answered
  stale there. It does too now.
- **How the race is tested** (`decision_targets/commit_tests.rs`, 4 race tests and one 500 test): a rival
  transaction locks the table against INSERT, writes its row, and commits only once `pg_locks` shows the real write
  waiting at its own INSERT. The test pool's sessions share an `application_name` unique to the test, and only the
  pool's other session counts as that waiter, so another test's waiter cannot release the rival early. So the write
  has always read the old state, with no timing guess. All four failed with 500 before the fix; with the mapping
  disabled, the three COMMIT races fail again (the supersede race does not reach COMMIT).
- **An unknown class or analyte on a class ruling is a 404**, as the record read is. Before, they were a 400 "reaches
  no drug" and a 409 "needs evidence". Reuses `read_target_connection`. API-only: the GUI cannot send either.
- **Class search lists a memberless class while a live ruling of its own stands** (any verdict but `withdrawn`), shown
  as "0 members". It could not be reached to withdraw, yet the ruling would silently apply again if members returned.
  On `drugref_alias304` the new query returns the same rows as the old for three searches and stays at about 0.1 s.
  It is a new reader of `curated_lab_effect`, listed in `tests/test_lab_effect_reader_contract.py`.
- **`vocabulary!` has one spelling source.** serde derived the JSON name from the variant identifier while `as_str` and
  `parse` used the literal; now all three use the literal. No wire spelling changed.
- **README:** the lab-effect routes are described, and the opening step no longer says to migrate only to `db/048`.
- **Looked at and left as they are:** a withdrawal's blank `method` stays refused (a test pins it on purpose since PR
  #328); a withdrawal's `expectedReachDigest` stays ignored, now documented on the field (a membership change never
  blocks taking a ruling back); `db/095`'s header is in an applied migration.
- **Already done before this round:** the withdrawal CHECK (`db/097`) and the router-level refusal tests for every
  lab-effect route (§ "Debt round 3").
- **Found and filed, not fixed: #376.** If both commits overlap, neither transaction sees the other's row, the trigger
  passes twice and the key has two live rows (reproduced on a scratch database). It needs a migration of a function
  every curated table shares.
- **Left in #322:** the class screen's default analyte, and the `classRulings` `serde(default)` owner call.

Code map: `reviewer-service/src/decision_targets.rs` (`commit_ruling`), `decision_targets/commit_tests.rs`,
`decisions.rs`, `class_lab_effect_write.rs`, `class_lab_effects.rs` (`search`), `reviewer-domain/src/lab_effects.rs`.

## Single-live across overlapping commits (#376, 2026-12-15) — `db/100`, suite 4392 → 4398

Two writers committing at the same moment on one NEW key could both pass the single-live check and leave two rulings in
force. **Reproduced by a test** on `curated_lab_effect` and `question_state` (2 live rows), then fixed.

- **The fix:** `forbid_multiple_live_assertions` takes a transaction-scoped advisory lock before it counts. The second
  COMMIT waits for the first, counts in a fresh snapshot, and is refused with the same error as before (so the service
  answers 409 `stale_form`, and the CLI fails as it did on the ordinary form of the race).
- **One lock per TABLE**, not per key as the issue suggested: a bulk load would need one lock per key, against a shared
  table sized by `max_locks_per_transaction`, and two loads in different key orders would deadlock. No measurable cost:
  2,000 keys check in about 40 ms and 10,000 in about 200 ms, before and after. Two transactions that write SEVERAL of
  these tables in opposite orders could still deadlock; PostgreSQL aborts one, loudly. The writers that touch more than
  one write them in the same order today.
- **READ COMMITTED only, as `db/086`.** At a higher isolation level the snapshot predates the wait and the race comes
  back silently, so the check refuses to run there. No writer uses one. The refusal carries SQLSTATE `25000`, not the
  plain `P0001` of a lost race, so the service answers it 500 and not "stale".
- **`question_state` moved onto the shared function.** `db/007`'s own copy had the same race; it is dropped, and the
  index is renamed `question_state_live_key`, so the index guard test covers it. 15 tables now share one rule.
- **Keys that already hold two live rows:** the migration checks every table once and refuses, naming the key; the
  operator points `superseded_by` of each older row at the newest and migrates again. Supersession only points at a
  LATER row, so if an older row should stand, a new row restating it goes in first. No standing audit: no new pair can
  form. All 59 local `drugref*` databases were checked read-only, none has one.
- **The service no longer calls every failure of that check "stale".** Now that the check waits, a timeout or a deadlock
  carries its name in the error context too, and was answered 409. `commit_ruling` also requires the code `P0001`;
  anything else stays a 500 (one live test, failing before). `reviewer-service` live tests 60 → 61.
- **#376 had been closed by accident** when PR #377 merged: its description read "Found, not fixed" followed by a colon
  and the number, which GitHub takes as a closing keyword. The commit hook cannot see a PR description (#124, checked
  in CI since 2026-12-17). **Check the issue list, not only the merge, when a PR names an issue it leaves open.**

Code map: `db/100_single_live_commit_lock.sql`, `tests/test_single_live_races.py`,
`reviewer-service/src/decision_targets.rs` (`commit_ruling`), `decision_targets/commit_tests.rs`.

## The class screen's default analyte (#322, 2026-12-15) — no migration, Python suite unchanged

The class lab-effect screen opened every class on `potassium`. **Measured on `drugref_alias304`:** of the 2,108 classes
with any reading, another analyte has more member readings in 1,724, and 799 opened on a table with no potassium
reading at all. Haemoglobin is the best-evidenced analyte of about half of them (1,049).

- **The service picks it, in the same read.** `analyteCode` is optional on `GET /v1/lab-effect-class-record`. Left out,
  the record is about the analyte with readings from the most members (`default_analyte`); a tie takes the first in the
  picker's order. The screen sends none for a freshly picked class, then keeps the analyte the record names, so a later
  reload never jumps to another one. The earlier belief that this needs a second load was wrong: the picker's counts,
  the slow part of the read, were already there.
- **Membership is still read once**, now by `members_of`, before the analyte is known. `member_rows` takes that array
  instead of walking the class view. On the 3,626-member class both give the same rows, in about the same time (84 ms
  plus 23 ms, against 101 ms).
- **A new app needs the new service** for this screen: an older one refuses the missing `analyteCode` with a 400.
- **A class with no reading on any analyte opens on its standing ruling's** (`standing_ruling_analyte`), else on the
  picker's first. That covers a memberless class, which the search lists only for that ruling, and one whose members
  lost their readings. A new reader of `curated_lab_effect`, counted in `tests/test_lab_effect_reader_contract.py`.
- **Tests:** the pick (most, tie, none), the query without `analyteCode`, the desktop shell leaving it out of the URL
  (sent empty it would be a 404), two new live tests and two extended. Service unit tests 31 → 33, live 61 → 63,
  desktop shell 18 → 19. The screen itself was not walked: it needs a live service inside Tauri.
- **Left in #322:** only the `classRulings` `serde(default)` owner call (**ruled and done 2026-12-17**, §
  "A drug panel says when class rulings are unavailable").

Code map: `reviewer-service/src/class_lab_effects.rs` (`default_analyte`, `load_class_in`),
`class_lab_effects/default_analyte_tests.rs`, `class_lab_effect_members.rs` (`member_rows`),
`reviewer-app/src/ClassLabEffects.svelte`.

## A CLI write that loses a race says so in one line (#379, 2026-12-16) — no migration, suite 4398 → 4413

Two operators, or the CLI and the reviewer service, can rule on the same key at the same moment. The database refuses the
loser and keeps nothing of it, but four CLI commands then printed a traceback. They now print one line and exit 2.

- **Every CLI writer of a single-live table was checked.** `policy record|withdraw`, `curate onchigh` and `keys revoke`
  were fixed; `keys register` and `profile rule` already caught it. `audit replay` loads such rows too, but only into an
  empty database, and reports any failure with exit 3. `curate acknowledge-departure`, `sign` and `publish` write no
  single-live table, and the ingest orchestrators none either.
- **`db.refusal` is the line's one home, and it says what the database does not.** "2 live rows for natural key" reads
  as if the write went in, so an operator could believe a stolen key was revoked. The line adds that nothing was
  written, and to check what stands now, because running the command again may replace the other writer's row.
- **Only an OVERLAPPING rival is refused.** A ruling another writer committed moments before ours started is superseded
  like any older one: no CLI command checks that what the operator last read still stands.
- **The refusal has two places to come from, not one.** At COMMIT (the deferred check finds the rival's live row), or
  inside `overlay.supersede`: when the rival's row is NEWER than ours, ours may not supersede it and
  `forbid_overlay_rewrite` raises "must reference a LATER row". So a handler needs the writer call AND the commit inside
  its `try`. Both are psycopg `RaiseException`.
- **`keys revoke` was missed by the issue**, which listed `cli_signing.py` as done: its commit was inside the `try`, but
  it caught only `ForeignKeyViolation`.
- **`profile rule` printed two lines, not one:** `str(exc)` of a trigger's refusal carries a `CONTEXT:` line naming a
  PL/pgSQL function, and of a bad value a `DETAIL:` line quoting the whole row. Never print `str(exc)` of a database
  error. For an unknown UUID it keeps the detail, which names the UUID, on the same line.
- **`curate onchigh` catches `RaiseException` and a deadlock only** (two files listing the same rules in opposite
  orders). A bad value in the ONC file is still a `ForeignKeyViolation` or `CheckViolation` and still a traceback: that
  is a defect in the file, not an operator's typo.

Code map: `tests/test_cli_lost_races.py` (each handler at both places; **a new CLI write of a single-live table joins
its list**), `db.refusal`, `cli_policy._write`, `cli_signing._handle_keys_revoke`, `cli_curate._handle_curate_onchigh`,
`cli_class_profile._handle_rule`.

## The reviewer app's `npm audit` is clean again (#314, 2026-12-16) — lockfile only, no code or test change

`npm audit` reported three high advisories in `reviewer-app/`, all in build tooling (`npm audit --omit=dev` was already
0, so nothing a reviewer runs was affected). `npm audit fix --package-lock-only` cleared them.

- **Three versions moved and nothing else:** `devalue` 5.9.0 → 5.9.4, `source-map-js` 1.2.1 → 1.3.0, `vite` 6.4.3 →
  6.4.6. No package was added or removed, no dependency list changed, and `package.json` is untouched (all three were
  inside its ranges).
- **Licences (rule 6) are unchanged**, read from both the lockfile and the installed `package.json` files: MIT,
  BSD-3-Clause, MIT. The whole lock is still MIT, Apache-2.0, ISC and BSD-3-Clause only.
- **Verified from a clean `npm ci`:** `npm run check` (141 files, 0 diagnostics), `npm test` (92 passed), `npm run
  build`, `npm audit` (0). The desktop shell was not launched.
- **The triage note on the issue was out of date:** it said CI runs no npm step. Since #318 the `reviewer-app-frontend`
  job runs `npm ci`, `npm run check` and `npm test`, so a lockfile change is checked on every PR. CI does not run
  `npm audit`: a new advisory is found only when someone runs it.

## A PR description that closes an issue by accident fails CI (#124, 2026-12-17) — no migration, suite 4413 → 4437

GitHub closes an issue when a merged PR's description puts a closing keyword next to its number, whatever the sentence
says. The commit hook (issue 118) cannot see a description. `.github/workflows/pr-body.yml` now runs
`drugref.pr_body_lint` over it and fails the PR.

- **A close is meant only when it stands alone on its own line** (owner ruling, 2026-12-17; the handover had
  recommended a label). That is the keyword, a space and the reference. A colon, a full stop, and several such closes
  separated by commas or full stops are accepted. Anything else on the line (a list marker, a quote mark, more words)
  and the close is reported.
- **The rule is per line, not per PR.** A description that closes one issue on purpose is still checked for a second,
  accidental one. A label would have switched the check off for the whole description.
- **The way out of a failed check is to edit the description**, so the workflow runs on `edited`. That is why it is its
  own workflow: in `ci.yml` every edit of a description would restart the pytest job.
- **Measured on the 154 merged PRs' descriptions: 33 would have failed, and 64 own-line closes pass.** The issue said
  this count was "unknown rather than zero". In six of the 33 the sentence does not say the PR closes the issue: PR 64
  and PR 119 quote the old "Filed rather than fixed" sentence, PR 300 says it does *not* close its issue, PR 354 asks
  whether to close one, PR 359 proposes closing one, and PR 377. What GitHub did with each was not looked up. The
  other 27 mean the close (one, PR 264, is unclear) but share its line with other words, such as two closes followed
  by "No migration". **That habit now needs a line break.**
- **The description reaches the check in an environment variable, never inside the `run:` script.** Anyone who can
  open a PR controls that text. A variable that is not set at all is exit 2, not a pass: an empty description arrives
  as an empty string.
- **`commit_lint` still holds the one keyword list.** New there: `scan`, the line scan with nothing left out, and
  `closes_alone`. `closing_references` is `scan` after dropping the block git appends to a commit message. A
  description has no such block: "# On branch ..." there is a heading, and the text after it reaches GitHub.
  `report` takes its wording as a parameter, because a PR has no `--no-verify`.
- **Writing about the rule re-arms it.** An example with a real number, in a PR description or a commit message,
  closes that issue. Write "issue 124", or a letter where the number would be.
- **Not covered:** a commit message that reaches `main` from a clone where the hook was never installed (CI does not
  read commit messages). **And the check blocks a merge only once the owner makes it a required check** in the
  repository's branch protection, which is a GitHub setting, not a file here. Its first real run was its own PR.

Code map: `src/drugref/pr_body_lint.py` (`unintended_closes`, `report`, `main`), `src/drugref/commit_lint.py` (`scan`,
`closes_alone`), `.github/workflows/pr-body.yml`, `tests/test_pr_body_lint.py` (23 tests; the 24th is one more case of
`test_nothing_opens_a_bare_psycopg_connection`, which runs once per module under `src/`).

## A drug panel says when class rulings are unavailable (#322, 2026-12-17) — no migration, no Python change

The last item of #322. `LabEffectRecord.classRulings` had `#[serde(default)]`, so a drug record from a service older
than class rulings (#311, 2026-12-01) decoded with an empty list. The panel then showed no "From a class ruling"
section, exactly as it does when no class ruling reaches the drug. A reviewer could rule on the drug without knowing
that a class ruling already stated the effect.

- **Owner ruling (2026-12-17): say "unavailable", do not refuse to open.** The panel still opens and the reviewer can
  still rule; an amber notice says the service is older than the app and does not report class rulings.
- **The list is now optional, and absent means unknown.** `class_rulings: Option<Vec<..>>` in `reviewer-domain`: serde
  reads a missing `Option` field as `None`, so the attribute is gone. The service always sends `Some`, and an empty
  list means it looked and none reach the drug. The desktop shell passes `None` on as `null`; in TypeScript the type
  is `ReachingClassRuling[] | null`.
- **Three readers had to decide what unknown means; the type checker listed them.** The panel shows the notice.
  `classesRulingOnKey` names no class (after a withdrawal the outcome line then does not say a class still states the
  effect; the notice above it is what tells the reviewer). The browser preview keeps unknown as unknown.
- **This is the pattern for a field a newer app reads from an older service:** an `Option`, and a screen that says so.
  The two fields added since (`analyte_code`, `code`) are `Option`s already. No app and service exchange a version.
- **Not walked in the GUI.** No older service exists to point the app at, so the notice was not seen on screen: the
  type check, the build and the decode test are what cover it. The notice reuses `.counter-sign-notice` (amber, 9px).
- Verified: `reviewer-domain` 51 (one test rewritten), `reviewer-service` 33 + 63 live on a scratch database at
  `db/100` (dropped afterwards), `src-tauri` 19, **vitest 92 → 93**; fmt and clippy on 1.98.0; `npm run check`, build.

Code map: `reviewer-domain/src/lab_effects.rs` (`LabEffectRecord.class_rulings`), `lab_effects_tests.rs`,
`reviewer-service/src/lab_effects.rs`, `reviewer-app/src/LabEffectReview.svelte`, `src/lib/labEffectOutcome.ts`
(`classesRulingOnKey`), `src/lib/labEffectTypes.ts`.

## Lab effects: three owner rulings (#356, #355, #360 item 2, 2026-12-17) — no migration, SPL_LAB runs 23 and 24, suite 4437 → 4450

**Three co-medication rules the owner ruled on 2026-12-17, all in `ingest/spl_lab_comed.py`.** Measured with two real
runs on the same corpus: run 23 before (`drugref_own358`, main at 82cce5b) and run 24 after (`drugref_rulings356`).

- **#356: "ACE inhibitors", "MAOIs" and "PPIs" read the MeSH class** (`PREFERRED_CLASSES`, three `(source,
  class_name)` rows). Each phrase folds onto a MeSH, a MED-RT EPC and a MED-RT MoA class, so the span was ambiguous and
  the reader read nothing from it. The owner chose MeSH on the member lists: it holds the non-US drugs (moclobemide,
  cilazapril, imidapril, zofenopril, spirapril), its extras are unmarketed compounds (omapatrilat, teprotide,
  timoprazole), and it loses only metabolites (moexiprilat, trandolaprilat). The MoA lists are wrong for this purpose:
  MAOI [MoA] holds the amphetamines and phentermine, ACE [MoA] aliskiren, PPI [MoA] vonoprazan and pyrithione zinc.
  `_first_named(preferred_classes=)` reads an ambiguous span as its preferred class when EXACTLY ONE of the classes
  sharing it is preferred; any other ambiguous span is skipped as before.
- **A shared phrase is the label's own when ANY of its classes holds the label's drug.** The drug may sit in the EPC
  class and not in the MeSH one, and "ACE inhibitors" on that label still names its own class. The skip is counted
  under the preferred class's name.
- **#355: a heading that is ONLY the term's analyte is no heading** (`_heading_end(analyte=)`). "Potassium:
  Hyperkalemia occurred in 2% of patients" heads lab findings. The run reads `term_id -> ` the analyte's name from
  `lab_effect_term` and `lab_analyte` and hands it to the reader. "Potassium supplements:" keeps its partner (the
  owner's option B), and so does "Potassium:" over a term with another analyte.
- **#360 item 2: a drug right before "system" is no partner** (`_CLASS_HEAD`): "Renin-angiotensin-aldosterone system:"
  is a body system, with or without a class head after it.

**Measured (run 23 → run 24, 502,619 readings both): 1,447 co-medications move; no role, direction or term moves.**
Co-medication drug 30,818 → 30,423, class 19,535 → 20,311. Rows of the `lab_effect` read view 7,823 → 7,828, of
them with a co-medication 1,404 → 1,411; the `unconfirmed_label_lab_effect` worklist stays at 4,603.
- **ACE inhibitors: 1,124 readings** (396 gain a partner, 728 change to it). The changes are "earliest named wins":
  "co-administration of an NSAID with ACE inhibitors or ARBs" read ARBs (652), "ACE inhibitors or indomethacin" read
  indomethacin (60); both partners are right and the reading holds one. The largest gain is co-trimoxazole's "drugs
  known to induce hyperkalemia, such as angiotensin converting enzyme inhibitors" (about 220, on combination labels,
  which state nothing).
- **PPIs: 308 readings, 307 of them on labels with NO resolved subject.** There the label's own class cannot be known,
  so "patients receiving PPIs, including omeprazole, and warfarin concomitantly" on a PPI label now reads PPIs. Before,
  228 of them read the label's own PPI by name (as wrong) and 79 read warfarin (right). No such label states
  anything. On the PPI labels WITH a subject the phrase is skipped as the own class (350 skips) and warfarin is read.
- **MAOIs: none.** No sentence in the corpus names them at a co-medication position beside one of the 14 lab terms.
  The rule is tested, and checked against the real vocabulary ("in patients receiving MAOIs" reads the MeSH class).
- **#355: 15 readings lose a partner** (9 potassium, 6 creatinine), in three sentence families ("Potassium: Since
  benazepril decreases aldosterone secretion, elevation of serum potassium can occur."; "Creatinine: In heart failure
  patients, greater than 50% increases in creatinine were observed ..."). All 15 were wrong partners.
- **#360 item 2: none.** No "<drug> system" heading or cue span reads a drug in this corpus; the 6 aldosterone readings
  of § "Lab effects: long headings" all had "inhibitors" after "system".
- **Precision.** Every sentence family on a wording with a resolved subject was read by the builder (41 families, 723
  readings; not a sample): **721 right, 2 wrong.** One is a run-on adverse-reaction list on a losartan label
  ("Hematologic: Thrombocytopenia Hypersensitivity: Angioedema ... in patients treated with losartan; some ...
  with other drugs including ACE inhibitors"): no full stop, so the cue reaches a class named for another reaction.
  The other is a pantoprazole wording carried by a label whose subject resolved to minocycline. A random 50 of the 723
  (`random.seed(356)`) were all right; 38 of them are one NSAID sentence, which is why the families were read instead.
- **Own-class skips, run 23 (the first run to print them, for #358):** 5,460, of them NSAID [EPC] 5,172, ARB [EPC]
  173, GLP-1 Receptor Agonist [EPC] 71, Bisphosphonate [EPC] 17, MeSH *Psychotropic Drugs* 14, MeSH *Anticoagulants*
  9, FDA-CYP *P-gp inhibitor* 2, Thiazide Diuretic [EPC] 2. So MeSH's broad grouping causes 23 skips and the SSRI
  case #358 was filed on did not occur. Posted on #358 with a recommendation to keep the rule. The 25 sentences were
  NOT read: they are not in the stored quote windows. Run 24 adds MeSH *Proton Pump Inhibitors* 350 and
  *Angiotensin-Converting Enzyme Inhibitors* 31 (5,841 in all): right skips of the #304 kind, on PPI and ACE labels.

**Traps.**
- **`PREFERRED_CLASSES` is a list of classes by NAME, on purpose** (three here, four more 2026-12-18: § "Lab effects:
  four more shared class phrases"). 253 sets of classes share a match key (514 keys): 127 are MED-RT EPC + MoA with no
  MeSH class at all, and MeSH's grouping is broad for some classes (#358). The owner rules on each class's member lists,
  so only those classes are listed. The rest is **#385**; add a class there only with its member lists compared.
- **A renamed preferred class goes back to "ambiguous" silently, but for one line.** `preferred_classes` returns the
  listed classes it did not find and the run prints a WARNING on the progress line (as the unmatched aliases do).
  Nothing refuses.
- **A wording with no resolved subject has no own class.** The preferred class is then read even on the label's own
  class (the 307 PPI readings above). Such a label states nothing, but the stored reading is wrong.
- **`analytes` is matched on the analyte's `display_name`, lower-cased.** "Hypertension Potassium:" (a glued title)
  and "Serum potassium:" are not the name alone; the second is already rejected by its lab word. Only potassium,
  sodium and creatinine are both a term's analyte and a registry drug today.
- **`read_wording` and `occurrence_rows` take both as optional keywords**, as they take the vocabularies: a caller that
  passes neither reads as before.

Code map: `ingest/spl_lab_comed.py` (`PREFERRED_CLASSES`, `preferred_classes`, `_heading_end`, `_first_named`,
`_CLASS_HEAD`), `ingest/spl_lab_read.py` (`read_wording`), `ingest/spl_lab_run.py` (`occurrence_rows`,
`ingest_spl_lab`); tests in `test_spl_lab_read_preferred.py` (new), `test_spl_lab_read_heading.py`,
`test_spl_lab_run.py`.

## An acknowledgement closes only the pairs its drug left (#292 item 1, 2026-12-17) — `db/101`, suite 4450 → 4452

`drugref.acknowledge_departure` (db/087) closed every open departed pair of the ruling's key that NAMED the given
drug, on either side. It never asked whether that drug is one of the departure's leavers. The GUI offers only leavers,
but the CLI and the HTTP API take any drug. At the moiety grain the ruling's own subject is in every pair, so
acknowledging it closed the whole departure although it never left, and the `CHANGED SINCE REVIEW` notice was gone for
every partner that did.

- **Owner ruling (2026-12-17): restrict to leavers, in SQL.** Each drug that left needs its own acknowledgement and
  rationale. Curators following the CLI hint see no change: the hint already named only leavers.
- **`db/101` replaces the function with one filter added:** the drug must be in `departure_leavers` of each pair it
  closes, asked one pair at a time (`ARRAY[s], ARRAY[p]`). `departed_graded_pairs` returns the LIVE ruling's id, which
  is the id `departure_leavers` reads `class_rule_member` by, so an acknowledgement given a superseded id still works.
  The lock, its bounded wait, LG001, LG003, LG004 and the derived release are copied unchanged from db/087.
- **A drug that is in a departed pair but stayed gets LG002** (`NothingDeparted`; the service's 409), the code a drug
  in no departed pair gets. No new code: the two cases need the same action (name a drug that left). The messages say
  so.
- **"Who left" is unchanged** (db/087 section 2). The partner is still named when neither side is gone (cause
  unknown), so every departed pair still has a drug that can acknowledge it.
- **Two counts had to follow, and one was a second copy of the rule.** `graded_pairs.pairs_to_acknowledge` (the CLI
  hint's "closes N") asks `departure_leavers` about each pair. The GUI's "closes N pairs" was counted in Rust
  (`reviewer_domain::closes_per_leaver`: every pair naming the leaver on either side); it is now counted in the
  service's `LIST_SQL` through the same function, and the Rust function and its test are deleted. The two counts differ
  only when a leaver is also named in a pair that another drug left (a drug in both classes of a rule).
- **Trap: a service on a database below `db/101` keeps the old rule.** The function's signature did not change, so the
  service's startup check (`store.rs`) cannot tell. Migrate before relying on the refusal.
- **Item 2 of #292** (the release recorded when one class of a class ruling has no finished run) was ruled and built
  next: `db/102`, § "Two owner rulings: an acknowledgement's release, a list item's length".
- Verified: `tests/test_graded_pairs_ack.py` +2 (both fail with `db/101` moved away); `reviewer-domain` 51 → 50 (the
  deleted function's test), `reviewer-service` 33 + 63 live on a scratch database at `db/101` (dropped afterwards); fmt
  and clippy. **Not tested live:** the GUI count for a leaver named in a pair it did not leave (no seed for it in
  Rust; the SQL rule it reads is the one the Python tests cover).

Code map: `db/101_acknowledge_only_leavers.sql`, `src/drugref/graded_pairs.py` (`pairs_to_acknowledge`,
`acknowledge`), `src/drugref/cli_curate.py` (the argument's help), `reviewer-service/src/departures.rs` (`LIST_SQL`,
the LG002 message), `reviewer-domain/src/departures.rs`; docs-site record "A reviewed grade never vanishes silently",
decision 3.

## Two owner rulings: an acknowledgement's release, a list item's length (#292 item 2, #360 item 1, 2026-12-18) — `db/102`, suite 4452 → 4458

- **A derived release covers every class of the ruling, or the acknowledgement is refused** (#292 item 2, `db/102`).
  `departure_reviewed_against` names the runs holding the classes' memberships, or a memberless class's source's
  latest finished run. A class with neither dropped out silently, so a class x class ruling recorded one release of
  two. It now raises LG004 naming each such class. `acknowledge_departure` (`db/101`) is not replaced: it lets the
  error through, and its own LG004 for a NULL is only a backstop.
- **The way out is the CLI**: `--reviewed-against` is typed there, so nothing is derived. The service passes LG004's
  message on (`departures.rs`, `refusal`), the only refusal whose database text a reviewer sees: db/102's holds class
  and source names, db/101's backstop the grain and ruling id, nothing about backends. Keep it that way if the message
  changes.
- **Not changed:** the membership branch counts any run, finished or not.
- **In a heading ending in ", and other drugs", each comma-separated item holds at most 5 words** (#360 item 1,
  `_LIST_ITEM_MAX_WORDS`). "Patients in the trial took warfarin, aspirin, and other drugs:" is a clause and names no
  partner. Measured over the corpus: no reading moves. An item that is wholly a class name is exempt (#389, § "Lab
  effects: run 25, and a class name as a list item").
- Verified: `reviewer-service` unit tests, the live departure test on a scratch copy at `db/102` (dropped), clippy, fmt.
  No live Rust test seeds a class without a release; the refusal itself is tested in `tests/test_graded_pairs_sql.py`.

## Lab effects: four more shared class phrases, and a drug inside one (#385, 2026-12-18) — no migration, no ingest run, suite 4458 → 4459

**#385 asked for a count first. Of the 253 sets of classes sharing a match key, 13 ever name a co-medication: 307 of
502,619 readings, 134 of them on labels with a resolved subject.** Measured by a scratch harness that reproduces run
24 exactly (readings, drug, class and own-skip counts) and settles one set at a time; it wrote no database.

| Shared phrase | Readings | With a subject | Owner's ruling (2026-12-18) |
|---|---|---|---|
| calcineurin inhibitors | 74 | 63 (sirolimus, abatacept) | MeSH (ciclosporin, tacrolimus, pimecrolimus; not voclosporin) |
| protease inhibitors | 36 | 26 (cyclophosphamide) | **MED-RT EPC** (9 HIV drugs; not fosamprenavir, nirmatrelvir) |
| reverse transcriptase inhibitors | 48 | 18 (ritonavir) | MeSH (34; the MoA class holds only foscarnet) |
| calcium channel blockers | 7 | 7 (dantrolene) | MeSH (95, magnesium sulfate, lamotrigine, pregabalin among them; EPC holds 3) |
| kinase inhibitors | 18 | 6 | unread: the row is about fostamatinib |
| anti-inflammatory agents | 5 | 5 | unread: the text says "nonsteroidal anti-inflammatory agents" |
| estrogen; progestin | 10; 7 | 4; 1 | unread: run-on adverse-reaction lists |
| skeletal muscle relaxants | 7 | 2 | unread: the hypokalemia is amphotericin's |
| neprilysin inhibitors | 2 | 2 | unread: run-on, the text is about angioedema |
| analgesic; xanthine oxidase inhibitor; adrenergic antagonists | 56; 29; 8 | 0 | unread |

- **"Prefer MeSH" is wrong as a rule, and here is the case:** MeSH's *Protease Inhibitors* holds lisinopril,
  sitagliptin, apixaban and rivaroxaban. It would have tied them to neutropenia with cyclophosphamide.
- **A drug inside a SHARED class name was read as the partner, fixed (no ruling needed).** `_first_named` hid the drugs
  inside class names only for the classes it could read, so "calcium channel blockers", shared and so skipped, gave
  the drug calcium ("hyperkalemia with calcium" on 7 dantrolene readings), and "xanthine oxidase inhibitor" the drug
  xanthine (29, lesinurad labels without a subject). `class_spans` now holds every class span, shared ones too.
- **Both changes against stored run 24: 194 co-medications move** (114 on labels with a subject): reverse transcriptase
  inhibitors 48, calcineurin inhibitors 74 (44 gained, 28 from corticosteroids and 2 from methotrexate, "earliest named
  wins"), protease inhibitors 36, calcium to calcium channel blockers 7, xanthine to nothing 29. Drug 30,423 → 30,384,
  class 20,311 → 20,448. **Confirmed by SPL_LAB run 25** (§ "Lab effects: run 25, and a class name as a list item").
- **Every family was read (not a sample): 104 of the 114 are right, 10 are wrong, one family.** "Protease inhibitors:
  Increased incidence of mucositis Increased risk of hemorrhagic cystitis may result from ... radiation treatment"
  (cyclophosphamide): two bullets glued without a full stop, so the heading reaches the next bullet's bleeding. 7 of the
  10 read `not_read` and state nothing; 3 read `causes`. The question put to the owner counted these 26 as right; the
  correction is on #385.

**#385 stays open on the owner's ruling** for a class-by-class review of the rest; 240 of its sets never matter in this
corpus, and settling most of the other 9 would add wrong partners.

Code map: `ingest/spl_lab_comed.py` (`PREFERRED_CLASSES`, `_first_named`), `tests/test_spl_lab_read_preferred.py`.

## Lab effects: run 25, and a class name as a list item (#385, #389, 2026-12-18) — no migration, SPL_LAB runs 25 and 26, suite 4459 → 4461

**SPL_LAB run 25 measured #385's round** on `drugref_classes385` (main at 1728f72), diffed per reading against run 24
(`drugref_rulings356`) on `(text_key, char_start, char_end, term_id)`:

- **Exactly the predicted 194 co-medications move** (155 class → class, 29 drug, 10 drug ↔ class); no reading appears
  or vanishes (502,619 both), no role or direction moves. Co-medication drug 30,423 → 30,384, class 20,311 → 20,448.
- Rows of the `lab_effect` read view 7,828 → 7,835, of them with a co-medication 1,411 → 1,420 (`co_medication_kind
  <> 'none'`); `lab_effect_label_statement` likewise 7,828 → 7,835. **The `unconfirmed_label_lab_effect` worklist stays
  at 4,603.**
- Own-class skips 5,841 (NSAID EPC 5,172, PPIs 350, ARB EPC 173, GLP-1 EPC 71, ACE inhibitors 31).

**#389, owner's ruling 2026-12-18 (option 2): a list item that is WHOLLY a class name is exempt from
`_LIST_ITEM_MAX_WORDS`.** "Glucagon-like peptide-1 receptor agonists, warfarin, and other drugs:" is read again (the
cap counts `\w+` runs, so hyphens split: 6 words). `co_medication` hands `_heading_end` the class occurrences the
heading holds, compared to an item by `_words` (lower-cased word runs: spacing, hyphens and case do not matter). A
class name inside a longer item ("Patients taking glucagon-like ...") is capped as before. Not covered: the 162 class
keys holding a comma are still split (a reading lost, never a wrong partner).

**Measured (run 25 → run 26, `drugref_items389`): no reading moves**: an empty per-reading diff and every figure
above unchanged. As #389 expected, the exemption guards future labels; this corpus holds no such heading that reads a
partner.

Code map: `ingest/spl_lab_comed.py` (`_heading_end(class_names=)`, `_words`), `tests/test_spl_lab_read_heading.py`
(`test_389_*`). Diff harness (not committed; 30 lines): load both databases' occurrences keyed as above, compare
`(role_read, direction_read, co_medication_moiety_uuid, co_medication_class_uuid)`.

## The ruling form's wording and a hidden draft (#315, 2026-12-19) — no migration, no Python or Rust change

The four residual minors of step 4's final review, all in the reviewer app. Python suite and Rust counts unchanged;
**vitest 93 → 97**.

- **The preview no longer promises "nothing new is written".** The drug form compares its draft with the record as the
  panel loaded it, but the service decides: it also compares `question_uuid` (which the app cannot see) and names the
  release afresh. The copy is now "This matches revision #N field for field as this panel last loaded it; if the
  service agrees, nothing new is written." The after-submit "No change" line is still the authoritative one.
- **"Reviewed against" carries a caveat in both ruling previews** (drug and class): `REVIEWED_AGAINST_CAVEAT`
  (`src/lib/presentation.ts`, its one home) says the release is the one the panel last loaded and that the service
  cites the release current at submit.
- **The outcome lists no longer credit the ruling alone.** "This ruling closed:" was a before/after comparison of two
  database reads, so it could list a reading a colleague closed in between. The headings now read "Readings closed
  since this panel last loaded:" / "Readings open again since this panel last loaded:" (the withdrawal's too), and one
  sentence under the lists says a colleague's ruling recorded in between can be in them.
- **A form whose reading or ruling is gone after a reload is closed with a notice.** Signing another ruling, or
  "Reload record", replaces the record while a form may be open; if the form's reading left `openReadings` (or its
  ruling was superseded) the form was hidden with its draft still in memory. `formAnchorPresent`
  (`src/lib/labEffectOutcome.ts`) is asked on every such load (`show` in `LabEffectReview.svelte`); the form closes
  and the panel says nothing was saved. A form whose anchor is still there keeps its frozen record, as before.
- **Item 3 (an onset above i32) was already done** (§ "Reviewer-app TypeScript tests").
- **The copy is the builder's, following the issue's own suggestions**; the owner may reword it freely (no test pins
  the wording).
- **Not done:** the class screen's "Reviewed against" has the caveat, but that screen has no outcome lists and resets
  its draft on a changed `reach_digest`, so items 2 and 4 do not apply to it.

Code map: `reviewer-app/src/LabEffectReview.svelte` (`show`), `LabEffectRulingForm.svelte`, `ClassRulingForm.svelte`,
`src/lib/labEffectOutcome.ts` (`formAnchorPresent`), `src/lib/presentation.ts`, `src/lib/labEffectOutcome.test.ts`.

## Issue 321: a class "does not hold" from the reviewer app (2026-12-20) — `db/103`, three stacked pull requests, suite 4461 → 4480

**The whole of issue 321 is built**, in three parts on three stacked branches. Each part's pull request targets `main`
and shows the earlier parts' commits until they merge. **Part 1** (pull request 392, `feat/321-class-does-not-hold`):
`db/103` and the Python writer. **Part 2** (pull request 393, `feat/321-part-b-service`): the Rust domain and the
service. **Part 3** (pull request 398, `feat/321-part-c-app`, opened after the whole-branch review): the reviewer app.
**None is merged yet**: the owner reviews and merges them in that order. The issue ends with Part 3's pull request
(its description carries the close). [Design](superpowers/specs/2026-12-19-drugref-class-no-effect-design.md),
[plan](superpowers/plans/2026-12-19-drugref-class-no-effect.md). One subsection per part follows; the last one holds
what spans the round: the lock order and why, the measured figures, the counts, the owner's calls, the manual screen
walk and the known small debts.

- **The owner's rulings (2026-12-19), and where each is met.**
  1. *Every class "no" preview says where the class stands*: the service's `standing` (Part 2) and the screen's
     "Where this class stands after this ruling" (Part 3), on an unchanged preview too.
  2. *A class "no" covers only the members previewed at the ruling*, and only while they are still members:
     `db/103`'s cover rule (Part 1). A drug that joins later is not covered; the class screen lists it under the
     ruling with **Extend to current members** (Parts 2 and 3).
  3. *The five drawbacks of the dry-run approach (design §4) are all addressed*: (a) a joiner given "no effect"
     unseen: the snapshot cover, and joiners shown; (b) "no effect" emerging from the sum of class and own rulings:
     every ruling preview, the drug form's too, is a dry run that names each role's source, and the guard and the
     lock order stop two overlapping writes from both missing it; (c) a typed count where the reviewer does not
     expect it: the preview names, per drug, the ruling behind each role; (d) gaps in revision numbers: a preview
     uses a throwaway id and never touches the sequence; (e) preview right but submit refused, an uncertain cost,
     commit-time checks skipped: a refusal re-runs the preview with a notice, the largest class's read is 0.9 s
     against a 5 s budget, and the dry run runs the deferred checks.

### A class "does not hold" covers only its snapshot (#321 part 1, 2026-12-20) — `db/103`, suite 4461 → 4477

Part A of three (pull request 392; it does not close the issue). Part B (Rust domain and service) is built: § "The
service previews and guards a class "does not hold"". Part C (the reviewer app) is built too: § "The reviewer app
previews "no effect" before every ruling".

- **Owner rulings on issue 321 (2026-12-19).** Every class "no" preview says where the class stands; all five
  consequences put to the owner must be addressed; a class "no" reaches only the members previewed at the time of the
  ruling, never a drug that joins later; a database change is acceptable. Design approved 2026-12-19
  ([spec](superpowers/specs/2026-12-19-drugref-class-no-effect-design.md),
  [plan](superpowers/plans/2026-12-19-drugref-class-no-effect.md)); the owner chose subagent-driven execution on
  2026-12-20.
- **`db/103_lab_effect_class_no_cover.sql`: the cover rule has one home.** A class `does_not_hold` rules a role out for
  a drug only when the drug is in the ruling's reach snapshot (`curated_lab_effect_reach.members`) AND still a member
  now. A joiner is not covered; a leaver loses the cover and regains it on rejoining; a class "no" with no snapshot
  row covers nobody (fail closed). A class `holds` is unchanged (it still reaches every current member). Three new
  views and one replaced:
  - `lab_effect_class_no_cover` — one row per (live class "no", any co-medication; current member), `covered` = in
    the snapshot;
  - `lab_effect_role_ruled_out_by_ruling` — RULING grain: live co-medication-free `does_not_hold` rows, `unspecified`
    listed under both `high` and `low`;
  - `lab_effect_role_ruled_out` — DRUG grain: which ruling rules out which role for which drug (`via_class_uuid`);
  - `lab_effect_coverage` — replaced: built on the drug grain, columns and states unchanged, plus
    `all_roles_ruled_out` (true can sit beneath `stated` or `cannot_establish`: a masked drug). "Four roles means all"
    is computed once, in its `ruled_out` CTE (`all_four`), and both the state and the column read it.
- **The Python writer** (`curation_lab_effect.record_lab_effect_ruling`): an identical class `does_not_hold` is
  written again (a new revision with a new snapshot) when the live row's snapshot differs from the class's current
  sorted members, or it has none. With the same members it writes nothing, as before; a class `holds` and every drug
  ruling keep the old idempotence. The snapshot and the check share one SQL spelling of the sorted members
  (`_sorted_members_sql`). **The writer has no "no effect" preview or guard**: a command that ever calls it for a
  class `does_not_hold` must add one (its docstring says so). No command calls it today.
- **Cost (Task 1 and 2 timings, `drugref_no321`).** The read is `lab_effect_coverage` for one analyte and the members
  of one class; the budget is 2.5 s per read. Before seeding: 0.68 s (84 members) and 0.69 s (3,626). After seeding
  300 drug and 8 class `does_not_hold` rulings, under db/092's view: 0.94 s and **11.8 s** (two correlated subplans
  re-expanded class membership per output row). Under db/103: **0.86 s and 0.90 s**; re-measured after the "four
  means all" change: 0.91 s and 0.90 s (last of three runs). The floor is now the pre-existing `stated` arm (the
  `lab_effect` view, about 0.7 s whatever the class size).
- **The class-rulings design's 4.8 s was not reproduced.** That spec gave no query text. On `drugref_quote294`, whose
  view definition is byte-identical to `drugref_items389`'s, the same query for the same 84-member class takes about
  0.6 s. Likely a cold cache, a loaded machine or a different query form; neither a changed view nor stale statistics
  explains it.
- **`drugref_no321`** (lab database, § Current DSN in HANDOVER): `createdb -T drugref_items389`, then 300 drug
  rulings (potassium, high; 150 `holds` and 150 `does_not_hold`, roles rotating) and 8 class `does_not_hold` rulings
  (one per role on "Cellular or Molecular Interactions [MoA]", 3,626 members, and "Antidepressive Agent [TC]", 84),
  then migrated to `db/103`. db/103 was edited before merge (the "four means all" change), so its one ledger row on
  this database (and none elsewhere) was deleted and the file applied again: it is only `CREATE OR REPLACE VIEW` and
  `COMMENT`, with unchanged columns.
- Tests: `tests/test_lab_effect_coverage.py` (the cover rule, the masked cases, `unspecified` and co-medication on
  the class path), `tests/test_curated_lab_effect.py` (the writer rule), `tests/test_lab_effect_reader_contract.py`
  (db/103's three reads), `tests/test_db.py` (the relation inventory).

Code map: `db/103_lab_effect_class_no_cover.sql`, `src/drugref/curation_lab_effect.py` (`record_lab_effect_ruling`,
`_reach_is_current`, `_sorted_members_sql`).

### The service previews and guards a class "does not hold" (#321 part 2, 2026-12-20) — no migration, suite unchanged

Part B of three (pull request 393): plan Tasks 4–9 on branch `feat/321-part-b-service`, stacked on
`feat/321-class-does-not-hold` (part 1, pull request 392: CI green, awaiting the owner's review, **not merged**). It
does not close the issue. Part C (the reviewer app, plan Tasks 10–13) is built: § "The reviewer app previews "no
effect" before every ruling".

- **Domain (`reviewer-domain/src/no_effect.rs`).** The preview's wire types: `NoEffectPreview` (gains, losses, the
  class standing, `digest`, `counts`, `unchanged`), `NoEffectGain` / `NoEffectLoss`, `RoleRuledOut` with its
  `RoleSource` (this ruling, the drug's own ruling, a class ruling), `ClassStanding`, `CoverageState`, and
  `UncoveredMembers` / `UncoveredMember`. `ApiErrorCode::NoEffectChanged` (`no_effect_changed`, a 409).
  `expected_no_effect_digest` on both ruling requests; `ReachingClassRuling.verdict`; `ClassLabEffectRecord.uncovered`.
  Every new field an older service may not send is an `Option` with `serde(default)`. The class request's `validate`
  accepts `does_not_hold`, which needs `expected_reach_digest` as `holds` does.
- **The dry run (`reviewer-service/src/no_effect.rs`).** A preview runs the real write in a transaction that is rolled
  back. The new row gets a throwaway id in [2^62, 2^63) (`throwaway_id`, inserted with `OVERRIDING SYSTEM VALUE`), so
  a preview consumes no sequence value and leaves no row and no reach row. `ruled_out_pairs` reads the (drug,
  direction) pairs ruled out on all four roles (`lab_effect_coverage.all_roles_ruled_out`, masked drugs included) before
  and after; `digest_of_pairs` is their md5, sorted in SQL; `change` builds gains, losses, role sources and the class
  standing from `db/103`'s views; `guard` compares the gains' digest with the one the reviewer was shown.
- **The drug write** moved, verbatim, to `lab_effect_write.rs` (`create`, and `preview` sharing one inner `run`); the
  routes are in `lab_effect_routes.rs`. **The class write** (`class_lab_effect_write.rs`) accepts `does_not_hold`,
  has `preview_class`, and writes an identical class "no" again when its snapshot differs from the current members
  (the "extend to current members" of design §5.5). Routes: `POST /v1/lab-effect-rulings/preview` and
  `POST /v1/lab-effect-class-rulings/preview`, with the write routes' authentication and validation.
- **Write-mode order, in both writes:** the deferred checks (`run_deferred_checks`: `SET CONSTRAINTS ALL IMMEDIATE`,
  so the single-live table lock is taken now), then the second coverage read, then the guard, then COMMIT. Taking
  the lock first makes two overlapping writes queue, so the second reads the first's committed row. Two race tests
  (`no_effect_race_tests.rs`) pin the order for each write: both fail when the deferred checks are moved after the
  coverage read.
- **The records (Task 9).** The class record's `uncovered` lists, under each live class `does_not_hold`, the current
  members it does not cover (read from `lab_effect_class_no_cover` where NOT `covered`; `Some(vec![])` when none). A
  drug's class rulings, on the drug record and on its row in another class's record, include a class `does_not_hold`
  only where that view marks the drug covered; every listed ruling carries its `verdict`. A class "no" is never
  `carved_out` (a drug's own `holds` does not lift it in `lab_effect_coverage`). No cover logic is in Rust.
- **Signing.** A class `does_not_hold` signs as any class ruling (`curated_lab_effect/v1`). A new vector, "a CLASS
  lab-effect does_not_hold ruling", is published in `tests/fixtures/signing_vectors.json` (added in
  `tests/make_signing_vectors.py`; no existing vector moved) and the Rust payload reproduces it.
- **Controller rulings made during the build (⇒ OWNER to see):**
  - a gain lists one role entry per ruling: a role ruled out by two rulings appears twice;
  - the guard is strict: a digest that is sent must match; only "no gains and no digest" passes without one;
  - an unchanged class preview still carries the standing (design §1, ruling 1, has no exception);
  - the unchanged (idempotent) path of both writes writes nothing and does not check a sent digest (nothing can be
    gained unseen when nothing is written);
  - a preview of a first class "no" still needs a member reading on the analyte (the evidence check stays, §7 call 9).

  The round's full list of calls for the owner, each with its cost if wrong, is in § "Issue 321 across the round".
- **Test helpers.** `decision_targets::commit_tests::until_waiting` is the one poll for "a writer is blocked on a
  lock". It polls from a pool of its own, never inside the lock holder's transaction: PostgreSQL reads
  `pg_stat_activity` once per transaction, so a session that connected after the first poll was never seen there
  (`commit_once_awaited` did that; fixed in this part). `live_lab_effect_revision_of_another_pair_is_refused` moved,
  verbatim, from `lab_effect_signing.rs` (it was 502 lines) to `class_lab_effect_signing_tests.rs`.
  `tests/test_lab_effect_reader_contract.py` had not followed the drug write's move to `lab_effect_write.rs` (the
  Python suite failed on the branch from that move until Task 9); it now lists that file and `reaching_rows`' second
  arm.
- **Counts.** Rust: `reviewer-service` 38 database-free, live set 94 passed; `reviewer-domain` 55; `src-tauri` 19.
  The live tests need `db/103` (service README). The Python suite is unchanged (4477): the new vector joins existing
  data-driven tests.

Code map: `reviewer-domain/src/no_effect.rs`; `reviewer-service/src/no_effect.rs`, `lab_effect_write.rs`,
`lab_effect_routes.rs`, `class_lab_effect_write.rs`, `class_lab_effect_members.rs` (`reaching_rows`,
`uncovered_by_ruling`); tests `no_effect_tests.rs`, `no_effect_unit_tests.rs`, `lab_effect_write_tests.rs`,
`class_no_effect_tests.rs`, `no_effect_race_tests.rs`, `class_lab_effects/no_cover_tests.rs`,
`class_lab_effect_signing_tests.rs`.

### The reviewer app previews "no effect" before every ruling (#321 part 3, 2026-12-20) — no migration, suite 4477 → 4480

Part C of three: plan Tasks 10–13 on `feat/321-part-c-app`, stacked on part 2 (pull request 393, **not merged**). Its
pull request is opened after the whole-branch review. **No screen was walked by eye** (§ "Issue 321 across the round"
holds the owner's two manual checklists).

- **Native commands (`reviewer-app/src-tauri/src/lab_effects.rs`).** `preview_lab_effect_ruling` and
  `preview_class_lab_effect_ruling` take `{ input }`, the write's own request body, and POST it to
  `/v1/lab-effect-rulings/preview` or `/v1/lab-effect-class-rulings/preview`. They answer the service's
  `NoEffectPreview`, or `null` when the service has no such route (a service older than the app).
  `command_error.rs`: `route_is_missing(status, body)` says a 404 with no error envelope means "no such route", not
  "no such record"; `refusal` is the shared decoder `decode_response` now uses.
- **Wire types (`src/lib/noEffectTypes.ts`)** mirror the domain's `no_effect.rs`. `isNoEffectChanged`
  (`src/lib/commandError.ts`) recognises the 409 `no_effect_changed` by its code, never its text.
  `expectedNoEffectDigest` is required (`string | null`) on both ruling requests, so no builder can forget it;
  `ReachingClassRuling.verdict` and `ClassLabEffectRecord.uncovered` are optional, for an older service.
- **Pure helpers (`src/lib/noEffect.ts`).** `previewRuling` and `previewClassRuling` are the only impure functions: thin
  `invokeChecked` wrappers (outside the native shell `previewRuling` answers `null`, as an older service would).
  Everything else is pure and tested: `gainGroups` (given "no effect" at once, or masked), `standingLines`,
  `roleSourceText`, `requiredCount`, `withDigest`, `withdrawCopy`, `previewCopy`, `countPrompt`, `recordEnabled`,
  `currentAnswer` and `previewOutOfDate`, `drugBlockShown`, `drugRevisionLine`, `drugWithdrawCopy`, `maskReason`,
  `distinctDrugCount`. **The typed count is the number of distinct drugs in the gains**, required whenever it is above
  zero; with no gains the old rule stands (type the member count above 200 members). A drug gained on both directions is
  one entry when its role lists are equal and one entry per direction otherwise. **A preview belongs to one exact
  request**: if a reload changes the request, the block is replaced by "The record changed since this preview; preview
  again.", Record is disabled and Preview is enabled again.
- **Class helpers (`src/lib/classLabEffects.ts`).** `classRulingRequest` (verdict `holds` or `does_not_hold`),
  `classVerdictOf`, `classFormFromRuling` (the pre-fill for Revise, Extend and re-assert), `uncoveredFor`,
  `joinerNotice`, `classRevisionLine`, and verdict-aware `memberStance` / `stanceText` / `carvedOut`. For a "no"
  draft: a member's own `holds` or another class's `holds` on the key contradicts, the member's own `does_not_hold`
  supports, and then an open label reading on the drafted key contradicts (role-blind, the same matcher the `holds`
  branch has always used). `carvedOut` is false for a "no" draft. In `src/lib/labEffectOutcome.ts`,
  `classRulingVerdict` reads a missing verdict as `holds`, and `classesRulingOnKey` now names only `holds` classes
  (before, withdrawing a drug's own ruling would have said a class "no" still states the effect).
- **The shared block (`src/NoEffectPreview.svelte`).** Props: `preview`, `checking`, `changed`, `verdict`,
  `ownClassUuid` (null on the drug form), `memberCount` (null on the drug form). It holds no request logic. In order it
  shows: the changed notice, the "unavailable" notice, the standing, the co-medication line, the gains headline, "Given
  "no effect" at once (N):", "Not yet: something still states an effect, or the effect cannot be established (N):" (each
  N the distinct drugs in that group, `distinctDrugCount`), the losses and the cover sentence. Every name is shown, in a
  scroll box, never "and N more". Under each name is one line naming the ruling behind each role, and **NO LABEL WAS
  READ FOR THIS DRUG** marks a drug whose labels were never read.
- **The class screen.** `ClassRulingForm.svelte`: a Verdict radio group (Holds / Does not hold); Preview runs the
  dry run; Record is enabled only for the request previewed, with the typed count when there are gains; a
  `no_effect_changed` refusal runs the preview again and shows the red notice. `ClassLabEffects.svelte`: under each
  live class "no", "N members joined after this ruling and are not covered:", the names, and **Extend to current
  members** (an ordinary revision with the same values, previewed like any other); "Revise to holds" is now "Revise"
  and keeps the verdict; withdrawing a class "no" has its own copy. `ClassMemberTable.svelte`: "(carved out)" only
  for a `holds` draft; the "Other class rulings" column starts with each ruling's verdict.
- **The drug form.** `LabEffectRulingForm.svelte` runs the same dry run. The block shows only while checking,
  against an older service, after a refusal, or when the preview has a gain or a loss. There is no typed count (one
  drug; §7 call 3). "Nothing new is written" is said only when the service answers `unchanged`.
  `LabEffectReview.svelte`: each "From a class ruling" row starts with its verdict.
- **Against an older service** (no preview route) both forms say the check is unavailable. A `holds` and every drug
  ruling record as before; a class `does_not_hold` cannot be recorded, and the class screen says the joiners are
  unavailable.
- **Counts.** vitest 97 → 219 (217, then 219 after the final review's fix wave); `src-tauri` 19 → 20
  (`route_is_missing`). Python 4477 → 4480: three must-read selectors joined `MUST_READ_SELECTORS` in
  `tests/test_reviewer_app_css.py` (`.decision-preview .no-effect-unread`, `.decision-revision .class-joiner-notice`,
  `.decision-preview .lab-preview-line`), one parametrised case each.

Code map: `reviewer-app/src-tauri/src/lab_effects.rs`, `command_error.rs`; `reviewer-app/src/lib/noEffectTypes.ts`,
`noEffect.ts`, `classLabEffects.ts`, `labEffectOutcome.ts`, `commandError.ts`;
`reviewer-app/src/NoEffectPreview.svelte`, `ClassRulingForm.svelte`, `ClassLabEffects.svelte`,
`ClassMemberTable.svelte`, `LabEffectRulingForm.svelte`, `LabEffectReview.svelte`; tests `src/lib/noEffect.test.ts`,
`noEffectForms.test.ts`, `classLabEffects.test.ts`, `labEffectOutcome.test.ts`, `commandError.test.ts`.

### Issue 321 across the round — the lock order, the figures, the owner's calls, the screen walk, the small debts

- **The dry run, in one place.** A preview runs the real write (every check, the insert, the supersession and, for a
  class, the reach row) in a transaction and always rolls it back. The new row takes a throwaway id, random in
  [2^62, 2^63) (`no_effect::throwaway_id`, inserted with `OVERRIDING SYSTEM VALUE`), so a preview consumes no
  sequence value and leaves no row, no reach row and no lock. The coverage of the drugs concerned (the one drug, or
  the class's current members) is read before and after (`ruled_out_pairs`, on `lab_effect_coverage`'s
  `all_roles_ruled_out`). **Gains** became ruled out on all four roles, **losses** stopped being so. The views are
  `db/103`'s (Part 1); no rule about "no effect" is written in Rust or TypeScript.
- **The guard.** Both write requests carry `expectedNoEffectDigest` (the md5 of the previewed gains, sorted in
  SQL). A write with any gain and a missing or different digest is refused with **409 `no_effect_changed`** and
  writes nothing; the app then runs the preview again. The guard is strict: a digest that is sent must match, and
  only "no gains and no digest" passes without one. Losses are never guarded (the safe direction).
- **The lock order, and why it is load-bearing.** Write mode: the target lock and every check, the insert, then
  `run_deferred_checks` (`SET CONSTRAINTS ALL IMMEDIATE`, which fires `db/100`'s deferred single-live trigger and so
  takes its table-wide `pg_advisory_xact_lock`, held to the end of the transaction) → `no_effect::change` (the
  second coverage read) → `no_effect::guard` → commit (`commit_ruling`). Preview mode: `change` →
  `run_deferred_checks` → rollback. **Why:** the target lock is per drug or per class, so a class "no" and a
  member's own "no" (or two classes sharing a member) do not exclude each other. Under READ COMMITTED each could read
  coverage without the other's uncommitted row, find no gain, and commit: four roles ruled out and no preview ever
  listed the drug. Taking the table-wide lock *before* the second read makes the later writer wait for the earlier
  commit, see its row, find a gain its digest does not cover, and be refused. A preview takes the lock *last*, so
  it holds it for milliseconds and still fails where the write would. The cost: lab-effect commits queue behind one
  coverage read of the drugs concerned. `no_effect_race_tests.rs` pins the order for both writes (each test fails
  when the deferred checks are moved after the coverage read).
- **Measured, on `drugref_no321`** (a synthetic seed: 300 drug rulings and 8 class `does_not_hold`; Part 1 has the
  details). `lab_effect_coverage` for one analyte and one class's members: before `db/103`, **11.8 s** for the
  3,626-member class and 0.94 s for the 84-member one; after `db/103`, **0.90 s and 0.91 s** (the budget for a whole
  class preview is 5 s). One drug: 33 ms in Task 2's measurement; the service's own query (`= ANY` with a one-element
  array) took about 210 ms until the final review's fix (below), and takes about 17 ms since. **The record reload under
  the lock** (both writes read the refreshed record before commit, so after `db/100`'s table-wide lock is taken;
  measured in the fix wave, read-only, debug build, warm): the class record of the 3,626-member class about 1.8 s (2.5 s
  cold), of the 84-member class about 0.5 s; a drug record about 20 ms. The old and new views give identical rows on
  51,058 coverage rows. The records' new reads: the drug panel's `reaching_rows` 16 ms, the class record's
  `reaching_rows` over 3,626 members 205 ms, `uncovered_by_ruling` 185 ms. **The class-rulings design's 4.8 s did not
  reproduce** (0.6 s on `drugref_quote294`, whose view text is byte-identical and whose statistics were analysed): most
  likely a cold cache, a loaded machine or a different query form.
- **Counts at the round's end.** Python 4461 → 4480 (the one home is § "How to run / test"). Rust: `reviewer-domain` 55,
  `reviewer-service` 40 database-free and 95 live, `reviewer-app/src-tauri` 20. vitest 219. These include the final
  review's fix wave (38 → 40 database-free, 94 → 95 live, vitest 217 → 219).
- **The final whole-feature review** (range 41f074e..3951623): 0 Critical, 3 Important, 5 Minor, "ready to merge: with
  fixes"; one fix wave fixed what follows.
  - *Important 1, fixed: the drug path's coverage read scanned the whole registry.* `no_effect.rs` filtered
    `lab_effect_coverage` with `moiety_uuid = ANY($1)`; with an array the planner cannot push the drug into the view's
    per-drug aggregate and builds the coverage of every drug (seq scans of `class_membership`, 41,174 rows, and the
    class DAG; a 96,792-row hash aggregate). A drug write makes that read under `db/100`'s table-wide lock. Now
    `drug_predicate` spells `= $1` for one drug and `= ANY($1)` otherwise, and `bind_drugs` binds to match, so the query
    text keeps one home. EXPLAIN (ANALYZE, BUFFERS) on `drugref_no321`, one drug, potassium, warm, custom and generic
    plans alike: `ruled_out_pairs` 211 ms → 17 ms, `change`'s coverage read 212 ms → 19 ms. The role-source read
    (`lab_effect_role_ruled_out`) was 16 ms either way; it uses the same predicate.
  - *Important 2, wording fixed; the question is issue 395 for the owner.* A write that unmasks a drug (takes back the
    "holds" or "cannot be established", or answers the last label reading, that kept a drug whose four roles are already
    ruled out from reading "no effect") previews nothing for it: the dry run watches the four roles (§7 call 10). Two
    sentences claimed the opposite. The drug form's withdrawal now reads (`drugWithdrawCopy`) "…what it reads then
    follows the other rulings and label readings on it. If other rulings still rule out all four roles, nothing states
    an effect and no "cannot be established" ruling of its own stands, it will read "no effect": this preview does not
    list that case, so check the drug's record after recording."; the class withdrawal (`withdrawCopy`) "…is lost (the
    list follows). The withdrawal does not touch members' own rulings or label readings.", and for a `holds` it adds
    that a member for which this ruling was all that stated an effect will read "no effect" unlisted; `maskReason` says
    a masked drug reads "no effect" "only once nothing states one" (or "only once no such ruling of its own stands").
    The scoped re-review of the fix wave then found a third sentence false on the same path: with no gains a counting
    "no" said 'This ruling rules out all four roles for no drug, so it gives no drug "no effect".', but revising a class
    `holds` to `does_not_hold` can unmask a member. It now reads "No drug becomes ruled out on all four roles by this
    ruling." (the spec's §5.4 still quotes the old sentence). The re-review also had the two withdrawal sentences name
    the drug's own "cannot be established", which keeps a drug from reading "no effect" on any role.
  - *Important 3, no change; issue 396 for the owner.* A member that leaves a class, has its other roles ruled out
    elsewhere while away, and rejoins is covered again (design §7 call 1) and reads "no effect" with no preview naming
    it. `db/103` does what the spec says and is not changed.
  - *Minors fixed:* the preview's per-group numbers count distinct drugs (`distinctDrugCount`; they counted rows, one
    per direction, so they could exceed the typed count); a gain must carry all four distinct roles
    (`has_all_four_roles`; a preview, not under the lock, could see a rival commit leave one to three); a live test of a
    gain masked by the drug's own `cannot_establish` (`live_a_gain_masked_by_cannot_establish_is_reported`);
    `UncoveredMember`'s doc comment said the opposite; `RoleSource::OwnRuling`'s wire shape is asserted;
    `route_is_missing`'s test has the `{}` body case; three doc comments reflowed. *Measured only:* the record reload
    under the lock (above).
- **⇒ OWNER: the builder's calls to check.** Each is one sentence, then what it costs if it is wrong.
  - *Design §7, the eleven calls:*
    1. Cover is the snapshot intersected with the current members: a leaver loses the cover and gets it back on
       rejoining (it was previewed). If wrong: a rejoining drug reads "no effect" without a fresh preview, which is
       **issue 396**, open for the owner.
    2. Every ruling preview is a dry run, not only a class "no". If wrong: none clinically; a few seconds per
       preview of a large class.
    3. No typed count on the drug form; the block and the digest guard it. If wrong: one prompt to add.
    4. The class form's typed count is the number of drugs ruled out on all four roles, not the member count. If
       wrong: one helper (`requiredCount`).
    5. A refused write may skip a revision number; only previews are gap-free. If wrong: the refusal path needs a
       sequence-free id too.
    6. The reach snapshot is not under the ruling's signature, though it now decides who is given "no effect":
       **issue 394**, open for the owner (three options with their consequences; the recommendation is to sign a
       digest of the member list for every class ruling). If wrong: an edited snapshot changes who reads "no
       effect" and no signature check notices.
    7. The Python writer has no preview and no guard, only the shared rules; no command calls it. If wrong: a
       future command that calls it gives "no effect" unpreviewed (its docstring says it must add both).
    8. Losses are listed but never block a write. If wrong: a reviewer can take "no effect" away without typing a
       count (the safe direction).
    9. The evidence check stays: a first class "no" needs a member whose label mentions the analyte. If wrong: the
       plainest "no" (no label mentions it at all) still cannot be recorded from the app.
    10. Previews and the guard work on "all four roles ruled out", masked drugs included, so a drug whose label still
        states an effect is listed and counted. If wrong: longer lists and higher typed counts. The other side of this
        call, a write that unmasks a drug and so previews nothing for it, is **issue 395**, open for the owner.
    11. Lab-effect commits queue behind one coverage read and the record's reload. If wrong: about 0.9 s plus 1.8 s of
        extra wait for a writer behind a write on the largest class. **Since issue 397 (2026-12-20) the reload runs
        after commit**, so only the coverage read (about 0.9 s on the largest class) is under the lock.
  - *Calls made during the build (the ledger's rulings):*
    - A gain lists one role entry per ruling, so a role ruled out by two rulings appears twice. If wrong: a few
      extra lines per drug in the preview.
    - The guard is strict: a digest that is sent must match, even when there are no gains. If wrong: a stale
      digest on a write with no gains is refused when it could pass.
    - An unchanged class preview still shows where the class stands (ruling 1 has no exception). If wrong: one
      extra read on a no-op preview.
    - The unchanged (idempotent) path of both writes writes nothing and checks no sent digest. If wrong: one guard
      call per write to add.
    - A live class "no" with no snapshot row counts as "members changed", so re-recording it writes a new revision
      with a snapshot. If wrong: such a row (none exists) could not be repaired by re-recording.
    - An existing test that inserted a class "no" without a reach row gains one (the spec's fail-closed rule wins).
      If wrong: none; test fixtures only.
    - For a "no" draft, an open label reading on the drafted key makes the member "contradicts". If wrong: one
      branch of `memberStance` to revert, and a member whose label disagrees shows as "neither".
    - That reading matcher ignores the role, as the `holds` branch always has, so a reading in another role also
      contradicts. If wrong: a role-aware matcher changes both verdicts' branches.
    - A drug given "no effect" at once reads "labels read", not the sketch's "labels read, nothing found" (its
      readings may have been answered by rulings). If wrong: one string.
    - The masked group's heading is "Not yet: something still states an effect, or the effect cannot be
      established"; the sketch's was untrue for a drug masked by its own "cannot be established". If wrong: one
      string.
    - The drug form reuses the shared block's wording ("This ruling rules out all four roles for 1 drug." and the
      list) instead of the spec's one-sentence form; the analyte is on the card's Analyte line. If wrong: two
      drug-form strings.
    - `classesRulingOnKey` names only `holds` classes (a fix outside Task 13's brief; all three callers mean
      "classes that state the effect"). If wrong: one filter to remove.
    - The final review's Important 2 is fixed by wording only (the sentences no longer say a drug will not read "no
      effect"; they name the case in which it will); listing and guarding unmasked drugs changes §7 call 10 and is issue
      395 for the owner. If wrong: an unmasked "no effect" stays unannounced until the owner rules.
    - The final review's Important 3 changes nothing in `db/103` (it does what the spec says); issue 396 holds the
      options. If wrong: the rare leave-and-rejoin sequence can give "no effect" unseen until the owner rules.
    - The screens were not walked by eye; the logic sits in tested pure helpers, and the owner walks them (below).
      If wrong: a layout or wiring fault is found at review.
  - *Process calls (no clinical effect):* the round worked in place on the feature branch in the owner's checkout, with
    no new worktree (cost if wrong: the owner's checkout is busy while tasks run); Task 1 committed nothing, so it had
    no task reviewer (cost if wrong: a bad measurement is caught only at Task 2 step 6); the four Task 2 minors were
    carried into Task 3's dispatch rather than left for the final review (cost if wrong: Task 3's diff is wider than its
    brief); there was no separate whole-part review before pull request 392 (cost if wrong: a cross-task defect in part
    1 is found after the pull request opens); Task 3's review minors went to its implementer with fix round 1 (cost if
    wrong: the fix diff is wider); Task 14 was split into the documents, then the whole-feature review and its one fix
    wave, then the full gates and part 3's pull request (cost if wrong: only order); the final review's fixes to part 1
    and part 2 code land on the part 3 branch, since the parts are stacked and no force-push is allowed (cost if wrong:
    pull requests 392 and 393 merged alone carry the slow drug-path read until part 3 merges); the parts are stacked
    rather than waiting for each merge (cost if wrong: a rebase after a review of an earlier part); no rebase onto
    `main` after PR 391 merged, because it is already an ancestor and a rebase needs a force-push (cost if wrong: none,
    the pull request's diff is the same); between commits 31890e0 and f8da9b5 one live test
    (`live_class_does_not_hold_is_refused`) was knowingly red until the guarded class write replaced it (cost if wrong:
    those commits cannot be checked out alone with a green live set); "a preview leaves nothing behind" on a withdrawal
    and on an extension, which the plan had left out, was tested in Task 8's new file rather than in a fix round on Task
    7 (cost if wrong: none, the same tests); the flaky `commit_once_awaited` test helper, older than this work, was
    fixed in Task 9 (cost if wrong: a small extra diff in a test helper); every Part 3 task ran the Python gates that
    scan the app and service source, after `tests/test_lab_effect_reader_contract.py` was found failing from Task 6 to
    Task 9 (cost if wrong: a few minutes per task).
- **The screens were NOT walked by eye.** A Tauri window cannot be driven from an agent session, so every decision
  sits in a tested pure helper and the `.svelte` files only branch on what those return. Nobody has seen the layout
  of the Verdict radio row, the scroll boxes or the block on the drug card. **The owner's manual checklists** (both
  need a scratch database at `db/103`, the service and the app, signed in as a reviewer):
  - *The class form and screen.* Open Class rulings and pick a class of about 5 to 90 members on an analyte where
    some members have readings; write down its member count M.
    1. **First class "no".** Direction high, Role causes, co-medication None, Verdict **Does not hold**. The summary
       above the form reads "… high: x of M members support; y contradict; z neither" (members with a "high"
       reading count as contradict). The table's "Against the draft" column shows plain supports / contradicts /
       neither, with no "(carved out)". Press Preview ruling: "Checking which drugs this would give 'no effect'…",
       then "Where this class stands after this ruling" with "High: 1 of 4 roles ruled out (causes). Remaining: more
       dangerous, monitoring, interferes." and "Low: 0 of 4 roles ruled out.". With no gains: "No drug becomes
       ruled out on all four roles by this ruling.", then "Covers the M members listed below…" and the member list. No
       typed-count box (M ≤ 200); Record class ruling is enabled. Record it: "Class ruling recorded for M members…"; the
       new ruling is current, with no joiner notice under it.
    2. **Second and third.** Repeat for more dangerous and for monitoring: the standing grows to 2, then 3, of 4.
    3. **Preview the fourth (interferes).** "High: 4 of 4 roles ruled out (causes, more dangerous, monitoring,
       interferes)."; "This ruling rules out all four roles for N drugs."; then "Given "no effect" at once (k):" and/or
       "Not yet: something still states an effect, or the effect cannot be established (j):", where k and j count
       distinct drugs (never more than N). Each drug shows its name, "high" and either "labels read" or the amber, bold
       **NO LABEL WAS READ FOR THIS DRUG**; masked drugs also show the reason, 'a label reading or a "holds" ruling
       states an effect; it reads "no effect" only once nothing states one' or 'its own ruling says the effect cannot be
       established; it reads "no effect" only once no such ruling of its own stands'. Under each name a line such as
       "causes: this class #41 · more dangerous: this class #42 · monitoring: this class #43 · interferes: this ruling".
       The list scrolls and never ends in "and N more". A box reads 'This ruling leaves N drugs ruled out on all four
       roles (listed above). Type N to enable "Record class ruling".'; Record stays disabled until exactly N is typed (M
       does not work unless M = N).
    4. **Record the fourth.** In a member's drug panel that drug reads "no effect" on high, unless it was in the
       "Not yet" group.
    5. **The `no_effect_changed` path.** Preview a ruling that changes the gains (for example a "no" on low for all
       four roles, one role at a time until the fourth preview shows gains). Before Record, use another window (or
       the CLI) to record a "no" on one member's own drug panel that changes which drugs are ruled out on all four
       roles for low. Type N and press Record: nothing is recorded; "Checking…" again, then the red notice "The
       drugs this ruling would rule out on all four roles changed since your last preview. Check the list again.",
       then the fresh list; the typed box is empty.
    6. **Add a member by hand** (a class-membership row in the database for a drug not in the class; reload the
       class). Under each of the four live "does not hold" rulings: an amber "1 member joined after this ruling and
       is not covered:", its name and **Extend to current members**.
    7. **Extend.** Press Extend to current members on one: the form opens with the same direction, role,
       co-medication and onset, verdict Does not hold. Preview it: "This will supersede revision #… on the same
       direction, role and co-medication." (not "nothing new is written"); the member list and the cover sentence
       count M+1; if extending makes four roles for the joiner it appears in the gains with a typed count. Record
       it: the joiner notice goes from under that ruling and stays under the other three.
    8. **Withdraw a class "no".** The preview says 'Members lose this class-level "does not hold"; any "no effect" it
       completed is lost (the list follows). The withdrawal does not touch members' own rulings or label readings.',
       then "These drugs are no longer ruled out on all four roles:" lists the drugs that were "no effect". Withdrawing
       a class **holds** adds 'A member whose four roles are ruled out, for which this ruling was all that stated an
       effect and which has no "cannot be established" ruling of its own, will read "no effect" afterwards; this preview
       does not list such members, so check the members after recording.'.
    9. **Holds draft.** A member with its own "does not hold" on the key shows "contradicts (carved out)" in the
       table and "— carved out" in the preview's member list; the "Other class rulings" column starts with the
       verdict ("does not hold · …").
    10. **Co-medication "no".** The preview says 'This "no" is for a co-medication, so it never counts toward "no
        effect".' and shows no standing lines.
    11. **Older service** (one without the preview routes). Preview a holds: the bold line says the check is
        unavailable and Record works as before (member count typed above 200). Preview a does not hold: the notice
        adds 'A class "does not hold" cannot be recorded until the service is updated.' and Record stays disabled.
        Under a live CLI-written class "no": "Whether members joined after this ruling is unavailable from this
        review service."
  - *The drug form.*
    1. **Three class "no" roles, then the drug's own fourth.** Record class "does not hold" rulings on high for
       causes, more dangerous and monitoring on a small class (class steps 1 and 2). In one member's drug panel,
       "From a class ruling" lists three rows starting "Does not hold · …" (a holds row starts "Holds · …"). Rule on
       that drug: high, interferes, no co-medication, does not hold; press Preview ruling: "Checking…", then "This
       ruling rules out all four roles for 1 drug.", "Given "no effect" at once (1):", the drug's name, "high",
       "labels read" (or **NO LABEL WAS READ FOR THIS DRUG**) and "causes: <Class> #… · more dangerous: <Class> #… ·
       monitoring: <Class> #… · interferes: this ruling". If a reading or a holds still states an effect on high,
       the drug sits under "Not yet: something still states an effect, or the effect cannot be established (1):"
       with its reason. No typed box; Record ruling is enabled. Record it.
    2. **A drug ruling that changes no "no effect"** (for example a holds on another role): no "no effect" block;
       the preview looks as it did before this round.
    3. **A ruling that changes nothing.** Revise a live ruling, change no field, preview: "The service checked:
       this matches revision #N field for field, so nothing new is written."; recording it says "No change:
       identical to revision #N.". Change one field (the onset) and preview again: "This will supersede revision
       #N…", never "nothing new is written".
    4. **Losses.** Withdraw the drug's own "no" from step 1, or revise it to holds, and preview: "These drugs are no
       longer ruled out on all four roles:", then the drug and high. A withdrawal's preview says "This takes back
       revision #N. Afterwards this drug has no ruling of its own on this direction, role and co-medication; what it
       reads then follows the other rulings and label readings on it. If other rulings still rule out all four roles,
       nothing states an effect and no "cannot be established" ruling of its own stands, it will read "no effect": this
       preview does not list that case, so check the drug's record after recording. Label readings the ruling had
       answered go back on the worklist."
    5. **The `no_effect_changed` path.** Preview a drug "no" that completes four roles (step 1, on low). Before
       Record, withdraw one of the class "no" rulings it relies on from another window or the CLI. Press Record:
       nothing is recorded; "Checking…", the red notice, then the fresh preview (the block may show nothing more).
    6. **Older service.** Preview any drug ruling: 'The check of which drugs this would give "no effect" is
       unavailable: this review service is older than the app.'; Record ruling works as before (a "does not hold"
       too). A revision repeating the live ruling field for field shows the old sentence "…as this panel last
       loaded it; if the service agrees, nothing new is written."; "From a class ruling" rows start with "Holds".
    7. **Out-of-date preview (class form).** Open a class preview; in another window record a ruling on the same
       class key, or change the class's membership, so the class screen reloads. The block is replaced by "The
       record changed since this preview; preview again.", Record is disabled and Preview ruling enabled; pressing
       it shows a fresh preview.
    8. **One-member class.** A class "no" preview on a one-member class reads "Covers the 1 member listed below as
       it is now. …".
- **Known small debts.** Most were paid on 2026-12-21 (§ "Issue 321's small debts"). **What is left is issue 400, all
  in the app and none clinical:** `aria-live` on the whole preview article may read a very long list, and
  `role="alert"` inside it may announce twice (needs a screen reader to judge); the forms' state machine (the sequence
  guard, the `no_effect_changed` re-run, clearing the typed count) has no test (the app has no component-test
  harness); the typed-count box sits after the member list rather than with the gains (a layout call for the owner's
  screen walk).

## Lab-effect writes read the record back after commit (#397, 2026-12-20) — no migration, suite unchanged

Issue 321's final review measured that both lab-effect writes read the refreshed record **before** commit, so while
`db/100`'s table-wide advisory lock was held (taken by `run_deferred_checks`, held to the end of the transaction):
about 1.8 s for the 3,626-member class's record, on top of the 0.9 s coverage read, during which every other
reviewer's lab-effect write waited. The issue's option 1 is built.

- **The order now.** Write mode in `lab_effect_write::run` and `class_lab_effect_write::run`: deferred checks →
  `no_effect::change` → `guard` → `commit_ruling` → the record, read on a fresh read-only snapshot from the pool
  (`lab_effects::load`, `class_lab_effects::load_class`). Under the lock: the coverage read and the guard only. The
  preview's order and the idempotent path (which takes no table-wide lock) are unchanged. The interaction-ruling write
  (`decisions.rs`) still reads its record before commit: it takes no table-wide lock, so it was out of scope.
- **A failed read after a successful commit says "recorded".** `AppError::recorded_not_reloaded(cause)` logs the cause
  and answers 500 with the new `ApiErrorCode::RecordedNotReloaded` (`recorded_not_reloaded`) and the text "the ruling
  was recorded, but the updated record could not be read; reload the record to see it". The app: the native shell
  passes the code through (`refusal`, not `unconfirmed`, because the service knows it committed);
  `isRecordedNotReloaded` (`src/lib/commandError.ts`); both ruling forms call `onUnconfirmed(message, true)`, and the
  two panels then reload with "The ruling was recorded, but the review service could not read the record back." (the
  class screen says "The class ruling …"). The drug panel also calls `onRecorded` then, as on a success, so the queue
  and a class screen above it learn the ruling is live (final review). The log line carries the committed `ruling_id`;
  a database cause's detail is in the `internal` line logged just before it. An older app drops the unknown code and
  shows the service's text, which still says the ruling was recorded. `reviewer-service/README.md` documents the 500.
- **Tests.** `error.rs` `a_failed_reload_after_commit_says_recorded` (status, code, the "was recorded" text, the cause
  not shown); the domain's spelling test; `command_error.rs` `a_recorded_but_not_reloaded_reply_keeps_its_code`;
  vitest `isRecordedNotReloaded`. No test forces a real read failure after a real commit (there is no seam to fail
  the pool between the two); the wiring is the one `map_err` at each call site. The live set is unchanged and green.
- **Not re-measured.** The lock window is now the coverage read by construction (0.9 s on the 3,626-member class,
  § "Issue 321 across the round"); no timed write was run on `drugref_no321`.
- **Counts.** `reviewer-service` 40 → 41 database-free, 95 live; `reviewer-domain` 55 (one assertion added to an
  existing test); `src-tauri` 20 → 21; vitest 219 → 220. Python unchanged.

## Issue 321's small debts (2026-12-21) — no migration, Python suite unchanged

A debt round on the minors the final review of issue 321 deferred (§ "Issue 321 across the round", "Known small
debts"). No rule changed and no migration; one sentence on the two ruling forms changed (the owner's call, below).

- **The write/preview tail has one home: `no_effect::settle`.** The two writes (`lab_effect_write::run`,
  `class_lab_effect_write::run`) each spelled the mode-specific tail twice: deferred checks → `change` → `guard` for a
  write, `change` → deferred checks for a preview. Both now build a `Written` (the arguments of `change`) and call
  `settle`, which holds the order and the reason for it; the callers keep only commit-then-reload and rollback.
  `Mode` is `Copy` (it is passed to `settle` and matched again). **Checked by mutation:** with the write arm's two
  steps swapped in `settle`, both `live_overlapping_writes_refuse_…` race tests fail; restored, they pass.
  `no_effect.rs` is now 488 lines: its next addition goes in a child module.
- **`role_sources` reads only the gained directions** (`AND o.query_direction = ANY($4)`): a class "no" on `high`
  no longer reads every gained member's `low` rows and throws them away. It still reads both directions of every
  gained drug when one drug gains on `high` and another on `low` (an exact per-pair filter was not worth a second
  query shape). **`label_read` is `lab_effect_coverage.label_count > 0`**, the view's own count of
  `spl_lab_label_subject`, no longer a second `EXISTS` on that table.
- **Tests added (live, `no_effect_change_tests.rs`, a sibling of `no_effect_tests.rs`, which was at 492 lines):**
  `change` reports a loss; `change` reports a masked gain (`stated`); `role_sources` returns no entry for a direction
  nobody gained. `no_cover_tests.rs`: a live class "no" with no reach snapshot lists every member as not covered and
  is on no drug record, and once withdrawn neither record names it. The drug write's digest test now sends a wrong
  digest too (the class write's already did). The unchanged class preview test no longer sends a digest its own
  comment said was never read.
- **One spelling each.** `db/100`'s lock key in the tests: `live_class_seed::hold_single_live_lock` (was a string in
  `no_effect_race_tests.rs` and in `decision_targets/commit_tests.rs`). `reviewer-domain/src/lib.rs` names the
  `no_effect` types it re-exports (the glob is gone); that pushed the file past 500 lines, so its inline `mod tests`
  moved verbatim to `lib_tests.rs` (`lib.rs` 362 lines). The class-ruling verdict default (`?? "holds"`) had a second
  copy in `classLabEffects.ts`'s member stance; it calls `classRulingVerdict` now.
- **App.** `labEffects.ts` (499 lines, with two properties joined on one line in two places to stay under the cap) is
  436: the browser stand-in's seed records moved verbatim to `labEffectPreviewData.ts` (the mutable id counter stays
  with its writer) and the two lines are split again. `extendOffered` decides whether "Extend to current members"
  shows (it was a test in markup). `noEffect.ts`'s three longest lines are split (the longest was 221 characters, now
  141; the app has no line-width rule). The native shell's `post_preview` is now a send plus `preview_reply`, tested
  on canned replies (a bare 404 is `None`, the service's own 404 and a 409 stay errors, a 200 is the preview). A
  vitest case shows `previewRuling` forwards to `preview_lab_effect_ruling` inside the shell (it stubs
  `window.__TAURI_INTERNALS__` and loads a fresh copy of the module, since `isTauri` is read at load).
- **⇒ OWNER: one sentence changed on both forms.** While the service has not answered for the request on screen
  (it is checking, or its answer was for another request) the preview used to say "This will supersede revision #N on
  the same direction, role and co-medication." before anything had been checked. It now says **"This is on the same
  direction, role and co-medication as revision #N."** (`revisionPendingLine`, one spelling for both forms); once the
  answer is in, the old sentences stand ("This will supersede…", or "The service checked: this matches… nothing new
  is written."). `classRevisionLine` takes the answer, not the preview, so it can tell "no answer" from "an older
  service" (which still reads "This will supersede…"). If wrong: one string. The manual checklists above are
  otherwise unchanged; in their steps the sentence is read after the answer.
- **Dropped from the list, nothing to do:** "the `uncovered_rows_group_per_ruling` unit test was written after
  `group_uncovered`" (history, not a defect); "`ClassMemberTable.svelte`'s verdict default sits in markup" (it has
  called the tested `classRulingVerdict` since commit 3951623).
- **Not done, and why** (the three items left in "Known small debts", now **issue 400**): each needs the screen seen
  or heard, which an agent session cannot do, or a component-test harness the app does not have.
- **Not checked.** No screen was walked by eye (as before). `preview_reply`'s test and the two `change` tests were
  green on first run: they pin behaviour that already existed, so no red was seen for them.
- **Counts.** `reviewer-service` 41 database-free, live 95 → 99; `reviewer-domain` 55; `src-tauri` 21 → 22; vitest
  220 → 223. Python unchanged (4480).

Code map: `reviewer-service/src/no_effect.rs` (`settle`, `Written`), `no_effect_change_tests.rs`,
`live_class_seed.rs` (`hold_single_live_lock`); `reviewer-domain/src/lib_tests.rs`;
`reviewer-app/src/lib/labEffectPreviewData.ts`, `labEffects.ts` (`revisionPendingLine`), `classLabEffects.ts`
(`extendOffered`); `reviewer-app/src-tauri/src/lab_effects.rs` (`preview_reply`).

## The standing open-issue ledger

**Moved here from HANDOVER by the PR #113 review round, and this is now its ONE home.** It lived in HANDOVER
for four rounds while HANDOVER's own header said *"put anything whose history is worth reading there, not
here"* — and the duplication had already cost: **#52's "422 broadened assertions" existed in the HANDOVER copy
and nowhere else**, so the bounded, deliberately-disposable file was the sole record of a figure a future slice
needs. HANDOVER now carries only what gates the NEXT session and points here.

**Examined by the debt round and deliberately NOT taken** — **#65** the issue itself says do not act until
curation scales · **#30 blocked: no PBS release on disk** (`downloads/` holds UNII, MED-RT, MeSH, GSRS only) ·
**#112/#105** blocked on class-grain content existing · **#89 `signing.py` was 605 lines against the filed
582, and `release_verification.py` went 532 → 540** (rule-3 documentation for #87; both split 2026-10-30, §
"The signing.py and release_verification.py splits") — **re-read that issue's
figures, do not re-derive them**; `curation.py` **crossed the cap at 523** (the db/038 round, issue
115's docstring — it was 500 with no headroom when this line was written; split 2026-10-31, § "The
curation.py split") · **#88** a type checker
is a real ongoing cost and a decision · **#82** changes the operator surface, held back deliberately (#104, its
pair here, was done 2026-11-21 as a status block) ·
**Filed by slice 5c.3's implementation round (2026-08-27)** — **[#159](https://github.com/cairn-ehr/drugref/issues/159)
`ingest_run.finished_at − started_at` is not a duration for ANY feed** — **CLOSED 2026-09-02 by `db/053`**, and
its own headline figure had already evaporated before anyone read it: the 49.85 s it cited for `spl_run` became
0.0026 s when the COPY-cost round moved `open_run` past the DailyMed scan. Both stamps are clock readings now
and the nine recorded durations account for 97–99.7% of each command's wall clock —
§ "The ingest-duration round". ·
**[#160](https://github.com/cairn-ehr/drugref/issues/160) the `spl_label_subject` `COPY` runs >4 min at 100%
CPU for 73,867 rows** — **CLOSED 2026-09-01, and by NONE of the three causes it named.** It was the foreign-key
check being planned onto `spl_label_by_wording` while the parent had no statistics; the fix is two `ANALYZE`s
costing 112 ms, and the ingest fell to 2 min 09 s. The issue's own ruling-out of the foreign key ("175 ms")
measured a real thing and explained it wrongly — § "The COPY-cost round".

**Filed by the COPY-cost round and its review (2026-09-01), BOTH CLOSED 2026-09-02** —
**[#174](https://github.com/cairn-ehr/drugref/issues/174) `ANALYZE` is skipped with a WARNING, not an error,
when the ingest role does not own the table** — **CLOSED**: psycopg discarded the warning, so the #160 fix
reverted at runtime, invisibly, under an admin-migrates/app-ingests role split while the ingest still reported
success. `db.connect` now installs a notice handler (`server_messages.py`) and `analyze.analyze_tables` refuses
unless the server actually analysed — verified at full scale on both sides of the role split,
§ "The notice-channel round". ·
**[#172](https://github.com/cairn-ehr/drugref/issues/172) `spl_evidence.py` is at 512/500** — **CLOSED** at the
seam the issue named: `Registry`/`load_registry`, a READ path inside the SOLE WRITER, moved to
`registry_read.py` (**518 → 428**, 430 today). The cap test it asked for became a **sweep** over every module under
`src/drugref` in `tests/test_module_size_cap.py`, replacing the two per-file cap tests that between them
guarded three files of 76 — which is how 518 happened with a green suite. The seven modules already over
the cap were a checked ledger there (all split by 2026-10-31, the ledger deleted), filed as
**[#177](https://github.com/cairn-ehr/drugref/issues/177)**.

**[#176](https://github.com/cairn-ehr/drugref/issues/176) the ingest-duration watershed dates rows by TIME, not
by WRITER** — **CLOSED 2026-09-03 by `db/054`**, with both directions reproduced: an older client publishing
666 µs for a two-second run, and a correctly-backdated new row refused. `duration_measured` is on the row,
written by **`provenance.finish_run`** in the same UPDATE as `finished_at` (the review round moved it there:
`DEFAULT false` governs INSERTs and the second stamp arrives by UPDATE); `db.migration_applied_at` is gone with
its only caller; **no row was backfilled** and the migration says why. The loaded-release block **degrades
rather than aborting** on an unmigrated database, alone among the six guarded sites, because it is the first —
§ "The watershed round" and § "The review round".

**[#179](https://github.com/cairn-ehr/drugref/issues/179) four tools deaf to the server, and none configured
logging** — **CLOSED by PR #183 (merged 2026-10-29)** (three tools, not four: the issue's fourth, `spl_make_fixture`,
does not connect): the three bare `psycopg.connect` calls go through `db.connect`, every
`tools/` entry point calls `server_messages.configure_logging`, and a source scan fails on a new bare connect
or an entry point without the call — § "The tools-channel round".

**[#182](https://github.com/cairn-ehr/drugref/issues/182) `db/054`'s no-backfill rule has no mechanism** —
**CLOSED by PR #184 (merged 2026-10-29), `db/055` + `db/056`** (filed by the #181 review round). The prose prohibition is now a
trigger floor on `ingest_run`: no INSERT may set `duration_measured`; a written `finished_at` never returns to
NULL; `false → true` only in the UPDATE writing the row's first `finished_at` (which is `finish_run`, and —
given the previous rule — never a backfill of finished rows); once true, the flag and both stamps are frozen —
§ "The measured-floor round".

**The SPL follow-ups (#163–#166, #168–#171, filed by the #161 and #167 reviews)** — **#163, #165, #166, #168,
#171 FIXED by the SPL follow-ups round, close on merge** — § "The SPL follow-ups round". **The PR #185 review
added #186, #187, #188; #187 is FIXED** — § "The negative-count refusal". **#188 and #170 are FIXED** — § "The
SPL census and Version round". **The PR #194 review added #195; FIXED** — § "The negative-count audit".
**Still open, each on its own stated trigger:** #164 (a migration that touches
`spl_wording_quote_budget` for a real reason), #169 (the 12th `ScanResult` counter). **#186 (persist #163's
per-run counts) is FIXED by `db/057`** — § "The SPL run census". **Its review added #199, FIXED** — § "The SPL
census reader" (`drugref status`'s seventh block).

**[#151](https://github.com/cairn-ehr/drugref/issues/151) `questions.py` over the cap** — **CLOSED by the
questions.py split (PR #189)**, the first of #177's modules — § "The questions.py split". `ingest/fda_cyp.py`
left second — § "The fda_cyp.py split" — and `ingest/fda_cyp_run.py` third — § "The fda_cyp_run.py split".
`signing.py` and `release_verification.py` left fourth and fifth — § "The signing.py and release_verification.py
splits". `curation.py` left last — § "The curation.py split" — so **#177 and #89 close on that PR's merge** and
the ledger in `tests/test_module_size_cap.py` is deleted.

**#213** (registry names miss US label spellings) **FIXED by the US-label-spellings round** (UNII official names as
drug-pass keys, no migration; § "The US-label-spellings round"). **#231** (no queryable name table for Cairn's pick)
**FIXED for the UNII official names by the moiety-names round** (`db/070`) **and for the BAN/AAN names by the
MeSH-synonyms round** (`db/071`, § "The MeSH-synonyms round"; owner: no chemical-name filter for now; closes with PR
#233), and **#230** (adoption inherited first-wins on a contested UNII) **FIXED with it** — § "The moiety-names
round". From #227's review: **#228** (source_checksum omits UNII_Names) and **#229** (adoption counts not
stored), **both FIXED by the SPL census widening** (`db/072`, § "The SPL census widening").
**#226** (other name-resolving ingests) **FIXED by the FDA-CYP official-names round** (onchigh needs nothing; FDA-CYP
reads the stored official names), which filed **[#239](https://github.com/cairn-ehr/drugref/issues/239)**: 625 `INN` claims are not the INN
(owner design call) — § "The FDA-CYP official-names round". **#132, #135 CLOSED** (PR #242), whose review filed
**#243** (no official names stays silent) — **FIXED by the FDA-CYP official-names guard** (§ of that name).
**#214** (class-hygiene candidates) **ADVANCED by the class-hygiene round** (`db/077`; stays open for "drugs with
X effects", which R19's head rule drops, and "consider alternative therapy" as an avoid phrasing), which filed
**[#245](https://github.com/cairn-ehr/drugref/issues/245)** ("non-X" → complement-group statements; owner wants it)
and **[#246](https://github.com/cairn-ehr/drugref/issues/246)** (a class word continuing into a differently spelled
longer class: bile acid sequestering, catecholamine-depleting) — § "The class-hygiene round". PR #247's review
filed **[#248](https://github.com/cairn-ehr/drugref/issues/248)** (name-keyed class exclusions go stale silently on
a rename) and **[#249](https://github.com/cairn-ehr/drugref/issues/249)** (`db/077`'s column has no group CHECK),
**both FIXED by the class-exclusion census** (`db/078`, § of that name). PR #250's review filed
**[#251](https://github.com/cairn-ehr/drugref/issues/251)** (split `tests/test_spl_run_census.py`, 507 lines),
**FIXED**: the group-CHECK tests moved verbatim to `tests/test_spl_run_census_groups.py` (442 + 80 lines, the two
modules' 48 tests and the suite total unchanged).
**[#153](https://github.com/cairn-ehr/drugref/issues/153)** (two concurrent pytest sessions on one database wipe
each other's schema) **FIXED** by the per-session test database: `conftest._migrated` creates, migrates and drops
`<dbname>_pid<pid>_<token>` per session (§ "How to run / test"; +6 tests, 3406 → 3412).
**The agent-debt round (2026-11-15, no migration)** —
**[#121](https://github.com/cairn-ehr/drugref/issues/121)** **FIXED**: a grade whose candidate a re-ingest dropped
vanished from `curated_ddi_pair` (each half INNER JOINs its candidate: `ddi_candidate_pair` for the moiety grain,
`class_pair_contraindication` for the class grain), and `drugref interactions` read "no curated grade", in the
pair form even "an ABSENT RULE". The pure filter `curation.orphaned_interaction_grades` keeps the
`curated_interaction` orphans of the asked subjects and, since #255 (below), the `curated_class_interaction`
orphans whose members include an asked drug.
The command banners `INCOMPLETE`, withholds the absent-rule sentence and exits **3**
(`cli_interactions.EXIT_INCOMPLETE`). Subject-level, so it over-warns: the safe direction. The
banner says "ruling(s)", because the view also carries `applies = false` rows the list never shows.
**[#123](https://github.com/cairn-ehr/drugref/issues/123)** **CLOSED** by a catalogue test (option 2, above),
transitive through views and column-precise. **[#224](https://github.com/cairn-ehr/drugref/issues/224)**: the
rule-4 checked no-match (cephalexin / perindopril vs an amoxicillin allergen) is now tested; the issue's comment
and docstring items were already done.
+13 tests, 3412 → 3425.
**The class-orphan narrowing (2026-11-16, `db/079`)** —
**[#255](https://github.com/cairn-ehr/drugref/issues/255)** **FIXED**: a class-grain orphan was bannered for
every drug, because its member expansion lived only as CTEs inside `curated_ddi_pair`. `db/079` lifts them into
**`class_rule_member`** (one row per live rule × side × moiety; `side` = `subject`|`partner`; includes
`applies = false` rules, which `curated_ddi_pair` still filters itself) and `curated_ddi_pair` reads it through
one CTE. **Lifting alone would not have worked**: `ci_class_pair_subtree` took its roots only from
`class_pair_contraindication`, so an orphan (its row there gone) expanded to nobody. `db/079` also seeds it from
`curated_class_interaction`'s two classes: still one walk, no root added on a healthy database, and the two
detectors reading the walk (`class_pair_rule_reach`, `gap_unreviewed_expansion_root`) are driven by
`class_pair_contraindication` and gain no rows. `class_grain_read.class_rules_reaching(conn, moieties)` returns the
live rules whose subject OR partner members meet the asked drugs, **plus any rule with EITHER side reaching nobody**
(that side's concern is unknowable, so it keeps #121's safe direction; per side because the likeliest orphan is one
class retired upstream, which drops the candidate and that class's members together). It runs only when a class
orphan exists; **without `db/079` the command keeps every class orphan** (the pre-#255 banner, exit 3) and says why
on stderr, rather than aborting after the list has printed. Filed by the pre-merge review:
**[#258](https://github.com/cairn-ehr/drugref/issues/258)**, membership is read as it is now, so a drug that alone
left a class that keeps other members is not bannered (needs membership history). Mutation-checked: dropping the overlay seed turns two tests red. Not done, **filed
[#256](https://github.com/cairn-ehr/drugref/issues/256)** (the issue's last paragraph): a grade also drops out
when the candidate survives but a partner leaves the class or an expansion-policy deny cuts it;
`curated_target_unresolved` does not see that. +11 tests, 3425 → 3436.
**The decision audit (2026-11-16, `db/080`–`db/081`)** —
**[#258](https://github.com/cairn-ehr/drugref/issues/258)** **FIXED** (closed by PR #264): each class ruling records
which drugs it reached when written, and the orphan banner reads that record, so a drug that alone left a class is
bannered again; releases name their build and drift, and with `DRUGREF_ARCHIVE` set every input file is archived
(§ "The decision audit"). Filed: **[#259](https://github.com/cairn-ehr/drugref/issues/259)** (release replay
from the archive, the spec's non-goal) · **[#260](https://github.com/cairn-ehr/drugref/issues/260)** (diff-based
membership tracking if archive disk grows, the owner's fallback) ·
**[#261](https://github.com/cairn-ehr/drugref/issues/261)** (archive files created `0600`; `drugref audit
archive` lets an `OSError` escape) · **[#262](https://github.com/cairn-ehr/drugref/issues/262)** (publish's
never-overwrite check can race) · **[#263](https://github.com/cairn-ehr/drugref/issues/263)** (an archive on a
PBS-ingesting database holds the encumbered file; under #25). **#256** got a comment: `drugref audit class-ruling`
now lists added / removed members. +99 tests, 3436 → 3535; the #264 final review added 13 more (3548) and
filed **[#265](https://github.com/cairn-ehr/drugref/issues/265)** (drift ignores sources the release never carried;
the db/081 view comment names `drugref signing`) and **[#266](https://github.com/cairn-ehr/drugref/issues/266)**
(`captured: none` conflates an empty snapshot with none).
**Archive fixes (2026-11-17, no migration)** — **#261** (archive files `0600`; `audit archive` traceback on `OSError`)
and **#262** (publish's never-overwrite check could race) **FIXED** (§ "The decision audit"). +4 tests, 3548 → 3552;
the #267 final review added 5 more (3557) and filed **[#268](https://github.com/cairn-ehr/drugref/issues/268)**
(`archive._check` reads "missing" vs "unreadable" differently on Python 3.12 and 3.14).
**Audit fixes (2026-11-17, `db/082`)** — **#268** (`archive._check` asked `is_file()`, so an unreadable run read
"missing" on 3.14; publish now refuses an unreadable archive in one line) and **#266** (`captured: none` for an
empty snapshot; `db/082`'s marker row, the owner's pick over a timestamp rule) **FIXED** (§ "The decision audit").
+13 tests, 3557 → 3570; the #269 final review added 6 more (3576).
**The release replay (2026-11-18)** — **[#259](https://github.com/cairn-ehr/drugref/issues/259)** **FIXED**
(close on merge): `drugref audit replay` (§ "The release replay"). Filed:
**[#270](https://github.com/cairn-ehr/drugref/issues/270)** (the curated export omits the reviewer annotation and
evidence-reference tables, which the reviewer-service writes today, and the question and accumulation tables, which
have no writer yet) and **#272** (the three writers no replay test exercises). +35 tests, 3576 → 3611.
**Replay coverage (2026-11-20)** — **#272 FIXED** (close on merge): the three writers replay end to end. **#270
guarded, still open**: `release_archive.NOT_EXPORTED` plus `test_release_export_coverage.py` (§ "The release
replay"). +2 tests, 3611 → 3613; its final review added the no-`ingest_run`-FK guard (3614).
**Registry drift (2026-11-21)** — **[#104](https://github.com/cairn-ehr/drugref/issues/104) FIXED** (close on
merge) by option 3: `drugref status`'s eighth block (§ "The registry-drift block"). Owner ruled on **#270**
(public keys and signatures travel too; § "The release replay"). +10 tests, 3614 → 3624 (3 from review).
**Who vouched for what (2026-11-22)** — **#270 FIXED** (close on merge): the export and the replay carry the
reviewer side (§ "Who vouched for what"). Filed **[#275](https://github.com/cairn-ehr/drugref/issues/275)** (the
question bookkeeping and accumulation tables, once they have a writer). +6 tests, 3624 → 3630 (2 from review: one
new test, and one per-module test picking up `replay_adapters.py`).
**Replay loader checks (2026-11-22)** — **[#277](https://github.com/cairn-ehr/drugref/issues/277) FIXED, CLOSED** (PR
#278): seeded rows compared, `point_rows` counts, three test gaps closed (§ "Replay loader checks"). The
same-transaction account tie stays documented, not handled. +4 tests, 3630 → 3634.
**Reviewed grades that no longer reach a pair (2026-11-23)** —
**[#256](https://github.com/cairn-ehr/drugref/issues/256) FIXED, CLOSED** for the class grain (PR #280): `drugref
interactions` banners `CHANGED SINCE REVIEW` when a live class ruling's reach snapshot holds an asked pair it no
longer reaches (§ "Reviewed grades that no longer reach a pair"). Filed
**[#279](https://github.com/cairn-ehr/drugref/issues/279)**: the moiety grain, which has no reach snapshot. Filed by
the PR #280 review, **[#281](https://github.com/cairn-ehr/drugref/issues/281)** (owner ruling): a drug that left
before a correction, or joined after the ruling, still departs silently. +15 tests, 3634 → 3649.
**Ever-graded pairs (2026-11-25)** — **[#281](https://github.com/cairn-ehr/drugref/issues/281) and
[#279](https://github.com/cairn-ehr/drugref/issues/279) FIXED** (the PR closes both; § "Ever-graded pairs"):
`db/083` records every pair a ruling key ever graded (`db/084`: a ruling's commit refreshes only its own key), and
`CHANGED SINCE REVIEW` ends only by `drugref curate acknowledge-departure`. Filed:
**[#283](https://github.com/cairn-ehr/drugref/issues/283)** (acknowledge from the reviewer GUI),
**[#284](https://github.com/cairn-ehr/drugref/issues/284)** (sign acknowledgements),
**[#285](https://github.com/cairn-ehr/drugref/issues/285)** (retitled after `db/084`: policy writes and ingest
finishes still run the ~5 s full refresh; acceptable), **[#282](https://github.com/cairn-ehr/drugref/issues/282)**
(two ignored Rust tests failed before this work), **[#287](https://github.com/cairn-ehr/drugref/issues/287)**
(two READ COMMITTED races can miss an episode). +72 tests, 3649 → 3721.
**The ledger lock (2026-11-26)** — **[#287](https://github.com/cairn-ehr/drugref/issues/287) FIXED** (`db/086`, §
"The ledger lock"): both refreshes and `acknowledge` take one advisory lock, so two racing commits cannot lose
an episode. +4 tests, 3721 → 3725. Its pre-merge review filed
**[#289](https://github.com/cairn-ehr/drugref/issues/289)** (the lock wait has no `lock_timeout`; an idle holder
stalls every ingest COMMIT, ruling save and ack -- needs a per-caller ruling).
**The bounded ack (2026-11-26)** — **[#289](https://github.com/cairn-ehr/drugref/issues/289) FIXED** (owner chose
"`acknowledge` only": it gives up after 30 s and names the holder; the commit-time refreshes still wait without
bound) and **[#282](https://github.com/cairn-ehr/drugref/issues/282) FIXED** (the live Rust tests seed their own
data and rerun safely) (§ "The bounded ack and self-contained live Rust tests"). +4 tests, 3725 → 3729.
**The GUI acknowledgement (2026-11-26)** — **[#283](https://github.com/cairn-ehr/drugref/issues/283) FIXED**
(`db/087`, § "The GUI acknowledgement"): the departure read, the leavers and the acknowledgement moved into SQL
functions (owner: one home, not a Rust copy); `graded_pairs.py` calls them, and so does the reviewer service's new
*Departed grades* view, which records `reviewed_against` derived from the ruling's class memberships (owner).
+9 tests, -1 (its race can no longer be staged), 3729 → 3737.
**Signed acknowledgements (2026-11-26)** — **[#284](https://github.com/cairn-ehr/drugref/issues/284) FIXED**
(`db/088`, § "Signed departure acknowledgements"): acks are a signature target kind (CLI and GUI batch signing),
NOT release content (owner). #293 item 3 (service `lib.rs` size) done (#293 itself done 2026-12-02, § "Debt round 3");
filed **[#295](https://github.com/cairn-ehr/drugref/issues/295)** (Tauri `signing.rs` 779 lines; **done 2026-12-02**, §
"The native `signing.rs` split"), and in review **[#297](https://github.com/cairn-ehr/drugref/issues/297)** (live queue
test race) and **[#298](https://github.com/cairn-ehr/drugref/issues/298)** (service `signing.rs` 1224 lines;
**done 2026-12-02**, § "The service `signing.rs` split", which filed
**[#331](https://github.com/cairn-ehr/drugref/issues/331)**, `reviewer-service/src/decisions.rs` at 650 lines, and
did it the same day);
second review **[#299](https://github.com/cairn-ehr/drugref/issues/299)** (the GUI's unsigned lists trust registry
status, never the mathematics; **the ack list verifies since 2026-12-03, the rulings' list and histories since
2026-12-04**).
+15 tests, 3737 → 3752.
**Lab effects, source evaluation (2026-11-27)** — [#294](https://github.com/cairn-ehr/drugref/issues/294) step 1
of 4 (§ "Drug effects on laboratory values"); its review filed
**[#301](https://github.com/cairn-ehr/drugref/issues/301)** (175,458 labels with no `openfda` block are skipped:
resolve them through DailyMed before quoting the survey's denominators; **done 2026-12-03**, § "The lab survey on
the resolved population"). +16 tests, 3752 → 3768.
**Lab effects, the first ingest (2026-11-28)** — #294 step 3 (§ "Lab effects: the first label ingest"); `db/093`.
+113 tests, 3888 → 4001.
**Filed by the class-profiles round (2026-11-07)** —
**[#202](https://github.com/cairn-ehr/drugref/issues/202)** a single-class read of `class_property` computes every
class — **FIXED by `db/065`, CLOSED (PR #211)**, with **#209** (lodged by PR #208's pre-merge review; no SQL view for
subclass-only inheritance: `class_subclass_only_property`) ·
**[#203](https://github.com/cairn-ehr/drugref/issues/203)** the `unconfirmed_class_property` worklist's composition
(one object dominates; MED-RT catch-all classes raise questions) ·
**[#204](https://github.com/cairn-ehr/drugref/issues/204)** (filed by the final review) `curated_property_ruling`
interaction answers never reach the prescribing-alert path — owner design call, curators hold off interaction
questions until it is decided · **[#206](https://github.com/cairn-ehr/drugref/issues/206)** and
**[#207](https://github.com/cairn-ehr/drugref/issues/207)** (filed by the pre-merge review) **FIXED by the
class-profile fixes round, CLOSED (PR #208)** (`db/064`; `questions.require_question_for`). **#210** (filed by PR
#208's review: rows written before #207 may still miscite) **FIXED by `citation_audit.miscited`**, a report-only
census, no migration, CLOSED (PR #212) (§ "The class-profiles round"). Figures on the issues and in the results
record. **Stale #133** (the `fda_cyp.py` split, done by § "The fda_cyp.py split") **was CLOSED on GitHub
2026-11-07**, alongside #130.

**#6, #25, #5** licence deeds need the owner's sign-off.

**Answered by measurement, still open** — **#19: the "41 vs 13" puzzle RESOLVES.** 41-of-739 was the TERMINOLOGY
grain; drugref holds **643** rules and the authoritative figure is **39 dead rules across 13 classes** — the
view's extra one is `Urease Inhibitors [MoA]`, whose only member is the rule's own subject (db/018 subtracts
it). **Two of its three asks already shipped.** · **#106: 46 of 21,370 pairs (0.22%) are reachable on two axes
and NONE is graded** — the shape is not live, and the 46 bounds the widening it proposes.

**Left open by 5c.2** — **#92 a mixed-kind class-pair rule expands to ZERO pairs silently** (the real fix is
schema-level: a rule naming two axes) · **#93 MED-RT carries no QT class** · **#94 the seven withheld entries**
need research. **#100 is CLOSED**: `ci_class_subtree`'s narrow definition is pinned from `pg_depend`,
mutation-verified against db/033's wide seed.

**Filed by 5c.4 and its review** - **#85 is CLOSED by `db/047`**: `signing_key_status_kind` is INSERT-only while
`signature_target_kind` remains free to move to a `/v2` · **#86 is implemented by `db/048`** with
`signed_by_unknown_key` as the fourth `signature_status` · #88 · #89. Unfiled:
`tests/test_cli_signing*.py` **cannot commit for real** — test isolation, shaped like #2.

**Filed by the PR #113 review, ALL FOUR NOW CLOSED by the db/038 round** — #114 (`effective_grades_for` had no
consumer → `drugref interactions`) · #115 (`total` → `rules_total`) · #116 (`effective_rank`, plus the
unrankable-severity detector) · #117 (`COMMENT ON` re-issued with seven). Full account: § "The db/038 round".
**#114 had to be REOPENED first** — it was auto-closed by `ed1ab5e`'s own "Filed rather than fixed: #114"
sentence, the fifth occurrence of that pattern and the second with that exact template.

**Closed by the guard round (2026-08-15)** — **118** (the `commit-msg` hook, which found a **sixth**
occurrence on its first run: #108 via `293758c`, uncounted for a round) · **120** (an unknown `moiety_uuid` now
banners and exits 2, via `registry_read`) · **122** (all four guards confirm the cause before asserting it, a
fifth guards the clinician path, and the LEDGER is what separates "not migrated yet" from "DROPPED"). Full
account: § "The guard round". **The unclosed half was [#124](https://github.com/cairn-ehr/drugref/issues/124)**: GitHub
also parses PR DESCRIPTIONS, which no commit hook can see. **Done 2026-12-17** (§ "A PR description that closes an issue by accident fails CI").

**#89's figures live ON THE ISSUE and nowhere else — do not re-derive them and do not restate them here.**
This paragraph used to carry the numbers, which made two homes for one set, and they had duly drifted:
`questions.py` was recorded here as **568** while the file was **664**. Re-measured at 5c.2g's `HEAD` and
posted to the issue, with the natural seam for `curation.py`. **`cli.py` is a separate issue
([#130](https://github.com/cairn-ehr/drugref/issues/130)) because its failure mode differs** — it sits at
exactly 500 against a HARD cap test, so the next line added to it breaks CI, and the cap has already begun
dictating where functions live rather than merely measuring size. **Resolved by PR #131's review round
(`cli_fda_cyp.py`); CLOSED on GitHub 2026-11-07 (found stale 2026-11-06).**

**Filed by the DrugCentral rounds (2026-08-23)** — **[#146](https://github.com/cairn-ehr/drugref/issues/146)**
the suite-count line in § "How to run / test" was guarded by prose only and had drifted **nine** times —
**CLOSED 2026-09-02** by `tests/test_suite_count.py`, which reads the stated number and compares it with what
`pytest` collected; § "The suite-count gate round" ·
**[#148](https://github.com/cairn-ehr/drugref/issues/148)** `exact_ddi_pair` adds a THIRD population to the
ungraded cross-source disagreement question — **635 of the 7,501 DrugCentral pairs are already reachable
through MED-RT's class expansion and nothing compares them**, which is #97/#106 one tier down ·
**[#149](https://github.com/cairn-ehr/drugref/issues/149)** `fda_cyp_run.FDA_CYP_TABLES` is not registered in
`test_source_clear_contract.py`'s `EXPECTED_TABLES`, so a table dropped from that tuple would be caught by
nothing (pre-existing, found while registering `interactions.DRUGCENTRAL_TABLES`) — **FIXED 2026-11-06**, § "The clear-contract registration round" ·
**[#151](https://github.com/cairn-ehr/drugref/issues/151)** `questions.py` is over rule 4's ~500-line
guideline and **71% of it is the one `_GAP_SOURCES` literal**, which grows with every source that adds a gap
kind — split out of #89 the way #130 was for `cli.py`, because the failure mode differs (a declarative table
with a visible seam, not dense prose with none). **Its figures live on the issue; do not restate them here.**
**FIXED 2026-10-30** — § "The questions.py split".
Full account: § "The DrugCentral ddi ingest".

**Filed by the 5c.3 SPL measurement round (2026-08-24)** —
**[#154](https://github.com/cairn-ehr/drugref/issues/154)** rule 6 for SPL section prose: NLM disclaims
(*"cannot guarantee the copyright status for any item"*) over labeling *"submitted to the FDA by companies"*,
while **openFDA dedicates the same bytes to the public domain under CC0 1.0** — the DIRIL shape, and it is a
posture call for the owner rather than a defect. The recommendation is to **reference the prose, not bundle
it**, which satisfies both readings and matches `db/045`'s citation-only SPL references ·
**[#155](https://github.com/cairn-ehr/drugref/issues/155)** MED-RT's PK axis is not a drug-class vocabulary:
**77,795 of its 80,042 matched occurrences (97.2%) name an EMPTY class**, its 59 concepts are pharmacokinetic
properties (`Clearance`, `Half-Life`, `Cytochromes`) and only 6 have a member, so matching them recognises
ordinary English and mints false positives carrying real class UUIDs. **Its figures live on the issues and in
§ "The 5c.3 SPL measurement round"; do not restate them here.** The round also **re-opened #102 in new terms**
— the potency band is pair-scoped, not class-scoped, which retires two of that issue's four options.

**Earlier rounds** — #81 chain-time variance (**its interleaved-control method is what the debt round used**) ·
#82 · **#75 `gap_uncurated_interaction_rule` costs ~2.7 s** — it is what both of that round's hot-path probes
were actually measuring · #65.

**Owned by 5c** — **#51 the 168 contradicted pairs**, which now also own the `spurious` deferral 5c.1 wrongly
handed to 5c.2 (ROADMAP § 5c.2) · **#52 the 422 broadened assertions** (no `concept_ui` on the row) · #55 ·
**#67 salt↔base strength equivalence has no source** · **#73 both views read every source at once** — for
`ddi_candidate_pair` that is now *wanted*, so **re-read it against 5c.2**; it is also why #19's third ask has a
scoping question · #20 n-ary interactions.

**From the slice-3 design** — **#68 3,631 moieties carry a GSRS `ACTIVE MOIETY` edge to something else** (~19%;
why 5c.2 expands salt forms on the projection side, not at read time) · #69 · **#70 354 all-false composites
reachable by nothing** · **#71 8,163 edges dropped, transiently counted**.

**Interaction model and identity** — #8 class-level `has_*` unused · **#36 discovery counts descendant classes,
not reachable members** · **#37 the DAG is expanded unprunably on every query** — restricting the *root set* is
safe, restricting the *walk* deletes the coagulation case · #48 · **#2 floor hardening** (`TRUNCATE` +
owner-role bypass; **13** `TRUNCATE`-ing modules depend on it — re-grep before quoting) · #3 UNII-change
immortality · #33 MeSH CAS keys name specific forms (behind #68) · #5 INN from UNII's `Display Name` ·
**#7/#29 row-at-a-time ingest** — the two MeSH legs are 75.7% of a 133 s chain.

**Drug effects on laboratory values** — **#294 closed 2026-11-27** on the owner's rulings (ReportTriage's request;
step 1, the source evaluation, done that day; step 2, the model, is PR #303; steps 3–4 are in ROADMAP; § "Drug
effects on laboratory values"). Its fourth role's consumer side is ReportTriage#36.
**Lab effects, open:** **#307 and #308 done 2026-12-05** (§ "Lab effects: reader debt"); its review filed **#339** (an
HTML entity's ";" still ends a sentence for the DDI readers), **#340** (outcome verbs outside the measured list) and
**#341** (no "decreased platelets" term form), **all three done 2026-12-06** (§ "Lab effects: reader debt round 2"),
which filed **[#342](https://github.com/cairn-ehr/drugref/issues/342)** ("the number / percent of patients with
<term>" reads as a precondition and hides about 110 readings; **done 2026-12-06**, 229 readings came back, § "Lab
effects: counted patients"); its own review filed **#344** (6 true readings found
only through glued text are lost to the word-start rule; **done 2026-12-06**, the glue is openFDA's own and 3 came
back, § "Lab effects: glued text") and **#345** ("platelet count falls below N" is not a term
form; **decided 2026-12-06: not added**, no label would gain a statement, § "Lab effects: "below" is not a direction
word") · **[#355](https://github.com/cairn-ehr/drugref/issues/355)** (filed by the PR #354 final check: a bare
analyte heading, "Potassium:", is read as the co-medication; **done 2026-12-17** on the owner's ruling, § "Lab
effects: three owner rulings") · **[#356](https://github.com/cairn-ehr/drugref/issues/356)** (filed by the
class-aliases round: a class stored on three axes, "ACE inhibitors", "MAOIs", "PPIs", is ambiguous and never read as
a lab co-medication; **done 2026-12-17**: they read the MeSH class, same section), which filed
**[#385](https://github.com/cairn-ehr/drugref/issues/385)** (253 more sets of classes share a match key; 13 ever
matter, four ruled 2026-12-18, § "Lab effects: four more shared class phrases"; the rest open, owner, class by class) · **#360** **done 2026-12-18**: item 2 ("<drug> system" alone) in § "Lab
effects: three owner rulings", item 1 (a non-list lead-in with an ", and other drugs" tail) in § "Two owner rulings" · **#389** (a list item that is
a class name: exempt from the cap) **done 2026-12-18** on the owner's ruling, § "Lab effects: run 25, and a class name
as a list item" ·
**#358** **closed 2026-12-18 on the owner's ruling: the rule stays** (any membership makes a class the label's own; 23
of 5,460 own-class skips come from MeSH, measured on run 23) · **#311–#315** step 4's final-review follow-ups (#310
fixed by PR #316, owner ruling; **#311 done by PR #323**, closed 2026-12-18; **#315 done 2026-12-19**, § "The ruling
form's wording and a hidden draft") (§ "Lab effects: reviewer review and
signing") · **#302** closed
2026-12-01: the last of its six minors, taking a mis-keyed DRUG ruling back, is `db/096` (§ "A drug lab-effect ruling
can be withdrawn") · **#329** (pin that every reader of live moiety rulings names its verdicts) **done 2026-12-02** (§
"Debt round 3") · from the PR #316 review: **#317** CI runs no Rust tests and **#319** no router-level authentication
test, **both fixed 2026-12-01** (§ "Debt round: Rust in CI, router authentication, two #302 items"); what #317 left
out is **#324**, **done 2026-12-04** (the live tests since § "Debt round 2", `reviewer-app/src-tauri` since § "CI
builds the desktop app's Rust crate"), and what #319 left out is **#326**, **done 2026-12-02** (the session check in §
"Debt round 2", the handlers' validation in § "Debt round 3") · **#297** (live queue test race) closed 2026-12-01:
already fixed by PR #316 · **#318** no TypeScript test runner for the reviewer app's pure helpers **done 2026-12-10**
(§ "Reviewer-app TypeScript tests") · **#320** (a 409 matched by message text) and **#312** (two `gap_kind` copies)
**done 2026-12-09** (§ "Debt round 4") · from the class-rulings round: **#321** a class `does_not_hold` from the GUI,
with a preview naming the members it would give "no effect" (§ "Lab effects: class rulings"), **done 2026-12-20**
(§ "Issue 321: a class "does not hold" from the reviewer app"): part 1 (`db/103` and the Python writer, pull request
392), part 2 (the service, pull request 393) and part 3 (the reviewer app, pull request 398), all merged, the issue
closed. From it: **[#394](https://github.com/cairn-ehr/drugref/issues/394)** a class lab-effect ruling's member
snapshot is not under the signature, and now decides who gets "no effect" (design §7 call 6), **open, ⇒ OWNER**: three
options with their consequences in the issue; the recommendation is to sign a digest of the member list for every
class ruling · **[#395](https://github.com/cairn-ehr/drugref/issues/395)** a write that unmasks a drug's "no effect"
(takes back the "holds" or "cannot be established", or answers the last label reading, that masked a drug whose four
roles are ruled out) previews nothing for it, **open, ⇒ OWNER** (the screens' wording was fixed by the final review's
fix wave) · **[#396](https://github.com/cairn-ehr/drugref/issues/396)** a member that leaves a class and rejoins is
covered again by a class "no" with no preview, so it can read "no effect" unseen, **open, ⇒ OWNER** (`db/103` not
changed) · **[#397](https://github.com/cairn-ehr/drugref/issues/397)** both lab-effect writes reload the record while
holding `db/100`'s table-wide lock (about 1.8 s for the 3,626-member class, on top of the 0.9 s coverage read), **done
2026-12-20** (§ "Lab-effect writes read the record back after commit") · issue 321's deferred review minors: **done
2026-12-21** (§ "Issue 321's small debts") but for three app items that need the screen, which are
**[#400](https://github.com/cairn-ehr/drugref/issues/400)**, **open, ⇒ OWNER** ·
**#322** that round's deferred review minors: the reviewer-app ones **done
2026-12-10** (§ "#322 reviewer-app minors"), the service ones **done 2026-12-11** (§ "#322 service minors"), the default
analyte **done 2026-12-15** (§ "The class screen's default analyte"), and the last item, the `classRulings`
`serde(default)` owner call, **done 2026-12-17** (§ "A drug panel says when class rulings are unavailable"): **#322 is
finished** · from that round: **#376** two overlapping commits on one new key both passed the single-live trigger,
**done 2026-12-15** (`db/100`, § "Single-live across overlapping commits") · from its review: **#379** a CLI write that
loses that race printed a traceback, **done 2026-12-16** (§ "A CLI write that loses a race says so in one line") ·
**#314** three dev-only `npm audit` advisories in the reviewer app, **done 2026-12-16** (§ "The reviewer app's
`npm audit` is clean again") · **#124** a CI check on PR descriptions for closing keywords, **done 2026-12-17** (§ "A PR
description that closes an issue by accident fails CI").

## Verify before the first production load

**Moved here from HANDOVER.md** in the #64 review round, for the same reason as the standing rules above: this list is
true until production happens, which is many rounds away, and it was being recompressed every session.

- **Re-run every parser against a full current release** (§ How to run / test — and #60) and re-confirm the aggregate
  numbers. Fixtures extracted from a real release are not the same thing: **5b found five spec errors that way**, each
  invisible to a green suite.
- **One data check, inherited from #17:** `claims.add_claim` canonicalises case-bearing claim values (UNII / INCHIKEY /
  CHEBI), so a database populated *before* that change could hold a spelling no lookup matches — **and such rows cannot
  be deleted.** Confirm BEFORE the first real load.
- **The two licence deeds (rule 6 blockers):** [#6](https://github.com/cairn-ehr/drugref/issues/6) re-confirm the MED-RT
  deed against the live NLM source-release doc (the distribution ships no licence file) ·
  [#25](https://github.com/cairn-ehr/drugref/issues/25) PBS redistribution — blocks bundling but not node-local ingest,
  and needs written Dept-of-Health confirmation.
- **A third, added by the slice-3 design:** GSRS's dedication reads *"**Unless otherwise noted**, the data provided by
  GSRS is public domain … CC0 1.0 Universal"*. CC0 is unconditionally AGPL-3.0-compatible and the clearance stands, but
  the clause is a **per-record exception**, so it re-confirms against the live licensing page before the first production
  load, exactly as #6 does for MED-RT. No noted exception was found on any record read.

## What the upstream documentation got wrong (verified against the real releases)

Each would be a silent, plausible bug invisible to a hand-written fixture — which is why every fixture is extracted from a
real release by a committed, re-runnable extractor. **MED-RT:** `Parent Of` runs parent → **child**, not the reverse; `[HC]`
concepts are the 26 **alphabetical navigation bins**, 18,450 of 21,058 class→ingredient edges; EPC membership is licence-clean
and **hierarchical**. **MeSH:** Descriptors **DO** carry UNIIs in `RegistryNumber` (aspirin D001241 = `R16CO5Y76E`), and a
record may carry several — key extraction is set-valued. **And the one 5b turned on:** MED-RT's MeSH `to_code` is a
**ConceptUI** (`M0004868`), *not* a DescriptorUI, in two shapes (legacy 8-char, modern 10-char — nothing keys off length);
resolving it against `desc2026` + `supp2026` reaches **99.88%** of MeSH-keyed objects, while the NDF-RT accessory crosswalk
yields only a **name** and is rejected. **UNII:** the gate columns live in `UNII_Records_*.txt`, never in `UNII_Names_*.txt`.
**GSRS (slice-3 design, 2026-08-05):** **the relationship direction is inverted from the naive reading** — for a
relationship of type `A->B` stored on record X and pointing at Y, **X plays role B and Y plays role A** (the stored edge
is the INBOUND one). Read naively, one "salt" had **124 parents**; read correctly, the busiest *parents* are Maleic Acid
(124 salts), Tartaric Acid (123), citric acid (117). Confirmed twice — the two mirror encodings agree on **15,039** edges,
and every solvate has exactly **one** anhydrous parent. **And the public API is not a substitute for the dump**: it
returns substance records with `relationships` **stripped entirely**, verified by control (`1D06KZ672I`, whose edge was
read straight out of the dump bytes, comes back from the API with zero relationships) — a first pass that trusted the API
concluded "GSRS holds no active-moiety data", which was an artifact of the transport.

## Architecture in one breath

ROADMAP states the model; what matters here is where each kind of data lives. **Hybrid store**: **rebuildable projections**
for ingested feeds (drop-and-rebuild, version-pinned, provenance-tagged via `ingest_run`) + an **append-only, SIGNABLE
overlay** for curated knowledge — **Plan C is the first content written to that tier**, and since `db/027`
`class_expansion_policy` now sits on its floor too, **the third, edited-in-place category no longer exists** (that table is
still cleared by no ingest).

**"Signed" was an overstatement in 5c.1 and is accurate again since 5c.4 (2026-08-10).** The 5c.1 design round
corrected the word to **signable** because no signing infrastructure existed — no key management, no signing identity,
no verification path. `db/030` built all three, so the tier is **SIGNED**: see § "Slice 5c.4" below and the
[signing the curated overlay](https://docs.drugref.org/decisions/signing-the-curated-overlay/) record. The constraint
5c.1 reasoned from — the floor refuses UPDATE, so a row committed before signing exists could never be signed
retrospectively — is why 5c.1 shipped empty and why 5c.4 landed ahead of 5c.2's ONC content. **5c.4 also dissolved it**:
signatures are DETACHED ROWS, not a column, so any row can be signed at any later time. Good ordering, not a trap.

**Rule-6 determination, made in the same round: DDInter is CC BY-NC-SA and is OUT of the bundled ladder permanently** —
non-commercial, so not AGPL-3.0-compatible. ROADMAP's old "DDInter *if its licence confirms*" predated the check. It may
attach only as a node-local, separately-licensed plug-in. The surviving ladder is ONC high-priority floor → SPL/DailyMed
(ONSIDES-*method*, **never its data** — § "The 5c.3 source evaluation" measured that its data holds no
interactions at all) → **DrugCentral's `ddi_ref_id = 2` subset, rule 6 ANSWERED** (its other two references are a
copyrighted book and a commercial compendium and are out — same section) → drugref's own curation.
Beside ROADMAP's two orthogonal structures, 5b adds a **third graph**, the MeSH condition DAG — an *object* structure, not a
subject one. **Substrate**: Python 3.12 + `uv`, `psycopg` v3, PostgreSQL ≥ 18. The reviewer client adds Tauri 2, Rust and
plain Svelte/TypeScript; its production trust boundary is an authenticated service, never direct client SQL. Advisory tier,
**integrity in the DB**.

## How to run / test

```bash
uv sync

# INSTALL THE COMMIT-MSG GUARD ONCE PER CLONE (issue 118). core.hooksPath is LOCAL git
# config, not a committed file, so a fresh checkout has no hook until this runs -- and a
# guard nobody installed is the "gate that exists and never fires" of issues 74/66/76.
# It refuses a commit body where a GitHub closing keyword sits next to an issue
# reference; `git commit --no-verify` is the escape for a deliberate close.
git config core.hooksPath .githooks

# 4480 tests (THE ONE HOME FOR THIS NUMBER -- it said 958 while the suite was at 969,
# then 1260 while it was at 1297, then 1395 while it was at 1409, and then 1451 while it
# was at 1564: FOUR occurrences, every one because the round that added the tests updated
# its OWN section and not this line. THE FOURTH RAN FOR FIVE ROUNDS (1465, 1511, 1516,
# 1540, 1564) BEFORE THE GUARD ROUND NOTICED, which is longer than any of the first
# three, so the comment demonstrably is NOT enough on its own: a slice section may record
# a suite delta, but it must ALSO land here -- verified green on 2026-09-02 at 2538
# passed in 70.96 s (db/044 added 16: 1763 → 1779; the live-queue round added no
# Python tests; db/045 and its registry-retention coverage added 8: 1779 → 1787;
# db/046's catalog-comment guard added 3: 1787 → 1790; db/047's key-trust round added
# 2: 1790 → 1792; db/048's GUI finalization added 2: 1792 → 1794; the DrugCentral
# re-measurement added 34 with NO migration: 1794 → 1828; the review-fix
# round on the same branch added 60 more: 1828 → 1888; and db/049, the DrugCentral
# ddi ingest, added 71: 1888 → 1959; and the final whole-branch review's fix round,
# on that same branch, added 3: 1959 → 1962 -- the writer's mixed-row transposition
# test, the orchestrator's stored-count reconciliation, and the blank-endpoint gap
# guard; and the PR-150 review-fix round -- db/050 -- added 43: 1962 -> 2005, which
# is where the floor checks, the Outcome partition, the folded first_wins, the
# autocommit refusal and the eight orchestrator-tail assertions that killed the
# surviving mutants all landed; and the 5c.3 SPL MEASUREMENT round added 59 with
# NO migration and no ingest: 2005 -> 2064, all of them on throwaway probe code
# under tools/, which is deliberate -- the figures that round published are worth
# exactly as much as the parser that produced them, and this project has recorded
# seven wrong figures from partially-working probes; then 3 more when a REVIEW
# CATCH forced that round to re-measure its own false-positive claim: 2064 ->
# 2067, the suppression tests, and see that section's headline -- the round had
# asserted 'lead is a verb' without checking, and its dictionary endpoint was
# deleting lithium; and the 5c.3 SUBJECT-RECOVERY round added 19, again with no
# migration and no ingest: 2067 -> 2086, all on throwaway probe code under
# tools/ -- and one of those 19 exists because the round's OWN tally was wrong
# by 44 labels while its other 18 tests passed, see that section's headline;
# and that round's REVIEW-FIX half added 32 more, 2086 -> 2118, when the delta
# whose two arms used different subject rules was corrected; and slice 5c.3's
# IMPLEMENTATION round -- db/051 and the SPL ingest -- added 178: 2118 -> 2296,
# the first round since db/049 to add a migration, and the first ever to add
# tests for a licensing determination that can be shown REFUSING a write; and
# the PR-161 REVIEW-FIX round -- db/052 -- added 53: 2296 -> 2349, almost all of
# them written to kill a mutant that had SURVIVED, not to cover a new line: the
# quote budget read out of pg_proc.prosrc instead of retyped, reconcile watched
# refusing at all, scan_release and iter_release_labels given their first direct
# tests, every floor including the novel one shown refusing, and cli_spl.py given
# its first test of any kind; and that round's OWN review added 8 more, 2349 ->
# 2357, when it found the new Registry type had broken two committed tools that
# no test exercised -- including the one the matcher's docstring cites as its
# evidence -- and that the brand-new entity guard carried an assertion which
# passed with the guard deleted); and the READER-SKIP CENSUS round -- issue
# #162, no migration -- added 45: 2357 -> 2402, being 18 on the census probe
# itself (which measures the SHIPPED reader, pinned by a test that the probe's
# second parse never disagrees with `extract_subject_uniis`), 24 on the three
# newly-counted reader skips and the line that finally REPORTS the two that
# refuse nothing, and 3 more parametrised cases on the existing guard test whose
# docstring already claimed it covered EVERY counter; and that round's OWN
# REVIEW-FIX half added 41: 2402 -> 2443, nearly all of them written against a
# defect the census could not have found because the 2026-08-21 release does not
# contain it -- the two vocabularies pinned to each other by monkeypatching EACH
# frozenset in turn, `<versionNumber/>` added to the census-versus-reader
# parametrize list (which had compared only `version`, `None` on both sides,
# while the two disagreed on the junk verdict that actually decides), the
# uppercase `M.ZIP` that lost a real label through the one bucket that does not
# refuse, the corrupt member zip and the unknown `encoding=` that each aborted
# the whole scan naming nothing, and the drop/report split made structural.
# ⇒ AND THE EIGHTH OCCURRENCE WAS CAUGHT MID-ROUND, BY THIS ROUND, AGAINST
# ITSELF: 2401 was written here off a `--collect-only` taken BEFORE the round's
# last test existed, and the full run said 2402. Even a number measured in the
# same session goes stale if it is measured before the work stops. Read it off
# the run that VERIFIES green, not off an earlier count -- and issue 146 (a test
# that reads this line and counts the suite) was the only real fix; it is now
# tests/test_suite_count.py, which measures exactly that.
# AND THE COPY-COST ROUND -- issue #160, no migration -- added 3: 2443 -> 2446,
# being the FK-parent-analysed-before-its-child pin, the whole-schema census of
# which foreign keys can be planned onto a loose index, and the ANALYZE
# identifier refusal. ITS OWN REVIEW ROUND then added 1: 2446 -> 2447, the
# empty-table-list refusal -- and rewrote the first of those three, because
# `reltuples >= 0` let two mutants live (it is `> 0` now: 0.0 means analysed
# WHILE EMPTY, which is the bug, not a milder version of it). FOUR mutants are
# now run against it, not two, and all four are killed.
# AND THE INGEST-DURATION ROUND -- issue #159, db/053 -- added 20: 2447 -> 2467,
# being 5 on provenance (the two stamps read off the clock, the RunClock type
# refusing a bare float, the derived eleven-module clock contract, and the one
# test that kills the mutant the derived contract cannot see) and 15 on db/053
# and the operator surface (the default, the CHECK shown refusing AND admitting
# NULL, three catalog comments asserted against the catalog, the pure duration
# formatter's five cases, the ledger watershed reader, and the status line).
# TWO of the 2447 that already existed had to CHANGE: the CHECK caught two test
# helpers stamping finished_at = now() against a clock_timestamp() default, i.e.
# finishing 3.8 ms before they started. Read off the run that
# VERIFIED GREEN AFTER THE LAST EDIT -- 2467 in 102.18 s -- which is the eighth
# occurrence's lesson.
# ⇒ AND THE NINTH OCCURRENCE HAPPENED IMMEDIATELY AFTERWARDS, IN THE SAME PLACE
# AS THE SEVENTH, ON THE VERY BRANCH THAT WROTE THE PARAGRAPH ABOVE. The
# ingest-duration round's own REVIEW commit (caa8505) added 8 tests -- the
# ledger-less `status` guard, the `1m60s` rounding cases and the AST clock
# contract -- and wrote "Suite 2467 -> 2475, green in 66.74 s" into its COMMIT
# MESSAGE while leaving this line at 2467. It merged that way as PR #175, so the
# file said 2467 while the suite was at 2475 for the whole of the merge. Caught
# again by the START-OF-SESSION check, again one round later, and corrected here
# to 2475 (64.84 s, 2026-09-02) BEFORE that session's work began.
# AND THE NOTICE-CHANNEL ROUND -- issues #174 and #172, no migration -- then took
# it to 2515, read off the run that VERIFIED GREEN AFTER THE LAST EDIT (62.50 s):
# +20 pure tests on `server_messages` (all eight protocol severities, the
# unknown-severity fail-loud branch in BOTH the level map and the filter, the
# non-localised severity preference and its fallback, and the formatting of an
# absent SQLSTATE/DETAIL/HINT), +13 DB-gated on the ANALYZE guard (the skip
# reproduced end to end, the RE-INGEST case that only the WARNING check can see,
# the no-message case that only `reltuples = -1` can see, the SPL entry point
# under the split role, a REAL psycopg Diagnostic, the collector's ordering and
# its removal on both paths, and a negative control proving a bare
# `psycopg.connect` hears nothing), +9 on the module-size sweep -- MINUS the two
# per-file cap tests it deletes and folds in (test_cli.py's and
# test_cli_signing.py's), which is why 2475 + 42 - 2 = 2515.
# ⇒ AND THE REVIEW OF THAT BRANCH TOOK IT TO 2538 (70.96 s), +23 with no
# migration: +10 DB-gated on the ANALYZE guard's THIRD check and its precondition
# (a skipped ANALYZE refused with `client_min_messages='error'`, the refusal
# naming the silenced setting, the happy path that a missing
# `pg_stat_clear_snapshot()` breaks, the counter moving inside one transaction,
# the refusal when NOTHING can witness, the quiet-channel-alone case that must
# NOT refuse, `never_analyzed` on a name matching no relation and on caller
# order, the role in the no-statistics message, and the `schema=` argument
# finally exercised outside `drugref`), +12 pure on `server_messages` (both
# handlers driven directly, an unreadable diagnostic in each, the SQLSTATE-class
# fallback in all three directions, the read-only severity map, and the rendered
# line pinned WHOLE rather than by containment), +1 on the registry halves being
# unwritable. The counts stayed at 9 on the size sweep -- the ratchet is a third
# assertion inside an existing parametrised test, not a new one.
# ⇒ THAT IS TWICE THAT A COMMIT MESSAGE HAS ABSORBED THIS NUMBER INSTEAD OF THIS
# LINE, AND THE SECOND TIME WAS ON A BRANCH WHOSE OWN DIFF ADDED THE SENTENCE
# SAYING A COMMIT MESSAGE IS NOT A HOME. Prose has now failed NINE times against
# nine rounds, several of which had just finished reading it. Issue 146 -- a test
# that reads this number and counts the collected suite -- was the only real fix,
# and it was not written.
# ⇒ A TENTH OCCURRENCE CANNOT NOW HAPPEN QUIETLY: ISSUE 146 IS WRITTEN.
# tests/test_suite_count.py reads THIS line and compares it with what pytest
# actually collected, so a round that adds tests and forgets this line fails the
# suite it just changed instead of being caught by a human a round later. That is
# the whole of the change: 2538 -> 2561, +23, being the gate itself (1), the pure
# readers it rests on and their refusals (21), and the negative control pinning
# the two command lines the gate must FIRE on (1).
# ⇒ AND THE REVIEW OF THAT BRANCH TOOK IT TO 2566, +5, WITH NO MIGRATION -- every
# one of the five closing a hole the gate had in ITSELF: the ledgered neutral
# VALUES driven against the installed pytest (1), the two conftest hooks that
# produce the number driven end-to-end under `pytester` including the counter
# reset a nested run needs (2), `--sw` moved out of the narrowing ledger and into
# the deselection control where it belongs (+1 there, -1 here), and the path
# argument test parametrised over a file, a node id and `.` (+2).
# THREE THINGS ABOUT IT ARE LOAD-BEARING, and each is the shape of a trap this
# repo has already paid for:
# ⇒ AND THE GATE THEN CAUGHT ITS FIRST REAL DRIFT, TWICE IN ONE ROUND, WHICH IS
# what it was built for: the db/054 round (issue 176) changed the suite and did
# not touch this line, and `uv run pytest` said so instead of a reviewer saying
# so a round later. 2566 -> 2571, +5 with a migration: +8 new (the default, the
# view carrying the flag, the column comment, the finished_at re-issue checked
# for what it DROPPED, the older-client reproduction, the refusal constant, the
# db/054 guard shown FIRING, and the two renderings of the explanatory line) and
# +2 in test_provenance (open_run's flag, and the backdated run the old
# watershed refused), less 5 removed with the watershed they tested (the
# straddling row, the no-ledger database, and the three `migration_applied_at`
# tests, that function having gone with its only caller).
# ⇒ ISSUE 177's questions.py SPLIT (no migration): 2750 -> 2752, +2 with NO new
# behaviour -- +1 pinning the merged _GAP_SOURCES order and the two halves'
# disjointness, -1 the ledger case questions.py no longer has, and +2 because the
# bare-connect sweep in test_tools_server_channel parametrises over EVERY file under
# src/, so each new module is a new case. A split always moves this number.
# ⇒ ISSUE 177's fda_cyp.py SPLIT (no migration): 2752 -> 2753 -- +1 pinning that
# fda_cyp and fda_cyp_cell raise ONE FdaCypParseError class, -1 the ledger case
# fda_cyp.py no longer has, +1 the sweep case for the new fda_cyp_cell.py.
# ⇒ ISSUE 177's fda_cyp_run.py SPLIT (no migration): 2753 -> 2754 -- -1 the ledger
# case fda_cyp_run.py no longer has, +1 the sweep case for fda_cyp_disposition.py,
# +1 pinning _footnote_text's FdaCypFootnoteError raise, which review found untested.
# ⇒ ISSUE 177's signing.py AND release_verification.py SPLITS (no migration): 2754 ->
# 2754 -- per module, -1 the ledger case it no longer has, +1 the sweep case for the
# new signing_contexts.py / release_signature.py. Its review round: 2754 -> 2760 --
# +5 a DB-free parametrized context_is_usable_for test, +1 the scalar-member
# (TypeError) case of the malformed-upstream-releases test.
# ⇒ ISSUE 177's curation.py SPLIT (no migration): 2760 -> 2760 -- -1 the last ledger
# case (the ledger itself is deleted), +1 the sweep case for class_grain_read.py.
# ⇒ ISSUE 187's NEGATIVE-COUNT REFUSAL (no migration): 2760 -> 2769 -- +8 in
# test_spl_type_invariants.py, +1 the bare-psycopg sweep case for ingest/counts.py.
# ⇒ ISSUES 188 + 170, THE SPL CENSUS AND Version ROUND (no migration): 2769 -> 2786 --
# +4 census, +11 spl_version via test_spl_reader_skips.py, +1 spike, +1 sweep case.
# ⇒ ISSUE 195's NEGATIVE-COUNT AUDIT (no migration): 2786 -> 2790 -- +2
# test_drugcentral_run.py, +2 test_spl_type_invariants.py.
# ⇒ THE PR 197 REVIEW ROUND (no migration): 2790 -> 2814 -- +9 spl_version via
# test_spl_reader_skips.py, +3 spike, +4 census, +4 test_counts.py, +4 tools.
# ⇒ ISSUE 186's SPL RUN CENSUS (db/057): 2814 -> 2823 -- +9 test_spl_run_census.py
#   (+7 in the PR, +2 in its review: the after-write rollback and the blank floor).
# ⇒ ISSUE 199's CENSUS READER (no migration): 2823 -> 2830 -- +7
#   test_spl_run_census.py (+5 in the PR: three pure formatter cases, the DB read, the
#   db/057 guard; +2 in its review: column-to-field mapping, last-FINISHED ordering).
#   - THE COUNT IS THE PRE-DESELECTION TOTAL. CI runs `-m "not livepage"`, which
#     deselects one test, so a selected-item count would be one lower in CI than
#     it is locally and this line could only ever have matched one of the two.
#     conftest's `pytest_deselected` adds them back, so both runs measure the same
#     thing -- pytest's own "collected N items".
#   - A NARROWED RUN SKIPS, AND THE SKIP IS ITSELF PINNED. `pytest tests/test_x.py`
#     collects a subset on purpose, so the comparison is skipped there. A detector
#     that were too eager would turn the gate into a PERMANENT skip, which is
#     issues 74/66/76 exactly, so the negative control asserts that a bare
#     `uv run pytest`, CI's command line, and all four spellings of the testpaths
#     directory come back NOT narrowed -- and ci.yml's SECOND pytest step fails on
#     any skip, which pins that branch shut there. ⇒ THE FIRST DRAFT OF THAT
#     CONTROL WAS A TAUTOLOGY AND THE REVIEW CAUGHT IT: it built the options it
#     tested FROM the ledger, so the comparison reduced to `neutral != neutral`.
#     Two real holes were behind it -- `./tests` and an absolute path (what an
#     IDE's "run all tests" emits) were reported as narrowed although they collect
#     everything, and `--sw` was in the ledger although it DESELECTS, so a genuine
#     drift under either came back as a skip. Both fixed; the path assertions are
#     now derived from nothing the code under test provides.
#   - THE OPTION LEDGER REFUSES A NAME IT DOES NOT RECOGNISE, AND ITS VALUES ARE
#     PYTEST'S OWN. The natural `options.get(name, neutral)` would make a renamed
#     pytest dest read as "not in use" forever; it raises instead, and a second
#     test pins every name against the installed pytest's own `config.option`.
#     ⇒ THE VALUE HALF WAS MISSING UNTIL THE REVIEW, and it is the half that goes
#     quiet: with `"ignore": []` recorded where pytest parks `None`, every full run
#     reports narrowing, every real drift returns a SKIP instead of a failure, and
#     all twenty-two sibling tests stay green. Observed. A third test now compares
#     the ledgered values with what `config.option` actually carries -- which also
#     closes the `addopts` hole, since one `addopts = "--ignore=..."` line in
#     pyproject.toml would have disabled the gate the same way.
# The remaining hole is small and deliberate: a narrowing the ledger does not know
# about collects FEWER tests than this line states, and the gate calls that DRIFT
# -- loud and wrong, rather than silent and right. Under-detection is noisy;
# over-detection is the one that goes quiet, which is why only the first is
# tolerated.
# THE SEVENTH OCCURRENCE HAPPENED, AND IT HAPPENED IN THE ONE PLACE THIS COMMENT
# SAID WAS SAFE. The review-fix commit (26a2a7d) wrote "suite 2118 passed with
# DRUGREF_TEST_DSN set" into its own COMMIT MESSAGE and did not touch this line,
# so the number was measured, published, and still not landed here -- the file
# read 2086 while the suite was at 2118 for the whole of the merged PR #157 and
# was caught by the START-OF-SESSION check the fifth occurrence added. A commit
# message is not a home: it cannot be edited after the fact and nobody greps it.
# That is SEVEN occurrences of one failure mode against a comment rewritten
# three times to prevent it. Issue 146 was the only real fix and, at that point,
# was still not written.
# THE SIXTH-AND-A-HALF CASE DID NOT HAPPEN, AND THAT IS WORTH RECORDING TOO: the db/049
# round read the collected count off `pytest --collect-only -q` at the START of its
# documentation task, wrote it HERE, and deliberately did not restate it in HANDOVER,
# ROADMAP or its own section heading -- which is the exact act that created the sixth
# occurrence. Issue 146 (a test that reads this number and counts the suite) was still
# the only thing that would make prose unnecessary, and was still not written.
# THE SIXTH OCCURRENCE WAS CAUGHT IN REVIEW ON THIS BRANCH, and is issue 146: the
# re-measurement round wrote 1828 into THREE more places (HANDOVER, ROADMAP and its
# own section heading) while filing an issue about this line drifting. All three now
# point here instead of restating it -- a number with four homes has four chances to
# be the one that is stale, and prose alone has now failed six times.
# THE FIFTH OCCURRENCE WAS A NEAR MISS AND IS WHY THE COMMENT NOW NAMES
# A SECOND FAILURE MODE: the pregnancy/lactation spike (PR #127) added 16 tests
# (1644 + 16) and updated NO document at all -- not this line, not ROADMAP, not its own
# section, because it had none. A round that lands via a different agent will not have
# read this comment, so CHECK THE COUNT AT THE START OF A SESSION, not only at its end.
# THE SIXTH OCCURRENCE HAPPENED ANYWAY, AND THE START-OF-SESSION CHECK IS WHAT CAUGHT IT:
# db/047 and db/048 each added 2 tests and each updated only its OWN § "Verified:" line,
# so this line read 1790 for two rounds while the suite was at 1792 and then 1794. That
# is now SIX occurrences of one failure mode against a comment that has been rewritten
# twice to prevent it -- prose is not a gate. A test that reads this number and counts
# the collected suite would be, and it does not exist: filed as issue 146.
# If you add tests, change it HERE.) The DB-gated majority SKIP without this DSN, exercising
# none of the schema, floor, views or orchestrators -- so always run WITH it before
# claiming green, and never with -k or --deselect: a skip is not a pass, and a
# deselected failure is not a pass either.
# ⇒ THE SUITE DOES NOT RUN IN THE DATABASE THIS DSN NAMES (issue 153). Each session
# CREATEs `<dbname>_pid<pid>_<token>` beside it, migrates that, and drops it at
# teardown, so concurrent sessions on one DSN no longer drop each other's schema (two
# full runs at once: 3412 + 3412 green, 2026-11-15) and the named database's contents
# are never touched. The token is random: two containers sharing one server can share a
# pid. The DSN's role needs CREATEDB; a session killed before teardown leaves its
# database behind for a hand `DROP DATABASE`. A test wanting the migrated database's DSN
# takes the `_migrated` fixture; `_dsn` is the configured one.
DRUGREF_TEST_DSN='host=localhost port=5532 dbname=drugref_test user=postgres' uv run pytest

# `ruff check .` is now the RIGHT command (issue 66). It used to walk downloads/ and
# hang, which is why this line said `ruff check src tests` for six rounds; pyproject's
# extend-exclude drops downloads/ and docs-site/site, so the bare form runs in 0.18 s.
# ruff is pinned in the dev group, so this resolves the lockfile's version rather than
# whatever is on PATH, and CI runs the same command in its own `lint` job.
uv run ruff check .

# Reviewer GUI, including live queue and append-only working records.
cd reviewer-app
npm install
# What CI's `reviewer-app-frontend` job runs (issue 318): the type check, then vitest (223 tests).
npm run check
npm test
npm run build
npm audit
# src-tauri: what CI's `reviewer-app` job runs (issue 324 part 2); no npm build needed for it:
(cd src-tauri && cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked)
# reviewer-domain and reviewer-service: what CI's `rust` job runs in each (issue 317), no database needed:
#   cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked
# The reviewer-service live tests need a database at db/103 (drugref_test stops at db/078):
# createdb -T drugref_test a scratch copy, migrate it with db.apply_migrations, run
#   DRUGREF_REVIEW_TEST_DATABASE_URL=... cargo test -- --ignored --test-threads=1
# in reviewer-service/, then dropdb the copy. Full recipe: reviewer-service/README.md.
npm run tauri build -- --debug --no-bundle
cd ..

# Re-measure against the real releases, ~137 s WITH gsrs (~114 s without: the 2.05 GB
# dump adds ~23 s). TWO manual steps: unzip Core_MEDRT_XML.zip into downloads/MEDRT/, and
# put the GSRS dump at downloads/GSRS/dump-public-*.gsrs (307 MB gzipped, gitignored --
# `ruff check .` walks it and hangs, which is why the lint line above names src tests).
# The documented `ingest chain` invocation below RUNS (#60 is fixed): mesh-relations
# declares desc/supp `secondary` -- it still reads both files in full to resolve MED-RT's
# MeSH-keyed to_code, it just does not DATE them, so check_release_agreement stops
# comparing mesh's and mesh-relations' tags on a pair of files read, not claimed, by both.
# The guard still refuses two steps dating the SAME MED-RT bytes differently -- that
# disagreement was, and remains, real.
uv run drugref --dsn "$DSN" migrate
uv run drugref --dsn "$DSN" ingest chain --downloads downloads \
    --unii-release 26Feb2026 --medrt-release 2026.07.06 \
    --mesh-release 2026 --mesh-relations-release 2026.07.06 \
    --gsrs-release 2026-02-26
uv run drugref --dsn "$DSN" status      # loaded releases per (source, writer) + unfinished runs

# The per-source subcommands still exist and are still the right tool for a PARTIAL
# re-ingest (one feed, without re-running the others); only `chain` takes --downloads, so
# each of these names its own files. M=downloads/MEDRT/Core_MEDRT_2026.07.06_XML.xml,
# D='--desc downloads/mesh/desc2026.gz --supp downloads/mesh/supp2026.gz'.
uv run drugref --dsn "$DSN" ingest unii  --release 26Feb2026  --unii downloads/UNII_Records_26Feb2026.txt
uv run drugref --dsn "$DSN" ingest medrt --release 2026.07.06 --medrt "$M"
uv run drugref --dsn "$DSN" ingest mesh  --release 2026       --pa downloads/mesh/pa2026.xml $D
uv run drugref --dsn "$DSN" ingest mesh-relations --release 2026.07.06 --medrt "$M" $D
uv run drugref --dsn "$DSN" ingest gsrs  --release 2026-02-26 --dump downloads/GSRS/dump-public-2026-02-26.gsrs
```

CI runs the suite against a PostgreSQL 18 service container, and `conftest` **fails rather than skips** when `CI` is set — so
the DB layer can never go green by being skipped. **`.github/workflows/ci.yml` has FOUR jobs**: `lint` (`uv run
ruff check .`, since issue 66; before it no lint of any kind ran in CI and `ruff` was not even a project
dependency), `pytest`, `rust` (`reviewer-domain` and `reviewer-service`, live tests included; #317, #324 part 1)
and `reviewer-app` (`reviewer-app/src-tauri`; #324 part 2). The Rust toolchain pin is the workflow-level
`RUSTUP_TOOLCHAIN`, read by both Rust jobs.

- **Schema:**  `001` identity spine · `002` classification · `003` registry generalised · `004` contraindication projection ·
  `005` supersession/floor hardening · `006` `ci_axis` + view contract · `007` question registry · `008` gap views · `009`
  local (PBS) tier · `010` descendant expansion · `011` moiety admission evidence · `012` expansion-policy review round
  (`ci_class_subtree`) · `013` MeSH condition registry · `014` the two 5b contraindication relations + `condition_ci_axis` ·
  `015` condition read path · `016` `gap_unresolved_ci_object` · `017` that view re-keyed on `(upper(object_source),
  object_code)` (#41) · `018` the interaction debt round (`ingest_unmatched_ingredient.reason`, `ci_rule_partner_reach`,
  `contraindications_for_condition`) · `019` slice 5b.2 (the two indication relations, `condition_indication_axis`,
  `condition.scr_class`, the reach view, `indications_for_condition`, `gap_condition_without_indication`) · **`020`–`024` Plan
  C** (five curated accumulation tables + the generic overlay floor; `class_subtree` + two read views; four gap views + gap
  kinds 8–11; `023` the review round; `024` the hoisted DAG walk) · **`025` `ingest_run.writer` + `loaded_release` +
  `ingest_run_incomplete`** · **`026` the fourth `reason` (`contraindication_class`) + `gap_unmatched_ingredient`'s explicit
  tie-break** · **`027` the expansion policy on the overlay floor** (surrogate `policy_id`, `withdrawn`,
  `class_expansion_policy_current` and its four readers re-issued) · **`028` the composition tree** (Slice 3, +
  gap kind 12) · **`029` the curated overlay** (5c.1: `curated_interaction`, `curated_condition`,
  `curated_ddi_pair`, `curated_condition_ruling`, two gap views + `curated_target_unresolved`, gap kinds 13–14) ·
  **`030` signing** (5c.4: six tables, `curated_signature_status`, `signature_backdated`, and
  `signature_status` appended to both 5c.1 read views) · **`031`–`034` the ONC floor** (5c.2: the `ONCHIGH` source
  and `CI_EPC` axis + gap kind 15; the class × class candidate and overlay tables; both grains in one
  `curated_ddi_pair`; then the hot-path recovery that gave the class grain its own `ci_class_pair_subtree`) ·
  **`035` the class grain's detectors** (`severity_kind` + five CHECK→FK conversions, `class_pair_rule_reach`,
  `gap_uncurated_class_interaction_rule` + gap kind 16, `gap_unreviewed_expansion_root` widened to both grains,
  `curated_target_unresolved`'s third arm, `curated_ddi_pair.severity_rank`, `curated_grain_disagreement`,
  `curated_class_interaction` as a `signature_target_kind`) · **`058`–`061` class profiles** (`058`
  `curated_property_ruling`, append-only, one live ruling per key; `059` six read-only base views —
  `class_profile_member`, `member_property_record`, `member_ruling_oriented`, `member_property`,
  `member_property_negation`, `class_asserted_property`; `060` four class-level views — `class_property`,
  `class_property_member`, `class_member_peculiarity`, `class_subclass_only_member`; `061`
  `gap_unconfirmed_class_property` + gap kind 19 `unconfirmed_class_property`; `062` the final review's fixes —
  `class_property`'s `asserted_by` aggregated in its CTE, the gap view closed through `member_ruling_oriented`,
  re-issued COMMENTs on `class_property_member`, `class_member_peculiarity`, `member_property`,
  `class_asserted_property`) · **`063`–`065`** class-profile fixes (one orientation per pair; the eligible
  denominator; one-class reads pushable) · **`066` SPL class mentions** (`spl_advice_level`,
  `spl_class_occurrence`, `spl_class_statement_evidence`, `spl_class_statement`,
  `gap_unconfirmed_label_class_statement`; `class_profile_read` joins it) · **`080`–`081` the decision
  audit** (#258: `080` `curated_class_interaction_reach`, insert-only, `captured` = `at_ruling` | `backfill_db080`;
  `081` `release_build`, the insert-only sidecar to `release_manifest`, and the `current_release` drift view;
  `082` `curated_class_interaction_snapshot`, one insert-only marker per snapshotted ruling, #266).
  **Read the LATEST file that touches an object for its
  actual shape** — 004's relationship CHECK is replaced by 006's FK, 006's `ddi_candidate_pair` by 010's then 012's then
  027's, 016's `gap_unresolved_ci_object` by 017's, 008's/012's `gap_unpopulated_contraindication` and 008's
  `gap_unmatched_ingredient` by 018's, and 018's by 026's; 029's `curated_ddi_pair` by 030's, 033's, 034's and now
  035's, 029's `curated_target_unresolved` by 035's, and 012's/027's `gap_unreviewed_expansion_root` by 035's; the
  five severity CHECKs in 020/029/032 are 035's foreign keys; and **025's `ingest_run_incomplete` comment is 053's** (issue #159), which also gave `ingest_run.started_at` its `clock_timestamp()` default, both columns a `COMMENT ON COLUMN`, and the table its finishes-after-it-starts CHECK.
- **Migrations are immutable once applied — and immutability starts at MERGE.** `apply_migrations` records each file's
  checksum and raises if an applied file changed, so altering a MERGED migration (*including* re-issuing a `COMMENT ON`) means
  a new `db/NNN_*.sql`. One still on an unmerged branch may be edited — the ledger binds a *database*, not the repo — as
  `db/013`–`db/016` and `db/019` were; verify with a full run after any such edit.
- **Code:** `src/drugref/{ids,claims,classes,conditions,db,interactions,local,questions}.py` +
  `src/drugref/{indications,accumulation,provenance,cli,cli_chain,cli_policy,overlay,curation}.py` +
  the 5c.4 signing stack `src/drugref/{signing,keys,signatures,releases,release_verification,cli_signing,cli_signing_release}.py`
  + the curated READ surface `src/drugref/{curated_read,cli_status,cli_interactions}.py` — `curated_read` owns
  both reads of the graded overlay (`effective_grades_for`, `unrankable_severities`), `cli_status` owns the two
  later `drugref status` blocks, and `cli_interactions` is `drugref interactions` (db/038, issue 114)
  + the class-profiles surface (`db/058`–`db/065`): `class_profile_read.py` (the READ; pure dataclasses),
  `cli_class_profile.py` (`drugref profile class|drug|rule`; pure renderers, no SQL), `curation_property.py`
  (the `curated_property_ruling` writer) and `gap_sources_class_profile.py` (gap kind 19's vocabulary)
  + the SPL class-mentions surface (`db/066`): `ingest/spl_class_vocab.py` (builds the class match vocabulary;
  `is_matchable`, the APC exclusion and `EXCLUDED_CLASSES` live here), `ingest/spl_advice.py` (the PURE advice reader:
  phrase rules, scope order, `WITHHELD`, `NMI_TEMPLATES`), `ingest/spl_advice_scope.py` (the PURE scope finding it
  reads: sentences, heading blocks, PLR table rows, `scope_index`; split out by #216), `spl_class_evidence.py` (the
  class pass and its row writer inputs; also the R19 hygiene: shadowed/official-name key drops, effect-word and
  boundary drops) and `tools/spl_class_census.py` (the census whose output is the results record's tables)
  + the decision-audit surface (`db/080`–`db/082`, #258): `class_ruling_reach.py` (the reach snapshot writer,
  `audit_ruling`; `departed_reach` was deleted by #281), `archive.py` (the `DRUGREF_ARCHIVE` content-addressed
  store and its verifier), `release_archive.py` (`publish_archived`: build row, release record, curated export),
  `release_state.py` (the `current_release` read and the release header line), `cli_audit.py`
  (`drugref audit class-ruling|archive|replay|departures|lab-effects`; `departures` in `cli_departures.py`, the
  `lab-effects` query in `lab_effect_audit.py`) and `release_replay.py` (`replay`, `schedule`: rebuild a release
  into an empty database; its per-orchestrator `ADAPTERS` live in
  `replay_adapters.py`, and its `_Loader` in `replay_loader.py`)
  + the ever-graded surface (`db/083`; `db/084` the per-key ruling refresh; `db/085` their comments; `db/086` the
  ledger lock, #287; `db/087` the departure / leaver / acknowledgement SQL functions, #283; `db/088` acks as a
  signature target kind, #284; #281/#279):
  `graded_pairs.py` (`refresh`, `departed`, `leavers`, `pairs_to_acknowledge`, `acknowledge`: the ledger's whole
  Python API, thin callers of db/087 since #283; the reviewer service's `departures.rs` calls the same functions) and `cli_departures.py` (the `CHANGED SINCE REVIEW` banner `report_departures`, pure
  `format_departure`, `ack_hints`, `format_ack_signatures`, `drugref audit departures`, `EXIT_INCOMPLETE`);
  ack signing in the reviewer stack is `ack_signing.rs` in each of `reviewer-domain`, `reviewer-service` and
  `src-tauri`, plus `AckSigning.svelte`
  + `src/drugref/ingest/*.py`; seed data under
  `src/drugref/data/`; fixtures under `tests/fixtures/`. **`accumulation.py`** is Plan C's single writer plus the two PURE evaluation rules a
  consumer applies (`fires`, `group_fires`) — drugref publishes facts, never verdicts, but hands out the rules as code so
  "count the contributors" means one thing. **`interactions.py`** now carries TWO write disciplines under one docstring:
  rebuildable contraindication projections, and (since `db/027`) the append-only curator history — do not let a future writer
  inherit the wrong one. **`cli.py`** is the `drugref` console script; its pure half (`STEPS`, `build_parser`,
  `resolve_inputs` — which raises `InputResolutionError` on zero **or** several matches — and `selected_steps`) is tested
  without a database. The MeSH-keyed stack: **`conditions.py`** / **`indications.py`** (single writers),
  **`ingest/mesh_concepts.py`** (pure/streaming: **ConceptUI → record** resolution, the descendant closure, the tree-number
  DAG), and **`ingest/mesh_rel_run.py`** — the ONE orchestrator for both halves, reading two authorities (MED-RT states the
  rule, MeSH defines its object; #60's tension) and running `mesh_ci_relations.py` / `mesh_ind_relations.py` as passes. **Two
  orchestrators here is not a refactor away — it is impossible**: a `condition_parent` edge is derived by BOTH closures, so no
  `reason` discriminator can split it (#39 one layer deeper). **FIVE things live in exactly one place, and a test pins each**:
  `mesh.iter_records`, `ingest/checksum.py`, `db.clear_source_tables`, `provenance.py`, and — since the policy-surface debt
  round — `overlay.supersede`, pinned by `test_only_overlay_points_a_row_at_its_successor`. **`curation.py`** is
  slice 5c.1's curated-overlay writer, and since issue 76 also holds `unresolved_targets` — the READ that gives
  `curated_target_unresolved` a consumer, called by `drugref status`'s third block. `unresolved_targets`
  lives there rather than in `cli.py` because a Python-embedded reader of an append-only curated table is invisible
  to the `pg_rewrite` sweep that finds every other reader; a grep test per curated table pins that. Its class-grain
  detector counts (`class_grain_counts`, the fifth block's read) moved to **`class_grain_read.py`** under #177/#89,
  under the same rule. **`overlay.py`** is the append-only
  tier's one correction primitive (#59): `supersede(conn, table, pk_column, new_id, key_columns, key_values)`, the
  INSERT-then-point ordering every curated writer needs, now called directly by `accumulation.py`, `questions.py` and
  `interactions.py` rather than each restating it. **`cli_policy.py`** is the `drugref policy record|withdraw|show` operator
  surface (#61), split out of `cli.py` to hold CLAUDE.md's ~500-line rule; like `cli.py` it writes no SQL of its own.
  **`curated_read.py`** (`db/037`, issue 110) is the consumer-facing READ of graded drug pairs —
  `effective_grades_for` over `curated_ddi_pair_effective` — and it exists because a view with no caller is
  half a feature: db/035 shipped `severity_rank` and nothing in `src/` read it, so drugref never applied its
  own two-grain precedence. **NO PRECEDENCE LOGIC LIVES THERE**: the rule that chooses between two grains is
  stated once, in the view, so a consumer querying from any language gets it. Its own `ORDER BY` sorts a LIST
  of different pairs and is presentation, not that rule. It is a seventh module rather than four functions in
  `curation.py` (485 lines) purely to hold rule 4, and it must not migrate into `interactions.py`, whose first
  sentence is "The ONLY module that writes the interaction tables".
- Dev DSN: **stated once, in [`HANDOVER.md`](HANDOVER.md) § Current DSN** — it is a volatile machine detail, and CLAUDE.md
  and the `nextsession` skill both already send readers there. It used to be restated here under "update both", which is the
  same two-homes defect the standing rules above warn about. **THE CURRENT MEASUREMENT DATABASE IS
  `drugref_5c2g`** — `drugref_db038` plus `db/039`–`db/041` and one FDA-CYP ingest, kept as slice 5c.2g's
  measured record. **IT SITS AT `db/041`, NOT AT HEAD**, and that is deliberate: it is a measured record, so
  the review round verified `db/042`+`db/043` against a `TEMPLATE` copy rather than migrating it in place.
  That copy is what proved the cross-source abort was real — 419 rows, every `substance` NULL, 33 withheld
  rows in db/042's migration window, `register_from_gaps` raising `NotNullViolation` before the fix and
  returning 55 questions after it. **Anything re-measured here from now on must state which migration the
  database was on**, because the two answers differ. **`drugref_db038` is retained as its immediate before/after control** and remains the one
  to reproduce a pre-5c.2g claim on. **Two cautions about `drugref_db038` specifically, both measured:** its
  `ddi_candidate_pair` is **21,877**, NOT the 21,664 that several earlier sections quote from
  `drugref_policy`/`drugref_5c4` — a figure carries the database it came from; and it holds **8 stale
  `open_question` rows** for `uncurated_interaction_rule` (601 cached against a live 593), which is
  [#104](https://github.com/cairn-ehr/drugref/issues/104) and which any ingest heals, so a round measuring
  question counts on a database built from it must read them AFTER a first ingest, not before.
  It was `drugref_db037` plus `db/038` (the db/038 round: `effective_rank`, the
  unrankable-severity detector, and issue 117's `COMMENT ON` correction) applied through the documented
  `CREATE DATABASE ... TEMPLATE` + `drugref migrate` path, which is that workflow re-tested rather than assumed
  for the **fifth** round running. `drugref_db037` was `drugref_db036` plus `db/037`, `drugref_db036` was
  `drugref_db035` plus `db/036`, and `drugref_db035` was `drugref_db034` (built 2026-08-13 from the real
  releases against the merged migrations, clean ledger, issue 91's answer) plus `db/035`. **THREE CONTROLS ARE
  KEPT, and they answer different questions**: `drugref_db037` is `db/038`'s immediate before/after (the one to
  reproduce a `db/038` claim on), `drugref_db036` is `db/037`'s and holds the interleaved hot-path measurement,
  and **`drugref_db034` is the pre-`db/035` control** — the database that reproduced the `db/035` `status`
  regression (§ "The PR #107 review round") and the only one that still exercises the class-grain block's
  missing-view guard. Same discipline that keeps `drugref_5c4`. Named for its migration head so the claim is
  checkable: `SELECT max(filename) FROM drugref.schema_migration` → `038`, ledger **38 rows**. **Every count
  below is unchanged from `drugref_db034`** — `db/035` adds detectors and no content, `db/036` adds no SQL
  object at all, `db/037` corrects arithmetic in a grain that holds zero rows, and `db/038` adds one derived
  column that equals its source on every one of the 255 live rows plus a detector that is empty on a healthy
  database (§§ "The class-grain detector round", "The low-hanging-debt round", "The db/038 round").
  It reproduced **every** count and ingest summary in § "Slice 5c.1" **at the end of the chain**, and every
  projection figure in § "Slice 5c.2": chain + `ingest onchigh` + `curate onchigh`, and **nothing else** — no
  keys, no signatures, no published release, no exercise rows, which is also why it re-verifies **nothing from
  the signing layer**. Its state and every figure: § "The reference-database rebuild". The `TEMPLATE` +
  `drugref migrate` workflow was re-tested on it and works.

  **What it STILL HOLDS today is the post-curate state, NOT § "Slice 5c.1"'s chain-end figures — three of that
  section's five must-not-move counts have legitimately moved here, and reading them off this database without
  the qualifier is the mistake this bullet exists to prevent.** `substance_moiety` **19,438** and
  `gap_uncurated_condition_contradiction` **168** hold unqualified. The other three are post-`onchigh`:
  `ddi_candidate_pair` is **21,877** table-wide (5c.1's **21,664** is now the **MED-RT-scoped** count — write the
  scope, as § "Slice 5c.2" already learned to), `open_question` **21,848** (was 21,842), and
  `gap_uncurated_interaction_rule` **593** (was 595). The ladder table in § "The reference-database rebuild"
  gives each stage's value; quote from there, not from § "Slice 5c.1", for anything downstream of the chain.

  **`drugref_5c4` is now a KEPT CONTROL, not the database to read** (built 2026-08-10, migrated through
  `db/030`). It reproduced every count and ingest summary in § "Slice 5c.1" and § "Slice 5c.4" when its chain
  finished, and it is where the only hot-path `EXPLAIN ANALYZE` against a **populated, signed** overlay was
  taken — the one measurement `drugref_db034` cannot supply, which is why it is kept. **It does not still HOLD
  all of them** — two sentences claiming both stood here until the final review — and the distinction decides
  whether a figure may be read off it today: the 5c.4 end-to-end exercise afterwards left **two** curated
  interaction rows, three registered keys (one `compromised`, one `rotated`), two row signatures and one
  published release in it, all deliberately. The five must-not-move counts were taken **before** any of that and
  are unaffected (that slice added no projection); the two curated rows have since moved
  `gap_uncurated_interaction_rule` from **595** to **593** there. It also carries **no** `db/031`–`db/034`
  objects — 5c.2's `psql -f` workaround went into `TEMPLATE` copies that were dropped — so it cannot answer a
  two-grain question at all. Re-measure on a fresh build before quoting a gap count.

  **CORRECTED 2026-08-10 — `drugref_5c1m` IS EMPTY, and this file said otherwise for two rounds.** It used to read
  "`drugref_5c1m` holds the real releases with the MERGED `db/029` … the current measurement database and the one to
  read rather than re-running the chain." **False on this machine, and verified twice** (slice 5c.4 tasks 9 and 11):
  `schema_migration` max is `029_curated_overlay.sql` but `substance_moiety` is **0**. It has the schema and no data.
  The *figures* attributed to it are sound — both task 9 and task 11 independently rebuilt from `downloads/` and
  reproduced them exactly, which is stronger evidence than reading them back would have been — but **the claim about
  where they live was wrong**. The general lesson is in § "Standing rules": a state file naming a database as
  authoritative is asserting something checkable, and nothing checked it. **`drugref_5c1m` is the ONLY empty one**
  — task 11 probed all five and the other four carry `substance_moiety` **19,438** as claimed (`drugref_5c1` 029,
  `drugref_policy` 027, `drugref_ops` 026, `drugref_planc` 022), so this is one database's history, not a general
  rot. Either drop `drugref_5c1m` or rebuild it under a new name; do not quote it.

  **`drugref_5c1` is still the control and is still kept:** it was migrated
  from a `db/029` that the two review rounds then edited twice more, so its ledger records
  `f2420c5c1196b7fa439ed4a876c6ea4a00c821d90852ebd709416a2acb19bc89` where the merged file hashes to
  `4a5efb350cd9af2a2172e9c186af713784555813ea7039a7b36bad800f011004` — **the one home for both values, quoted whole
  because `db.apply_migrations` prints the first twelve characters** (`recorded f2420c5c1196..., now
  4a5efb350cd9...`), so its error text can be compared against this line as a string. `apply_migrations` refuses
  there permanently, and it is a *pre-merge* schema (hardcoded `relationship` CHECK, the stale `~739` in
  `COMMENT ON TABLE`, `pair_count` as `count(*)`, no `question_uuid` index). **KEEP IT — it is the control**, and the
  only artefact that can still show the merged `pair_count` differs from the shipped one (§ "Slice 5c.1"); the name
  is therefore claimed, so a rebuild follows the plan's `createdb` recipe under a NEW name. Same treatment as the
  three below, for the same reason. **`drugref_policy` holds
  the real releases WITH `db/027`** at every figure above — the #35 measurement database and the one to read rather than
  re-running the ~103 s ingest. `drugref_ops` is the pre-round baseline (its ledger holds a drifted `db/025`, so
  `apply_migrations` refuses there; reads are unaffected), `drugref_planc` the pre-Plan-C one — and now `drugref_policy` too:
  this round's own `db/027` edits landed after it was migrated, so its ledger also refuses `apply_migrations` (reads
  unaffected). **A verification database is never patched — rebuild it, under a new name**: for a drifted ledger
  `apply_migrations` refuses permanently, and the drifted copy is often the only control for what the edit changed
  (`drugref_5c1` is exactly that). Expect a drift whenever a migration is edited; expect to keep both sides.
- **`drugref_dur159` is the ingest-duration round's verification database** (2026-09-02, issue #159): built
  from **nothing** rather than from a template — `createdb` → `migrate` → `ingest chain` + `onchigh` +
  `fda-cyp` + `drugcentral` + `spl`, all nine feeds, because a template carries nine `ingest_run` rows written
  under the OLD meaning and the whole point was to measure new ones. **`drugref_dur159mixed` is its
  counterpart**: a fresh clone of `drugref_spl160fix` then `migrate`, i.e. the production upgrade path, and the
  only artefact showing `db/053` applying over rows that predate it (the CHECK validated all nine) and
  `drugref status` refusing to call their stamps a duration. Keep both.
- **`drugref_names` is the moiety-names round's verification database** (2026-11-14, #231): `createdb -T
  drugref_usnames`, migrated to `db/070`, one `ingest moiety-names` (UNII_Names 26Feb2026, 1,630 names).
  `drugref_test_names` was this branch's test DB. **Never patch it.**
- **`drugref_hygiene214` is the class-hygiene round's verification database** (2026-11-15, #214): `createdb -T
  drugref_ambig132`, migrated to `db/077`, SPL run 19 (`hygiene214`) is the shipped measurement; it also carries
  run 18, refused by the old class floor (an unfinished row, nothing written). `drugref_test_hygiene214` was this
  branch's test DB. **Never patch it.**
- **`drugref_names243` is the FDA-CYP official-names guard's verification database** (2026-11-15, #243):
  `createdb -T drugref_ambig132`, one plain `ingest fda-cyp`, then `TRUNCATE moiety_official_name`, one refused
  ingest and one `--allow-resolution-drop` ingest. **Its official names are gone, so never use it as a template.**
  `drugref_test_names243` was this branch's test DB.
- **`drugref_lab304` is the lab-reader tuning round's measurement database** (2026-11-29, #304): `createdb -T
  drugref_hygiene214`, migrated to `db/093`, one `ingest spl-lab` (SPL_LAB run 20, the tuned reader). It supersedes
  `drugref_lab294` (step 3's run 20) as the database the owner's clinical read samples from (`--seed 304`). **Never
  patch either.**
- **`drugref_quote294` is the quote-windows round's measurement database** (2026-11-29, #294): `createdb -T
  drugref_lab304`, migrated to `db/094`, one `ingest spl-lab` (SPL_LAB run 21: quotes, and the first full run of
  the reader with PR #306's review fixes). The `--seed 304` sample was drawn from run 20, not from this. **Never
  patch it.**
- **`drugref_classes385` and `drugref_items389` are the run-25 round's measurement databases** (2026-12-18,
  #385/#389): `drugref_classes385` = `createdb -T drugref_rulings356`, migrated to `db/102`, one `ingest spl-lab` with
  main at 1728f72 (SPL_LAB run 25: the four #385 classes); `drugref_items389` = `createdb -T drugref_classes385`, one
  `ingest spl-lab` with the #389 exemption (run 26). **Never patch either.**
- **`drugref_own358` and `drugref_rulings356` are the three-rulings round's measurement databases** (2026-12-17,
  #356/#355/#360/#358): `drugref_own358` = `createdb -T drugref_alias304`, migrated to `db/100`, one `ingest spl-lab`
  with main at 82cce5b (SPL_LAB run 23: the first run with the aliases, the own-class skip and the long headings, and
  the first to print `own_class_skips`); `drugref_rulings356` = `createdb -T drugref_own358`, one `ingest spl-lab` with
  the three rulings (run 24). Diff the two to see what the rulings moved. **Never patch either.**
- **`drugref_alias304` is the class-aliases round's measurement database** (2026-12-08, #304): `createdb -T
  drugref_quote294`, migrated to `db/099`, one `ingest spl` (SPL run 22, release tag `alias304`: the class aliases;
  430,491 class rows, the restated floor). Its SPL_LAB rows are still run 21's. **Never patch it.**
- **`drugref_excl248` is the class-exclusion census's check database** (2026-11-15, #248/#249): `createdb -T
  drugref_hygiene214`, migrated to `db/078`, no ingest. It shows `db/078`'s `NOT VALID` CHECK standing over run 19,
  which `VALIDATE` rejects. `drugref_test_excl248` was this branch's test DB. **Never patch it.**
- **`drugref_ambig132` is the FDA-CYP resolution round's verification database** (2026-11-14, #132, #135):
  `createdb -T drugref_role134`, migrated to `db/075`, one `ingest fda-cyp` (run 2026-05-29T14:00).
  `drugref_test_floor135` was this branch's test DB. **Never patch it.**
- **`drugref_role134` is the FDA-CYP pinned-headings round's verification database** (2026-11-14, #134):
  `createdb -T drugref_fdacyp226`, migrated to `db/074`, one `ingest fda-cyp` (run 2026-05-29T14:00).
  `drugref_test_heading134` was this branch's test DB. **Never patch it.**
- **`drugref_fdacyp226` is the FDA-CYP official-names round's verification database** (2026-11-14, #226):
  `createdb -T drugref_names`, migrated to `db/073`, one `ingest fda-cyp` (run 2026-05-29T14:00).
  `drugref_test_fdacyp226` was this branch's test DB. **Never patch it.**
- **`drugref_synonyms` is the MeSH-synonyms round's verification database** (2026-11-14, #231): `createdb -T
  drugref_names`, migrated to `db/071`, one `ingest mesh-synonyms` (MeSH 2026, 18,692 stored).
  `drugref_test_mesh` was this branch's test DB. **Never patch it.**
- **`drugref_allergy` is the allergy-groups round's verification database** (2026-11-09): `createdb -T drugref_profiles`,
  migrated to `db/069` (a COMMENT-only wording fix; `db/068` was left untouched because the ledger refuses a changed checksum), allergy groups ingested (MeSH 2026). `drugref_test_allergy` was this branch's test DB. **Never patch it.**
- **`drugref_classmentions` is the SPL class-mentions round's verification database** (2026-11-08): built from
  **nothing** at `db/066` (`createdb` → `migrate` → chain + `onchigh` + `fda-cyp` + `drugcentral` + `ingest spl`).
  **SPL run 17 is the shipped measurement**; the database also carries an aborted run 9 and the superseded runs
  10–16 (per-source rebuilds on the same DB). **Never patch it.** Reproduce the tables with
  `uv run python -m tools.spl_class_census --dsn "$DSN" --openfda downloads/OPENFDA`.
- **`drugref_profiles` is the class-profiles round's verification database** (2026-11-07): built from
  **nothing** at `db/061` — `createdb` → `migrate` → `ingest chain` + `onchigh` + `fda-cyp` + `drugcentral`,
  **no SPL** (not a property source), then migrated to `db/062` by the final review's fix wave, to `db/063` by the pre-merge review, to `db/064` by the follow-up round (#206), and to `db/065` by the
  #202/#209 round.
  `curated_property_ruling` is empty there. Commands, timings and every figure: [the results
  record](superpowers/specs/2026-11-07-drugref-class-profiles-results.md); re-run the cost figures with
  `tools/class_profile_census.sql`.
- **`drugref176` is the watershed round's (#176)** — from nothing, migrated to `db/054`, a real `ingest unii` and a hand-built
  **old-client** row (the issue's `pg_sleep(2)`, recorded as 666 µs): the `0.0s` → `unmeasured` correction
  beside a measured row. **db/054 was edited in #181's review, so `drugref176` carries the OLD checksum and
  REFUSES to migrate — rebuild it from nothing if needed.**
- **`drugref_notice174` is the SPL/role-split one** — chain + SPL as owner, then the same SPL ingest under role
  `drugref_app` (no ownership) twice, the second with `MAINTAIN`. **It still carries `drugref_app` and its
  GRANTs**, so it is the one database where the role split can be re-run (that round's record §1);
  **`options='-c role=…'` in a DSN runs an ingest AS another role** with no authentication story.
  `drugref_dur159`/`drugref_dur159mixed` are #159's, `drugref_spl160fix` (2 min 09 s) + `drugref_spl160`
  (12 min 51 s) show #160's 630 s, `drugref_spl051`/`drugref_spl` are #159's and the pre-`db/051` base,
  `drugref_dc049`/`drugref_dc101` DrugCentral's. **All of them predate `db/054` (and `db/055`/`db/056`, which add only triggers), so every runtime they show now
  reads `unmeasured` until re-ingested — intended, not a regression.** They also predate `db/057`: none has the `spl_run_census` table, so `status` exits 2 on
  each until migrated (and there is no backfill: those counts were never stored).
  **Never patch one — rebuild under a new name**; editing an APPLIED migration breaks every database carrying
  it (`apply_migrations` is checksum-immutable).
- **Upstream feed files are NOT committed** (`downloads/` is gitignored):
  - **MED-RT** — [NCI EVS](https://evs.nci.nih.gov/ftp1/MED-RT/) (`Core_MEDRT_*_XML.zip`); regenerate the fixture with
    `make_medrt_subset.py <xml> > tests/fixtures/medrt_subset.xml` (keep the endpoint redaction — a test enforces it).
  - **MeSH** — [NLM](https://nlmpubs.nlm.nih.gov/projects/mesh/MESH_FILES/xmlmesh/): `desc2026.gz`, `supp2026.gz`,
    `pa2026.xml`. NLM throttles per connection hard; a segmented byte-range fetch beats it ~18×. **No gunzip step since #40.**
    Regenerate 2b's with `make_mesh_subset.py downloads/mesh tests/fixtures/`, 5b's with `make_mesh_ci_subset.py
    downloads/mesh/{desc,supp}2026.gz tests/fixtures/` — **AFTER `make_medrt_subset.py`**, since its wanted set is read out of
    `medrt_subset.xml`: the first hand-picked version left every CI object resolving to nothing while both files looked
    healthy alone.
  - **PBS** — `pbs.gov.au/publication/schedule/2026/07/2026-07-01-PBS-API-CSV-files.zip?variant=3`: `?variant=3` is
    **required** or the server 404s, and files are UTF-8 **with a BOM** (`encoding='utf-8-sig'`). Ingest reads **only**
    `items.csv`; regenerate with `make_pbs_subset.py downloads/tables_as_csv/items.csv > …`.
  - **UNII** — `UNII_Records_*.txt` at the `downloads/` root is the file every parser reads; `UNII_Names_*.txt` beside it
    carries none of the gate's membership signals.
  - **GSRS** (slice 3) — `downloads/GSRS/dump-public-2026-02-26.gsrs`, **321,487,817 bytes gzip → ~2.05 GB**, JSON-lines
    with **two tab characters prefixing each line** before the `{`. Not linked from any static page: the URL
    (`https://gsrs.ncats.nih.gov/assets/downloads/dump-public-*.gsrs`) is held in the SPA's lazily-loaded JS chunk, so it
    changes without a redirect. 173,080 records / 168,002 UNIIs, and **all 19,438 drugref moieties are present (100%)** —
    the only bridge in this project that loses nothing, because GSRS is where drugref's UNII keys come from.


**Moved verbatim from HANDOVER (2026-11-28, #294 step 3):**

- **`drugref_allergy` is the allergy round's** — `createdb -T drugref_profiles`, migrated to `db/069`, allergy groups ingested
  (MeSH 2026); never patch it. Its test DB: `drugref_test_allergy`. `drugref_profiles` untouched at `db/065`.
- **`drugref_classmentions` is the previous round's** — built from nothing at `db/066` (chain + `onchigh` + `fda-cyp` +
  `drugcentral` + `ingest spl`). **SPL run 17 is the shipped measurement**; it also carries an aborted run 9 and
  superseded runs 10-16. **Never patch it**; census: `uv run python -m tools.spl_class_census --dsn ... --openfda downloads/OPENFDA`.
- **`drugref_profiles` is the class-profiles round's** — built from nothing at `db/061` (chain + `onchigh` +
  `fda-cyp` + `drugcentral`, no SPL), migrated to `db/065`, `curated_property_ruling` empty. **Its builds and figures are in the
  [results record](superpowers/specs/2026-11-07-drugref-class-profiles-results.md)**; re-measure #203 there (#202's figures: its §6 `db/065` addendum).

## The tech-debt loop (ported from cairn-ehr, 2026-12-09)

`/techdebt-loop` triages every open issue into `loop:*` labels, then launches `scripts/techdebt-loop.sh` detached. The
driver spawns one fresh headless `claude -p "/techdebt-next"` session per `loop:ready` issue. Each worker plans, does
TDD, runs the local gate, reviews twice, opens a PR, arms auto-merge and waits for it to land. State lives in GitHub
labels and PRs, so re-running after any interruption is safe. Logs and worktrees live in `~/.drugref-loop/`. Driver
tests: `bash scripts/tests/techdebt-loop-test.sh`. CI runs them in the `loop-driver` job, which is NOT one of the five
required checks and does not run shellcheck (0.9, which Ubuntu 24.04 packages, raises a false SC2218 on the test file
that 0.11 does not). So after any edit to the driver, the guard hook or either `techdebt-*` skill, whose prose the tests
pin, also run the tests and `shellcheck scripts/*.sh scripts/tests/*.sh` by hand. Design rationale: the cairn-ehr repo's
`docs/superpowers/specs/2026-07-29-techdebt-loop-skill-design.md`.

- **Three things must be true before the first run.** (1) "Allow auto-merge" is on in the repo settings. (2) The
  `protect_main` ruleset still requires all five CI jobs. Without required checks, `--auto` merges at once, before CI
  runs. Rulesets do not show in the branch-protection API (`repos/…/branches/main/protection` returns 404); probe
  with `gh pr checks <merged-pr> --required`. The driver runs that probe itself at launch and refuses to start (exit
  3) when the last three merged PRs list no required check at all. (3) A project `.claude/settings.json` allowlist
  exists. A headless worker cannot answer a permission prompt, so any command outside the allowlist ends the run as
  `failed-permission`.
- **Required checks do not bind the operator's login.** PR #363 itself merged with `pytest` still pending. The checks
  gate a worker only because it merges with `gh pr merge --auto` and never `--admin`. That is a hard rule in the worker
  skill, and the allowlist's `Bash(gh:*)` does not stop it, so `scripts/techdebt-loop-guard.sh` does: a PreToolUse hook
  that `.claude/settings.json` runs before every Bash call. It acts only when `TECHDEBT_OUTCOME_FILE` is set (a
  driver-spawned session; an interactive one is untouched) and blocks `gh pr merge` with `--admin` or without `--auto`,
  and any `git push` to `main`. It reads the command as text, so it stops a mistake and is not a sandbox
  (`uv run python` can still do anything). The real fix, if that ever matters, is a separate non-bypass GitHub login for
  workers.
- **The ruleset's `code_scanning` rule needs CodeQL results on every PR.** Until CodeQL default setup was switched
  on (2026-12-09) the rule could never pass. GitHub's own evaluation of the #363 and #365 merges reads
  `code_scanning: fail` ("Waiting for Code Scanning results"), and both landed only because the operator's merge
  bypasses the ruleset; a worker's `--auto` merge would have waited for ever. So a PR that sits `BLOCKED` with all
  five required checks green: suspect this rule first. The per-rule verdicts are in
  `gh api repos/cairn-ehr/drugref/rulesets/rule-suites`, which the worker allowlist denies, so the operator runs
  it. The `code_quality` rule passes. No drugref PR had merged by `--auto` on that date: watch the first
  `--max-issues 1` run for it.
- **The local gate is `scripts/run-db-gated-tests.sh`, never a bare `uv run pytest`.** Without `DRUGREF_TEST_DSN`
  most of the suite skips and pytest exits 0. A worker cannot write `VAR=… cmd`, because permission rules match
  command prefixes. The script sets the variable; its default DSN mirrors HANDOVER's "Current DSN" and must
  follow it. Two whole runs on 2026-12-09 took 3 min 08 s and 8 min 14 s, both inside the 10 min Bash cap a
  worker has. A worker that hits the cap splits the run by test-file path, and a run with path arguments skips
  the suite-count comparison by design, so the worker skill names that one skip as expected.
- **A worker never runs `ruff format`.** `main` is not formatted and CI checks only `ruff check .`; a format
  gate on "changed files" would fail on almost any file a worker touches.
- **Budgets are sized for this repo's 50-75 min CI**: a 4 h per-worker timeout, a ~100 min CI watch in the worker,
  and a 90 min adopted watch in the driver (`ADOPT_WAIT_SECS`). cairn-ehr's 3 h / 40 min / 30 min would count every
  slow-but-green run as a failure. Two failures in a row stop the whole run.
- **A failed `gh` is not an empty answer (#364).** The driver retries a failed list query up to three times (`gh_retry`)
  and logs `post-mortem could not query GitHub` when it still could not ask. It strips `loop:in-progress` only from an
  issue it has confirmed closed. It checks a worker's `dry` against GitHub itself and counts the cycle failed when the
  queue is not empty or could not be read. It stops with exit 2 when a `merged` or `skipped` issue comes back in the
  same run (the label did not change, so the loop would spend a session on it per pass, for ever). At launch it removes
  the `loop:in-progress` label (and nothing else) from closed issues whose `loop/<n>-*` PR merged, and names any closed
  issue that carries the label with no merged PR, for the operator to check by hand.
- **A killed gate run drops its database (#364).** `kill` sends SIGTERM, on which pytest used to die without teardown,
  leaving one `drugref_test_pid…` database per gate run the driver timed out. `tests/conftest.py` now turns SIGTERM into
  `pytest.exit` while the session database exists, so teardown runs as it does on Ctrl-C. Measured through the driver's
  own timeout with a headless session in between: the database was gone within 6 s. `kill -9` still leaks. List
  leftovers with `psql "<DSN>" -Atc "select datname from pg_database where datname like 'drugref_test_pid%'"`.
- **`loop:agent-filed` is the provenance gate.** Workers run under the operator's gh login, so the issues they file
  pass the author gate. Neither skill makes such an issue eligible until the operator removes the label.

## Repo facts

- GitHub `cairn-ehr/drugref` · default branch `main` · **AGPL-3.0** · attribution in `NOTICE`, whose MED-RT/MeSH *scope*
  claims 5b and 5b.2 each corrected (5b.2's names all **six** MeSH-keyed predicates). **Plan C, the ingest-operability round
  and #35 add no source, so `NOTICE` is unchanged.** Rules: CLAUDE.md + `nextsession`.
- Public docs site: `docs-site/` (MkDocs Material) → `docs.drugref.org`, deployed by `.github/workflows/docs.yml`; `uv run
  --group docs mkdocs build --strict -f docs-site/mkdocs.yml` is its test. Its **Design decisions** section holds *living*
  records and is **where a standing correction to an artefact that cannot be edited — an immutable spec, or a MERGED
  migration's prose — goes**. **Twenty-two** live there (re-count with `ls docs-site/docs/decisions/*.md` and
  SUBTRACT `index.md`, which is the section's landing page and not a record — 23 files, 22 records; the count read
  "eleven" for two rounds because that subtraction was never written down here, and "fourteen" for many rounds after
  it because no round that added a record re-counted); a reversed decision is removed, not tombstoned.
