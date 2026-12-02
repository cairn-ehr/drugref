# drugref — drug effects on laboratory values: source evaluation

**Date:** 2026-11-27 · **Issue:** [#294](https://github.com/cairn-ehr/drugref/issues/294) (requested by
ReportTriage) · **Status:** source evaluation, step 1 of 4. The model, read view and gap view are the next
document; nothing is ingested yet. **Measured with:** `tools/lab_effect_survey.py` (openFDA export of 2026-08-22,
14 partitions, SHA-256s in the [mining record §2](2026-08-24-drugref-slice-5c3-spl-mining-measurement.md)) and the
`drugref_allergy` database (MED-RT 2026.07.06, MeSH 2026).

## 1. The question, and the owner's rulings so far

ReportTriage ranks incoming laboratory reports, partly by the patient's medicines. It needs drugref to say, for
a substance or a class, which analyte is affected, in which direction and in which **role**. It also needs a
gap view, so that "drugref has no statement" can be told apart from "drugref says there is no effect".

**Owner rulings (2026-11-27):**

1. **Record and grade, the consumer filters ("A").** drugref records label statements with a strength grade
   taken from the section they appear in. Restricting it to effects a curator judged clinically salient ("B")
   is the later refinement, once there are more curators.
2. **A fourth role: the result itself is unreliable.** A substance can make a result untrustworthy, or not
   comparable with the usual reference range, without changing the patient's physiology. Clinicians find this
   hard to anticipate. The consumer side is tracked as
   [ReportTriage#36](https://github.com/cairn-ehr/ReportTriage/issues/36).

So the model needs four roles: **causes** the abnormality; makes it **more dangerous**; defines a
**monitoring protocol**; **interferes** with the result (false reading, or a reference range that no longer
applies).

## 2. Licences

Rule 6 (CLAUDE.md) is a blocker, not a cleanup. Sources already in drugref keep their clearance as recorded in
`NOTICE`. The new sources were checked on 2026-11-27 against the publisher's own page. **The LiverTox page refused
a second automated fetch (captcha), so its quote comes from that one check; re-read it by hand before the ingest
that uses it.** LOINC's terms were read in full from the licence text the owner supplied (2026-11-27); §2.1.

| Source | Licence, as stated by the publisher | Verdict for drugref tables |
|---|---|---|
| openFDA `drug/label` | "public domain and made available with a Creative Commons CC0 1.0 Universal dedication", except content "clearly marked by a warning" (open.fda.gov/terms) | **Clear**, as already used (`NOTICE`). Label prose is written by the manufacturer, so drugref stores the facts it extracts and short quotes (the existing SPL quote budget), not bulk text |
| DailyMed SPL | NLM: government works "may be freely used"; content contributed by others "may" be copyrighted | **Clear on the same terms**, as already used (`NOTICE`) |
| MED-RT | public domain (VA), already ingested | **Clear** (`NOTICE`) |
| MeSH 2026 | NLM Terms and Conditions, already ingested | **Clear** (`NOTICE`) |
| LiverTox (NIDDK, NCBI Bookshelf NBK547852) | "This publication is in the public domain"; "copyright free" | **Clear with conditions**: exclude figures marked "Reprinted with permission"; bulk download from the LitArch FTP (`livertox_NBK547852.tar.gz`), never by crawling the Bookshelf; credit NIDDK |
| DILIrank 2.0 / DILIst (FDA NCTR) | no licence of its own; FDA site policy: "not copyrighted. They are in the public domain" | **Clear**, from fda.gov, not from the journal papers (copyrighted) |
| LOINC (Regenstrief) | free to "use, copy, or distribute ... for any commercial or non-commercial purpose", subject to terms that forbid changes, derivative works and one field of use (§2.1) | **Usable under its own licence, never inside the AGPL tables** (§2.1). Not needed for the model, by owner ruling (§6) |
| MedDRA (MSSO) | "may not grant any sublicense nor publish nor otherwise distribute MedDRA to a third party"; names "open-source platforms, publicly accessible datasets" as violations (MSSO statement, 2026-05-20) | **Blocked** |
| OnSIDES v3.1.1 | data CC BY 4.0, but every effect is a MedDRA code | **Blocked as data** (MedDRA). The method stays usable (MIT), as PROJECT-NOTES already records |
| SIDER 4.1 | CC BY-SA 4.0, but its effect terms are MedDRA; frozen since 2015 | **Blocked as data** (MedDRA) |
| CTCAE v6.0 (NCI) | NCI text "free of copyright", but "Each CTCAE v6.0 term is a MedDRA v28.0 LLT" | **Uncertain**: the grading text is clear, the term strings and LLT codes are not. Not needed for this work (thresholds stay in ReportTriage) |
| Young's *Effects of Drugs on Clinical Laboratory Tests*, Lexicomp, Micromedex, CLSI EP07 tables | proprietary | **Barred** |
| AMT, SNOMED CT, ATC | barred from drugref tables already | **Barred** |

### 2.1 LOINC, read in full

The owner supplied the full licence text on 2026-11-27. It is more permissive about **distribution** than the
first check suggested, and it changes none of the §6 rulings:

- **Distribution is allowed.** "portions of the Group 1 Artifacts or Group 3 Artifacts may be incorporated into
  other products and services, such as ... data dictionaries, online terminology services, software programs",
  provided the product carries the fixed LOINC notice, keeps third-party copyrighted content out (or complies
  with it), and gives every extracted item "the corresponding identifier from LOINC ... and ... the
  corresponding LOINC display name".
- **Its terms are not free-software terms.** It forbids changing "any contents of, any fields", creating
  "derivative works ... without the prior written permission", and use "for the purpose of developing or
  promulgating a different standard for identifying patient observations". A field-of-use restriction and a ban
  on modification cannot be passed through AGPL-3.0 (§10 of the AGPL forbids imposing further restrictions on
  recipients). So LOINC content can travel **beside** drugref, as a separate work under its own licence and
  notice. It cannot be **part of** the AGPL-licensed tables.
- **The Part File carries SNOMED CT.** "The LOINC Part File ... include[s] SNOMED Clinical Terms", and SNOMED CT
  is barred here. If drugref ever references LOINC, it uses LOINC Table codes (`LOINC_NUM` with
  `LONG_COMMON_NAME`), never Part numbers, and only codes whose `EXTERNAL_COPYRIGHT_NOTICE` is empty.
- **The field-of-use clause binds the design.** drugref's analyte concepts must not be **derived from** LOINC. If
  they were, a drugref analyte list could be read as "a different standard" built from LOINC material. They are
  derived from MeSH conditions (§6, ruling 2), so the clause does not reach them.
- **Consumers are unaffected.** LOINC codes "may be used in electronic records and electronic messages in
  conjunction with laboratory test results ... without the need to include this Copyright Notice". ReportTriage
  matching its own LOINC-coded results to drugref analytes is that use.

**No openly licensed dataset dedicated to drug effects on laboratory values, or to assay interference, was
found.** The content has to be extracted (labels) or curated.

## 3. What each candidate holds, measured

### 3.1 US labels (openFDA): the main source for all four roles

`tools/lab_effect_survey.py` reads every record (262,032) and keeps human prescription labels with exactly one
substance: **32,998 labels, 1,931 substances**. A combination label is skipped, because its warning cannot be
attributed to one ingredient. For each substance and effect it keeps the **strongest** section that mentions
the effect, in the order boxed warning > warnings and cautions > warnings > precautions > laboratory tests >
drug interactions > adverse reactions > adverse reactions table.

**These are mention counts, an upper bound.** "Do not use in patients with hyperkalemia" mentions the effect
without saying the drug causes it. A statement-level reader will find fewer. The patterns read potassium as a
measured analyte (serum, plasma or blood potassium, or a potassium level), so a potassium salt in a product name
is not counted; "creatinine clearance" dosing text and "platelet aggregation" are excluded the same way (each
pinned in `tests/test_lab_effect_survey.py`).

**The population is the openFDA-keyed subset, not every US prescription label.** Of the 262,032 records, 175,458
have no `openfda` block, so the survey cannot tell their product type or substance and skips them (36,375 of them
carry a boxed warning or a warnings and cautions section); a further 49,577 are not prescription labels, 3,340 are
combinations and 659 name no substance. The tool counts each reason. Resolving the unkeyed labels through
DailyMed, as the ingest does, is [#301](https://github.com/cairn-ehr/drugref/issues/301). The two misses below
were checked against the unkeyed labels by product-name prefix, and both hold.

**Test set (the 10 rows in #294, expanded to 68 drug × effect checks with common class members):** 66 are
found in the label, 63 of them in a boxed warning or a warnings or precautions section. The two misses are
structural, not signal failures:

- **aspirin**: no single-substance prescription label (US aspirin is OTC). The unkeyed aspirin labels in
  prescription format are all combinations (with dipyridamole, omeprazole, or caffeine and dihydrocodeine);
- **trimethoprim and the INR**: the warfarin warning sits on the sulfamethoxazole/trimethoprim combination
  label, which the survey skips. The unkeyed single-substance trimethoprim labels do not mention the INR either.
  Combination labels need an attribution rule (§5).
- *(Addendum, 2026-12-03, #301: on the resolved population the **aspirin miss was the filter**, the
  trimethoprim one holds. See the addendum at the end of §3.1.)*

Weak spots: trimethoprim and creatinine is found only in adverse reactions. naproxen and creatinine, furosemide
and creatinine, and trimethoprim and potassium reach only precautions. Amiodarone, the azoles and metronidazole
state the INR effect in precautions or drug interactions, which is the right place for an interaction seen through
a laboratory value. Carbimazole is not US-marketed, so methimazole stood in.

**Over-inclusion, and what the grade does about it** (substances, of 1,931, with any mention, and with a
mention in the boxed warning or a warnings section):

| Effect | Any mention | Boxed or warnings | Boxed only |
|---|---:|---:|---:|
| potassium high | 223 | 76 | 5 |
| potassium low | 403 | 179 | 9 |
| sodium low | 283 | 82 | 2 |
| creatinine high | 571 | 215 | 22 |
| bleeding | 852 | 411 | 68 |
| INR high | 297 | 80 | 3 |
| neutrophils low | 618 | 241 | 16 |
| platelets low | 746 | 245 | 14 |

The grade cuts each list to between a quarter and a half. **It does not make a salient list on its own**: 245
substances mention low platelets in a boxed warning or warnings section. This is the expected cost of ruling A.
Ruling B (curated salience) is what closes it, and the read view must carry the grade so the consumer can filter
meanwhile.

**The interference section** (`drug_and_or_laboratory_test_interactions`) is present for only **161
substances**. In an evenly spaced sample of 41:

| Reading | Count | Examples |
|---|---:|---|
| a false reading or method interference | 20 (2 of them imaging, not laboratory) | cephalosporins and urine glucose (copper reduction); fosinopril and one digoxin RIA kit; oxaprozin and benzodiazepine immunoassays; maltose and GDH-PQQ glucose strips; flucytosine and creatinine methods |
| a real change that shifts the reference range | 10 | oestrogens, progestins and androgens on binding globulins and total T4; IM lidocaine and CK; positive Coombs with cephalosporins |
| empty or "none known" | 5 | |
| another section misfiled by openFDA | 6 | atropine, tucatinib, zolmitriptan |

So the section is the right place for the fourth role, and often names the **method** ("tests that use
Benedict's and Fehling's solutions"), which matters because interference is usually method-specific. But it is
thin. Interference statements also appear in other sections. Biotin, the most common real-world case, has no
prescription label at all. The fourth role will need curated additions sooner than the other three.

**Addendum, the resolved population (2026-12-03, [#301](https://github.com/cairn-ehr/drugref/issues/301)).**
`tools/lab_effect_survey.py --dsn` keys every label by the subject the lab ingest recorded for it
(`spl_lab_label_subject` on `drugref_lab304`, SPL_LAB run 20 over this same export and DailyMed 2026-08-21). That
is the DDI subject rule, DailyMed included, with a multi-moiety label filed as a combination. The population grows
from **32,998 labels and 1,931 substances to 44,491 labels and 2,311 moieties**: 31,646 through openFDA's UNIIs,
12,804 through DailyMed's active moiety and 41 through its active substance (the salt). Skipped: 155,365 absent
from the DailyMed Human Rx release, 49,577 not prescription labels, 5,523 combinations, 299 unresolved, and 6,777
with none of the ingest's sections (`no_section`, as the ingest counts them; `not_in_ingest` is 0). 29,132 skipped
unkeyed labels still carry a prescription-format section: 27,823 are absent from the DailyMed release (a release
gap, not a resolution gap), 1,035 are combinations, 176 unresolved and 98 `no_section` (the section present but
blank).
**2,311 counts moieties at drugref's grain, where a salt is its own moiety (#67):** 439 of the names also appear
with a salt suffix (abacavir and abacavir sulfate), so there are at most about 1,870 distinct drugs (fewer where
one base has several salts).

- **Test set:** 67 of 68 found (was 66), 64 in a boxed warning or a warnings or precautions section (was 63).
  **aspirin** has one single-substance prescription label, resolved through DailyMed, that names bleeding in
  warnings and cautions: the miss above was the openFDA-keyed filter. **trimethoprim and the INR still
  misses**: its two DailyMed-resolved labels do not mention the INR either. Furosemide and creatinine moves from
  precautions to warnings and cautions, so it leaves the weak spots; potassium chloride and potassium high moves
  from warnings to warnings and cautions.
- **Over-inclusion** (moieties with any mention / boxed or warnings / boxed only; keyed → resolved). The grade
  still cuts each list to between a quarter and a half:

| Effect | Any mention | Boxed or warnings | Boxed only |
|---|---:|---:|---:|
| potassium high | 223 → 277 | 76 → 102 | 5 → 7 |
| potassium low | 403 → 491 | 179 → 208 | 9 → 9 |
| sodium low | 283 → 348 | 82 → 101 | 2 → 2 |
| creatinine high | 571 → 687 | 215 → 261 | 22 → 23 |
| bleeding | 852 → 1,061 | 411 → 506 | 68 → 88 |
| INR high | 297 → 394 | 80 → 102 | 3 → 4 |
| neutrophils low | 618 → 760 | 241 → 293 | 16 → 22 |
| platelets low | 746 → 931 | 245 → 288 | 14 → 20 |

- **The interference section** is present for 256 moieties (was 161); the sample above was not re-read.

### 3.2 MED-RT: a partial seed, with the role always missing

Against 26 test-set pairs checked in `drugref_allergy`:

- **`CI_with`** (already ingested as `moiety_condition_contraindication`) matches **11 of 26**: spironolactone
  and eplerenone with hyperkalaemia; desmopressin with hyponatraemia; warfarin, apixaban and clopidogrel with
  haemorrhage; methotrexate and clozapine with neutropenia; heparin, enoxaparin and methotrexate with
  thrombocytopenia. It has none of the ACE inhibitors, ARBs, NSAIDs or trimethoprim for potassium, none of the
  diuretics for potassium or sodium, no SSRI, no carbamazepine, no digoxin, and no kidney injury.
- **`CI_with` does not say the role.** Under Hyperkalemia it lists drugs that cause it (potassium salts,
  potassium-sparing diuretics). Under Hypokalemia it lists QT-prolonging drugs (sotalol, dofetilide, pimozide),
  which low potassium makes more dangerous. Under Neutropenia it lists drugs that cause it (cytotoxics) next to
  clozapine (a monitoring protocol). A reviewer must assign the role every time.
- **`induces`** (`moiety_induced_condition`, 154 rows) matches **none** of the test set.
- **The physiologic-effect axis gives mechanism-level seeds.** `Decreased Renal K+ Excretion [PE]` has 48
  members: the ACE inhibitors, the ARBs, amiloride and spironolactone. That is most of the potassium-high row.
  But `Increased Renal K+ Excretion [PE]` has 5 members and no loop or thiazide diuretic. The axis is uneven, so
  it can only be a seed, never a basis for "no statement means no effect".

### 3.3 LiverTox and DILIrank: the liver tests, with a time to onset

Not downloaded. Neither is in the test set. LiverTox is the one source found that states a usual **time from
starting the drug to the effect** (its latency field), which #294 asks for "where known". Its A–E likelihood
score is a grade the read view could carry. DILIrank gives a per-drug DILI concern class. Both are clear (§2).
Worth a later ingest for ALT, AST, ALP and bilirubin. Not first.

### 3.4 What no clear source gives

- **Time to effect** for anything except liver injury. Labels state it only occasionally ("within the first 3
  months" for agranulocytosis). It stays nullable and is curated.
- **Australian-only medicines and wording** (carbimazole). TGA product information is not checked or cleared
  here. That is the local tier's question (Slice 8).

## 4. The grain the sources speak at

- **Subject:** labels speak for one product, which resolves to a moiety through the existing SPL subject
  resolution. MED-RT speaks for moieties and classes. The test set speaks mostly in classes ("thiazide
  diuretics"), so class statements and `class_subtree` (which already answers "is this moiety in this class,
  including subclasses") are needed from the start.
- **Object:** an analyte plus a direction. Labels speak in clinical terms ("hyperkalemia", "agranulocytosis",
  "bleeding"), not analytes. drugref's MeSH `condition` registry already holds the clinical terms (Hyperkalemia
  D006947, Hypokalemia D007008, Hyponatremia D007010, Neutropenia D009503, Agranulocytosis D000380,
  Thrombocytopenia D013921, Hemorrhage D006470, Acute Kidney Injury D058186, Chemical and Drug Induced Liver
  Injury D056486). The analyte mapping still has to be authored: "hyperkalaemia" is potassium high, but
  "bleeding" reaches haemoglobin low only through a pathway, and "INR high" only with warfarin present.
- **Conditional statements:** the INR row is an interaction with a co-medication (warfarin), seen through a
  laboratory value. The model needs an optional co-medication condition. That should reuse the
  interaction layer's subjects, not a new vocabulary.
- **Interference:** analyte plus, often, the **method** ("copper reduction", "GDH-PQQ strip", "immunoassay").
  There is no open method vocabulary. The method stays free text with a quote, unless one is found.

## 5. How a first ingest would be validated

1. **Reproduce the test set.** The survey's 66 of 68 is the mention-level ceiling. The statement-level ingest
   reports which rows it reproduces, which it knowingly contradicts, and why. Done-when in #294 asks for this
   list of disagreements.
2. **A precision sample by hand,** as the class-mentions round did: n = 100 statements, stratified by section
   grade, read by a clinician, with Wilson lower bounds published.
3. **Combination labels** need a rule before they count. The trimethoprim INR miss shows the cost of skipping
   them. A measured option: accept a combination-label statement for an ingredient only when the single-
   ingredient label also exists and does not contradict it.
4. **Review and signing** go through the existing reviewer, as for every curated statement. Label-derived rows
   are recorded as "not confirmed" until a curator rules.

## 6. Owner rulings (2026-11-27) and what is still open

1. **Analytes are drugref's own concepts, with no LOINC codes in drugref's tables.** The consumer maps them to
   LOINC on its side: ReportTriage already holds LOINC codes for its results, and the list is small and stable.
   §2.1 shows a LOINC crosswalk is lawful as a separate, separately noticed work. Whether to ship one later
   (beside the repo, or as a node-local plug-in) is **left open**: there is one consumer, and it already has the
   codes.
2. **Statements key to the existing MeSH `condition` registry**, plus a small authored condition → (analyte,
   direction) map. Labels name conditions (hyperkalaemia), and ReportTriage needs analytes (potassium, high).
   This reuses the existing machinery (`condition_subtree`, curated condition rulings) and the drug–disease
   layer's provenance. Bleeding reaches haemoglobin only through a pathway, so the map needs a marker for that.
   Deriving the analytes from MeSH, not LOINC, also keeps LOINC's field-of-use clause out of reach (§2.1).
3. **The additive-effect registry** (`db/020`) is keyed to MED-RT physiologic-effect classes and is empty. It
   answers "do these effects add up", which is a different question. This evaluation finds no reason to build
   on it, beyond reusing MED-RT `Decreased Renal K+ Excretion [PE]`-style classes as seeds.
