/**
 * Pure helpers behind the "no effect" previews (#321). Before a lab-effect ruling is written the
 * service says which drugs it would leave ruled out on all four roles (drugref's only "no
 * effect"); these functions group that answer for display, work out what the reviewer must
 * type, and tie the write to the preview that was seen. Only `previewRuling` and
 * `previewClassRuling` are not pure: they forward to the native shell.
 */

import { COUNT_CONFIRMATION_THRESHOLD } from "./classLabEffects";
import type { CreateClassLabEffectRulingRequest } from "./classLabEffectTypes";
import { invokeChecked } from "./commandError";
import { LAB_EFFECT_ROLES, revisionPendingLine } from "./labEffects";
import type { CreateLabEffectRulingRequest, LabEffectDirection, LabEffectVerdict } from "./labEffectTypes";
import type { CoverageState, NoEffectGain, NoEffectPreview, RoleRuledOut } from "./noEffectTypes";
import { wireLabel } from "./presentation";

/** True inside the native shell; false in the browser stand-in, which has no service to ask. */
const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/**
 * Ask the service what a drug ruling would do; null when the service is older and has no preview
 * route. The browser stand-in answers null too, so its drug form still records as it did.
 */
export async function previewRuling(input: CreateLabEffectRulingRequest): Promise<NoEffectPreview | null> {
  if (!isTauri) return null;
  return invokeChecked<NoEffectPreview | null>("preview_lab_effect_ruling", { input });
}

/** Ask the service what a class ruling would do; null when the service is older and has no preview route. */
export async function previewClassRuling(input: CreateClassLabEffectRulingRequest): Promise<NoEffectPreview | null> {
  return invokeChecked<NoEffectPreview | null>("preview_class_lab_effect_ruling", { input });
}

/**
 * One drug of the gains with the directions it gained on. A drug that gained on both `high`
 * and `low` is ONE entry with two directions when the same rulings rule out its roles in both;
 * when the two directions rest on different rulings (an `unspecified` ruling speaks to both, a
 * `high` one to one) it is one entry per direction, so no role entry is ever merged away or lost.
 */
export interface GainedDrug {
  /** The drug. */
  moietyUuid: string;
  /** Display name of the drug. */
  displayName: string;
  /** Directions it gained on, `high` before `low`. */
  directions: LabEffectDirection[];
  /** False when no label was read for this drug. */
  labelRead: boolean;
  /** True when something still states an effect, or the effect cannot be established: not yet "no effect". */
  masked: boolean;
  /** The drug's state after the write (`ruled_no_effect`, or what masks it). */
  stateAfter: CoverageState;
  /** Every ruling that rules a role out, as the service ordered them (a role may appear twice). */
  roles: RoleRuledOut[];
}

/** A stable text for one role entry, so two role lists can be compared. */
function roleEntryKey({ role, source }: RoleRuledOut): string {
  return source.kind === "this_ruling"
    ? `${role}|this`
    : source.kind === "own_ruling"
      ? `${role}|own|${source.revisionId}`
      : `${role}|class|${source.revisionId}|${source.classUuid}`;
}

/** Listed drugs grouped per drug (see `GainedDrug`), in name order. */
function grouped(listed: NoEffectGain[]): GainedDrug[] {
  const groups = new Map<string, GainedDrug>();
  for (const gain of listed) {
    const masked = gain.stateAfter !== "ruled_no_effect";
    const key = [gain.moietyUuid, gain.stateAfter, gain.labelRead, ...gain.roles.map(roleEntryKey)].join("/");
    const group = groups.get(key);
    if (group) group.directions.push(gain.direction);
    else
      groups.set(key, {
        moietyUuid: gain.moietyUuid,
        displayName: gain.displayName,
        directions: [gain.direction],
        labelRead: gain.labelRead,
        masked,
        stateAfter: gain.stateAfter,
        roles: gain.roles,
      });
  }
  const byName = (a: GainedDrug, b: GainedDrug): number =>
    a.displayName.localeCompare(b.displayName) || a.moietyUuid.localeCompare(b.moietyUuid) || a.directions[0].localeCompare(b.directions[0]);
  const sorted = [...groups.values()].sort(byName);
  for (const group of sorted) group.directions.sort(); // alphabetical is the wanted order: "high" before "low"
  return sorted;
}

/**
 * The drugs a preview lists, grouped per drug, each group in name order: gains given "no
 * effect" at once; gains masked by something that still states an effect; and `unmasked`, drugs
 * whose four roles were already ruled out and which this write leaves reading "no effect"
 * (#395; empty when an older service sent no such list).
 */
export function gainGroups(preview: NoEffectPreview): { atOnce: GainedDrug[]; masked: GainedDrug[]; unmasked: GainedDrug[] } {
  const gains = grouped(preview.gains);
  return {
    atOnce: gains.filter((d): boolean => !d.masked),
    masked: gains.filter((d): boolean => d.masked),
    unmasked: grouped(preview.unmasked ?? []),
  };
}

/** Capitalise the first letter ("high" becomes "High"). */
function capitalised(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/**
 * Where a class stands after the ruling, one line per direction, e.g. "High: 3 of 4 roles ruled
 * out (causes, more dangerous, monitoring). Remaining: interferes." Empty when the preview does
 * not count (a co-medication ruling) or has no standing (a drug preview); a preview that would
 * write nothing still has its lines.
 */
export function standingLines(preview: NoEffectPreview): string[] {
  if (!preview.counts || preview.standing === null) return [];
  return preview.standing.map(({ direction, ruledOutRoles }): string => {
    const out = LAB_EFFECT_ROLES.filter((role): boolean => ruledOutRoles.includes(role));
    const remaining = LAB_EFFECT_ROLES.filter((role): boolean => !out.includes(role));
    const head = `${capitalised(direction)}: ${out.length} of ${LAB_EFFECT_ROLES.length} roles ruled out`;
    if (out.length === 0) return `${head}.`;
    const named = `${head} (${out.map(wireLabel).join(", ")})`;
    return remaining.length === 0 ? `${named}.` : `${named}. Remaining: ${remaining.map(wireLabel).join(", ")}.`;
  });
}

/**
 * Say which ruling rules one role out: "causes: this class #41", "more dangerous: its own
 * ruling #17", "monitoring: this ruling", "interferes: Class B #29". `ownClassUuid` is the
 * class being ruled on (null on the drug form, where every class ruling is named by its class).
 */
export function roleSourceText(role: RoleRuledOut, ownClassUuid: string | null): string {
  const { source } = role;
  const from =
    source.kind === "this_ruling"
      ? "this ruling"
      : source.kind === "own_ruling"
        ? `its own ruling #${source.revisionId}`
        : `${source.classUuid === ownClassUuid ? "this class" : source.className} #${source.revisionId}`;
  return `${wireLabel(role.role)}: ${from}`;
}

/** The number of distinct drugs in a list of the preview (a drug on two directions counts once). */
function drugCount(listed: NoEffectGain[]): number {
  return new Set(listed.map((gain): string => gain.moietyUuid)).size;
}

/**
 * Every drug the preview lists: the gains and the unmasked drugs. The service never puts one
 * (drug, direction) pair in both, but one drug can be in both, once per direction, so count
 * drugs by `moietyUuid` (as `drugCount` does), never by entry.
 */
function listedDrugs(preview: NoEffectPreview): NoEffectGain[] {
  return [...preview.gains, ...(preview.unmasked ?? [])];
}

/**
 * The number the reviewer must type before recording: the number of distinct drugs the preview
 * lists, gained (masked ones too) or unmasked; a drug on two directions counts once. With none,
 * the member count when it is above the usual threshold, else null. With no preview (an older
 * service) only the member-count rule applies.
 */
export function requiredCount(preview: NoEffectPreview | null, memberCount: number): number | null {
  const listed = preview ? drugCount(listedDrugs(preview)) : 0;
  if (listed > 0) return listed;
  return memberCount > COUNT_CONFIRMATION_THRESHOLD ? memberCount : null;
}

/** A text for any JSON value with object keys sorted, so equal values give equal text whatever the property order. */
function canonicalJson(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(canonicalJson).join(",")}]`;
  if (value !== null && typeof value === "object") {
    const entries = Object.entries(value).sort(([a], [b]): number => (a < b ? -1 : 1));
    return `{${entries.map(([k, v]): string => `${JSON.stringify(k)}:${canonicalJson(v)}`).join(",")}}`;
  }
  return JSON.stringify(value) ?? "null";
}

/** The request without its digest field: the part a preview speaks for. */
function withoutDigest(request: object): object {
  const { expectedNoEffectDigest: _digest, ...rest } = request as Record<string, unknown>;
  return rest;
}

/**
 * True when the request that was previewed equals the request about to be sent, ignoring only
 * `expectedNoEffectDigest` and property order. A null previewed request (nothing previewed) is false.
 */
export function previewIsFor(previewedRequest: object | null, request: object): boolean {
  return previewedRequest !== null && canonicalJson(withoutDigest(previewedRequest)) === canonicalJson(withoutDigest(request));
}

/** The copy for withdrawing a class ruling: its own wording when the live ruling is a `does_not_hold`. */
export function withdrawCopy(liveVerdict: LabEffectVerdict): string {
  return liveVerdict === "does_not_hold"
    ? 'Members lose this class-level "does not hold"; any "no effect" it completed is lost (the list follows). ' +
        "The withdrawal does not touch members' own rulings or label readings."
    : // Taking back a "holds" can unmask a member's "no effect"; the check lists such members (#395).
      "Members lose this class ruling. The withdrawal does not touch members' own rulings or label readings. " +
      "A member whose four roles are ruled out, for which this ruling was all that stated an effect and which has " +
      'no "cannot be established" ruling of its own, will read "no effect" afterwards; ' +
      "the check below names every such member.";
}

/**
 * The drug form's withdrawal paragraph. Taking back the drug's own ruling can unmask a
 * "no effect" (other rulings already rule out all four roles); the check below it names the
 * drug when it does (#395), so the sentence points there instead of claiming what the drug
 * will read.
 */
export function drugWithdrawCopy(revisionId: number): string {
  return (
    `This takes back revision #${revisionId}. Afterwards this drug has no ruling of its own on this direction, ` +
    "role and co-medication; what it reads then follows the other rulings and label readings on it. " +
    "If other rulings still rule out all four roles, nothing states an effect and no " +
    '"cannot be established" ruling of its own stands, it will read "no effect": ' +
    "the check below says so when that is the case. " +
    "Label readings the ruling had answered go back on the worklist."
  );
}

/** The request to send: the previewed request plus the preview's digest (null with no preview). */
export function withDigest<T extends { expectedNoEffectDigest: string | null }>(
  request: T,
  preview: NoEffectPreview | null,
): T {
  return { ...request, expectedNoEffectDigest: preview?.digest ?? null };
}

/** Shown in the preview while the service runs its check. */
export const CHECKING_TEXT = "Checking which drugs this would give 'no effect'…";

/** Shown with the fresh preview after the service refused a write whose preview had gone stale. */
export const NO_EFFECT_CHANGED_TEXT =
  "The drugs this ruling would rule out on all four roles changed since your last preview. Check the list again.";

/** The mark beside a gained drug whose labels were never read: its "no effect" rests on no label at all. */
export const NEVER_READ_MARK = "NO LABEL WAS READ FOR THIS DRUG";

/** Why a masked drug does not read "no effect" yet; null for a drug that reads it at once. */
export function maskReason(drug: GainedDrug): string | null {
  if (!drug.masked) return null;
  if (drug.stateAfter === "cannot_establish")
    return 'its own ruling says the effect cannot be established; it reads "no effect" only once no such ruling of its own stands';
  return 'a label reading or a "holds" ruling states an effect; it reads "no effect" only once nothing states one';
}

/** The number of distinct drugs in one group of `gainGroups` (a drug may have a row per direction). */
export function distinctDrugCount(group: GainedDrug[]): number {
  return new Set(group.map((drug): string => drug.moietyUuid)).size;
}

/** "1 drug" / "3 drugs". */
function drugs(count: number): string {
  return count === 1 ? "1 drug" : `${count} drugs`;
}

/** The sentences of the preview block; null where a sentence does not apply. */
export interface PreviewCopy {
  /** The service has no preview route (it is older than the app). */
  unavailable: string | null;
  /** A co-medication "no", which never counts. */
  coMedication: string | null;
  /** How many drugs are ruled out on all four roles (or that none is, for a counting "no"). */
  gains: string | null;
  /** How many drugs already ruled out on all four roles newly read "no effect" (or that an older service cannot say). */
  unmasked: string | null;
  /** The heading of the losses list. */
  losses: string | null;
  /** Which members a class "no" covers. */
  cover: string | null;
}

/**
 * Which sentences the preview block shows. `verdict` is the request's; `memberCount` is the
 * class's member count, or null on the drug form (no class, so no cover sentence and no
 * "cannot be recorded" against an older service).
 */
export function previewCopy(preview: NoEffectPreview | null, verdict: LabEffectVerdict, memberCount: number | null): PreviewCopy {
  const no = verdict === "does_not_hold";
  const isClass = memberCount !== null;
  if (preview === null) {
    const base = 'The check of which drugs this would give "no effect" is unavailable: this review service is older than the app.';
    const blocked = isClass && no ? ' A class "does not hold" cannot be recorded until the service is updated.' : "";
    return { unavailable: base + blocked, coMedication: null, gains: null, unmasked: null, losses: null, cover: null };
  }
  const count = drugCount(preview.gains);
  const unmaskedCount = drugCount(preview.unmasked ?? []);
  const unmasked =
    preview.unmasked === null
      ? preview.unchanged
        ? null
        : "This review service is older than the app: it cannot list a drug whose four roles are already ruled out " +
          'and which this ruling would leave reading "no effect". Check the record after recording.'
      : unmaskedCount > 0
        ? `This ruling leaves ${drugs(unmaskedCount)} reading "no effect" whose four roles were already ruled out: ` +
          "it takes away what still stated an effect, or said the effect cannot be established."
        : null;
  const gains =
    count > 0
      ? `This ruling rules out all four roles for ${drugs(count)}.`
      : no && preview.counts && !preview.unchanged
        ? "No drug becomes ruled out on all four roles by this ruling."
        : null;
  return {
    unavailable: null,
    coMedication: no && !preview.counts ? 'This "no" is for a co-medication, so it never counts toward "no effect".' : null,
    gains,
    unmasked,
    losses: preview.losses.length > 0 ? "These drugs are no longer ruled out on all four roles:" : null,
    cover:
      isClass && no
        ? `Covers the ${memberCount === 1 ? "1 member listed below as it is" : `${memberCount} members listed below as they are`} now. ` +
          "A drug that joins this class later is not covered until the ruling is extended to it."
        : null,
  };
}

/**
 * The label of the typed-count input, saying what is counted so the reviewer can find the
 * number on screen; null when nothing has to be typed (`requiredCount` is null). `action` is
 * the Record button's text.
 */
export function countPrompt(preview: NoEffectPreview | null, memberCount: number, action: string): string | null {
  const required = requiredCount(preview, memberCount);
  if (required === null) return null;
  if (preview !== null && drugCount(listedDrugs(preview)) > 0) {
    const what = preview.unmasked?.length ? 'ruled out on all four roles or newly reading "no effect"' : "ruled out on all four roles";
    return `This ruling leaves ${drugs(required)} ${what} (listed above). Type ${required} to enable "${action}".`;
  }
  return `This class has more than ${COUNT_CONFIRMATION_THRESHOLD} members. Type the member count (${required}) to enable "${action}".`;
}

/** A preview the service answered, with the request it was asked about. */
export interface PreviewAnswer<R> {
  request: R;
  /** Null: the service is older and has no preview route. */
  preview: NoEffectPreview | null;
}

/**
 * Whether Record may be pressed: a preview answered for exactly this request, a `does_not_hold`
 * had a real preview (an older service cannot name the drugs it gives "no effect"), and the
 * typed count equals `requiredCount` when one is required.
 */
export function recordEnabled<R extends { verdict: string }>(
  answer: PreviewAnswer<R> | null,
  request: R | null,
  memberCount: number,
  typed: string,
): boolean {
  if (answer === null || request === null || !previewIsFor(answer.request, request)) return false;
  if (request.verdict === "does_not_hold" && answer.preview === null) return false;
  const required = requiredCount(answer.preview, memberCount);
  return required === null || typed.trim() === String(required);
}

/**
 * The answer when it was for exactly `request`; null when nothing has answered yet, there is no
 * request, or the answer was for another request (the record reloaded and the live revision
 * moved, or the draft changed). Only a current answer may be shown as the preview or recorded.
 */
export function currentAnswer<R extends object>(answer: PreviewAnswer<R> | null, request: R | null): PreviewAnswer<R> | null {
  return answer !== null && request !== null && previewIsFor(answer.request, request) ? answer : null;
}

/**
 * True when an answer is on screen but no longer speaks for `request` (see `currentAnswer`): the
 * form must show `STALE_PREVIEW_TEXT` in its place, keep Record disabled and let Preview run again.
 */
export function previewOutOfDate<R extends object>(answer: PreviewAnswer<R> | null, request: R | null): boolean {
  return answer !== null && currentAnswer(answer, request) === null;
}

/** Shown in place of an out-of-date preview (`previewOutOfDate`). */
export const STALE_PREVIEW_TEXT = "The record changed since this preview; preview again.";

/**
 * Whether the drug form shows the "no effect" block (spec §5.4, "Drug form": only when the dry
 * run reports a change). It shows while the service checks, against an older service (to say
 * the check is unavailable), after a refused write (to say why nothing was recorded), and when
 * the drug gains, loses or newly reads "no effect" (#395: an unmasked drug; a service too old to
 * list one says so, unless nothing is written). `answer` is the current answer, or null.
 */
export function drugBlockShown(answer: PreviewAnswer<unknown> | null, checking: boolean, changed: boolean): boolean {
  if (checking) return true;
  if (answer === null) return false;
  const { preview } = answer;
  if (changed || preview === null || preview.gains.length > 0 || preview.losses.length > 0) return true;
  return preview.unmasked === null ? !preview.unchanged : preview.unmasked.length > 0;
}

/**
 * The drug form's sentence on what the ruling does to the live revision. "Nothing new is
 * written" comes from the service's preview (`unchanged`), never from comparing fields; only an
 * older service (an answer with a null preview) keeps the panel's own field comparison
 * (`repeatsLive`, from `repeatsLiveRuling`). Before any answer it claims neither
 * (`revisionPendingLine`).
 */
export function drugRevisionLine(
  expectedRevisionId: number | null,
  answer: PreviewAnswer<unknown> | null,
  repeatsLive: boolean,
): string {
  if (expectedRevisionId === null) return "This is the first ruling on this direction, role and co-medication.";
  if (answer === null) return revisionPendingLine(expectedRevisionId);
  if (answer.preview?.unchanged)
    return `The service checked: this matches revision #${expectedRevisionId} field for field, so nothing new is written.`;
  if (answer.preview === null && repeatsLive)
    return (
      `This matches revision #${expectedRevisionId} field for field as this panel last loaded it; ` +
      "if the service agrees, nothing new is written."
    );
  return `This will supersede revision #${expectedRevisionId} on the same direction, role and co-medication.`;
}
