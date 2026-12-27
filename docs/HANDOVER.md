# HANDOVER — drugref

> **The volatile half: where we are right now.** Regenerated at the end of every working session
> (nextsession rule 9) and kept **under 130 lines**, so a rewrite costs nothing.
>
> **THIS LINE IS THE ONLY HOME FOR THAT NUMBER.** Do not restate it in `CLAUDE.md`, a skill, or elsewhere.
> A bound is a vocabulary like any other, and this repo has repeatedly lost rounds to one rule kept in two
> places.
>
> **The stable half is [`PROJECT-NOTES.md`](PROJECT-NOTES.md)** — traps, state by layer, commands, schema and
> code map. Edited in place, under no bound. Slice sequencing is [`ROADMAP.md`](ROADMAP.md); canonical what/why
> is in the immutable specs under [`superpowers/specs/`](superpowers/specs/).

## ⇒ NEXT

**Issue 406 is built, its pull request is open** (`db/110`; PROJECT-NOTES § "The ingest "no effect" list is confirmed in
the app"). **The first command that writes `withdrawn` or `answered` (issue 275) goes through `questions.set_state`.**
**A test that commits to a SEEDED table restores it itself.** **After each ingest a signed-in reviewer confirms the
app's Ingest "no effect" list**: publish refuses until then, and no command can do it. **Curators may work the
`interacts_with` questions** on a database with `db/109`+. **⇒ NEXT (agent): nothing queued.** **⇒ OWNER:** (1) Confirm
the "builder's calls" in § "Four owner rulings of 2026-12-24"; still to confirm: issues 394–396, 321. (2) Review issue
406's pull request, walk its screen, confirm its builder's calls. (3) Close issues 96, 97, 98 and 99: `db/035` fixed all
four (checked 2026-12-24). (4) Walk both screens on a scratch copy of `drugref_items389` at `db/110`, judging issue 400.
(5) Issue 204, later, if wanted: a class "yes" confirmed for every member (its design, §5, option C). (6) **Make issue
124's check required** (branch protection: `pr-body / closing-keywords`), or it blocks no merge. (7) **Issue 421**, with
issue 275 (no effect before its first writer): a put-away question is still missed when its gap closes and reopens
between two ingest starts; a call at every ruling write, or a database trigger. **In a PR description a close is meant
only alone on its own line; elsewhere write "issue N". A new single-live table uses `forbid_multiple_live_assertions`,
under READ COMMITTED; a new CLI write of one joins `tests/test_cli_lost_races.py` and prints `db.refusal`; a new ruling
write in the service commits through `decision_targets::commit_ruling` (a lab-effect one runs `no_effect::settle`
first). Service `lib.rs` is near 500 lines: new service code goes in a child module. A screen that branches on why a
request failed: `invokeChecked`, and a code, never text. A field an older service may not send: an `Option`, and the
screen says "unavailable".** **Standing (§ Debt round 3):** a new reader of `curated_lab_effect` goes in
`tests/test_lab_effect_reader_contract.py`; a new authenticated route in one of the three lists in
`router_validation_tests.rs`; **a live test seeding an admin follows `live_accounts.rs`**; a reviewer-app pure helper, a
test in `src/lib/*.test.ts`. Suite total: **only** PROJECT-NOTES § "How to run / test".

**Step 4 ✅** (PROJECT-NOTES § "Lab effects: reviewer review and signing", § "class rulings"). A ruling takes effect when
SAVED, not signed. **Live Rust tests need `db/110`+** (service README). **Not done:** biotin rulings; live GUI walk. **⇒
OWNER, step 4's calls to confirm:** co-medication choices are "none" plus those the pair's labels/rulings name (no free
search); the preview does not predict which readings a ruling closes; `reviewed_by` stores the display name (after a
rename, re-saving writes a new revision); a pair with no readings left refuses a new key, an existing ruling stays
revisable; evidence capped at 200 per pair; a `not_read` reading never pre-fills a role. **Classes:** a new class ruling
needs a member reading on the analyte; the typed count above 200 members applies to withdrawals too. **Open (spec
§12):** may a ruling hide readings only when it cites the pair's question? **⇒ OWNER, #294 step 3** ([tuned
results](superpowers/specs/2026-11-29-drugref-lab-reader-tuning-results.md)): (a) the clinical read of the `--seed 304`
sample on `drugref_lab304` (§3: effect 86%, role 90.9%, direction 100%, co-medication 90%; Wilson lower bounds 77.9 /
83.1 / 95.7 / 82.6); (b) confirm the builder's calls (tuned §1: no co-medication from tables, first word as the salt
link, non-claims read `not_read`; step-3 §2: OTC skipped, combinations to no drug, the adverse-reactions rules, the
precedence; **quotes §2**: windows keyed on the reading not the term, none for `not_an_effect`, none for any wording a
label carries in `drug_interactions`).

**⇒ STANDING (#258):** `DRUGREF_ARCHIVE` (absolute path; unset = no archive I/O, and publish warns the release is NOT
reconstructable). **Publish refuses on any run ingested before the archive was set**: build production from nothing with
it set. **Only the lab databases (§ Current DSN) carry `db/079`+.** No `ruff format`. **Never VALIDATE `db/078`'s
`NOT VALID` CHECK. No `-p no:cacheprovider` in full runs.**

**⇒ OWNER:** **#263** (under #25): an archive on a PBS-ingesting database holds the encumbered PBS file and its release
record lists the PBS run; fine node-local, decide before archives are shared. **#244** (brand → composition: *Augmentin*
finds nothing, so its amoxicillin is never allergy-checked): owner design pass; SPL (public domain, on disk) has brand
names + ingredient UNIIs, not Australian-only brands. **Still owed (#231/#232):** the exclusion list applies to search
(*glucose* does not find dextrose); from #227: glance at the exclusions and the 12 shadowed names. **From #270:**
profiles put reviewers' names, qualifications and bios into the archive; fine node-local, decide before archives are
shared (with #263). **#275**: the question bookkeeping and accumulation tables are not exported; the coverage guard will
NOT fire for their first writer. Decide with that writer.

**⇒ CARRY TO cairn-ehr's allergy slice (do not edit that repo from here):** `no-match` is NOT "safe" for
cross-reactivity: case (c), cefalexin for a penicillin allergy, answers `no-match` (no cross-reactivity rule yet, for
any beta-lactam). `unplaced` means "not checked" (30% of prescribable moieties). The group is `structural-seed`, not
clinically reviewed, and the read says so.

## ⇒ DO THIS NEXT

0. **Allergy groups (owner):** (a) who reviews the allow-list so `structural-seed` can come off; (b) when does case (c)
   come, and at what grain (R1 side-chain groups vs blanket); (c) **#223**: the registry's `RXNORM_IN` lacks MED-RT's
   RxCUIs for ampicillin / amoxicillin / nafcillin sodium / Penicillin, which blocks any MED-RT `has_SC` join.
1. **Owner's clinical read of the class-mentions round's precision sample** (results record, "Precision sample" and "Gates").
   Trade-offs to decide:
   - Sentence-scope avoid / monitor are withheld by EXACT agreement. Most disagreements were the machine reading
     STRONGER than the label (the safe direction). Should the gate count safe-direction disagreement, and
     re-admit those levels?
   - Contraindicated reads stronger than the label in 22 of 100 (safe direction; zero read lower). Acceptable?
   - **#220**: withheld readings are stored as `not_read`, so no curator ever sees them. Store the level, and
     put withheld strength readings on the worklist? (Also decide **#221**.)
   - The reader's two conventions: "Reserve concomitant prescribing ..." reads `avoid` (4,638 spans);
     "separate administration" reads `adjust_dose`. Keep, or change?
   - Wilson lower bounds are below 90% at n = 50 (results record gate table): is a larger sample wanted?
2. The still-owed **clinical read of the class-profiles results §5** (beta blockers, ACE inhibitors, SSRIs);
   **then** write its docs-site *Design decisions* record (living decisions only).
3. **Owner design calls on #203** (MED-RT "Unknown ..." catch-all classes; near-universal properties such as
   `CI_with Drug Hypersensitivity`). Whatever is chosen, "not confirmed" stays "not confirmed".
4. **Owner questions**: should an ASSERTED property passing down to a subclass honour a `class_expansion_policy`
   deny (today not: db/060, db/065)? May a `curated_interaction` cite the gap-19 `interacts_with class` question
   about the same pair (today the guard says no; from #207)?
5. **Owner design call on #239** (625 `INN` claims are not the INN): rename to UNII's `[INN]` name, and what rule
   for the 74 that collide with another moiety's display name and the 99 hydrate forms? A rename ripples into
   onchigh's name check, the FDA-CYP / SPL name keys, the `moiety_official_name` snapshot and Cairn's search.
   Likely also a PBS-bridge recall gap (Australian names follow the INN; not measured).
   **Owner design calls from #214:** **#245** (turn the dropped "non-X" spans into statements about the complement
   group: which parent class to subtract from) and **#246** (a class word continuing into a differently spelled
   longer class, e.g. "catecholamine-depleting drugs" on `Catecholamine [EPC]`: no mechanical rule found).
   Both likely need hand evaluation. **#214 stays open** for "drugs with X effects" (dropped by R19's head rule; a
   with/having exemption) and "consider alternative therapy" as an avoid phrasing: both move figures, owner call.
6. **#155** (PK-axis classes): this round answers it by exclusion (the MED-RT PK and APC axes are never matched).
   Owner to close it or say what remains.
7. Still open on their own triggers: #164, #169 (SPL); `5c.5` pregnancy/lactation is gated on a clinician review
   that has not happened. From #258: **#265** (drift scope: needs a node-local source list, owner input).

## Open follow-ups

Full ledger: [PROJECT-NOTES § "The standing open-issue ledger"](PROJECT-NOTES.md). **Open: #285, #385, #400, #421;** **open from #258: #260, #263, #265**. **#214, #244, #245, #246.** **Open from allergy groups: #223, #224.**
**Open from class profiles: #203. From class mentions: #220, #221.** **#239**, **#164**, **#169**, **#155**, **#102**;
**#67** (salt↔base) blocks a grain; **#158**, #148, #152, #128/#129, #94. Before production: re-run every parser on
current releases **with `DRUGREF_ARCHIVE` set**, resolve #17, the three rule-6 deeds (#6, #25, GSRS).

## Current DSN

- Test-only DSN: `host=localhost port=5532 dbname=drugref_test user=postgres` (`DRUGREF_TEST_DSN`; never for reviewer
  accounts or GUI data). Pytest uses a per-session copy (#153): concurrent sessions are safe; the role needs CREATEDB.
- **The lab databases** (never patch any): `drugref_items389` (SPL_LAB run 26) ← `drugref_classes385` (`db/102`, run 25)
  ← `drugref_rulings356` (run 24) ← `drugref_own358` (`db/100`, run 23) ← `drugref_alias304` (`db/099`, SPL run 22) ←
  `drugref_quote294` (`db/094`, run 21) ← `drugref_lab304` (`db/093`, run 20: the `--seed 304` sample). **Scratch, not
  in it:** `drugref_no321`, issue 321's synthetic timing seed (`db/103`): never a template (use `drugref_items389`).
- **Every older named database** (`drugref_hygiene214` SPL run 19, `drugref_excl248`, the FDA-CYP / names chain, the
  allergy / class rounds', the pre-`db/054` ones; `drugref176` REFUSES to migrate) is in PROJECT-NOTES § "How to run
  / test". **Never patch one; rebuild under a new name. Never use `drugref_names243` as a template.** Create a test
  DB with `createdb` first (pytest creates its session copy beside it).
- Corpora: `downloads/OPENFDA/` (14 partitions, 2026-08-22), `downloads/DAILYMED/` (6 Human Rx parts, 2026-08-21,
  17.6 GB). **`downloads/` is gitignored, so every SHA-256 is in the mining record §2**: verify against that table.
