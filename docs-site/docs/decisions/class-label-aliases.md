# A drug class is matched by its label abbreviation too

**Status:** Active
**Last reviewed:** 2026-12-18
**Applies to:** the SPL class pass (`drugref.spl_class_occurrence`, `drugref.spl_class_statement`) and the lab-effect
reader's co-medication (`drugref.spl_lab_effect_occurrence`), through their shared class vocabulary
(`drugref.ingest.spl_class_vocab.CLASS_ALIASES`)
**Full derivation:** issue [#304](https://github.com/cairn-ehr/drugref/issues/304); PROJECT-NOTES § "Lab effects:
class aliases"

## Context

drugref finds a drug class in label text by matching the stored class names: MED-RT's *Nonsteroidal
Anti-inflammatory Drug [EPC]*, MeSH's *Monoamine Oxidase Inhibitors*, and so on. The only spellings derived from a
stored name are the other grammatical number (*Diuretics* → *Diuretic*) and, for FDA-CYP, label word order.

Labels mostly write the abbreviation instead: *NSAIDs*, *SSRIs*, *MAOIs*, *ACE inhibitors*, *SNRIs*, *ARBs*, *PPIs*.
Many also use a spelling no stored name has: *non-steroidal*, *angiotensin II receptor blockers* (MED-RT writes
"Angiotensin 2"), *digitalis glycosides*. In the 220,448 lab-section wordings of the 2026-08-22 openFDA corpus,
*NSAID(s)* alone appears in 15,396. None of these spellings was ever matched.

One phrase was also matched to the wrong class. *Serotonin norepinephrine reuptake inhibitors*, without "and",
matched only on its last three words, as the *Norepinephrine Reuptake Inhibitor* class. All 51 of that class's label
statements came from this misreading.

## Decision

**A short, hand-kept table maps each label spelling to the phrase it spells out**: *NSAID* to *nonsteroidal
anti-inflammatory drug*, *ARB* to *angiotensin 2 receptor blocker*, and so on (14 entries, each with its plural).
The table maps spellings to spellings. It never names a class:

- an alias reaches **every class its spelled-out phrase matches as a whole**. *MAOIs* reaches the same three
  classes (MED-RT EPC, MED-RT MoA and MeSH) that *monoamine oxidase inhibitors* reaches, and is just as ambiguous.
  A class that matches only part of the phrase is not reached: *SNRIs* never reaches the NRI class;
- a match through an alias is stored with `match_form = 'alias'` (`db/099`), so a reviewer can tell a spelling
  drugref chose from one the source published. When a class is reached both ways, the more direct form is recorded;
- an alias whose phrase reaches no class (a renamed class, or a source not ingested) is named in a warning on the
  progress line of both ingests (SPL and SPL_LAB);
- an alias key that equals a drug name is dropped, as any class key is;
- left out: *TCA* (also the TCA cycle and trichloroacetic acid) and a bare *digitalis* (also the plant, and
  *digitalis toxicity*).

All spellings are drugref's own words, so the table raises no licensing question.

## Consequences

- **The SPL class pass** (SPL run 22 against run 19, same corpus): class rows 299,374 → 430,491, spans
  222,683 → 303,874. All 50 spans in a random sample of the new ones name the class they are attached to.
  Statements (labelling drug × class) 13,875 → 14,908: contraindicated 939 → 1,099, monitor 936 → 1,105, avoid
  968 → 990, adjust dose 1,722 → 1,772. ARB statements go from 0 to 99, and NSAID statements from 125 to 292. The
  unconfirmed label-class-statement worklist grows from 4,565 to 4,966 questions. The class-row floor was restated
  to 430,491. Drug × drug pairs do not move.
- **The lab-effect reader** names a class co-medication through an alias when the alias reaches one class
  (*NSAIDs*, *SSRIs*, *ARBs*, *SNRIs*, *digitalis glycosides*). A phrase that reaches several classes is skipped,
  with seven exceptions, each a class listed by name.
- **In the lab-effect reader, *ACE inhibitors*, *MAOIs* and *PPIs* name the MeSH class** (owner ruling 2026-12-17,
  issue [#356](https://github.com/cairn-ehr/drugref/issues/356)). Each reaches a MeSH, a MED-RT EPC and a MED-RT MoA
  class, in the abbreviation and spelled out. The MeSH member lists hold the drugs not marketed in the US
  (moclobemide, cilazapril, zofenopril); their extras are compounds nobody is prescribed. The MoA lists do not mean
  what a label means: MED-RT's *Monoamine Oxidase Inhibitors [MoA]* holds the amphetamines. The three classes are
  listed by name; a listed class that is renamed upstream is named in a warning on the SPL_LAB progress line.
  Measured on the 2026-08-22 corpus, 1,124 lab readings now name ACE inhibitors as the co-medication (396 had none)
  and 308 name PPIs; no lab sentence names MAOIs beside a lab term. Of the 723 changed readings on labels with a
  known subject, 721 are right. The SPL class pass is unchanged: it stores every class a phrase reaches, flagged
  ambiguous.
- **Four more phrases are settled, each on its own member lists** (owner ruling 2026-12-18, issue
  [#385](https://github.com/cairn-ehr/drugref/issues/385)). *Calcineurin inhibitors*, *reverse transcriptase
  inhibitors* and *calcium channel blockers* name the MeSH class. ***Protease inhibitors* names the MED-RT EPC class**
  (the HIV drugs), because MeSH's list also holds the ACE inhibitors, the gliptins and apixaban: "prefer MeSH" is not
  safe as a general rule. MeSH's *Calcium Channel Blockers* also holds magnesium sulfate, lamotrigine and pregabalin;
  it was chosen because the EPC class holds only three drugs. Of the 249 other sets of classes that share a phrase, 9
  ever name a co-medication in the corpus, mostly in text where reading them would be wrong. They are skipped.
- **A drug inside a class name is never the partner, also when the class is skipped.** Before 2026-12-18 a skipped
  *calcium channel blockers* was read as the drug calcium.
- **A class that holds the label's own drug is not its co-medication**, just as the drug itself is not: on an NSAID
  label, "patients on long-term NSAID treatment" names the drug the label is about. The exception is "other"
  right before the class, after any cue but a patient cue (*administered in combination with other diuretics* on
  spironolactone's label, *concomitant use of diclofenac ... with other NSAIDs*). After a patient cue, *in patients
  taking other NSAIDs* is the class taken instead. Without this rule, 12-row samples found 6 of 12 changed and about
  9 of 12 gained lab co-medications wrong. With it, measured on the 2026-08-22 corpus, 3,219 readings gain a class
  co-medication, 6,544 change partner and 268 lose one, and 49 of 50 sampled changes were right. Those figures
  predate the final review's widening of "other" from "right after the cue" to "right before the class", which
  only turns skips into partners and was not re-measured. Every skip is counted by class on the SPL_LAB run line:
  5,460 on the first run that printed them, 23 of them through MeSH's broad grouping. Such a grouping
  still makes a class "own" (owner ruling 2026-12-18, [#358](https://github.com/cairn-ehr/drugref/issues/358)):
  a narrower rule would have *SSRIs* read as the partner on an SSRI's own label. A phrase that reaches
  several classes is the label's own when any of them holds the label's drug.
- In the **SPL class pass**, "non-" before an alias names the complement group and is dropped, as for any class:
  *non-NSAID analgesics* is not an NSAID mention. The lab reader has no "non-" rule.
- Adding an entry changes both readers at once. Each entry needs its corpus count beside it, the same rule as the
  class exclusions and the drug-name exclusions (the three plain spelling variants of a counted entry excepted).

## Related

- [A drug is matched by its US label spelling too](us-label-spellings.md): the same gap for drug names.
- [A label naming two drugs is evidence, not an assertion](evidence-is-not-an-assertion.md): what a class mention
  is worth.
