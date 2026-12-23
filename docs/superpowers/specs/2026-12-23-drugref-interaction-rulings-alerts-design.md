# Interaction rulings reach the prescribing alerts: design (issue 204)

**Status:** RULED AND BUILT 2026-12-23 (`db/108`). The owner chose option A of section 5 ("for now"). Section 7 records
what was decided and where the build differs from sections 3 and 4.
**Figures:** measured 2026-12-23 on `drugref_items389` (`db/102`), read-only.

## 1. The ruling

Owner, 2026-12-23, on issue 204: **a "yes" raises an alert; a "no" never silences one.**

- A reviewer's `holds` on an interaction raises an alert marked **"severity not graded"**.
- A reviewer's `does_not_hold` removes nothing. The alert and the help page both go on showing the interaction, with
  the reviewer's exception beside it.
- The price, accepted with the ruling: prescribers keep seeing alerts a reviewer has rejected.

## 2. What happens today

`curated_property_ruling` stores these answers. Only the class-profile (help page) views read it. The alert views
(`exact_ddi_pair`, `ddi_candidate_pair`, `curated_ddi_pair`) never do.

| Answer | Help page | Alert |
|---|---|---|
| `holds` | shows the interaction | none: **under-warning** |
| `does_not_hold` | hides it as a confirmed exception | still fires, with no word of the exception |
| `cannot_establish` | not confirmed | unchanged |

**Two worklists write this kind of answer, not one.** Issue 204 counts only the first.

| Worklist kind | Asks | Open questions |
|---|---|---|
| `unconfirmed_class_property` | does drug X interact with drug Y | 506 |
| `unconfirmed_class_property` | does drug X interact with class K | 36 |
| `unconfirmed_label_class_statement` | X's labels warn about class K: does it interact | 4,966 |

Of the 506 drug-with-drug questions, 42 are about pairs that already raise an alert through a class rule. So a "yes"
could add at most 464 pairs, and a "no" today contradicts a live alert for at most 42.

## 3. Proposal

**3.1 "Yes" on two drugs: a third arm of `exact_ddi_pair`.** One row per live `holds`, with `candidate_source`
`'DRUGREF'`, `relationship` `'interacts_with'` and `severity` NULL. That view is already on the alert path, is keyed on
the unordered pair as these rulings are (`db/063`), and already carries rows with no severity. A consumer that reads it
gets the new alerts without a change. A separate view was rejected: a consumer that forgot to read it would miss
warnings and nothing would say so.

**3.2 "No": a view of exceptions, joined and never subtracted.** `ruled_interaction_exception` has one row per pair a
live `does_not_hold` covers, with the reviewer, the date and the release reviewed. The alert reader joins it and prints
the exception beside the alert. A consumer that does not read it shows the alert without the note, which is the safe
way to be out of date.

**3.3 The help page stops hiding a rejected interaction that still alerts.** It keeps the words "confirmed exception"
and adds "the prescribing alert still fires".

**3.4 A pair with both.** A "no" for X with Y and a "yes" for X with Y's class can both be live. The alert fires, with
the exception beside it.

**3.5 `cannot_establish` changes nothing.** It is not a "yes", and it removes no warning.

**3.6 The question text changes with the behaviour.** Both kinds end "Answering does not change prescribing alerts".
That becomes "'holds' raises a prescribing alert marked 'severity not graded'; 'does not hold' removes none". Until
this is built the old sentence is true, and curators still hold off the interaction questions.

## 4. What the build must also reach

- `ingest/spl_checks.py` counts "novel" label pairs against `exact_ddi_pair`. A reviewer's own rows must be left out
  there, or each ruling moves an ingest floor.
- `member_property_record` (`db/059`) reads `exact_ddi_pair` for both drugs of a pair. A reviewer's own rows must be
  left out there too, or a ruling becomes an "observed" source record on the class profile whose question it answered.
- `exact_ddi_pair`'s COMMENT says "some upstream authority asserts" and that it does not expand class rules.
- If class answers fan out (question 1), record whom each ruling reached when it was made, as `db/080` does for class
  rules, and compare it on replay (issue 258).
- Rulings are already signed, in the release manifest and in the archive. No new payload version is needed.

## 5. For the owner to decide

**Question 1: does "drug X interacts with class K" alert for every member of K?**

This is the large one. If every open label question were answered "yes" and fanned out, about **141,000** pairs would be
covered. About 28,000 pairs alert today, and only 6,041 of the 141,000 are among them. The median class has 13 members,
but "Enzyme Inhibitors" has 994 and "Cardiovascular Agents" 691.

| Option | Effect on the prescriber | What is lost |
|---|---|---|
| **A. No fan-out: only drug-with-drug answers alert** | At most 464 new alert pairs, each one a pair a reviewer named. | X with a member of K stays silent, though the help page says X interacts with K. The two still disagree, for class answers only. |
| **B. Fan out to every current member** | The help page and the alerts agree everywhere. | One "yes" on a broad class adds hundreds of ungraded alerts. Too many alerts teach prescribers to click past the real ones. |
| **C. Fan out, but only when the reviewer says so** | The reviewer is shown the member list and its size, and confirms that the answer is meant for each member. Otherwise the class answer stays on the help page, which says no alert fires. | More work: a new field on the ruling, therefore a new signature version, and a preview. |

**Recommendation: A now, C later.** A closes the under-warning for every pair a reviewer has actually named, and cannot
flood anyone. The help page must then say, beside a class answer, that no alert fires for its members. C is the right
end state, because whether "class K" means every member is a clinical judgement and no rule can make it.

**Question 2: may an ungraded alert stay ungraded?** Recommended: yes. In the graded views a rule whose severity cannot
be ranked already passes every threshold (`effective_rank` 0), so nothing hides it. `exact_ddi_pair` has no such column,
and a consumer filtering on `severity_rank` would drop these rows: the build must add one, or say so in the view's
COMMENT. A table that grades drug-with-drug pairs is a separate piece of work.

## 6. Tests the build starts from

1. A `holds` on (X, Y) puts the pair in `exact_ddi_pair` with no severity, whichever drug the question named.
2. A `does_not_hold` on a pair that alerts leaves the alert in place, and the reader prints the exception.
3. The help page lists that interaction with both statements.
4. `cannot_establish`, a superseded ruling and a condition ruling add nothing.
5. The label ingest's "novel" count is unchanged by a ruling.
6. A class answer raises no alert, and the help page says so (option A).

## 7. Decided, and what the build changed

**Owner, 2026-12-23:** question 1, **option A for now**: only an answer about two named drugs alerts. Question 2 was not
asked separately; the build follows the recommendation, and an ungraded alert stays ungraded.

- **3.1** as proposed. `exact_ddi_pair` also gains `effective_rank` (0 where no severity was stated), for every source.
- **3.2** covers drug-with-drug answers only. A "no" about a class is not spread over its members, because that would
  put a reassuring note on pairs no reviewer looked at. The view has `alert_fires`, which reads all three alert views.
- **3.3** as proposed, plus a note beside every class answer that it changes no alert, also when an upstream source
  states the same rule: that rule alerts only for members filed on its own axis, so its existence proves no alert. (The
  first build left the note out there; the final review of pull request 411 put it back.) A rejected drug pair that
  still alerts is listed on both drugs' pages. Not covered: a class "no" that removes an upstream class interaction from
  the class's and its members' pages (issue 414).
- **3.4** does not hold under option A: the class "yes" raises no alert, so the pair alerts only if an upstream source
  says so. The exception is listed either way, with `alert_fires` false when nothing alerts.
- **3.5** holds for upstream alerts. A reviewer's own "yes" stops alerting when `cannot_establish` (or any other answer)
  replaces it.
- **3.6** changes only the drug-with-drug questions. Under option A the old sentence stays true of class and condition
  questions, so all 4,966 label questions keep it.
- **Section 4:** no reach snapshot is needed, because nothing fans out. `member_property_record` (`db/059`) also reads
  `exact_ddi_pair` and now returns the reviewer's row. That is harmless: `member_property` already added the same row
  and counts each source once.
- **Questions already on the worklist:** their text is stored, so `db/108` rewrites the sentence on the drug-with-drug
  ones; otherwise they would say "does not change prescribing alerts" until the next ingest.
- **Left for the owner:** issue 414 (above) and issue 415 (neither new view shows whether the ruling is signed).
