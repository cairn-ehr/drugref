/**
 * The "no effect" answers an ingest created (#396, #406): native adapter, an isolated browser
 * preview, and the pure helpers behind the screen. An ingest writes no ruling, so no preview
 * ever showed these; publishing waits until a signed-in reviewer confirms having read the list.
 */

import { invoke } from "@tauri-apps/api/core";
import { CommandError, invokeChecked, isStaleForm, isUnconfirmed, errorText } from "./commandError";

/** True inside the native shell; false in the browser stand-in. */
const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** One (drug, analyte, direction) an ingest made read "no effect"; mirrors `reviewer_domain`. */
export interface IngestNoEffectFinding {
  /** The finding's id in this database. */
  findingId: number;
  /** The ingest run that made the drug read "no effect". */
  ingestRunId: number;
  /** The source that run read, e.g. "MED-RT". */
  source: string;
  /** The release of that source. */
  upstreamRelease: string;
  /** RFC 3339 time the finding was recorded (the run's finish). */
  foundAt: string;
  /** The drug. */
  moietyUuid: string;
  /** Display name of the drug. */
  displayName: string;
  /** The analyte. */
  analyteCode: string;
  /** Display name of the analyte. */
  analyteName: string;
  /** The direction that reads "no effect". */
  direction: "high" | "low";
  /** False when no label was read for this drug: its "no effect" rests on no label at all. */
  labelRead: boolean;
  /** The registered `LABEFFECT:` key that opens the drug's record; null when it has none. */
  drugTargetKey: string | null;
}

/** The whole list, with the digest that names exactly these findings. */
export interface IngestNoEffectList {
  /** Every unseen finding, oldest run first, then by drug. */
  findings: IngestNoEffectFinding[];
  /** Sent back to confirm: the service refuses when the list is no longer this one. */
  digest: string;
}

/** What one confirmation recorded. */
export interface IngestNoEffectConfirmation {
  /** Number of findings recorded as seen. */
  recorded: number;
  /** The signed-in reviewer's name, as the service recorded it. */
  seenBy: string;
}

/** Browser-only findings so the layout can be inspected without a service. */
let previewList: IngestNoEffectList = {
  digest: "preview",
  findings: (["sotalol", "nadolol"] as const).map((displayName, index) => ({
    findingId: index + 1,
    ingestRunId: 41,
    source: "MED-RT",
    upstreamRelease: "2026.12.07",
    foundAt: "2026-12-20T03:15:00Z",
    moietyUuid: `00000000-0000-4000-8000-00000000005${index}`,
    displayName,
    analyteCode: "potassium",
    analyteName: "Potassium",
    direction: "high" as const,
    labelRead: index === 0,
    drugTargetKey: null,
  })),
};

/** Load every ingest-made "no effect" no reviewer has seen: what `drugref audit no-effect` prints. */
export async function loadIngestNoEffect(): Promise<IngestNoEffectList> {
  if (isTauri) return invoke<IngestNoEffectList>("load_ingest_no_effect");
  return { ...previewList, findings: [...previewList.findings] };
}

/** Record that the signed-in reviewer has seen the list `expectedDigest` names. No name is sent. */
export async function confirmIngestNoEffect(expectedDigest: string): Promise<IngestNoEffectConfirmation> {
  if (isTauri) return invokeChecked<IngestNoEffectConfirmation>("confirm_ingest_no_effect", { input: { expectedDigest } });
  const recorded = previewList.findings.length;
  if (recorded === 0) throw new CommandError("nothing is left to confirm", { code: "stale_form" });
  previewList = { digest: "preview-empty", findings: [] };
  return { recorded, seenBy: "Dr Maya Chen (preview)" };
}

/** The findings of one ingest run. */
export interface FindingRun {
  /** The run. */
  ingestRunId: number;
  /** The source it read. */
  source: string;
  /** The release of that source. */
  upstreamRelease: string;
  /** RFC 3339 time its findings were recorded. */
  foundAt: string;
  /** Its findings, in the service's order. */
  findings: IngestNoEffectFinding[];
}

/** Group the list by the run that made each finding, keeping the service's order. */
export function findingRuns(list: IngestNoEffectList): FindingRun[] {
  const runs = new Map<number, FindingRun>();
  for (const finding of list.findings) {
    const run = runs.get(finding.ingestRunId);
    if (run) run.findings.push(finding);
    else {
      const { ingestRunId, source, upstreamRelease, foundAt } = finding;
      runs.set(ingestRunId, { ingestRunId, source, upstreamRelease, foundAt, findings: [finding] });
    }
  }
  return [...runs.values()];
}

/** The number of distinct drugs listed (a drug on two analytes, directions or runs counts once). */
export function listedDrugCount(list: IngestNoEffectList): number {
  return new Set(list.findings.map((finding): string => finding.moietyUuid)).size;
}

/** "1 drug" / "3 drugs". */
function counted(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

/** What is on the list, and that it scrolls: a reviewer must not take the visible part for all of it. */
export function listHint(list: IngestNoEffectList): string {
  const entries = counted(list.findings.length, "entry", "entries");
  return `${counted(listedDrugCount(list), "drug", "drugs")} in ${entries}, oldest ingest first. Scroll to read them all.`;
}

/** The typed-count label: what is counted and the number, as on the class ruling form (#321). */
export function confirmPrompt(list: IngestNoEffectList): string {
  const drugs = listedDrugCount(list);
  return `This list holds ${counted(drugs, "drug", "drugs")}. Once you have read it, type ${drugs} to enable the button.`;
}

/** Whether the list may be confirmed: there is something on it and the typed number is its drug count. */
export function confirmEnabled(list: IngestNoEffectList, typed: string): boolean {
  return list.findings.length > 0 && typed.trim() === String(listedDrugCount(list));
}

/** The sentence after a confirmation. */
export function confirmedText(done: IngestNoEffectConfirmation): string {
  return `Recorded: ${done.seenBy} has read ${counted(done.recorded, "entry", "entries")}. They no longer hold back a release.`;
}

/** The sentence after a failed confirmation; the screen has reloaded the list by then. */
export function failedText(error: unknown): string {
  if (isStaleForm(error)) return `${errorText(error)}. The list below was loaded again.`;
  if (isUnconfirmed(error))
    return (
      `It is not known whether your confirmation was recorded (${errorText(error)}). ` +
      "If the entries are gone from the list below, someone's confirmation was recorded; if they are still there, yours was not."
    );
  return `Nothing was recorded: ${errorText(error)}`;
}
