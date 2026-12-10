/** Narrow native signing adapter plus explicitly simulated browser-preview state. */

import { invoke } from "@tauri-apps/api/core";
import {
  markPreviewDecisionSigned,
  markPreviewDecisionsObjected,
  previewPendingSignatures,
} from "./decisions";
import { CLASS_PREVIEW_MESSAGE } from "./classLabEffects";
import {
  markPreviewLabEffectSigned,
  previewLabEffectPendingSignatures,
  previewLabEffectSignatureFields,
} from "./labEffects";
import type {
  AdministrativeSigningKeyStatus,
  CanonicalField,
  DeviceSigningStatus,
  PendingReviewSignature,
  ReviewSignaturePreview,
  ReviewSignatureQuery,
  SigningKeyReplacement,
  SigningKeyAdministrationResult,
  SigningKeySummary,
  SigningKeyTrustStatus,
  SigningKeyTrustSummary,
  SignedRevisionRecord,
} from "./types";

/** Whether signing calls may cross the protected native trust boundary. */
const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Fixed browser-preview fingerprint; no private key exists in browser preview. */
const PREVIEW_FINGERPRINT = "a".repeat(64);

/** Mutable browser-only enrolment state used for responsive workflow inspection. */
let previewEnrolled = true;

/** Pending browser-only preview retained across the explicit confirmation step. */
let previewPending: ReviewSignaturePreview | null = null;

/** Browser-only public trust projection for responsive administration testing. */
let previewTrustKeys: SigningKeyTrustSummary[] = [
  previewTrustKey(PREVIEW_FINGERPRINT, "active", "Dr Maya Chen", "maya.chen", 4, 2, 0),
  previewTrustKey("c".repeat(64), "compromised", "Dr Rowan Ellis", "rowan.ellis", 7, 3, 2),
  previewTrustKey("d".repeat(64), "retired", "Dr Aisha Patel", "aisha.patel", 12, 5, 0),
];

/** Load current enrolments and whether an encrypted vault exists on this device. */
export async function loadSigningStatus(): Promise<DeviceSigningStatus> {
  if (isTauri) return invoke<DeviceSigningStatus>("signing_status");
  return {
    localVaultExists: previewEnrolled,
    localKeyFingerprint: previewEnrolled ? PREVIEW_FINGERPRINT : null,
    keys: previewEnrolled ? [previewKey()] : [],
  };
}

/** Load current unsigned revisions that remain available after queue refresh or restart. */
export async function loadPendingReviewSignatures(): Promise<PendingReviewSignature[]> {
  if (isTauri) return invoke<PendingReviewSignature[]>("load_pending_signatures");
  return [...previewPendingSignatures(), ...previewLabEffectPendingSignatures()];
}

/** Load the administrator's public signing-key trust projection. */
export async function loadSigningKeyTrust(): Promise<SigningKeyTrustStatus> {
  if (isTauri) return invoke<SigningKeyTrustStatus>("load_signing_key_trust");
  return { keys: previewTrustKeys.map((key): SigningKeyTrustSummary => ({ ...key })) };
}

/** Append a browser-preview or live administrative trust correction. */
export async function administerSigningKey(
  keyFingerprint: string,
  status: AdministrativeSigningKeyStatus,
): Promise<SigningKeyAdministrationResult> {
  if (isTauri) {
    return invoke<SigningKeyAdministrationResult>("administer_signing_key", {
      keyFingerprint,
      input: { status },
    });
  }
  const current = previewTrustKeys.find(
    (key): boolean => key.keyFingerprint === keyFingerprint,
  );
  if (!current) throw new Error("signing key was not found");
  if (status === "retired" && current.status !== "active" && current.status !== "retired") {
    throw new Error("only an active key can be retired");
  }
  const affected = status === "compromised" ? current.currentRevisionCount : 0;
  const key: SigningKeyTrustSummary = {
    ...current,
    status,
    statusFrom: new Date().toISOString(),
    registeredAt: new Date().toISOString(),
    enrolled: false,
    affectedCurrentRevisionCount: affected,
  };
  previewTrustKeys = previewTrustKeys.map(
    (candidate): SigningKeyTrustSummary =>
      candidate.keyFingerprint === keyFingerprint ? key : candidate,
  );
  if (keyFingerprint === PREVIEW_FINGERPRINT) {
    if (status === "compromised") {
      markPreviewDecisionsObjected("signed_by_revoked_key");
    }
    previewEnrolled = false;
    previewPending = null;
  }
  return {
    key,
    withdrawnEnrolment: current.enrolled,
    revisionsAwaitingCounterSignature: affected,
  };
}

/** Generate or reopen the native vault and enrol only its public key. */
export async function enrolLocalSigningKey(passphrase: string): Promise<SigningKeySummary> {
  if (isTauri) return invoke<SigningKeySummary>("enrol_local_signing_key", { passphrase });
  previewEnrolled = true;
  return previewKey();
}

/** Retire the current enrolment before deleting its fixed native vault files. */
export async function replaceLocalSigningKey(): Promise<SigningKeyReplacement> {
  if (isTauri) return invoke<SigningKeyReplacement>("replace_local_signing_key");
  const replacement: SigningKeyReplacement = {
    keyFingerprint: PREVIEW_FINGERPRINT,
    preservedSignatureCount: 0,
    registryStatus: "rotated",
  };
  previewEnrolled = false;
  previewPending = null;
  return replacement;
}

/** Prepare and retain exact canonical metadata before asking for a passphrase. */
export async function prepareReviewSignature(
  query: ReviewSignatureQuery,
): Promise<ReviewSignaturePreview> {
  if (isTauri) return invoke<ReviewSignaturePreview>("prepare_review_signature", { query });
  // The browser preview has no class records, so it never lists a class ruling to sign.
  if (query.kind === "class_lab_effect") throw new Error(CLASS_PREVIEW_MESSAGE);
  const signedAt = new Date().toISOString();
  const fields =
    query.kind === "lab_effect"
      ? previewLabEffectSignatureFields(query, signedAt)
      : previewSignatureFields(query, signedAt);
  const preview: ReviewSignaturePreview = {
    revisionId: query.revisionId,
    payloadContext: PREVIEW_CONTEXTS[query.kind],
    payloadDigest: "b".repeat(64),
    keyFingerprint: query.keyFingerprint,
    signedAt,
    fieldCount: fields.length,
    fields,
  };
  previewPending = preview;
  return preview;
}

/** Signing context per review kind, for browser-preview payloads only. */
const PREVIEW_CONTEXTS: Readonly<Record<ReviewSignatureQuery["kind"], string>> = {
  interaction_rule: "curated_interaction/v1",
  condition_contradiction: "curated_condition/v1",
  lab_effect: "curated_lab_effect/v1",
  // Unreachable: the preview refuses class signing before reading this (CLASS_PREVIEW_MESSAGE
  // above); the entry exists because the Record type must cover every kind.
  class_lab_effect: "curated_lab_effect/v1",
};

/** Representative complete canonical fields used only for visual workflow testing. */
function previewSignatureFields(
  query: ReviewSignatureQuery,
  signedAt: string,
): CanonicalField[] {
  const sharedTail: CanonicalField[] = [
    { name: "severity", value: "major" },
    {
      name: "mechanism",
      value: "Additive pharmacodynamic effects may increase clinically significant toxicity.",
    },
    {
      name: "management",
      value: "Review the indication and patient-specific risk. Monitor closely and use a safer alternative when the combined risk outweighs benefit.",
    },
    { name: "evidence_grade", value: "established" },
    { name: "question_uuid", value: "33333333-3333-4333-8333-333333333333" },
    { name: "source", value: "MED-RT" },
    { name: "reviewed_by", value: "Dr Maya Chen" },
    { name: "reviewed_against", value: "MED-RT 2026-08-01; DrugCentral 2026-07-15" },
    { name: "reviewed_at", value: "2026-08-18T00:00:00.000000Z" },
    { name: "signer_key_fingerprint", value: query.keyFingerprint },
    { name: "signed_at", value: signedAt },
  ];
  if (query.kind === "interaction_rule") {
    return [
      { name: "subject_moiety_uuid", value: "11111111-1111-4111-8111-111111111111" },
      { name: "object_class_uuid", value: "22222222-2222-4222-8222-222222222222" },
      { name: "relationship", value: "CI_with" },
      { name: "applies", value: "true" },
      ...sharedTail,
    ];
  }
  return [
    { name: "subject_moiety_uuid", value: "11111111-1111-4111-8111-111111111111" },
    { name: "object_condition_uuid", value: "44444444-4444-4444-8444-444444444444" },
    { name: "ruling", value: "contraindicated" },
    ...sharedTail,
  ];
}

/** Sign the already-confirmed native payload and return the refreshed record of its kind. */
export async function completeReviewSignature(
  query: ReviewSignatureQuery,
  preview: ReviewSignaturePreview,
  passphrase: string,
): Promise<SignedRevisionRecord> {
  if (isTauri) {
    return invoke<SignedRevisionRecord>("complete_review_signature", {
      query,
      payloadDigest: preview.payloadDigest,
      passphrase,
    });
  }
  if (!previewPending || previewPending.payloadDigest !== preview.payloadDigest) {
    throw new Error("prepare this exact signature again before confirming it");
  }
  previewPending = null;
  // No class_lab_effect branch: preparing a class signature already threw in the preview,
  // so `previewPending` can never hold one here.
  return query.kind === "lab_effect" ? markPreviewLabEffectSigned(query) : markPreviewDecisionSigned(query);
}

/** Representative public key used only by browser layout preview. */
function previewKey(): SigningKeySummary {
  return {
    keyFingerprint: PREVIEW_FINGERPRINT,
    algorithm: "Ed25519",
    holder: "Dr Maya Chen",
    status: "active",
    enrolledAt: "2026-08-18T00:00:00Z",
    signatureCount: 0,
  };
}

/** Build one representative browser-only trust row without private material. */
function previewTrustKey(
  keyFingerprint: string,
  status: string,
  holder: string,
  username: string,
  signatureCount: number,
  currentRevisionCount: number,
  affectedCurrentRevisionCount: number,
): SigningKeyTrustSummary {
  return {
    keyFingerprint,
    algorithm: "Ed25519",
    holder,
    status,
    statusFrom: "2026-08-18T00:00:00Z",
    registeredAt: "2026-08-18T00:00:00Z",
    reviewerUuid: crypto.randomUUID(),
    username,
    reviewerFullName: holder,
    enrolled: status === "active",
    signatureCount,
    currentRevisionCount,
    affectedCurrentRevisionCount,
  };
}
