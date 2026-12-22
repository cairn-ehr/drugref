/**
 * Lab-effect review (#294 step 4): the native adapter, an isolated browser preview, and the
 * pure helpers the panel's decisions rest on. The database alone decides which readings a ruling
 * answers (`lab_effect_open_label_statement`); nothing here computes that for real data.
 */

import { invoke } from "@tauri-apps/api/core";
import { CommandError, invokeChecked } from "./commandError";
import { PREVIEW_REVIEWER, previewRecord, previewRecords } from "./labEffectPreviewData";
import type {
  CoMedication,
  CreateLabEffectRulingRequest,
  LabEffectDirection,
  LabEffectEvidence,
  LabEffectReading,
  LabEffectRecord,
  LabEffectRole,
  LabEffectRuling,
  LabEffectVerdict,
} from "./labEffectTypes";
import { pendingReasonFor } from "./presentation";
import type { CanonicalField, PendingReviewSignature, ReviewSignatureQuery } from "./types";

/** Whether calls may cross the protected native trust boundary. */
const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Next browser-preview ruling id; deliberately overlaps decision ids, as real ids do. */
let nextPreviewRulingId = 3;

/**
 * A preview's revision sentence while the service has not answered for the request on screen
 * (it is still checking, or its answer was for another request). It names the live revision and
 * claims nothing: only the service's answer can say "supersedes" or "nothing new is written".
 */
export function revisionPendingLine(revisionId: number): string {
  return `This is on the same direction, role and co-medication as revision #${revisionId}.`;
}

/** The fields that say which claim a ruling answers within one (drug, analyte) pair. */
export interface LabEffectKey {
  /** Direction ruled on. */
  direction: LabEffectDirection;
  /** Role ruled on. */
  role: LabEffectRole;
  /** Co-medication condition ruled on. */
  coMedication: CoMedication;
}

/** The editable ruling form. `role` and `verdict` start null so the reviewer must choose them. */
export interface LabEffectRulingForm {
  /** Direction ruled on. */
  direction: LabEffectDirection;
  /** Role ruled on; null until the reviewer picks one. */
  role: LabEffectRole | null;
  /** Co-medication condition ruled on. */
  coMedication: CoMedication;
  /** The finding; null until the reviewer picks one. */
  verdict: LabEffectVerdict | null;
  /** Earliest onset in days, or null when not stated. */
  onsetMinDays: number | null;
  /** Latest onset in days, or null when not stated. */
  onsetMaxDays: number | null;
  /** Assay method; sent only for an `interferes` ruling. */
  method: string;
}

/** One option of the form's co-medication select. */
export interface CoMedicationChoice {
  /** Text shown to the reviewer. */
  label: string;
  /** Wire value sent when chosen. */
  value: CoMedication;
}

/** The four roles a reading or ruling can carry, in display order. */
export const LAB_EFFECT_ROLES: LabEffectRole[] = [
  "causes",
  "more_dangerous",
  "monitoring",
  "interferes",
];

/** The three directions, in display order. */
export const LAB_EFFECT_DIRECTIONS: LabEffectDirection[] = ["high", "low", "unspecified"];

/** The three verdicts the ruling form offers, in display order (`withdrawn` is the Withdraw action, never a form choice). */
export const LAB_EFFECT_VERDICTS: LabEffectVerdict[] = [
  "holds",
  "does_not_hold",
  "cannot_establish",
];

/** Return a stable string for a co-medication, usable as a select value or list key. */
export function coMedicationKey(coMedication: CoMedication): string {
  return coMedication.kind === "none" ? "none" : `${coMedication.kind}:${coMedication.uuid}`;
}

/** Return whether two co-medication conditions are the same. */
export function sameCoMedication(a: CoMedication, b: CoMedication): boolean {
  return coMedicationKey(a) === coMedicationKey(b);
}

/** Return whether a ruling sits on the given natural key. */
function onKey(ruling: LabEffectRuling, key: LabEffectKey): boolean {
  return (
    ruling.direction === key.direction &&
    ruling.role === key.role &&
    sameCoMedication(ruling.coMedication, key.coMedication)
  );
}

/** Narrow a reader's role to a ruling role; `not_read` and `not_an_effect` give null. */
function rulingRole(roleRead: string): LabEffectRole | null {
  return LAB_EFFECT_ROLES.find((role): boolean => role === roleRead) ?? null;
}

/**
 * Prefill a form from one open reading. Direction and co-medication are copied as read
 * (`unspecified` stays `unspecified`); a `not_read` reading leaves `role` null, so no default
 * can record "causes" by accident. Verdict always starts null.
 */
export function rulingFormFromReading(reading: LabEffectReading): LabEffectRulingForm {
  return {
    direction: reading.direction,
    role: rulingRole(reading.roleRead),
    coMedication: reading.coMedication,
    verdict: null,
    onsetMinDays: null,
    onsetMaxDays: null,
    method: "",
  };
}

/**
 * Prefill a form from a live ruling, to revise it (the panel's only way back to a ruling whose
 * readings are closed). A withdrawn ruling leaves `verdict` null: ruling again needs a choice.
 */
export function rulingFormFromRuling(ruling: LabEffectRuling): LabEffectRulingForm {
  return {
    direction: ruling.direction,
    role: ruling.role,
    coMedication: { ...ruling.coMedication },
    verdict: ruling.verdict === "withdrawn" ? null : ruling.verdict,
    onsetMinDays: ruling.onsetMinDays,
    onsetMaxDays: ruling.onsetMaxDays,
    method: ruling.method ?? "",
  };
}

/** Largest onset the service accepts: its field is a Rust i32. */
const MAX_ONSET_DAYS = 2_147_483_647;

/** Return the onset as entered, or null when the input is empty (an empty number input binds a non-number). */
function onsetDays(value: number | null): number | null {
  return typeof value === "number" && !Number.isNaN(value) ? value : null;
}

/**
 * Say why the onset fields cannot be sent, or null when they can. The service takes whole,
 * non-negative days that fit a Rust i32, so 1.5 is refused here, never rounded: rounding
 * would record a number the reviewer did not enter.
 */
export function onsetProblem(form: LabEffectRulingForm): string | null {
  const bad = [form.onsetMinDays, form.onsetMaxDays].some((value): boolean => {
    const days = onsetDays(value);
    return days !== null && !(Number.isInteger(days) && days >= 0 && days <= MAX_ONSET_DAYS);
  });
  return bad ? "Onset must be a whole number of days, zero or more." : null;
}

/**
 * Build the wire request, or null while role or verdict is still unchosen or an onset is
 * not a whole number (submit stays disabled). Method is dropped unless the role is
 * `interferes`; the service checks the rest.
 */
export function formToRequest(
  form: LabEffectRulingForm,
  targetKey: string,
  expectedRevisionId: number | null,
): CreateLabEffectRulingRequest | null {
  if (form.role === null || form.verdict === null || onsetProblem(form) !== null) return null;
  const method = form.role === "interferes" ? form.method.trim() : "";
  return {
    targetKey,
    direction: form.direction,
    role: form.role,
    // A plain copy: the form may be a Svelte state proxy, which cannot be cloned or stored.
    coMedication: { ...form.coMedication },
    verdict: form.verdict,
    onsetMinDays: onsetDays(form.onsetMinDays),
    onsetMaxDays: onsetDays(form.onsetMaxDays),
    method: method || null,
    expectedRevisionId,
    expectedNoEffectDigest: null,
  };
}

/**
 * Build the request that takes one live drug ruling back (db/096): the same key, no onset or
 * method, and the revision being withdrawn, so a stale panel cannot withdraw a newer ruling.
 */
export function withdrawRequest(
  ruling: LabEffectRuling,
  targetKey: string,
): CreateLabEffectRulingRequest {
  return {
    targetKey,
    direction: ruling.direction,
    role: ruling.role,
    coMedication: { ...ruling.coMedication },
    verdict: "withdrawn",
    onsetMinDays: null,
    onsetMaxDays: null,
    method: null,
    expectedRevisionId: ruling.revisionId,
    expectedNoEffectDigest: null,
  };
}

/**
 * Co-medication options: "none" first, then each distinct co-medication the pair's readings,
 * evidence or rulings name. Names come from readings or rulings; evidence carries none.
 */
export function coMedicationChoices(record: LabEffectRecord): CoMedicationChoice[] {
  const choices: CoMedicationChoice[] = [{ label: "None — the drug alone", value: { kind: "none" } }];
  const seen = new Set(["none"]);
  for (const { coMedication } of [...record.openReadings, ...record.evidence, ...record.rulings]) {
    const key = coMedicationKey(coMedication);
    if (seen.has(key) || coMedication.kind === "none") continue;
    seen.add(key);
    const name = coMedicationName(record, coMedication) ?? coMedication.uuid;
    choices.push({ label: `With ${name} (${coMedication.kind})`, value: coMedication });
  }
  return choices;
}

/** The display name a reading or ruling gives a co-medication, or null if none does. */
export function coMedicationName(record: LabEffectRecord, coMedication: CoMedication): string | null {
  return (
    [...record.openReadings, ...record.rulings].find(
      (item): boolean =>
        item.coMedicationName !== null && sameCoMedication(item.coMedication, coMedication),
    )?.coMedicationName ?? null
  );
}

/** The live ruling's revision id on a natural key (the form's `expectedRevisionId`), or null. */
export function liveRevisionFor(record: { rulings: LabEffectRuling[] }, key: LabEffectKey): number | null {
  return (
    record.rulings.find((ruling): boolean => ruling.supersededBy === null && onKey(ruling, key))
      ?.revisionId ?? null
  );
}

/**
 * Whether a request repeats the live ruling field for field, so the service would write
 * nothing: the Python writer's compared fields (verdict, onset, method, reviewer, release).
 * The question is not on the wire; every GUI ruling cites the pair's one question, so a
 * Python-written ruling without it is the only miss, and the after-submit check
 * (`rulingOutcome` in `labEffectOutcome.ts`) stays the authority.
 */
export function repeatsLiveRuling(
  request: CreateLabEffectRulingRequest,
  live: LabEffectRuling | undefined,
  reviewerName: string,
  reviewedAgainst: string | null,
): boolean {
  return (
    live !== undefined &&
    live.verdict === request.verdict &&
    live.onsetMinDays === request.onsetMinDays &&
    live.onsetMaxDays === request.onsetMaxDays &&
    live.method === request.method &&
    live.reviewedBy === reviewerName &&
    live.reviewedAgainst === (reviewedAgainst ?? live.reviewedAgainst)
  );
}

/** Group rulings by natural key: each group is the live ruling first, then older revisions newest first (drug or class record). */
export function rulingGroups(record: { rulings: LabEffectRuling[] }): LabEffectRuling[][] {
  const groups = new Map<string, LabEffectRuling[]>();
  for (const ruling of [...record.rulings].reverse()) {
    const key = `${ruling.direction}|${ruling.role}|${coMedicationKey(ruling.coMedication)}`;
    groups.set(key, [...(groups.get(key) ?? []), ruling]);
  }
  return [...groups.values()].map((group) => [
    ...group.filter((ruling): boolean => ruling.supersededBy === null),
    ...group.filter((ruling): boolean => ruling.supersededBy !== null),
  ]);
}

/** Render an onset range in words, or say none was stated. */
export function onsetLabel(min: number | null, max: number | null): string {
  if (min === null && max === null) return "not stated";
  if (min === null) return `up to ${max} days`;
  return max === null ? `from ${min} days` : `${min}–${max} days`;
}

/** Load one pair's open readings, quoted evidence and rulings. */
export async function loadLabEffectRecord(targetKey: string): Promise<LabEffectRecord> {
  if (isTauri) return invoke<LabEffectRecord>("load_lab_effect_record", { targetKey });
  return structuredClone(previewRecord(targetKey));
}

/** Record one ruling; the service refuses it (409) if the natural key changed since loading. */
export async function createLabEffectRuling(
  input: CreateLabEffectRulingRequest,
): Promise<LabEffectRecord> {
  if (isTauri) return invokeChecked<LabEffectRecord>("create_lab_effect_ruling", { input });
  const record = previewRecord(input.targetKey);
  const live = liveRevisionFor(record, input);
  if (live !== input.expectedRevisionId) {
    throw new CommandError("this ruling changed since this form was loaded; reload the record", {
      code: "stale_form",
    });
  }
  const reviewedAgainst =
    record.nextReviewedAgainst ??
    record.rulings.find((ruling): boolean => ruling.revisionId === live)?.reviewedAgainst;
  if (!reviewedAgainst) {
    throw new Error("this pair has no label readings left; only an existing ruling can be revised");
  }
  // Preview stand-in for the service's idempotent step: an identical ruling writes nothing.
  const liveRuling = record.rulings.find((ruling): boolean => ruling.revisionId === live);
  if (repeatsLiveRuling(input, liveRuling, PREVIEW_REVIEWER, record.nextReviewedAgainst)) {
    return structuredClone(record);
  }
  const revisionId = nextPreviewRulingId++;
  const name = coMedicationName(record, input.coMedication);
  record.rulings = record.rulings.map((ruling) =>
    ruling.revisionId === live ? { ...ruling, supersededBy: revisionId } : ruling,
  );
  record.rulings.push({
    revisionId,
    direction: input.direction,
    role: input.role,
    coMedication: input.coMedication,
    coMedicationName: name,
    verdict: input.verdict,
    onsetMinDays: input.onsetMinDays,
    onsetMaxDays: input.onsetMaxDays,
    method: input.method,
    reviewedBy: PREVIEW_REVIEWER,
    reviewedAgainst,
    reviewedAt: new Date().toISOString(),
    supersededBy: null,
    signatureStatus: "unsigned",
  });
  // Preview stand-in for db/092 rule 3: only the drug's own `does_not_hold` on a class ruling's key carves it out.
  // `?? null`: a record whose class rulings are unknown (#322) stays unknown.
  record.classRulings = record.classRulings?.map((ruling) =>
    ruling.direction === input.direction && ruling.role === input.role && sameCoMedication(ruling.coMedication, input.coMedication)
      ? { ...ruling, carvedOut: input.verdict === "does_not_hold" }
      : ruling,
  ) ?? null;
  // Preview stand-in, not db/092: drop only the reading whose own key equals the ruling's key.
  // A withdrawal answers nothing; the preview keeps no closed readings, so it reopens none.
  if (input.verdict === "withdrawn") return structuredClone(record);
  record.openReadings = record.openReadings.filter(
    (reading): boolean =>
      !(
        reading.direction === input.direction &&
        reading.roleRead === input.role &&
        sameCoMedication(reading.coMedication, input.coMedication)
      ),
  );
  return structuredClone(record);
}

/** Browser-preview live lab-effect rulings still awaiting a signature. */
export function previewLabEffectPendingSignatures(): PendingReviewSignature[] {
  return [...previewRecords.values()].flatMap((record) =>
    record.rulings
      .filter((ruling): boolean => ruling.supersededBy === null && ruling.signatureStatus !== "signed")
      .map((ruling): PendingReviewSignature => ({
        kind: "lab_effect",
        targetKey: record.targetKey,
        revisionId: ruling.revisionId,
        subjectName: record.subjectName,
        objectName: record.analyteName,
        decision: `${ruling.verdict} · ${ruling.role} · ${ruling.direction}`,
        reviewedBy: ruling.reviewedBy,
        reviewedAt: ruling.reviewedAt,
        pendingReason: pendingReasonFor(ruling.signatureStatus),
        objectedSignatureCount:
          pendingReasonFor(ruling.signatureStatus) === "needs_counter_signature" ? 1 : 0,
      })),
  );
}

/** Mark one browser-preview ruling signed after simulated verification. */
export function markPreviewLabEffectSigned(query: ReviewSignatureQuery): LabEffectRecord {
  const record = previewRecord(query.targetKey);
  record.rulings = record.rulings.map((ruling) =>
    ruling.revisionId === query.revisionId ? { ...ruling, signatureStatus: "signed" } : ruling,
  );
  return structuredClone(record);
}

/**
 * The 23 `curated_lab_effect/v2` fields of one browser-preview ruling, in frozen order.
 * `reach_members_sha256` (issue 394) is null: a drug ruling has no member list to sign.
 */
export function previewLabEffectSignatureFields(
  query: ReviewSignatureQuery,
  signedAt: string,
): CanonicalField[] {
  const record = previewRecord(query.targetKey);
  const ruling = record.rulings.find((item): boolean => item.revisionId === query.revisionId);
  if (!ruling) throw new Error("this lab-effect revision is not in the preview record");
  const co = ruling.coMedication;
  const coUuid = co.kind === "none" ? null : co.uuid;
  const days = (value: number | null): string | null => (value === null ? null : String(value));
  const values: [string, string | null][] = [
    ["subject_class_uuid", null],
    ["subject_moiety_uuid", record.moietyUuid],
    ["analyte_code", record.analyteCode],
    ["direction", ruling.direction],
    ["role", ruling.role],
    ["co_medication_moiety_uuid", co.kind === "moiety" ? coUuid : null],
    ["co_medication_class_uuid", co.kind === "class" ? coUuid : null],
    ["subject_kind", "moiety"],
    ["subject_uuid", record.moietyUuid],
    ["co_medication_kind", co.kind],
    ["co_medication_uuid", coUuid ?? "00000000-0000-0000-0000-000000000000"],
    ["verdict", ruling.verdict],
    ["onset_min_days", days(ruling.onsetMinDays)],
    ["onset_max_days", days(ruling.onsetMaxDays)],
    ["method", ruling.method],
    ["question_uuid", record.questionUuid],
    ["source", "DRUGREF"],
    ["reviewed_by", ruling.reviewedBy],
    ["reviewed_against", ruling.reviewedAgainst],
    ["reviewed_at", ruling.reviewedAt],
    ["reach_members_sha256", null],
    ["signer_key_fingerprint", query.keyFingerprint],
    ["signed_at", signedAt],
  ];
  return values.map(([name, value]): CanonicalField => ({ name, value }));
}
