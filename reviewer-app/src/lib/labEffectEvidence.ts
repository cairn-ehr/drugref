/**
 * Label-evidence helpers for the lab-effect panel: split a quote around its matched span, and
 * sort the evidence under the open reading it supports. Moved verbatim from `labEffects.ts`
 * to keep that module under the ~500-line rule.
 */

import { sameCoMedication } from "./labEffects";
import type { LabEffectEvidence, LabEffectRecord } from "./labEffectTypes";

/** A quoted label sentence split around the matched span, for highlighting. */
export interface QuoteParts {
  /** Text before the match. */
  before: string;
  /** The matched words. */
  span: string;
  /** Text after the match. */
  after: string;
}

/** Evidence sorted into the open reading it supports, plus everything else. */
export interface GroupedEvidence {
  /** Evidence per open reading, parallel to `record.openReadings`. */
  byReading: LabEffectEvidence[][];
  /** Occurrences whose reading is already answered, and `not_an_effect` preconditions. */
  other: LabEffectEvidence[];
}

/**
 * Split a quote around its matched span. Offsets count characters (Unicode code points, as
 * the ingest does), so the quote is split by code point, not by UTF-16 unit. Null when the
 * quote or offset is missing or the span does not fit.
 */
export function quoteParts(evidence: LabEffectEvidence): QuoteParts | null {
  const start = evidence.spanStartInQuote;
  if (evidence.quoteText === null || start === null) return null;
  const chars = Array.from(evidence.quoteText);
  const end = start + evidence.spanLength;
  if (start < 0 || evidence.spanLength <= 0 || end > chars.length) return null;
  return {
    before: chars.slice(0, start).join(""),
    span: chars.slice(start, end).join(""),
    after: chars.slice(end).join(""),
  };
}

/** Sort the flat evidence list under the open reading it supports (direction, role, co-med). */
export function groupEvidence(record: LabEffectRecord): GroupedEvidence {
  const byReading = record.openReadings.map((): LabEffectEvidence[] => []);
  const other: LabEffectEvidence[] = [];
  for (const evidence of record.evidence) {
    const index = record.openReadings.findIndex(
      (reading): boolean =>
        reading.direction === evidence.direction &&
        reading.roleRead === evidence.roleRead &&
        sameCoMedication(reading.coMedication, evidence.coMedication),
    );
    if (index < 0) other.push(evidence);
    else byReading[index].push(evidence);
  }
  return { byReading, other };
}
