/**
 * What a recorded lab-effect ruling changed, worked out by DIFFING two database results:
 * the record the panel showed before submitting and the record the service returned after.
 * Nothing here decides which readings a ruling answers — that rule lives only in the view
 * `drugref.lab_effect_open_label_statement` (db/092). Kept apart from `labEffects.ts` to
 * hold both under the ~500-line cap.
 */

import { coMedicationKey, liveRevisionFor } from "./labEffects";
import type {
  CoMedication,
  CreateLabEffectRulingRequest,
  LabEffectDirection,
  LabEffectReading,
  LabEffectRecord,
  LabEffectRole,
  LabEffectVerdict,
} from "./labEffectTypes";

/**
 * One reading whose open directions differ between two records. As a CLOSED reading it
 * was open in the first record and (partly) not in the second; `rulingOutcome` reuses the
 * shape for a REOPENED reading by swapping the records, so read "closed" as "reopened".
 */
export interface ClosedReading {
  /** The reading as the first record listed it. */
  reading: LabEffectReading;
  /** The query directions (high / low) the second record no longer lists as open. */
  closedDirections: string[];
  /** True when the second record still lists the reading, with other directions open. */
  partly: boolean;
}

/** The panel's account of one submitted ruling. */
export interface RulingOutcome {
  /** Set when the service wrote nothing: the live revision on the key is unchanged. */
  unchangedRevisionId: number | null;
  /** Readings that left the open list (or lost a direction) between the two records. */
  closed: ClosedReading[];
  /** Set when the ruling was a withdrawal (db/096): it answers nothing, so it closes nothing. */
  withdrawn: boolean;
  /**
   * Readings that came back onto the open list (`closedDirections` = the directions
   * reopened). A withdrawal does this, and so does a `holds` revised to another verdict.
   */
  reopened: ClosedReading[];
  /**
   * Classes whose ruling states the effect for this drug on the withdrawn key (db/092
   * rule 2): the drug's own ruling is gone, the class ruling is not. Empty unless withdrawn.
   */
  statedByClasses: string[];
  /** Whether the database still lists any open reading for the pair. */
  stillOpen: boolean;
}

/** Identify a reading by what it claims (direction, role read, co-medication), not by position. */
export function readingKey(reading: LabEffectReading): string {
  return `${reading.direction}|${reading.roleRead}|${coMedicationKey(reading.coMedication)}`;
}

/**
 * Whether the place an open ruling form sits under is still on the panel. `anchor` is the
 * panel's `formReading`: a reading's `readingKey`, or `ruling:<revision id>` for a revision or
 * a withdrawal. A reload can take either away (a colleague's ruling answers the reading, or
 * supersedes the ruling); the form would then be hidden with its draft still in memory, so
 * the panel closes it and says so (#315).
 */
export function formAnchorPresent(record: LabEffectRecord, anchor: string): boolean {
  if (anchor.startsWith("ruling:")) {
    const revisionId = Number(anchor.slice("ruling:".length));
    // The panel shows the form only under a LIVE ruling, so a superseded one counts as gone.
    return record.rulings.some((ruling): boolean => ruling.revisionId === revisionId && ruling.supersededBy === null);
  }
  return record.openReadings.some((reading): boolean => readingKey(reading) === anchor);
}

/**
 * The verdict of a class ruling the service reported. A service older than class "does not
 * hold" rulings (#321) sends none, and every class ruling it knows is a `holds`.
 */
export function classRulingVerdict(ruling: { verdict?: LabEffectVerdict | null }): LabEffectVerdict {
  return ruling.verdict ?? "holds";
}

/**
 * Name the classes whose live `holds` ruling sits on `key`'s direction, role and
 * co-medication. Once the drug has no ruling of its own on that key (a withdrawn one
 * carves nothing out, db/096), each of them states the effect for the drug.
 *
 * A record from a service that did not report class rulings (`null`, #322) names none:
 * the panel itself says the list is unavailable.
 */
export function classesRulingOnKey(
  record: LabEffectRecord,
  key: { direction: LabEffectDirection; role: LabEffectRole; coMedication: CoMedication },
): string[] {
  return (record.classRulings ?? [])
    .filter(
      (ruling): boolean =>
        classRulingVerdict(ruling) === "holds" && // a class "does not hold" states no effect
        ruling.direction === key.direction &&
        ruling.role === key.role &&
        coMedicationKey(ruling.coMedication) === coMedicationKey(key.coMedication),
    )
    .map((ruling): string => ruling.className);
}

/**
 * List the readings open in `before` whose open directions shrank in `after` (a reading
 * missing from `after` lost all of them). A pure set difference of two database results.
 */
export function closedReadings(before: LabEffectRecord, after: LabEffectRecord): ClosedReading[] {
  const afterByKey = new Map(after.openReadings.map((reading) => [readingKey(reading), reading]));
  const closed: ClosedReading[] = [];
  for (const reading of before.openReadings) {
    const still = afterByKey.get(readingKey(reading));
    const closedDirections = reading.openDirections.filter(
      (direction): boolean => !still?.openDirections.includes(direction),
    );
    if (closedDirections.length > 0) closed.push({ reading, closedDirections, partly: still !== undefined });
  }
  return closed;
}

/**
 * Describe a submitted ruling. If the form expected a live revision and that same revision
 * is still live afterwards, the service took its idempotent path and wrote nothing (a write
 * always supersedes the expected revision; a stale form is refused with a 409 instead).
 */
export function rulingOutcome(
  before: LabEffectRecord,
  after: LabEffectRecord,
  request: CreateLabEffectRulingRequest,
): RulingOutcome {
  const unchanged =
    request.expectedRevisionId !== null &&
    liveRevisionFor(after, request) === request.expectedRevisionId;
  return {
    unchangedRevisionId: unchanged ? request.expectedRevisionId : null,
    closed: unchanged ? [] : closedReadings(before, after),
    withdrawn: request.verdict === "withdrawn",
    statedByClasses: request.verdict === "withdrawn" ? classesRulingOnKey(after, request) : [],
    // The same set difference, the other way round: open after, not open before.
    reopened: unchanged ? [] : closedReadings(after, before),
    stillOpen: after.openReadings.length > 0,
  };
}
