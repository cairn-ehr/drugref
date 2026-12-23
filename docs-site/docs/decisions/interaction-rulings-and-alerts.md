# A reviewer's "yes" raises an alert; a "no" never silences one

**Status:** Active
**Last reviewed:** 2026-12-23 (issue 204)
**Applies to:** `curated_property_ruling` rows with `interacts_with`, `exact_ddi_pair`, `ruled_interaction_exception`, `db/108`, `drugref interactions`, `drugref profile`
**Full derivation:** the [interaction rulings design](https://github.com/cairn-ehr/drugref/blob/main/docs/superpowers/specs/2026-12-23-drugref-interaction-rulings-alerts-design.md)

## Context

drugref asks reviewers whether a drug interacts with another drug, or with a whole class of drugs. The answers used to
change only the class profile, the page a prescriber reads for help. The prescribing alerts never read them, so a
confirmed interaction warned nobody at the moment of prescribing.

## Decision

**1. A "yes" about two named drugs raises an alert** (owner ruling, 2026-12-23). It appears in `exact_ddi_pair` with
source `DRUGREF` and no severity, because the reviewer was not asked for one. An alert nobody graded must not be
filtered out by a severity threshold, so the view carries `effective_rank`, which is 0 for such a pair and passes every
threshold.

**2. A "no" never removes an alert** (owner ruling, 2026-12-23). It is published in `ruled_interaction_exception`, to be
shown beside the alert. A consumer that does not read that view shows the alert without the note, which is the safe way
to be out of date.

**3. An answer about a whole class raises no alert and removes none, for now** (owner ruling, 2026-12-23). Class answers
stay on the class profile. A "no" about a class is not turned into exceptions for its members either: that would put a
reassuring note on a pair no reviewer looked at.

**4. Wherever the profile and the alerts differ, the profile says so.** A rejected interaction that still alerts reads
"the prescribing alert still fires". A class answer reads "a reviewer's class answer, which itself raises no
prescribing alert".

## Why class answers do not reach the alerts

If every open question about a drug and a class were answered "yes" and applied to each member, about 141,000 pairs
would be covered, against about 28,000 that alert today. One "yes" about a broad class would add hundreds of ungraded
alerts, and too many alerts teach prescribers to click past the ones that matter.

## Consequences

- Prescribers keep seeing alerts that a reviewer has rejected. This is the accepted price of decision 2.
- A drug and a member of a class can be shown as interacting on the profile and raise no alert. The profile says so.
- The likely next step is to let a reviewer confirm, with the member list in front of them, that a class answer is meant
  for every member. That needs a new field in the signed ruling.
