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
import { LAB_EFFECT_ROLES } from "./labEffects";
import type { CreateLabEffectRulingRequest, LabEffectDirection, LabEffectVerdict } from "./labEffectTypes";
import type { NoEffectPreview, RoleRuledOut } from "./noEffectTypes";
import { wireLabel } from "./presentation";

/** Ask the service what a drug ruling would do; null when the service is older and has no preview route. */
export async function previewRuling(input: CreateLabEffectRulingRequest): Promise<NoEffectPreview | null> {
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
  /** True when something still states an effect: the drug is not yet "no effect". */
  masked: boolean;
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

/**
 * Gains grouped per drug (see `GainedDrug`), split into drugs given "no effect" at once and
 * drugs masked by something that still states an effect; each in name order.
 */
export function gainGroups(preview: NoEffectPreview): { atOnce: GainedDrug[]; masked: GainedDrug[] } {
  const groups = new Map<string, GainedDrug>();
  for (const gain of preview.gains) {
    const masked = gain.stateAfter !== "ruled_no_effect";
    const key = [gain.moietyUuid, masked, gain.labelRead, ...gain.roles.map(roleEntryKey)].join("/");
    const group = groups.get(key);
    if (group) group.directions.push(gain.direction);
    else
      groups.set(key, {
        moietyUuid: gain.moietyUuid,
        displayName: gain.displayName,
        directions: [gain.direction],
        labelRead: gain.labelRead,
        masked,
        roles: gain.roles,
      });
  }
  const byName = (a: GainedDrug, b: GainedDrug): number =>
    a.displayName.localeCompare(b.displayName) || a.moietyUuid.localeCompare(b.moietyUuid) || a.directions[0].localeCompare(b.directions[0]);
  const sorted = [...groups.values()].sort(byName);
  for (const group of sorted) group.directions.sort(); // alphabetical is the wanted order: "high" before "low"
  return { atOnce: sorted.filter((d): boolean => !d.masked), masked: sorted.filter((d): boolean => d.masked) };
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

/**
 * The number the reviewer must type before recording: the number of distinct gained drugs
 * (masked ones too; a drug on two directions counts once). With no gains, the member count when
 * it is above the usual threshold, else null. With no preview (an older service) only the
 * member-count rule applies.
 */
export function requiredCount(preview: NoEffectPreview | null, memberCount: number): number | null {
  const drugs = new Set(preview?.gains.map((gain): string => gain.moietyUuid));
  if (drugs.size > 0) return drugs.size;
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
    ? 'Members lose this class-level "does not hold". Any "no effect" it completed is lost (the drugs are listed below). Members\' own rulings and label readings are unchanged.'
    : "Members lose this class ruling. Their own rulings and label readings are unchanged.";
}

/** The request to send: the previewed request plus the preview's digest (null with no preview). */
export function withDigest<T extends { expectedNoEffectDigest: string | null }>(
  request: T,
  preview: NoEffectPreview | null,
): T {
  return { ...request, expectedNoEffectDigest: preview?.digest ?? null };
}
