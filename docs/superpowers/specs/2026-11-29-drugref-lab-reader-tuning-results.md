# drugref — lab effects, reader tuning (#304): results record

**Date:** 2026-11-29 · **Issues:** [#304](https://github.com/cairn-ehr/drugref/issues/304) under
[#294](https://github.com/cairn-ehr/drugref/issues/294) step 3 · **Before:** the
[first-ingest results record](2026-11-28-drugref-lab-effects-ingest-results.md) (its figures and rules are not
repeated here) · **Database:** `drugref_lab304` (`createdb -T drugref_hygiene214`, migrated `db/078`–`db/093`,
then one `drugref ingest spl-lab` run: SPL_LAB run 20). No migration; same corpora as step 3 (openFDA 2026-08-22,
DailyMed 2026-08-21). Quote windows are still the next round.

## 1. What changed (each item pinned by a test sentence shortened from a mis-read row of the step-3 sample)

| #304 item | change | module |
|---|---|---|
| 1. bleeding time | the `bleeding` term refuses "bleeding time(s)" (possessive `\w*+`, so "bleedin" cannot backtrack past the refusal) | `spl_lab_terms` |
| 2. co-medication | new cues "concomitant / concurrent / combined use of", "co-administration of"; the **earliest** drug or class after the cue wins (it was drugs first); a drug inside a lab term ("serum potassium"), inside a matched class name, or directly before receptor / antagonist / inhibitor / blocker / agonist is skipped; **no co-medication is read from a table**; the subject's own drugs take in moieties sharing its first word (`with_salt_siblings`) | `spl_lab_read`, `spl_lab_run` |
| 3. interference | `interferes.assay` also reads "false prolongation" and "reagent(s)" | `spl_lab_read` |
| 4. preconditions | "contraindicated in …" and "history of …" before the term read `not_an_effect` **ahead of** a causal verb; a causal verb inside the history gap ("history of ulcers may develop bleeding") keeps the claim | `spl_lab_read` |
| 5. monitoring | adds "observe(d) closely for", "closely observ…", "alert for the signs", "baseline … measurements / determinations"; "well monitored" no longer fires | `spl_lab_read` |
| 6. non-claims | `not_read` for a "(see …)" cross-reference title or a "defined as" / "Grades:" definition just before the term, an animal finding, "X may result from …", and a table row of zeros after the term | `spl_lab_read` |

### Builder's calls for the owner

1. **No co-medication from a table.** In step 3's sample, 5 of the 11 adverse-reactions-table readings carried a wrong
   co-medication: another table's regimen, or the subject itself. One was right (mesna's ifosfamide), and that one
   is lost. **A combination-regimen table now reads as the drug alone**, which overstates what a regimen table says
   (3 of those 5 tables do name a real partner). Reading a regimen from a table's caption is a separate rule, not
   attempted here.
2. **First word as the salt link.** "diclofenac sodium" and "diclofenac" are separate registry moieties until #67
   lands. The shortcut also joins "insulin glargine" to "insulin lispro". It only drops a candidate, but the next
   drug or class named after the cue may then be read instead. A counter-ion first word ("sodium", "potassium",
   "methyl", …) is never a stem (PR #306 review).
3. **The new non-claim rules read `not_read`, never `not_an_effect`.** A reading the reader declines stays in the
   read view (design spec 2.5), so a wrong rule loses a role, not an effect. Of the #304 rules, only the
   contraindication and history rules can remove a reading from the view (the older rule 8 precondition can too).

**PR #306 review fixes, after the run and the sample below.** The figures in §2 and §3 measure the reader BEFORE
these; none is re-measured. A reason clause ("because …", "since … may produce", "…: fetal hemorrhage has been
reported") stops the contraindication reach; the history rule needs the term within two words of "history of";
"risk for" counts as "risk of"; the bleeding-time refusal and the class-head check no longer cross punctuation; the
animal and assay-interference cues apply to the term's clause (up to ";"), not the sentence; the other-cause rule
needs a modal or present form ("may result from", "results from"); "change from baseline" is not monitoring; a
`<th>` row header is a cell for the zero-row check. Every change makes fewer readings leave the view or move from
a role to `not_read`. Follow-ups: #307 (which decline rule gave a `not_read`), #308 (term patterns cross sentence
ends; rule 8 hides "had <term>").

## 2. The run (2026-11-29)

| figure | step 3 (`drugref_lab294`) | tuned (`drugref_lab304`) |
|---|---|---|
| labels / wordings / subjects | 205,678 / 220,448 / unchanged | same |
| readings | 508,900 | **503,425** (5,475 "bleeding time" mentions are no longer terms) |
| causes · not_read · monitoring | 413,818 · 62,456 · 21,775 | 401,097 · 62,684 · **26,178** |
| not_an_effect · more_dangerous · interferes | 8,839 · 1,314 · 698 | **11,191** · 1,314 · **961** |
| readings with a co-medication: drug · class | 31,048 · 2,403 | 34,019 · **9,837** |
| statements (`lab_effect_label_statement`) | 7,765 over 1,656 drugs | 7,739 over 1,655 drugs |
| worklist (`gap_unconfirmed_label_lab_effect`) | 4,608 | 4,603 |
| coverage: stated · examined_nothing_found · not_examined | 4,759 · 27,595 · 239,778 | 4,753 · 27,601 · 239,778 |
| wall clock / peak RSS | 10 min 30 s / 7.7 GB | 10 min 16 s / 8.1 GB |

The class co-medications quadrupled, mostly from two sources. One is the NSAID boilerplate "concomitant use of
oral corticosteroids or anticoagulants" (Anticoagulants 800 → 3,033; Corticosteroid [EPC] 2,512, which the step-3
scorer gave as the right answer for ibuprofen). The other is "potassium-sparing diuretics" in potassium sentences
(1,355).

**Test set: 62 of 68 reproduced, 4 contradicted, 2 missing. Unchanged, and the same six rows**
(first-ingest record §4).

**The step-3 sample re-read in the tuned run** (same text key, offset and term): 16 roles fixed, 0 broken. 15
co-medications changed. 11 are now right. Three tables moved from a wrong drug to null, but their tables do name a
partner (gemcitabine's carboplatin, pembrolizumab's platinum regimen, docetaxel's prednisone), so they are still
wrong. One right reading was lost (mesna's ifosfamide, to the table rule). Losartan is unchanged and still wrong:
null where NSAIDs is right, because the class vocabulary has no key for "NSAIDs". This set was tuned on, so it is a
regression check, not a measurement.

## 3. Fresh precision sample

Drawn by `tools/lab_effect_sample.py --n 100 --seed 304` (same strata and unit as step 3). The scorer was a separate
reader, given the role definitions and the sentences, not the rules or the tuning. It was a different reader from
step 3's, so the two rates differ by scorer as well as by the tuning.

| question | step 3 (seed 294) | tuned (seed 304) | Wilson 95% lower bound |
|---|---|---|---|
| is it a drug effect at all | 80 / 100 | **86 / 100** | 77.9% |
| … of the readings in the read view (all but `not_an_effect`) | 80 / 97 | 86 / 98 | |
| role, where one was read (`not_read` excluded) | 74 / 92 (80.4%) | **80 / 88 (90.9%)** | 83.1% |
| direction, on the effect rows | 80 / 80 | 86 / 86 | 95.7% |
| co-medication (null when none is named counts as right) | 80 / 100 | **90 / 100** | 82.6% |

By section (n · effects · role right / wrong / not read · co-medication wrong): boxed 12 · 11 · 11/0/1 · 0;
warnings & cautions 11 · 11 · 10/0/1 · 1; warnings 11 · 8 · 8/3/0 · 0; precautions 11 · 11 · 10/0/1 · 3;
lab-test interference 11 · 10 · 6/1/4 · 3; laboratory tests 11 · 8 · 8/0/3 · 0; drug interactions 11 · 9 · 9/0/2
· 3; adverse reactions 11 · 10 · 10/1/0 · 0; adverse-reactions table 11 · 8 · 8/3/0 · 0.

Both `not_an_effect` readings were right (ketorolac contraindication, naproxen history). Of the 12 `not_read`, 6
were rightly declined (a negation, cross-reference titles, physiology, withdrawal bleeding) and 6 were real effects.
The scorer marked 22 rows as close calls (8, 13, 16, 21, 30, 31, 33, 35, 39, 44, 46, 53, 72, 77, 80, 83, 84, 86,
88–90, 99). Footnotes and captions are the main judgement call: grouped-term footnotes and table captions were
scored as effects (88–90), definition footnotes as non-effects (80, 99). Scoring those alike moves 3–5 rows.

**What remains** (added to #304; none is the size "bleeding time" was):

1. **Co-medication named before the term or as a heading** (9 of 10 co-medication errors): "Corticosteroids,
   ACTH: … hypokalemia", "Drugs that interfere with hemostasis (e.g., NSAIDs …)", "with ARBs, aldosterone blockers,
   heparin" lists that have no cue, and the class word "NSAIDs", which the class vocabulary lacks.
2. **`not_read` on real effects** (6), including a trial count, an SSRI class statement, SIADH as a mechanism, a
   placebo-comparison rate, and "potentiates the anticoagulant", which is still no cue (step 3 noted it for
   metronidazole).
3. **Table captions and footnotes read as `causes`** (3): a CTC grade threshold, a "fatal bleed" endpoint
   definition, a "Non-Hemorrhagic" caption. The definition rule needs "defined as" or "Grades:" directly before the
   term, and these word it otherwise.
4. **Preconditions** (2): pre-existing hyponatremia, which makes indomethacin more dangerous, and a "patients with
   bleeding ulcers" caption.
5. **Interference** (1): telavancin's PT/INR assay artefact reads `causes`, because it does not say "false".
6. **Another drug or no claim** (2): lisinopril's sentence about captopril, and advice to rule out non-drug causes
   of bleeding.

Scored rows (facts and short notes, no label prose):
[`2026-11-29-drugref-lab-reader-tuning-sample-scored.jsonl`](2026-11-29-drugref-lab-reader-tuning-sample-scored.jsonl).
The sentences regenerate from `drugref_lab304` with the tool and `--seed 304`.

## 4. What is left for step 3

- **Quote windows**, under their own 25% budget trigger and never for `drug_interactions` (owner-scoped).
- **The owner's clinical read** of this sample, which replaces step 3's as the one to read, and confirmation of the
  builder's calls (§1 here and §2 of the first-ingest record).
- #304's remaining items (§3), only if the owner wants another round before quotes.
