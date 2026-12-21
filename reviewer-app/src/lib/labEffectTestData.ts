/**
 * Test-only builders for lab-effect wire objects (#318). Each returns a complete, valid
 * object with plain defaults; a test overrides only the fields it is about, so the reader
 * sees what matters. Imported by `*.test.ts` files only, never by the app.
 */

import type {
  LabEffectEvidence,
  LabEffectReading,
  LabEffectRecord,
  LabEffectRuling,
  ReachingClassRuling,
} from "./labEffectTypes";
import type { NoEffectGain, NoEffectPreview, RoleRuledOut } from "./noEffectTypes";

/** An open reading: "high", read as `causes`, no co-medication, open for `high` only. */
export function reading(overrides: Partial<LabEffectReading> = {}): LabEffectReading {
  return {
    direction: "high",
    roleRead: "causes",
    coMedication: { kind: "none" },
    coMedicationName: null,
    openDirections: ["high"],
    strongestSection: "warnings_and_cautions",
    sectionRank: 1,
    labelCount: 1,
    ...overrides,
  };
}

/** A live, unsigned `holds` ruling on ("high", `causes`, no co-medication). */
export function ruling(overrides: Partial<LabEffectRuling> = {}): LabEffectRuling {
  return {
    revisionId: 1,
    direction: "high",
    role: "causes",
    coMedication: { kind: "none" },
    coMedicationName: null,
    verdict: "holds",
    onsetMinDays: null,
    onsetMaxDays: null,
    method: null,
    reviewedBy: "Dr Reviewer",
    reviewedAgainst: "release-1",
    reviewedAt: "2026-12-01T00:00:00Z",
    supersededBy: null,
    signatureStatus: "unsigned",
    ...overrides,
  };
}

/** A quoted label occurrence whose span is "rise" inside "Potassium may rise." */
export function evidence(overrides: Partial<LabEffectEvidence> = {}): LabEffectEvidence {
  return {
    setId: "set-1",
    version: "1",
    section: "warnings_and_cautions",
    termId: "hyperkalemia",
    roleRead: "causes",
    roleRule: null,
    direction: "high",
    coMedication: { kind: "none" },
    quoteText: "Potassium may rise.",
    spanStartInQuote: 14,
    spanLength: 4,
    ...overrides,
  };
}

/** A live class `holds` ruling reaching the drug on ("high", `causes`, no co-medication). */
export function classRuling(overrides: Partial<ReachingClassRuling> = {}): ReachingClassRuling {
  return {
    revisionId: 10,
    classUuid: "class-1",
    className: "ACE inhibitors",
    classSource: "MED-RT",
    direction: "high",
    role: "causes",
    coMedication: { kind: "none" },
    coMedicationName: null,
    carvedOut: false,
    ...overrides,
  };
}

/** A (drug, analyte) record with nothing open, no evidence and no rulings. */
export function record(overrides: Partial<LabEffectRecord> = {}): LabEffectRecord {
  return {
    targetKey: "LABEFFECT:drug-1:potassium",
    moietyUuid: "drug-1",
    subjectName: "Lisinopril",
    analyteCode: "potassium",
    analyteName: "Potassium",
    questionUuid: "question-1",
    nextReviewedAgainst: "release-1",
    openReadings: [],
    evidence: [],
    evidenceTruncated: false,
    rulings: [],
    classRulings: [],
    ...overrides,
  };
}

/** One role ruled out by the ruling being previewed. */
export function roleOut(role: RoleRuledOut["role"], source: RoleRuledOut["source"] = { kind: "this_ruling" }): RoleRuledOut {
  return { role, source };
}

/** A gain on `high` that is "no effect" at once, label read, ruled out by this ruling alone on `causes`. */
export function gain(overrides: Partial<NoEffectGain> = {}): NoEffectGain {
  return {
    moietyUuid: "drug-a",
    displayName: "drug A",
    direction: "high",
    stateAfter: "ruled_no_effect",
    labelRead: true,
    roles: [roleOut("causes")],
    ...overrides,
  };
}

/** A counting preview with no gains, no unmasked drugs, no losses and no standing. */
export function noEffectPreview(overrides: Partial<NoEffectPreview> = {}): NoEffectPreview {
  return { counts: true, unchanged: false, standing: null, gains: [], unmasked: [], losses: [], digest: "digest-1", ...overrides };
}
