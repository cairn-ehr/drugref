# drugref — lab effects, quote windows (#294 step 3): results record

**Date:** 2026-11-29 · **Issue:** [#294](https://github.com/cairn-ehr/drugref/issues/294) step 3 · **Before:** the
[reader-tuning record](2026-11-29-drugref-lab-reader-tuning-results.md) (its figures and rules are not repeated
here) · **Migration:** `db/094` · **Database:** `drugref_quote294` (`createdb -T drugref_lab304`, migrated
`db/094`, then one `drugref ingest spl-lab` run: SPL_LAB run 21, 10 min 39 s). Same corpora (openFDA 2026-08-22,
DailyMed 2026-08-21).

## 1. What shipped

| piece | what it does |
|---|---|
| `spl_lab_wording_quote` (`db/094`) | the lab ingest's quote windows: db/051's columns and CHECKs, source `SPL_LAB` only |
| `spl_lab_wording_quote_budget` (deferred constraint trigger) | db/051's three rules on this table's denominator (summed windows ≤ `ceil(0.25 × char_count)`, no overlap, none past the end), **plus a fourth: no quote on a wording any label of the run carries in `drug_interactions`** |
| `lab_effect_label_evidence` | gains `quote_text` and `quote_start` (appended): the stored window containing the span, NULL when none does |
| `ingest/spl_lab_quote.py` (pure) | chooses which spans feed `spl_quote.quotes_for`, unchanged; the orchestrator writes the windows after the label sections and reports `quotes` / `quoted_chars` |

The trigger is copied, not generalised, so that changing one budget never changes the other. Tests watch it refuse
each rule (`tests/test_spl_lab_quote.py`), and a test reads the deployed trigger's source to check that it states
the same share and names the same section as the Python.

## 2. Builder's calls for the owner

1. **"Distinct" means the reading, not the term.** db/051's rule windows the first occurrence of each distinct
   moiety, because a moiety is the DDI ingest's statement unit. Here the statement unit is (analyte, direction,
   role, co-medication), so the window goes to the first occurrence of each distinct (term, direction, role,
   co-medication). **Measured both ways on the full corpus:**

   | key | windows | stored (mean of a quoted wording) | budget used | statements with a quote |
   |---|---|---|---|---|
   | term (first build) | 148,944 | 5.1% | 10.9% | 82.2% |
   | **reading (shipped)** | **181,084** | **5.8%** | **13.4%** | **94.9%** |

   With the term key, "hyperkalemia" first read as a cause left its later *monitoring* reading with no window. The
   reading key costs 0.7 points of a wording and closes almost all of that gap.
2. **`not_an_effect` readings earn no window** (a precondition never reaches the read view). `not_read` readings do,
   because they are on the curator worklist.
3. **A wording carried in `drug_interactions` by ANY label is never quoted**, including where another label
   carries the same bytes in a quotable section. Wordings are de-duplicated across sections, and the DDI ingest
   already quotes interactions sections up to 25%. The trigger checks this against the run's own
   `spl_lab_label_section` rows, so it does not depend on the DDI ingest having run.

## 3. Measured (run 21)

- **Wordings:** 220,448 read; 83,733 carry an effect reading; **9,619 of those are excluded** (carried in
  `drug_interactions` somewhere); 74,114 quotable; **73,547 quoted** (567 quotable wordings are too short for any
  ±60 window to fit their budget).
- **Stored:** 181,084 windows, 26,754,001 characters. That is 2.5 windows per quoted wording; **5.8% of a quoted
  wording on average** (median 4.3%, max 25.2%; above 25% only through `ceil` on short wordings); 3.3% of all
  quotable characters; 13.4% of the budget the determination allows. The DDI ingest's figure is 20.5%, because an
  interactions section names many moieties and a lab section names few terms.
- **Coverage:** 99.4% of first term occurrences sit inside a window. **94.9% of the 7,717 statements**
  (`lab_effect_label_statement`) have at least one quoted citing occurrence. By strongest section:

  | strongest section | statements | with a quote |
  |---|---|---|
  | boxed_warning | 251 | 100.0% |
  | warnings_and_cautions | 2,405 | 99.8% |
  | warnings | 385 | 99.2% |
  | precautions | 685 | 100.0% |
  | drug_and_or_laboratory_test_interactions | 13 | 92.3% |
  | laboratory_tests | 21 | 95.2% |
  | **drug_interactions** | **410** | **10.5%** (excluded by rule; the 10.5% are cited elsewhere too) |
  | adverse_reactions | 3,533 | 99.6% |
  | adverse_reactions_table | 14 | 100.0% |

- **Read view speed:** `lab_effect` 0.66 s with the quotes loaded (`drugref_lab304`, no quote table: 1.07 s; the
  join costs nothing measurable).

**Run 21 is also the first full run of the reader with PR #306's review fixes** (the reader-tuning record says its
run predates them). Readings: `not_an_effect` 11,191 → 8,308, `causes` 401,097 → 406,776, `not_read` 62,684 →
60,029, `interferes` 961 → 820. Statements: 7,739 → 7,717. **Test set unchanged: 62 reproduced, 4 contradicted,
2 missing.** The tuned sample (`--seed 304`) was scored on run 20 and was not re-drawn.

## 4. What is left for step 3

- **The owner's clinical read** of the tuned sample, and confirmation of the builder's calls (§2 here, §1 of the
  tuning record, §2 of the first-ingest record).
- #304's residual patterns, only if the owner wants another round.
- Then **step 4**: review and signing in the reviewer app; the Rust service must also snapshot class reach.
