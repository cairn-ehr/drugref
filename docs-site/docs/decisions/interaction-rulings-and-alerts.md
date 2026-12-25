# A reviewer's "yes" raises an alert; a "no" never silences one

**Status:** Active
**Last reviewed:** 2026-12-24 (issues 414 and 415)
**Applies to:** `curated_property_ruling` rows with `interacts_with`, `exact_ddi_pair`, `ruled_interaction_exception`, `alerting_pair`, `db/108`, `db/109`, `drugref interactions`, `drugref profile`
**Full derivation:** the [interaction rulings design](https://github.com/cairn-ehr/drugref/blob/main/docs/superpowers/specs/2026-12-23-drugref-interaction-rulings-alerts-design.md)

## Context

drugref asks reviewers whether a drug interacts with another drug, or with a whole class of drugs. The answers used to
change only the class profile, the page a prescriber reads for help. The prescribing alerts never read them, so a
confirmed interaction warned nobody at the moment of prescribing.

"Alert" here means a row in one of the three views a prescribing system reads to warn: `exact_ddi_pair`,
`ddi_candidate_pair` and `curated_ddi_pair`. drugref fires nothing itself.

## Decision

**1. A "yes" about two named drugs raises an alert** (owner ruling, 2026-12-23). It appears in `exact_ddi_pair` with
source `DRUGREF` and no severity, because the reviewer was not asked for one. An alert nobody graded must not be
filtered out by a severity threshold, so the view carries `effective_rank`, which is 0 for such a pair and passes every
threshold.

**2. A "no" never removes an alert** (owner ruling, 2026-12-23). It is published in `ruled_interaction_exception`, to be
shown beside the alert. A consumer that does not read that view shows the alert without the note, which is the safe way
to be out of date. The one alert a reviewer's answer can take away is the reviewer's own: when a "yes" is replaced by
another answer, the alert that "yes" raised goes with it. Where no alert exists for the pair, `drugref interactions`
prints the "no" as "one reviewer's reading, not a safety finding".

**3. An answer about a whole class raises no alert and removes none, for now** (owner ruling, 2026-12-23). Class answers
stay on the class profile. A "no" about a class is not turned into exceptions for its members either: that would put a
reassuring note on a pair no reviewer looked at.

**4. Wherever a reviewer's answer leaves the profile and the alerts differing, the profile says so.** A rejected
interaction between two drugs that still alerts reads "the prescribing alert still fires", on both drugs' pages. A
class "yes" reads "a reviewer's class answer, which itself raises no prescribing alert", also when an upstream source
states the same rule, because that rule alerts only for members filed on its own axis. A class "no" reads "a
reviewer's class answer, which itself removes no prescribing alert". `drugref profile rule` says the same when the
answer is recorded.

A class "no" also takes an interaction that an upstream source states for that class off the class's page and its
members' pages. One stated for a parent class still passes down and stays. The class's own page always says that a
reviewer ruled it out and that this removes no alert. Any other page (a subclass, a member, the drug itself) says so
only where an alert really fires that the page does not show (owner ruling, 2026-12-24, issue 414). Elsewhere the line
would only reassure, about a pair no reviewer looked at.

**5. Every reviewer answer on the alert path says whether it is signed, and nothing depends on it** (owner ruling,
2026-12-24, issue 415). `exact_ddi_pair` (for a reviewer's own rows) and `ruled_interaction_exception` carry
`signature_status`, and `drugref interactions` prints it. An unsigned "yes" still alerts, because waiting for a
signature would leave a confirmed interaction silent. An unsigned "no", or one signed with a revoked key, is still shown
beside the alert, marked as such, so a prescribing system can decide how far to trust it.

## Why class answers do not reach the alerts

If every open label question about a drug and a class (4,966 of them) were answered "yes" and applied to each member,
about 141,000 pairs would be covered, against about 28,000 that alert today. One "yes" about a broad class would add
hundreds of ungraded alerts, and too many alerts teach prescribers to click past the ones that matter.

## Consequences

- Prescribers keep seeing alerts that a reviewer has rejected. This is the accepted price of decision 2.
- A drug and a member of a class can be shown as interacting on the profile and raise no alert. The profile says so.
- An answer takes effect when it is saved, signed or not. The status shown is the key registry's view; only
  `drugref verify` checks the signature itself.
- Question text is stored. `db/108` rewrites the drug-with-drug questions already on the worklist, so none goes on
  saying that answering changes no alert.
- The likely next step is to let a reviewer confirm, with the member list in front of them, that a class answer is meant
  for every member. That needs a new field in the signed ruling.
