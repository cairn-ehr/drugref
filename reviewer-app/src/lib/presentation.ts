/** Pure presentation transformations shared across reviewer GUI components. */

import type { CoMedication } from "./labEffectTypes";
import type {
  PendingReviewSignature,
  ReviewKind,
  ReviewQueueItem,
  ReviewQueueSummary,
  SignatureStatus,
} from "./types";

/** Maximum number of letters displayed in a reviewer avatar. */
const REVIEWER_INITIALS_LENGTH = 2;

/** Number of characters in the date portion of an RFC 3339 timestamp. */
const RFC3339_DATE_LENGTH = 10;

/** Count at which an English display noun uses its singular form. */
const SINGULAR_COUNT = 1;

/** Honorific omitted from reviewer avatars because it adds no identifying letter. */
const LEADING_DOCTOR_HONORIFIC = /^Dr\s+/u;

/** Human labels for the complete published registry-level signature vocabulary. */
const SIGNATURE_STATUS_LABELS: Readonly<Record<SignatureStatus, string>> = {
  unsigned: "Unsigned",
  signed: "Signed",
  signed_by_revoked_key: "Signed by revoked key",
  signed_by_unknown_key: "Signed by unknown key",
  bad_signature: "Signature does not verify",
};

/** Human labels for each review queue kind. */
const REVIEW_KIND_LABELS: Readonly<Record<ReviewKind, string>> = {
  interaction_rule: "Interaction rule",
  condition_contradiction: "Condition conflict",
  lab_effect: "Lab effect",
  class_lab_effect: "Class lab effect",
};

/** Return a concise human label for a review queue kind. */
export function reviewKindLabel(kind: ReviewKind): string {
  return REVIEW_KIND_LABELS[kind];
}

/** Render the published registry-level signature vocabulary for human review. */
export function signatureStatusLabel(status: SignatureStatus): string {
  return SIGNATURE_STATUS_LABELS[status];
}

/** Return whether a current revision still needs an independent attestation. */
export function signatureNeedsAttestation(status: SignatureStatus): boolean {
  return status !== "signed";
}

/** The pending reason of a needs-attention revision's status: unsigned and bad
 * signatures need a fresh signature; registry-objected ones a counter-signature. */
export function pendingReasonFor(status: SignatureStatus): PendingReviewSignature["pendingReason"] {
  return status === "unsigned" || status === "bad_signature" ? status : "needs_counter_signature";
}

/** Derive stable uppercase avatar initials from a reviewer's display name. */
export function reviewerInitials(fullName: string): string {
  return fullName
    .replace(LEADING_DOCTOR_HONORIFIC, "")
    .split(/\s+/u)
    .map((part: string): string => {
      const [initial = ""] = part;
      return initial;
    })
    .join("")
    .slice(0, REVIEWER_INITIALS_LENGTH)
    .toUpperCase();
}

/** Return the total number of unresolved records represented by a queue summary. */
export function unresolvedQueueCount(summary: ReviewQueueSummary): number {
  return summary.interactionRules + summary.conditionContradictions + summary.labEffects;
}

/** Keep an empty result set's page heading human-readable as "page 1 of 1". */
export function visiblePageCount(totalPages: number): number {
  return Math.max(totalPages, SINGULAR_COUNT);
}

/** Extract the calendar date from the service's RFC 3339 queue timestamp. */
export function queueReadDate(generatedAt: string): string {
  return generatedAt.slice(0, RFC3339_DATE_LENGTH);
}

/** Render a working-record timestamp as a compact local date and time. */
export function workingRecordDate(recordedAt: string): string {
  return new Date(recordedAt).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

/**
 * Return the selected item when retained by a refreshed page; else `held` when it is the
 * selection (an item kept on screen after a ruling retired it from the queue); else the
 * page's first item.
 */
export function retainedQueueSelection(
  items: ReviewQueueItem[],
  selectedId: string,
  held: ReviewQueueItem | null = null,
): ReviewQueueItem | null {
  const [firstItem = null] = items;
  return (
    items.find((item: ReviewQueueItem): boolean => item.id === selectedId) ??
    (held?.id === selectedId ? held : null) ??
    firstItem
  );
}

/** Render the enrolled signing-key count with the correct English noun. */
export function keyCountLabel(keyCount: number): string {
  return `${keyCount} ${keyCount === SINGULAR_COUNT ? "key" : "keys"}`;
}

/** Render a wire spelling as words ("does_not_hold" → "does not hold"); an unread role says so. */
export function wireLabel(value: string): string {
  return value === "not_read" ? "role not read" : value.replaceAll("_", " ");
}

/** Say what a co-medication condition is, in words; `name` falls back to the UUID. */
export function coMedicationText(coMedication: CoMedication, name: string | null): string {
  return coMedication.kind === "none" ? "drug alone" : `with ${name ?? coMedication.uuid} (${coMedication.kind})`;
}

/**
 * Shown after a ruling preview's "Reviewed against" release. The form reads the release from the
 * record as loaded, but the service names it afresh when it writes: after a new ingest the two
 * differ, so the preview must not present its copy as what will be stored (#315).
 */
export const REVIEWED_AGAINST_CAVEAT = "(as this panel last loaded it; the service cites the release current when you submit)";

/**
 * The ruling preview's "Reviewed against" line. With no label reading left the service cites
 * the live ruling's release, so only a revision can be recorded: null means a FIRST ruling on
 * this key, which the service refuses (409), so the preview must not offer to record it.
 * `noReadings` says why there is no release, e.g. "this pair has no label readings left".
 */
export function reviewedAgainstText(
  nextReviewedAgainst: string | null,
  expectedRevisionId: number | null,
  noReadings: string,
): string | null {
  if (nextReviewedAgainst !== null) return nextReviewedAgainst;
  return expectedRevisionId === null ? null : `the live ruling's release (${noReadings})`;
}
