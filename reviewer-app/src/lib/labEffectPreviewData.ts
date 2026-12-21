/**
 * The browser stand-in's lab-effect records (#294 step 4): seed data only, so the drug panel
 * works with no review service. Moved verbatim out of `labEffects.ts`, which reads and
 * updates them (`loadLabEffectRecord`, `createLabEffectRuling`, the signing stand-ins). The
 * native shell never touches this module's data.
 */

import type { CoMedication, LabEffectEvidence, LabEffectRecord } from "./labEffectTypes";

/** The browser-preview account's full name (`accounts.ts`), stored as `reviewedBy`. */
export const PREVIEW_REVIEWER = "Dr Maya Chen";

/** Browser-preview moiety: spironolactone. */
const PREVIEW_MOIETY = "8d1f6a43-7c20-5b9e-a4d5-0e3b7c92f168";

/** Browser-preview co-medication class: ACE inhibitors. */
const PREVIEW_ACE_CLASS: CoMedication = { kind: "class", uuid: "c4b1d2e3-5f60-5a71-8b92-a3b4c5d6e7f8" };

/** Build one preview occurrence, locating `span` inside `quote` so offsets stay right. */
function previewEvidence(
  quote: string,
  span: string,
  fields: Pick<LabEffectEvidence, "section" | "roleRead" | "roleRule" | "direction"> &
    Partial<LabEffectEvidence>,
): LabEffectEvidence {
  return {
    setId: "5a1c2e8e-preview",
    version: "14",
    termId: span.toLowerCase(),
    coMedication: { kind: "none" },
    quoteText: quote,
    spanStartInQuote: quote.indexOf(span),
    spanLength: span.length,
    ...fields,
  };
}

/** Browser-only lab-effect records, keyed by target key, so the panel works without a service. */
export const previewRecords = new Map<string, LabEffectRecord>([
  [
    `LABEFFECT:${PREVIEW_MOIETY}:potassium`,
    {
      targetKey: `LABEFFECT:${PREVIEW_MOIETY}:potassium`,
      moietyUuid: PREVIEW_MOIETY,
      subjectName: "spironolactone",
      analyteCode: "potassium",
      analyteName: "Potassium",
      questionUuid: "6e2d9a41-0b7c-5d38-9f14-2a6c8e0b4d71",
      nextReviewedAgainst: "openFDA SPL 2026-09-15 (preview)",
      // Seed data: the not_read reading is shown open for "high" only, as if ruling #2 had answered its "low" half.
      openReadings: [
        { direction: "high", roleRead: "causes", coMedication: { kind: "none" }, coMedicationName: null, openDirections: ["high"], strongestSection: "warnings_and_cautions", sectionRank: 2, labelCount: 12 },
        { direction: "high", roleRead: "more_dangerous", coMedication: { kind: "none" }, coMedicationName: null, openDirections: ["high"], strongestSection: "warnings_and_cautions", sectionRank: 2, labelCount: 9 },
        { direction: "high", roleRead: "causes", coMedication: PREVIEW_ACE_CLASS, coMedicationName: "Angiotensin-converting Enzyme Inhibitors [EPC]", openDirections: ["high"], strongestSection: "drug_interactions", sectionRank: 7, labelCount: 4 },
        { direction: "unspecified", roleRead: "not_read", coMedication: { kind: "none" }, coMedicationName: null, openDirections: ["high"], strongestSection: "drug_and_or_laboratory_test_interactions", sectionRank: 5, labelCount: 2 },
      ],
      evidence: [
        previewEvidence("Spironolactone can cause hyperkalemia, which may be fatal.", "hyperkalemia", { section: "warnings_and_cautions", roleRead: "causes", roleRule: "causes.can_cause", direction: "high" }),
        previewEvidence("Patients with elevated serum potassium are at risk of serious arrhythmia on spironolactone.", "elevated serum potassium", { section: "warnings_and_cautions", roleRead: "more_dangerous", roleRule: "more_dangerous.predisposes_to_toxicity", direction: "high" }),
        previewEvidence("Hypokalemia may develop when it is combined with loop diuretics.", "Hypokalemia", { section: "warnings", roleRead: "causes", roleRule: "causes.may_develop", direction: "low", setId: "9b03d4f1-preview" }),
        previewEvidence("Do not use in patients with hyperkalemia.", "hyperkalemia", { section: "precautions", roleRead: "not_an_effect", roleRule: "not_an_effect.precondition", direction: "high" }),
        previewEvidence("See Warnings for effects on serum potassium.", "serum potassium", { section: "drug_and_or_laboratory_test_interactions", roleRead: "not_read", roleRule: null, direction: "unspecified" }),
        previewEvidence("Concomitant use with ACE inhibitors increases the risk of hyperkalemia.", "hyperkalemia", { section: "drug_interactions", roleRead: "causes", roleRule: "causes.risk_increase", direction: "high", coMedication: PREVIEW_ACE_CLASS }),
      ],
      evidenceTruncated: false,
      // Seed data: ruling #2 below carves spironolactone out of this class ruling, so withdrawing #2 shows the class reaching it again.
      classRulings: [
        { revisionId: 90, classUuid: "c1a55e00-0000-5000-8000-000000000090", className: "Diuretics (preview class)", classSource: "MED-RT", direction: "low", role: "causes", coMedication: { kind: "none" }, coMedicationName: null, carvedOut: true },
      ],
      rulings: [
        { revisionId: 1, direction: "low", role: "causes", coMedication: { kind: "none" }, coMedicationName: null, verdict: "cannot_establish", onsetMinDays: null, onsetMaxDays: null, method: null, reviewedBy: "Dr Rowan Ellis", reviewedAgainst: "openFDA SPL 2026-08-01 (preview)", reviewedAt: "2026-11-20T10:02:00Z", supersededBy: 2, signatureStatus: "signed" },
        { revisionId: 2, direction: "low", role: "causes", coMedication: { kind: "none" }, coMedicationName: null, verdict: "does_not_hold", onsetMinDays: null, onsetMaxDays: null, method: null, reviewedBy: "Dr Maya Chen", reviewedAgainst: "openFDA SPL 2026-09-15 (preview)", reviewedAt: "2026-11-27T15:40:00Z", supersededBy: null, signatureStatus: "unsigned" },
      ],
    },
  ],
]);

/** Return the preview record for a key, or refuse a key the preview does not carry. */
export function previewRecord(targetKey: string): LabEffectRecord {
  const record = previewRecords.get(targetKey);
  if (!record) throw new Error("browser preview has no lab-effect record for this pair");
  return record;
}
