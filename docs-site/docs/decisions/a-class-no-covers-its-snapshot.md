# A class "does not hold" covers only the members it was previewed for

**Status:** Active
**Last reviewed:** 2026-12-27 (issue 406: a signed-in reviewer confirms an ingest's "no effect" list in the app; the command line only prints it)
**Applies to:** `curated_lab_effect`, `curated_lab_effect_reach`, `curated_lab_effect_payload`, `lab_effect_coverage`, `lab_effect_class_no_cover`, `lab_effect_role_ruled_out`, `lab_effect_role_ruled_out_by_ruling`, `ingest_no_effect_finding`, `ingest_no_effect_seen`, `ingest_no_effect_unseen`, `db/103`, `db/104`, `db/105`, `db/110`, `drugref audit no-effect`, `drugref publish`, the reviewer service's ruling writes and their preview routes, the reviewer app's ruling forms
**Full derivation:** the [class "does not hold" design spec](https://github.com/cairn-ehr/drugref/blob/main/docs/superpowers/specs/2026-12-19-drugref-class-no-effect-design.md)

## Context

drugref has one way of saying a drug has **no effect** on a laboratory value: `ruled_no_effect` in the coverage
view. A ruling covers one role (causes, makes more dangerous, defines monitoring, interferes with the assay), so a
drug reads "no effect" only when a curator's "does not hold", with no co-medication, stands for **all four roles**.
The four pieces can come from different rulings, reviewers and classes: the drug's own rulings and the rulings of
any class it belongs to.

A class ruling reaches many drugs at once. A class "does not hold" could therefore give "no effect" to a drug nobody
looked at: a member whose labels were never read, a drug that joins the class at the next ingest, or a drug whose
fourth role was supplied by someone else's ruling a minute earlier. "No effect" is reassurance, and reassurance
nobody checked is the direction that harms.

## Decision

**1. A class "does not hold" covers only the members in its reach snapshot that are still members** (owner ruling,
2026-12-19; `db/103`). Every class ruling records the members it reached when it was written. A class "does not
hold" rules a role out for a drug only when the drug is in that snapshot **and** is still in the class. A drug that
joins the class later is not covered until a reviewer extends the ruling to it: the class screen lists, under each
class "does not hold", the members that joined after it, with **Extend to current members**, which writes a new
revision (previewed like any other) whose snapshot is today's members. A drug that leaves the class loses the cover
and gets it back if it rejoins, because it was previewed. A class "does not hold" with no snapshot covers nobody. A
class **holds** is not limited this way: it still reaches every current member, because the error there is a warning
too many, not false reassurance.

**2. Every ruling preview is a dry run answered by the reviewer service**, for a drug ruling and a class ruling,
for every verdict and for a withdrawal. The service performs the real write in a transaction, reads from the
database which drugs become ruled out on all four roles (or stop being so), and rolls back. It leaves no row, no
revision number and no lock behind. The preview names each such drug, marks the ones whose labels were never read,
and names the ruling behind each of its four roles. On the class form the reviewer types the number of those drugs
before Record is enabled. No rule about "no effect" is written in the service's Rust or the app's TypeScript: the
database's views are the one home of "who is covered" and "what makes four", so the preview cannot drift from what
the write will do.

**3. "No effect" is said only when all four roles are ruled out, and previews watch that, not today's state.** A
drug can have all four roles ruled out and still not read "no effect", because a label reading or a "holds" states
an effect, or its own "cannot be established" stands. If that goes away later, the drug reads "no effect" with no
ruling written at that moment. So a preview lists those drugs too, under "Not yet", with the reason, and they count
toward the typed number.

**4. A write that would rule out all four roles for a different set of drugs than its preview showed is refused.**
The write carries a digest of the drugs its preview listed. If the set has changed (another reviewer's ruling on
another drug or class landed in between), the service refuses the write and the app runs the preview again, with a
notice that the list changed. Two overlapping writes on different targets cannot both miss a drug: each write takes
the database's table-wide lock for lab-effect rulings before it reads the drugs a second time, so the later one sees
the earlier one's row and is refused. So the set of drugs a write rules out on all four roles is always a set some
preview showed.

**5. A class ruling's signature covers its member list** (owner ruling, 2026-12-22; `db/104`). The snapshot decides
who a class "does not hold" covers, so it is signed: every class ruling, "holds" and "does not hold" alike, signs a
digest of the members in its snapshot, as one more field (`reach_members_sha256`) of a new payload version,
`curated_lab_effect/v2`. The digest is SHA-256 over the member identifiers, sorted and joined by commas, and is
computed from the snapshot each time a signature or a release is checked. A snapshot given another member list, or
deleted, then fails the ruling's signature and fails release verification, where before both still passed. One rule
for the whole table was chosen over signing the list only for "does not hold": one rule is simpler for every
verifier to get right. A drug ruling has no member list and signs "none".

**6. A preview also lists the drugs a write unmasks, and the digest covers that list** (owner ruling, 2026-12-22, issue
395). Decision 3 lists a masked drug when its fourth role is ruled out. The other half is the write that later takes the
mask away: a "holds" or a "cannot be established" taken back or revised to "does not hold" (the drug's own, or a class
"holds" that was all that stated an effect for a member), or the drug's own "does not hold" that answers its last open
label reading. Such a write changes no role, so it gained nothing, yet the drug reads "no effect" the moment it is
saved. The preview now lists every such drug as "unmasked": all four roles ruled out before and after the write, reading
"no effect" after it and not before. A drug and direction are never in both lists (one drug can be, once per direction:
gained on one, unmasked on the other). The digest of decision 4 covers the unmasked list too, with its own spelling, so
a write that would unmask a different set of drugs than its preview showed is refused in the same way, and a write that
unmasks any drug must carry a digest. On the class form the unmasked drugs count toward the typed number.

**7. Every "no effect" an ingest creates is listed, and publishing waits until a reviewer has seen it** (owner ruling,
2026-12-22, issue 396; `db/105`). Decisions 2 to 6 cover ruling writes. An ingest writes no ruling, so it shows nobody
anything, yet it can make a drug read "no effect" in three ways: a drug rejoins a class whose "does not hold" covers it,
after its other roles were ruled out while it was away; a label is rebuilt without the reading that masked a drug whose
four roles are ruled out; a class "holds" stops reaching a drug that left the class. So when an ingest run opens, the
database records which (drug, analyte, direction) read "no effect", and when the run finishes, every one that reads "no
effect" and is not in that record becomes a finding of that run. `drugref audit no-effect` lists the findings no
reviewer has seen, by run. The reviewer app's **Ingest "no effect"** screen shows the same list, and there the signed-in
reviewer records that they have read it (owner ruling, 2026-12-27, issue 406; `db/110`). The record names the account of
the login, never a typed name. It covers exactly the list that was shown, and is refused if the list has changed. The
command line cannot record it, because it cannot know who is typing. `drugref publish`
refuses while any finding is unseen and its drug still reads "no effect". Every `drugref ingest` command ends with one
line when something is unseen. Seeing changes no answer: a reviewer who disagrees records a ruling on the drug. The
cover rule of decision 1 is unchanged (a drug that rejoins is covered again); ending the cover for good when a drug
leaves was not chosen, because it needs the in-database membership history that was set aside (issue 258).

## Consequences

- Lab-effect ruling commits queue behind the write's last reads, which run under the table-wide lock: one coverage
  read of the drugs concerned and the reload of the record the app is shown. For a drug ruling that is milliseconds
  (about 17 ms and 20 ms); for the largest class (3,626 members) about 0.9 s and 1.8 s, measured with hundreds of
  live rulings.
- A refused write may skip a revision number, as a failed commit always could; a preview never does.
- A drug that joins a class is not "no effect" until a reviewer extends the ruling. Until then it reads "label read,
  nothing found" or "not examined", which say nothing reassuring.
- A class "does not hold" still needs a member whose label mentions the analyte, as any first class ruling does, so
  the plainest "no" (no label mentions it at all) cannot yet be recorded from the reviewer app.
- An app older than the service sends no digest and is refused only when its write would give some drug "no
  effect"; a service older than the app has no preview route, and the app then cannot record a class "does not
  hold" at all.
- A class ruling signed before `db/104` keeps its version-one signature and still reads signed, but that signature
  does not cover the member list. `drugref publish` refuses while such a ruling is live, and names each one, until a
  reviewer has signed it again with `drugref sign` (owner ruling, 2026-12-23, issue 402). The reviewer app does not
  list them. A ruling nobody signed holds nothing back, because signing is optional for each ruling.
- The same refusal covers a signed class ruling none of whose signatures verifies any more: its member list was
  altered after it was signed, or its signing key has since been revoked as compromised. A reviewer checks the list
  and signs again with a live key.
- A release published before `db/104` is still checked as it was published, without the member lists. A release
  published after it covers every class ruling's member list, signed or not.
- A write that unmasks a drug names it too (owner ruling 2026-12-22, issue 395): one that takes back or revises to "does
  not hold" the "holds" or "cannot be established", or answers the last label reading, that kept a drug whose four roles
  are already ruled out from reading "no effect". The preview lists such drugs apart from the gains, the digest covers
  both lists, and the write is refused when either differs from what was previewed. On the class form they count toward
  the typed number. A review service older than this cannot list them, and the app then says so.
- A drug that leaves a class and rejoins it is covered again without a new preview. If other rulings ruled out its
  remaining roles while it was away, it reads "no effect" on rejoining. It is then a finding of the ingest that put it
  back, and nothing is published until a reviewer has seen it (decision 7).
- Between the ingest and the reviewer's look, the drug does read "no effect" in the database the ingest was run on. What
  waits is the release. A consumer that reads that database directly, without a release, is not held back.
- A ruling written while an ingest run is open is listed as that run's finding although its reviewer saw a preview: the
  reviewer is asked to look twice. A finding whose drug stops reading "no effect" holds nothing back; if the drug reads
  "no effect" again later, the same finding is listed again until it is seen.
- Each ingest run now reads the coverage of the whole database twice, when it opens and when it finishes: about one
  second each on a full registry (19,438 drugs, 3,292 pairs reading "no effect").
- Publishing after an ingest that created a "no effect" needs the reviewer service and the app: no command can record
  that the list was read. Any signed-in reviewer can do it; it is not reserved for administrators.
- The "seen" record is bound to a login and is not signed. Someone who can write to the database directly can still
  insert one. A signature was offered to the owner under issue 406 and not chosen.
- A record made before `db/110` holds a typed name and no account. It still counts as seen, and stays recognisable by
  the missing account.
- The release archive carries the findings and the "seen" records (owner ruling, 2026-12-23, issue 405), so a rebuilt
  release shows who had looked, and when. The rebuild's own ingests write the findings, and each record is put on the
  finding of the same run, drug, analyte and direction. A finding the rebuild did not make itself is reported as a
  difference, and is restored so that its record is not lost.
- The Python writer (`record_lab_effect_ruling`) follows the same cover rule but has no preview and no guard. No
  command calls it; a command that ever does must add both.

## Related

- [Lab effects are keyed to drugref's own analytes](lab-effects-keyed-to-analytes.md) -- the coverage states, the
  four roles, and what a class ruling reaches
- [Release tag as the decision-audit anchor](release-tag-as-the-audit-anchor.md) -- the per-ruling reach snapshot
  this decision reads
- [A curated correction needs a deferred check](correcting-a-curated-assertion.md) -- the single-live check whose
  table-wide lock orders overlapping writes
- [Signing the curated overlay](signing-the-curated-overlay.md) -- payload versions, and why an older signature
  is always checked under the version it was made with
- Code: `db/103_lab_effect_class_no_cover.sql`, `db/104_lab_effect_reach_signed.sql`,
  `reviewer-service/src/lab_effect_signing.rs`, `reviewer-service/src/no_effect.rs`,
  `reviewer-service/src/lab_effect_write.rs`, `reviewer-service/src/class_lab_effect_write.rs`,
  `reviewer-app/src/NoEffectPreview.svelte`, `reviewer-app/src/lib/noEffect.ts`
