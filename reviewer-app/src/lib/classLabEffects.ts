/**
 * Class lab-effect rulings (#294): the native adapter and the pure helpers the class screen's
 * counts and guards rest on. Every display decision lives here as a small pure function; the
 * guards, co-medication choices and key parsing are tested in `classLabEffects.test.ts`.
 *
 * The counts are a reading aid only: no threshold here decides anything, and nothing here
 * decides which rows a class ruling reaches (the database does, db/092).
 */

import { invoke } from "@tauri-apps/api/core";
import { invokeChecked } from "./commandError";
import type {
  ClassLabEffectRecord,
  ClassMemberEvidence,
  ClassSearchResponse,
  CreateClassLabEffectRulingRequest,
} from "./classLabEffectTypes";
import {
  coMedicationKey,
  formToRequest,
  sameCoMedication,
  type CoMedicationChoice,
  type LabEffectRulingForm,
} from "./labEffects";
import type { CoMedication, LabEffectDirection, LabEffectRole, LabEffectRuling } from "./labEffectTypes";

/** Whether calls may cross the protected native trust boundary. */
const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** What the class screen shows in browser-preview mode: there is no class fixture. */
export const CLASS_PREVIEW_MESSAGE = "Class rulings need the live review service.";

/** How one member's evidence stands against the drafted class ruling. */
export type Stance = "supports" | "contradicts" | "neither";

/** The natural key of the class ruling being drafted (what the summary is counted against). */
export interface ClassDraft {
  /** Direction drafted. */
  direction: LabEffectDirection;
  /** Role drafted. */
  role: LabEffectRole;
  /** Co-medication condition drafted. */
  coMedication: CoMedication;
}

/** Support counts over every member of the class. */
export interface ClassSummary {
  supports: number;
  contradicts: number;
  neither: number;
  total: number;
}

/** Above this many members, submitting needs the member count typed (owner, 2026-11-30). */
export const COUNT_CONFIRMATION_THRESHOLD = 200;

/** Whether a class this size needs its member count typed before submitting. */
export function needsCountConfirmation(memberCount: number): boolean {
  return memberCount > COUNT_CONFIRMATION_THRESHOLD;
}

/** Whether the typed text is exactly the member count (surrounding spaces ignored). */
export function countConfirmed(memberCount: number, typed: string): boolean {
  return typed.trim() === String(memberCount);
}

/**
 * Whether the member's own live `does_not_hold` sits on exactly the drafted direction, role
 * and co-medication: db/092 then keeps the class ruling off this member ("carved out").
 */
export function carvedOut(member: ClassMemberEvidence, draft: ClassDraft): boolean {
  return member.ownRulings.some(
    (ruling): boolean =>
      ruling.verdict === "does_not_hold" &&
      ruling.direction === draft.direction &&
      ruling.role === draft.role &&
      sameCoMedication(ruling.coMedication, draft.coMedication),
  );
}

/**
 * Classify one member against the draft, first match wins:
 * (1) its own `does_not_hold` on the drafted key → contradicts (it is carved out);
 * (2) a reading with the same co-medication whose direction matches the draft's, or either
 *     side is `unspecified` → supports (any role: a `holds` answers a reading in any role);
 * (3) it has readings with the same co-medication, all in the opposite direction → contradicts;
 * (4) otherwise (nothing found, no label read, or readings only under another co-medication)
 *     → neither. Absence is never counted as contradiction.
 */
export function memberStance(member: ClassMemberEvidence, draft: ClassDraft): Stance {
  if (carvedOut(member, draft)) return "contradicts";
  const sameCo = member.readings.filter((reading): boolean =>
    sameCoMedication(reading.coMedication, draft.coMedication),
  );
  const agrees = sameCo.some(
    (reading): boolean =>
      reading.direction === draft.direction ||
      reading.direction === "unspecified" ||
      draft.direction === "unspecified",
  );
  if (agrees) return "supports";
  // Here every same-co-medication reading is in the opposite direction (step 2 took the rest).
  return sameCo.length > 0 ? "contradicts" : "neither";
}

/** Count supports / contradicts / neither over ALL members (the table may page; this never does). */
export function classSummary(record: ClassLabEffectRecord, draft: ClassDraft): ClassSummary {
  const summary: ClassSummary = { supports: 0, contradicts: 0, neither: 0, total: record.members.length };
  for (const member of record.members) summary[memberStance(member, draft)] += 1;
  return summary;
}

/** The summary line at the top of the record, e.g. "ACE inhibitors · Potassium high: 16 of 17 members support; 0 contradict; 1 neither". */
export function summaryLine(record: ClassLabEffectRecord, draft: ClassDraft): string {
  const s = classSummary(record, draft);
  return `${record.className} · ${record.analyteName} ${draft.direction}: ${s.supports} of ${s.total} members support; ${s.contradicts} contradict; ${s.neither} neither`;
}

/**
 * Co-medication options: "none" first, then each distinct co-medication the members' readings
 * or the class's own rulings name (a revision or withdrawal must be able to show its key even
 * when no reading carries it any more). Readings carry no name, so one is borrowed from a
 * ruling that names it, else the UUID.
 */
export function classCoMedicationChoices(record: ClassLabEffectRecord): CoMedicationChoice[] {
  const named = [...record.rulings, ...record.members.flatMap((member) => member.otherClassRulings)];
  const choices: CoMedicationChoice[] = [{ label: "None — the drug alone", value: { kind: "none" } }];
  const seen = new Set(["none"]);
  for (const { coMedication } of [...record.members.flatMap((member) => member.readings), ...record.rulings]) {
    const key = coMedicationKey(coMedication);
    if (seen.has(key) || coMedication.kind === "none") continue;
    seen.add(key);
    const name =
      named.find((item): boolean => item.coMedicationName !== null && sameCoMedication(item.coMedication, coMedication))
        ?.coMedicationName ?? coMedication.uuid;
    choices.push({ label: `With ${name} (${coMedication.kind})`, value: coMedication });
  }
  return choices;
}

/**
 * Build a class `holds` request from the shared ruling form (reusing the drug form's onset and
 * method rules), or null while the role is unchosen or an onset is invalid. It echoes the
 * record's `reachDigest`, so the service refuses it if the membership changed meanwhile.
 */
export function classHoldsRequest(
  form: LabEffectRulingForm,
  record: ClassLabEffectRecord,
  expectedRevisionId: number | null,
): CreateClassLabEffectRulingRequest | null {
  const base = formToRequest({ ...form, verdict: "holds" }, record.targetKey, expectedRevisionId);
  if (base === null) return null;
  const { targetKey: _drugKey, ...ruling } = base;
  return {
    ...ruling,
    verdict: "holds",
    classUuid: record.classUuid,
    analyteCode: record.analyteCode,
    expectedReachDigest: record.reachDigest,
  };
}

/** Build the request that withdraws one live class ruling: same key, no onset or method. */
export function classWithdrawRequest(
  ruling: LabEffectRuling,
  record: ClassLabEffectRecord,
): CreateClassLabEffectRulingRequest {
  return {
    classUuid: record.classUuid,
    analyteCode: record.analyteCode,
    direction: ruling.direction,
    role: ruling.role,
    coMedication: { ...ruling.coMedication },
    verdict: "withdrawn",
    onsetMinDays: null,
    onsetMaxDays: null,
    method: null,
    expectedRevisionId: ruling.revisionId,
    expectedReachDigest: null,
  };
}

/** Split a `LABCLASS:<class uuid>:<analyte code>` key (the pending list's target key). */
export function classKeyParts(targetKey: string): { classUuid: string; analyteCode: string } {
  const [, classUuid = "", analyteCode = ""] = targetKey.split(":");
  return { classUuid, analyteCode };
}

/** Find classes that reach at least one drug, by literal text in their name. */
export async function searchClasses(q: string): Promise<ClassSearchResponse> {
  if (!isTauri) throw new Error(CLASS_PREVIEW_MESSAGE);
  return invoke<ClassSearchResponse>("search_lab_effect_classes", { q });
}

/**
 * Load one class's members, their evidence on the analyte, and its rulings. `null` lets the
 * service pick (normally the analyte with readings from the most members); the record says which.
 */
export async function loadClassRecord(classUuid: string, analyteCode: string | null): Promise<ClassLabEffectRecord> {
  if (!isTauri) throw new Error(CLASS_PREVIEW_MESSAGE);
  return invoke<ClassLabEffectRecord>("load_class_lab_effect_record", { classUuid, analyteCode });
}

/** Record a class ruling or withdrawal; the service refuses it (409) if the key or membership changed. */
export async function createClassRuling(
  input: CreateClassLabEffectRulingRequest,
): Promise<ClassLabEffectRecord> {
  if (!isTauri) throw new Error(CLASS_PREVIEW_MESSAGE);
  return invokeChecked<ClassLabEffectRecord>("create_class_lab_effect_ruling", { input });
}
