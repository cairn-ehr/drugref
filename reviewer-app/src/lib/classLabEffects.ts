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
import { classRulingVerdict } from "./labEffectOutcome";
import type {
  ClassLabEffectRecord,
  ClassMemberEvidence,
  ClassSearchResponse,
  CreateClassLabEffectRulingRequest,
} from "./classLabEffectTypes";
import type { NoEffectPreview, UncoveredMember } from "./noEffectTypes";
import {
  coMedicationKey,
  formToRequest,
  revisionPendingLine,
  rulingFormFromRuling,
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

/** The two verdicts a class ruling can draft (#321); `withdrawn` takes a ruling back instead. */
export type ClassVerdict = "holds" | "does_not_hold";

/** The natural key and verdict of the class ruling being drafted (what the summary is counted against). */
export interface ClassDraft {
  /** Direction drafted. */
  direction: LabEffectDirection;
  /** Role drafted. */
  role: LabEffectRole;
  /** Co-medication condition drafted. */
  coMedication: CoMedication;
  /** The verdict drafted. */
  verdict: ClassVerdict;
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
 * Whether a `holds` draft is kept off this member ("carved out"): the member's own live
 * `does_not_hold` sits on exactly the drafted direction, role and co-medication (db/092). A
 * `does_not_hold` draft carves nobody out: the member's own "no" agrees with it.
 */
export function carvedOut(member: ClassMemberEvidence, draft: ClassDraft): boolean {
  if (draft.verdict === "does_not_hold") return false;
  return member.ownRulings.some(
    (ruling): boolean =>
      ruling.verdict === "does_not_hold" &&
      ruling.direction === draft.direction &&
      ruling.role === draft.role &&
      sameCoMedication(ruling.coMedication, draft.coMedication),
  );
}

/** Whether a member's own or another class's live ruling with this verdict sits on exactly the drafted key. */
function hasRulingOnKey(member: ClassMemberEvidence, draft: ClassDraft, verdict: string): boolean {
  const onKey = (r: { direction: string; role: string; coMedication: CoMedication }): boolean =>
    r.direction === draft.direction && r.role === draft.role && sameCoMedication(r.coMedication, draft.coMedication);
  return (
    member.ownRulings.some((r): boolean => r.verdict === verdict && onKey(r)) ||
    // An older service sent no verdict on a class ruling: that meant `holds`.
    member.otherClassRulings.some((r): boolean => classRulingVerdict(r) === verdict && onKey(r))
  );
}

/** The member's readings with the drafted co-medication whose direction matches the draft's (`unspecified` on either side matches). */
function readingsOnKey(member: ClassMemberEvidence, draft: ClassDraft): { sameCo: number; agreeing: number } {
  const sameCo = member.readings.filter((reading): boolean =>
    sameCoMedication(reading.coMedication, draft.coMedication),
  );
  const agreeing = sameCo.filter(
    (reading): boolean =>
      reading.direction === draft.direction ||
      reading.direction === "unspecified" ||
      draft.direction === "unspecified",
  );
  return { sameCo: sameCo.length, agreeing: agreeing.length };
}

/**
 * Classify one member against the draft.
 *
 * A `does_not_hold` draft, first match wins: (1) a `holds` of the member's own or of another
 * class on the drafted key → contradicts; (2) a `does_not_hold` there → supports (a ruling
 * decides before any reading: the reviewer already answered what the label says); (3) a
 * reading that matches the key (below) → contradicts, because the label states the effect the
 * draft would rule out; (4) otherwise neither.
 *
 * A `holds` draft, first match wins: (1) the member's own `does_not_hold` on the drafted key,
 * or another class's `does_not_hold` there → contradicts (the first carves it out); (2) a
 * reading that matches the key → supports; (3) it has readings with the same co-medication,
 * all in the opposite direction → contradicts; (4) otherwise (nothing found, no label read, or
 * readings only under another co-medication) → neither.
 *
 * A reading matches the key when its co-medication equals the draft's and its direction equals
 * the draft's, or either side is `unspecified`; its role is not compared (a `holds` answers a
 * reading in any role). Absence is never counted as contradiction.
 */
export function memberStance(member: ClassMemberEvidence, draft: ClassDraft): Stance {
  const { sameCo, agreeing } = readingsOnKey(member, draft);
  if (draft.verdict === "does_not_hold") {
    if (hasRulingOnKey(member, draft, "holds")) return "contradicts";
    if (hasRulingOnKey(member, draft, "does_not_hold")) return "supports";
    return agreeing > 0 ? "contradicts" : "neither";
  }
  if (carvedOut(member, draft) || hasRulingOnKey(member, draft, "does_not_hold")) return "contradicts";
  if (agreeing > 0) return "supports";
  // Here every same-co-medication reading is in the opposite direction.
  return sameCo > 0 ? "contradicts" : "neither";
}

/**
 * The member table's "Against the draft" cell: the stance, with "(carved out)" only where a
 * `holds` draft really is kept off the member. A "no" draft shows the stance alone.
 */
export function stanceText(member: ClassMemberEvidence, draft: ClassDraft): string {
  const stance = memberStance(member, draft);
  return carvedOut(member, draft) ? `${stance} (carved out)` : stance;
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
 * Build a class `holds` or `does_not_hold` request from the shared ruling form (reusing the
 * drug form's onset and method rules), or null while the role is unchosen or an onset is
 * invalid. It echoes the record's `reachDigest`, so the service refuses it if the membership
 * changed meanwhile. `expectedNoEffectDigest` is null here: `withDigest` sets it from the preview.
 */
export function classRulingRequest(
  form: LabEffectRulingForm,
  record: ClassLabEffectRecord,
  verdict: "holds" | "does_not_hold",
  expectedRevisionId: number | null,
): CreateClassLabEffectRulingRequest | null {
  const base = formToRequest({ ...form, verdict }, record.targetKey, expectedRevisionId);
  if (base === null) return null;
  const { targetKey: _drugKey, ...ruling } = base;
  return {
    ...ruling,
    verdict,
    classUuid: record.classUuid,
    analyteCode: record.analyteCode,
    expectedReachDigest: record.reachDigest,
    expectedNoEffectDigest: null,
  };
}

/** The class verdict a form drafts: `does_not_hold` when chosen, else `holds` (the class form's default). */
export function classVerdictOf(form: LabEffectRulingForm): ClassVerdict {
  return form.verdict === "does_not_hold" ? "does_not_hold" : "holds";
}

/**
 * Prefill the class form from a live ruling, keeping its verdict: revising a `holds` or a
 * `does_not_hold`, extending a `does_not_hold` to the current members (the same values; the
 * service writes a new revision because the members changed), or re-asserting a withdrawn key
 * (which starts as `holds`).
 */
export function classFormFromRuling(ruling: LabEffectRuling): LabEffectRulingForm {
  return { ...rulingFormFromRuling(ruling), verdict: ruling.verdict === "does_not_hold" ? "does_not_hold" : "holds" };
}

/** What the screen says under one class ruling about members it does not cover; `members` may be empty. */
export interface JoinerNotice {
  text: string;
  members: UncoveredMember[];
}

/**
 * The joiner notice under a LIVE class `does_not_hold`: how many current members joined after
 * it (so it does not cover them), or that an older service could not say. Null for any other
 * ruling, or when every member is covered.
 */
export function joinerNotice(record: ClassLabEffectRecord, ruling: LabEffectRuling): JoinerNotice | null {
  if (ruling.verdict !== "does_not_hold" || ruling.supersededBy !== null) return null;
  if (record.uncovered == null)
    return { text: "Whether members joined after this ruling is unavailable from this review service.", members: [] };
  const members = uncoveredFor(record, ruling.revisionId);
  if (members.length === 0) return null;
  const text =
    members.length === 1
      ? "1 member joined after this ruling and is not covered"
      : `${members.length} members joined after this ruling and are not covered`;
  return { text, members };
}

/**
 * Whether "Extend to current members" is offered under a live class ruling: only when its
 * joiner notice names members to extend to (an older service's notice names none).
 */
export function extendOffered(notice: JoinerNotice | null): boolean {
  return notice !== null && notice.members.length > 0;
}

/**
 * The preview's sentence about revisions. Only the service's preview can say a write changes
 * nothing (`unchanged`): an extension repeats the live ruling field for field and still writes a
 * new revision, because the members changed. `answer` is the service's answer for the request on
 * screen (its `preview` is null from an older service), or null while there is none: then the
 * sentence claims neither a supersession nor "unchanged" (`revisionPendingLine`).
 */
export function classRevisionLine(
  withdrawingRevisionId: number | null,
  expectedRevisionId: number | null,
  answer: { preview: NoEffectPreview | null } | null,
): string {
  if (withdrawingRevisionId !== null) return `This takes back revision #${withdrawingRevisionId}.`;
  if (expectedRevisionId === null) return "This is the first class ruling on this direction, role and co-medication.";
  if (answer === null) return revisionPendingLine(expectedRevisionId);
  if (answer.preview?.unchanged)
    return `The service checked: this matches revision #${expectedRevisionId} field for field, so nothing new is written.`;
  return `This will supersede revision #${expectedRevisionId} on the same direction, role and co-medication.`;
}

/** The members that one live class `does_not_hold` (by revision) does not cover; empty when none or an older service. */
export function uncoveredFor(record: ClassLabEffectRecord, revisionId: number): UncoveredMember[] {
  return record.uncovered?.find((entry): boolean => entry.revisionId === revisionId)?.members ?? [];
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
    expectedNoEffectDigest: null,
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
