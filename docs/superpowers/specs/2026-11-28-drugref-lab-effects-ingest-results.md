# drugref — lab effects, the first label ingest: results record

**Date:** 2026-11-28 · **Issue:** [#294](https://github.com/cairn-ehr/drugref/issues/294) step 3 of 4 ·
**Design:** [lab-effects design](2026-11-27-drugref-lab-effects-design.md) (its figures and rules are not repeated
here) · **Database:** `drugref_lab294` (`createdb -T drugref_hygiene214`, migrated `db/078`–`db/093`, then one
`drugref ingest spl-lab` run: SPL_LAB run 20). Scope agreed with the owner for this round: the ingest without quote
windows. Quotes and their budget trigger are the next round.

## 1. What was built

- `ingest/spl_lab_terms.py`: the 14 term patterns, keyed by `term_id` and pinned to `lab_effect_term`. A substring
  prefilter (`TERM_KEYWORDS`; each keyword is pinned as necessary by a test) cut partition 1 from 83 s to 34 s
  with identical readings.
- `ingest/spl_lab_read.py`: role, direction and co-medication per term, read from the sentence (`spl_advice_scope`'s
  splitter). Rules in precedence order: `causes.adverse_reactions_table`, `interferes.assay`, `more_dangerous.*`,
  `monitoring.instruction`, negation (`not_read`), `causes.verb`, `not_an_effect.precondition`,
  `causes.adverse_reactions_section`, otherwise `not_read`. A co-medication is the first drug, else class, named
  **after** a co-administration cue in the same sentence, never ambiguous, and never the label's own subject.
- `ingest/spl_lab.py`: one pass over openFDA reading all nine graded sections; the subject rule; `combination`.
- `spl_lab_evidence.py` (COPY writers, clear order), `ingest/spl_lab_run.py` (the orchestrator), `drugref ingest
  spl-lab` (in `cli_spl.py`), the replay adapter, and `db/093` (below).
- `tools/lab_effect_testset.py` and `tools/lab_effect_sample.py`: the two measurements in §3 and §4.

## 2. Decisions made in this step (builder's calls, for the owner to confirm)

1. **Which labels:** prescription labels and labels with no `openfda` block. OTC labels (`HUMAN OTC DRUG`) are
   skipped and counted. An unkeyed label reaches a drug only through the DailyMed **Human Rx** release, so an
   unkeyed OTC label is filed `absent_from_dailymed` and attributed to nobody.
2. **Combination labels** (more than one moiety on the resolved route) are kept, with no moiety and resolution
   `combination` (`db/093`), so their readings reach no drug and the count is visible. No attribution rule yet.
3. **Subject resolution vocabulary** (`db/093`): db/051's five routes plus `combination`, with the
   resolved-iff-moiety CHECK and one subject row per label.
4. **The adverse-reactions rules are positive evidence, not a default:** a bare listed term reads `causes` only
   when the wording opens with the "ADVERSE REACTIONS" heading or is the section's HTML table.
5. **Role precedence** interferes > more_dangerous > monitoring > causes. A sentence that says both "may cause"
   and "monitor" reads `monitoring`.
6. **`effective_time` is text** (`db/093`), as db/051 stores it: the first real run aborted at the label COPY on
   openFDA's `"2009103009"` (ten digits) against db/091's `date` column.
7. **The direction is the term's own.** Every seeded term carries its direction in its wording; no scope override.

## 3. The run (2026-11-28, openFDA 2026-08-22 + DailyMed 2026-08-21)

| figure | value |
|---|---|
| records read | 262,032 |
| labels kept | 205,678 (skipped: 49,577 not prescription, 6,777 no graded section) |
| distinct wordings / label sections | 220,448 / 511,707 |
| DailyMed targets | 170,935 |
| subjects (labels) | openfda_unii 31,646 · dailymed_active_moiety 12,804 · dailymed_active_substance 41 · **combination 5,523** · absent_from_dailymed 155,365 · unresolved 299 |
| readings (occurrence rows) | 508,900: causes 413,818 · not_read 62,456 · monitoring 21,775 · not_an_effect 8,839 · more_dangerous 1,314 · interferes 698 |
| readings with a co-medication | 31,048 drug · 2,403 class |
| statements (`lab_effect_label_statement`) | 7,765 over 1,656 drugs |
| worklist questions (`unconfirmed_label_lab_effect`) | 4,608 |
| coverage states (all moieties × analytes × directions) | stated 4,759 · examined_nothing_found 27,595 · not_examined 239,778 (9.8 s) |
| wall clock / peak RSS | 10 min 30 s / 7.7 GB |

**75.5% of kept labels reach no drug** (`absent_from_dailymed`): openFDA does not key them and the DailyMed Human
Rx release does not carry them. This is #301's population, now measured through the ingest's own
subject rule; it is a coverage gap of the release pairing, not of the reader.

Readings by rule: causes.verb 276,148 · causes.adverse_reactions_section 95,234 · causes.adverse_reactions_table
42,436 · monitoring.instruction 21,775 · not_an_effect.precondition 8,839 · more_dangerous.risk_factor 774 ·
interferes.assay 698 · more_dangerous.term_predisposes 540. Bleeding is 41% of all readings (206,691).

## 4. Against #294's test set

`tools/lab_effect_testset.py` reads the **read view** for each (effect, drug) of the source evaluation's test set.
**62 of 68 reproduced, 4 contradicted, 2 missing, 0 not in the registry.** Every potassium, sodium, creatinine,
bleeding and platelet row is reproduced, digoxin's `more_dangerous` among them.

| row | verdict | why (read from the statements) |
|---|---|---|
| amiodarone, INR high (with warfarin) | contradicted | read only as `monitoring` ("monitor PT/INR"), by the monitoring > causes precedence |
| miconazole, INR high | missing | no resolved single-drug miconazole label states it (topical/OTC products) |
| trimethoprim, INR high | missing | no INR term in trimethoprim's own labels |
| cyclophosphamide, doxorubicin, carboplatin: neutrophils low, "more dangerous / monitoring" | contradicted | the labels state myelosuppression as `causes` (doxorubicin: 3 labels, `not_read`). Knowingly: the test set's role is the consumer's protocol view, the labels' is the drug effect |

**Co-medication on the INR rows:** only fluconazole's statement carries warfarin (151 labels, precautions).
Metronidazole and voriconazole state the INR rise with no co-medication, because "potentiates the anticoagulant
effect of warfarin" is no cue in the reader's list. The statement is still listed (as standalone `causes`).

## 5. Precision sample

Drawn by `tools/lab_effect_sample.py --n 100 --seed 294`: 12 from boxed warnings, 11 from each other section,
unit = one reading in one section of a resolved label. Scored by a separate reader not given the rules, on four
questions: is it a drug effect at all, role, direction, co-medication.

| question | correct | rate | Wilson 95% lower bound |
|---|---|---|---|
| is it a drug effect at all | 80 / 100 | 80.0% | 71.1% |
| … of the 97 readings that reach the read view (all but `not_an_effect`) | 80 / 97 | 82.5% | |
| role, where one was read (`not_read` excluded: 8) | 74 / 92 | 80.4% | 71.2% |
| direction, on the effect rows | 80 / 80 | 100% | 95.4% |
| co-medication (null when none is named counts as right) | 80 / 100 | 80.0% | 71.1% |

By section (n · effects · role right / wrong / not read · co-medication wrong): boxed 12 · 10 · 11/1/0 · 1;
warnings & cautions 11 · 10 · 9/1/1 · 0; warnings 11 · 8 · 9/2/0 · 1; precautions 11 · 9 · 8/3/0 · 4;
**lab-test interference 11 · 8 · 3/4/4 · 1**; laboratory tests 11 · 8 · 7/3/1 · 0; drug interactions 11 · 9 ·
9/0/2 · **7**; adverse reactions 11 · 9 · 9/2/0 · 1; adverse-reactions table 11 · 9 · 9/2/0 · **5**.

All three `not_an_effect` readings were right (preconditions), so the one reading that leaves the read view hid
no real effect in this sample. Of the 8 `not_read`, 3 were real effects (a QT risk factor; two prothrombin-time
rises).

**Systematic errors, in order of size** (each a tuning item, filed as #304):

1. **"Bleeding time" read as bleeding** (7 of 20 non-effects): a platelet-function test, not haemoglobin low. The
   term needs a `bleeding time(s)` exclusion. This is most of the two lab sections' weakness.
2. **Co-medication cues miss lists and "of X with Y"** ("with NSAIDs, aspirin, warfarin", "co-administration of
   NSAIDs with ACE inhibitors"), 14 rows; and **7 wrong attachments**: the subject under another name (diclofenac
   sodium, gemcitabine, docetaxel: `own_moieties` holds the moiety, the label names the salt or the table repeats
   it), a drug from another table, and two lifted from non-drug phrases ("serum potassium" → potassium,
   "angiotensin II receptor antagonist" → angiotensin II).
3. **Interference not read when the label says the reading is false**: daptomycin's "false prolongation of
   prothrombin time … with certain reagents" read `causes` three times. `interferes.assay` needs "false
   prolongation" and reagent wording.
4. **Preconditions after "contraindicated in … hemorrhagic diathesis" / "history of" variants** read `causes`
   (ketorolac, nabumetone).
5. **Monitoring wording not covered** ("observe closely for", "be alert for the signs", "baseline … measurement"),
   and one false `monitoring` from "well monitored studies".
6. **Non-claims read as `causes`**: cross-reference titles, endpoint and grade definitions under tables, animal
   findings, general physiology, a table row reporting zero events.

The scoring is one reader's, not yet the owner's clinical read; the scorer flagged rows 15, 22, 24, 43, 52, 59,
63, 70 and 91 as close calls. Scored rows (facts and short notes, no label prose):
[`2026-11-28-drugref-lab-effects-sample-scored.jsonl`](2026-11-28-drugref-lab-effects-sample-scored.jsonl); the
sentences regenerate with the tool and `--seed 294`. **Tool fix from this sample:** the sentence window is now centred on the term (it was cut from the
scope start, and six table rows lost the term past 1,200 characters).

## 6. What is left for step 3

- **Quote windows** under their own 25% budget trigger, never for `drug_interactions` (owner-scoped to next round).
- **Owner's clinical read** of §5 and confirmation of §2's calls.
- Reader tuning (§5, #304), then a re-run and a fresh sample.
- Step 4: the Rust reviewer service must write the class-ruling reach snapshot.
