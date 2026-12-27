# Reviewer manual

Drugref Reviewer is the human governance surface for Drugref's curated clinical
knowledge. It is a cross-platform desktop application backed by an authenticated
service—not a general public drug browser and not a direct PostgreSQL client.

The workflow keeps four things deliberately separate:

1. an ingested candidate or published gap;
2. research notes and citation-only evidence;
3. an immutable clinical revision; and
4. a detached signature over that revision's exact content.

Saving one does not silently manufacture the next.

## First run and sign-in

The desktop core asks the service whether an administrator already exists before it
opens a workspace. On a new deployment, only first-administrator registration is
available. The database serialises that bootstrap so concurrent clients cannot create
two first administrators.

After bootstrap, reviewers sign in with their username and password. The resulting
session authorises service actions; it is not a clinical signature. Administrators can
create additional accounts, revise profiles, rotate passwords and revoke all sessions
for an account. The last active administrator cannot be disabled or demoted.

## Work the review queue

The queue is loaded from Drugref's live gap views. Search and the type, source and
relationship filters run on the service, with stable pagination and database-derived
filter values.

Selecting an item opens its canonical review target, provenance, current clinical
history and working record. The queue categories cover:

- uncurated interaction rules, reviewed once at the rule grain so the decision can
  govern the pairs it expands to;
- drug–condition contradictions, reviewed at the stable moiety-condition pair because
  indication and contraindication may both be true in different contexts; and
- lab-effect pairs: one item per drug and laboratory analyte, where a label reading has
  no curator ruling yet (see the next section).

Candidates remain advisory. Merely appearing in the queue does not turn source data
into a curated Drugref judgement.

## Record research without making a decision

Reviewers can append Markdown annotations and structured evidence references such as a
DOI, PMID, PMCID, clinical-trial identifier, SPL identifier or URL. These entries are
immutable, reviewer-attributed research history.

They carry citation and context only. They do not encode a verdict, evidence grade,
confidence score, clinical ruling or signature. This lets research accumulate before a
decision is ready without making an unfinished note look authoritative.

## Review a drug's effect on a laboratory value

A lab-effect item is one drug and one analyte (for example a drug and INR). The panel
shows the label readings still open for that pair, the quoted label text behind each
(at most 200 quotes per pair), and the rulings already made, with their history.

Choose **Rule on this reading** to open the form. Every field stays editable, because the
machine's direction or role may be the error. The form asks for:

- **Direction** (high, low or unspecified) and **Role** (required: causes, more
  dangerous, monitoring, or interferes with the result).
- **Co-medication**: none, or one of the drugs or drug classes named by the pair's labels
  or rulings.
- **Verdict** (required): **holds**, **does not hold** or **cannot establish**.
- **Earliest and latest onset** in days (both optional).
- **Assay method affected** (optional), shown only when the role is "interferes".

Choose **Preview ruling** to see the exact row. The preview says whether it is the first
ruling for that direction, role and co-medication, supersedes an earlier one, or is
identical to the live one, and it states: "This ruling is read by consumers as soon as you
submit it; signing comes after." Choose **Record ruling** to append it, or **Keep
editing** to go back. To correct a ruling, choose **Revise this ruling** under it: the
form opens prefilled from that ruling, even when its reading has closed. A correction
supersedes the earlier ruling and never edits it. Saving the same ruling twice changes
nothing, and the panel says "No change". After saving, the panel lists which readings the
ruling closed, any readings it no longer answers (they are open again), and whether the
pair is still open; it stays on screen even when the pair has left the queue. If a new
ruling was saved on the same direction, role and co-medication after the form was loaded
(by another reviewer, or by you in another window), the save is refused and the panel
asks you to reload. Onset is whole days, zero or more: a fraction keeps **Preview
ruling** disabled.

To take a ruling back, choose **Withdraw this ruling** under it. Use it when a ruling was
filed under the wrong direction, role or co-medication: revising it there would add a
second ruling on the right key and leave the wrong one in force. The form opens locked,
showing the ruling being taken back. Choose **Preview withdrawal**, then **Record
withdrawal**. A withdrawn ruling states nothing: it is not "does not hold" and not
"cannot establish". The label readings it had answered go back on the list, and the
panel names them under "These readings are open again". If a class ruling holds on the
same direction, role and co-medication, the preview and the panel say that the effect is
still stated for the drug through that class. A withdrawn ruling shows "Taken back" and
offers **Rule on this again**. A withdrawal is signed like any other ruling.

- **A ruling takes effect when it is saved, not when it is signed.** Signing adds
  attribution; it never decides what a reader sees.
- **"No reading" is not "no effect".** A pair with no label reading left says only that no
  machine reading is still waiting for a ruling. To say a reading is wrong, rule **does
  not hold**; to say the evidence is not enough, rule **cannot establish**.
- **Each ruling is signed on its own** (kind `curated_lab_effect/v2`) and appears under
  **Pending signatures** like any other revision. The reviewer's display name is stored
  with the ruling. Renaming a reviewer leaves existing signatures valid, but saving the
  same ruling again after a rename writes a new revision, which needs its own signature.
- The preview does not predict which readings a ruling will close. A reading the machine
  could not read never pre-fills a role.
- Class rulings that reach the drug are listed read-only under **From a class ruling**, each starting with its
  verdict, naming the class and saying whether this drug's own "does not hold" carves it out. They are made and
  withdrawn on the **Class rulings** screen (next section).
- Rulings on interferences nobody asked about (for example biotin) are not done in the
  app yet.

## Rule on a whole class of drugs

A class often shares a lab effect with most of its members (ACE inhibitors raise
potassium). **Class rulings** in the sidebar records that once, for the class. Search
class names and choose a class. It opens on the analyte with label readings from the most
members; the picker shows that number for every analyte and changes to another. If no
member has a label reading on any analyte, it opens on the analyte of a class ruling
still in force, or else on the first in the picker. The record lists every member drug
(direct members and members of subclasses) with its label readings, its own rulings and
the other class rulings reaching it. Each member is shown as having label readings, as
"labels read, nothing found", or as "no label read"; neither of the last two counts
against the class. Once a role is chosen, a summary line counts how many members support
the drafted ruling, contradict it (their own "does not hold" on the same key, or readings
only in the opposite direction; for a drafted "does not hold", their own or another class's "holds", or a label
reading on the key), or neither. **Open drug panel** opens a member's own
lab-effect panel; it is shown for members that have a lab-effect question (a label
reading on the analyte).

- **A class ruling says the effect holds or does not hold for every member.** To rule differently for one drug,
  rule on that drug: its own "does not hold" carves it out of a class "holds". A class **does not hold** covers only
  the members listed in its preview, and only while they stay in the class: a drug that joins the class later is not
  covered. Under each class "does not hold" the screen lists the members that joined after it ("N members joined
  after this ruling and are not covered") with **Extend to current members**, which opens the form on the same
  values; its preview and its record are the ordinary ones.
- **Every ruling preview checks which drugs it would give "no effect"**, on this screen and on a drug's panel. A drug
  reads "no effect" only when a "does not hold" with no co-medication stands for all four roles. While the review
  service tries the ruling and takes it back, the preview says "Checking which drugs this would give 'no effect'…".
  It then lists every drug the ruling would rule out on all four roles, in two groups: "Given "no effect" at once",
  and "Not yet" (something still states an effect, or the effect cannot be established; the drug reads "no effect"
  only once nothing does). Each drug shows the ruling behind each of its four roles, and **NO LABEL WAS READ FOR THIS
  DRUG** where none was. Drugs that would stop being ruled out are listed under "These drugs are no longer ruled out
  on all four roles". For a class "does not hold" the preview first says where the class stands: how many of the
  four roles its rulings rule out, for high and for low. On the class form, when the list is not empty, type the
  number of drugs listed to enable **Record class ruling**; a drug's form needs no typed number and shows the block
  only when it has something to list. If the list changed before you record (another reviewer ruled in between),
  nothing is recorded: the preview runs again with a red notice; check the list and record again. Against a review
  service older than the app, the preview says the check is unavailable, and a class "does not hold" cannot be
  recorded. **The preview also lists a drug that a ruling unmasks**: a drug whose four roles are already ruled out
  starts to read "no effect" once the last thing that kept it from doing so goes away. That happens when a "holds" or
  "cannot be established" is taken back or revised to "does not hold", or when the drug's last open label reading is
  answered. Such drugs are listed under "This ruling leaves N drugs reading "no effect" whose four roles were already
  ruled out", they count toward the number you type on the class form, and the ruling is not recorded if that list
  changed since the preview. Against a review service too old to list them, the preview says so: check the drug's record
  after recording.
- **An ingest can make a drug read "no effect" too, and no preview shows that.** New source data can put a drug back in
  a class whose "does not hold" covers it, drop the label reading that kept a ruled-out drug from reading "no effect",
  or take a drug out of the class whose "holds" was all that stated an effect for it. After each ingest open
  **Ingest "no effect"** in the sidebar. It lists every such drug nobody has seen yet, under the ingest that caused it,
  with the analyte and the direction. The list scrolls: read it to the end. Choose an entry to open the drug's record
  beside the list, and record a ruling there if you disagree. A drug marked **NO LABEL WAS READ FOR THIS DRUG** has no
  record of its own to open: rule on it from **Class rulings**, through a class that contains it. Once you have read the
  list, type the number of drugs it holds and choose **I have read this list**. That records that you, as signed in,
  have seen exactly the entries shown; it changes no answer and is not signed. If the list changed in the meantime
  (another ingest, or another reviewer was first), nothing is recorded: the app loads the new list and says so. No
  release is published while an entry is unseen. The operator can print the same list with `drugref audit no-effect`, but
  only a signed-in reviewer can record that it was read.
- **A class ruling never closes a member's own label readings.** Each member's queue item
  stays open: the class ruling saves the consumer a lookup, not the curator a
  drug-by-drug review.
- **The preview lists every member the ruling reaches** and, for a "holds", marks those carved out. It
  states: "This ruling is read by consumers as soon as you submit it, for every member
  listed; signing comes after." For a class of **more than 200 members**, **Record
  class ruling** (or **Record withdrawal**) stays disabled until you type the member
  count. When the preview lists drugs it would give "no effect", you type that number of drugs instead, whatever
  the class size.
- A first class ruling on a direction, role and co-medication needs evidence: it is
  refused if no member has a label reading on the analyte. A revision or re-assertion of
  an existing ruling is not refused for that; it cites the release the earlier ruling
  cited. Any class ruling is refused if the class's members changed (for example after
  an ingest) since the record was loaded, or if someone else ruled on the same key: the
  app reloads the record and says so; check it and draft the ruling again.
- If the app cannot confirm that a ruling was saved (the review service's reply was
  lost), it reloads the record and says so. The ruling may already be in force for every
  member: check the list of class rulings before recording it again.
- **Withdraw** takes back a live class ruling. Withdrawing a "holds", every member loses the class-confirmed effect;
  withdrawing a "does not hold", members lose the class-level "does not hold", and any "no effect" it completed is
  lost (the preview lists those drugs). The withdrawal does not touch members' own rulings or label readings.
  Withdrawing a "holds" can make a member read "no effect" when its four roles are ruled out and this ruling was all
  that stated an effect for it; the preview lists every such member. A withdrawal is never refused because the class's
  members changed. A
  class that has lost all its members still appears in the search ("0 members") while a
  ruling of its own stands, so you can withdraw it; the ruling would apply again if
  members returned. A withdrawn ruling offers **Re-assert**, which opens the form filled
  in from it; after the preview it is recorded again as a new revision. A live ruling
  offers **Revise** the same way.
- Class rulings and withdrawals are signed like any other ruling, under **Pending
  signatures**. A class ruling's signature also covers the list of members the ruling
  was made for, so that list cannot be changed afterwards without the signature failing.
  A class ruling signed before 2026-12-22 keeps its signature, which does not cover the
  list. No release is published until such a ruling is signed again; the app does not
  list them, so the operator signs with `drugref sign`.

## Record a clinical revision

The decision form uses Drugref's controlled clinical vocabularies. Before submission,
the reviewer sees the proposed immutable revision and the current row it will replace.
The service derives reviewer identity and upstream-release provenance itself.

Choose **Record revision** to append the new row. A correction inserts a complete
replacement and supersedes the previous row; it never edits clinical history in place.
If another reviewer changed the target after the form was loaded, stale-write
protection rejects the submission and asks for a refresh.

Recording succeeds before signing. That brief unsigned state is intentional: database
publication and possession of a device-local private key are separate operations.

## Enrol and use a signing key

A reviewer can create an Ed25519 key protected by a separate signing-vault passphrase.
The encrypted private half remains in Tauri Stronghold on that device. Only the public
key and its fingerprint are enrolled with the service; the vault passphrase is never
sent there and is not the account password.

Before signing, the app shows the complete human-readable canonical content in signed
order. Long mechanism and management fields remain visible, every identifier and
provenance field is shown, and SQL `NULL` is explicit. Confirm only after comparing that
content with the decision you intend to attest.

The desktop core signs locally. The service then independently rebuilds the canonical
bytes, verifies the Ed25519 signature against the enrolled public key and inserts the
detached signature. Raw canonical bytes and private key material never enter the
WebView.

## Pending signatures and key replacement

Current revisions without a registry-unobjected signature that verifies appear under
**Pending signatures**, including after a queue refresh or application restart. The same
complete confirmation is required whether this is the first signature, an independent
counter-signature, or a new signature on a revision listed as **Re-sign** (its recorded
signature does not match its current content).

If the local vault passphrase is lost, use **Replace key**. The service first records a
time-scoped rotation and withdraws that enrolment; only after it commits does the native
client remove the fixed local vault files. Earlier signatures remain in the audit
history and remain acceptable when they predate the rotation boundary.

## Account and public-key administration

Administrators have two distinct governance surfaces:

- **Accounts** — create reviewers, append profile or role corrections, rotate a
  password, disable an account and revoke its sessions.
- **Key trust** — inspect every public fingerprint, reviewer enrolment, status boundary,
  signature count and current-review impact; then append retirement or compromise after
  explicit confirmation.

Retirement is time-scoped: signatures made before the boundary retain their standing.
Compromise permanently objects to every signature from that fingerprint. Affected
current revisions return to Pending signatures until an independent unobjected key
counter-signs them. The compromised signature remains immutable, and clinical rows
remain visible throughout.

The status displayed by database views is registry policy, not a cached cryptographic
verdict. The GUI distinguishes **Signed**, **Unsigned**, **Signed by revoked key** and
**Signed by unknown key**. An unknown fingerprint is the stronger warning when every
signature is objected; one independent unobjected signature still restores **Signed**.
Historical mathematics is checked by `drugref verify`; PostgreSQL does not perform
Ed25519 verification itself.

The review service does not stop at registry policy for what it shows you. It verifies
every ruling revision and departure acknowledgement the registry reads as signed: in the
pending lists (a ruling is listed as **Re-sign**) and in each ruling's history (shown as
**Signature does not verify**). It does so when none of the unobjected signatures
verifies over the current content, for example one copied from another revision, or a
revision altered after signing. Such a revision stays pending until someone signs it
again.

## Deliberate limits

The reviewer currently has no offline write/synchronisation mode, private-key export or
recovery, automatic clinical re-review, signature quorum requirement, release-manifest
signing UI, or general consumer drug-search surface. Browser preview is representative
layout data only and never substitutes for an authenticated native request.

For the underlying security model, see [Architecture](../architecture/index.md) and
[Signing the curated overlay](../decisions/signing-the-curated-overlay.md).
