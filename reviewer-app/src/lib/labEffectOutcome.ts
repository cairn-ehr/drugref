/**
 * What a recorded lab-effect ruling changed, worked out by DIFFING two database results:
 * the record the panel showed before submitting and the record the service returned after.
 * Nothing here decides which readings a ruling answers — that rule lives only in the view
 * `drugref.lab_effect_open_label_statement` (db/092). Kept apart from `labEffects.ts` to
 * hold both under the ~500-line cap.
 */

import { coMedicationKey, liveRevisionFor } from "./labEffects";
import type {
  CreateLabEffectRulingRequest,
  LabEffectReading,
  LabEffectRecord,
} from "./labEffectTypes";

/** One reading the database listed as open before the ruling and (partly) not after it. */
export interface ClosedReading {
  /** The reading as it was listed before the ruling. */
  reading: LabEffectReading;
  /** The query directions (high / low) that are no longer open. */
  closedDirections: string[];
  /** True when the reading is still listed with other directions open. */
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
  /** Readings a withdrawal put back on the open list (`closedDirections` = the directions reopened). */
  reopened: ClosedReading[];
  /** Whether the database still lists any open reading for the pair. */
  stillOpen: boolean;
}

/** Identify a reading by what it claims (direction, role read, co-medication), not by position. */
export function readingKey(reading: LabEffectReading): string {
  return `${reading.direction}|${reading.roleRead}|${coMedicationKey(reading.coMedication)}`;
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
    // The same set difference, the other way round: open after, not open before.
    reopened: unchanged ? [] : closedReadings(after, before),
    stillOpen: after.openReadings.length > 0,
  };
}
