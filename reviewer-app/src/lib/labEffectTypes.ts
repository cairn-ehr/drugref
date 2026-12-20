/** Wire types of lab-effect review (#294 step 4), mirroring `reviewer-domain/src/lab_effects.rs`
 * (and `ReachingClassRuling` from `class_lab_effects.rs`) under camelCase. Kept apart from
 * `types.ts` to hold both under the ~500-line cap. */

import type { SignatureStatus } from "./types";

/** Which way the drug moves the analyte; `unspecified` = the label names no direction. */
export type LabEffectDirection = "high" | "low" | "unspecified";

/** What a lab-effect statement means clinically (db/090 vocabulary). */
export type LabEffectRole = "causes" | "more_dangerous" | "monitoring" | "interferes";

/** The reviewer's finding on one lab-effect claim; `withdrawn` takes the live ruling on a key back (db/095 class, db/096 drug). */
export type LabEffectVerdict = "holds" | "does_not_hold" | "cannot_establish" | "withdrawn";

/** The co-medication a lab effect depends on, tagged by `kind` on the wire. */
export type CoMedication =
  | { kind: "none" }
  | { kind: "moiety"; uuid: string }
  | { kind: "class"; uuid: string };

/** A reviewer's ruling on one lab-effect claim, sent to `create_lab_effect_ruling`. */
export interface CreateLabEffectRulingRequest {
  /** Canonical `LABEFFECT:<moiety uuid>:<analyte code>` key. */
  targetKey: string;
  /** Direction ruled on. */
  direction: LabEffectDirection;
  /** Role ruled on. */
  role: LabEffectRole;
  /** Co-medication condition ruled on. */
  coMedication: CoMedication;
  /** The finding. */
  verdict: LabEffectVerdict;
  /** Earliest onset, in days after starting the drug. */
  onsetMinDays: number | null;
  /** Latest onset, in days after starting the drug. */
  onsetMaxDays: number | null;
  /** Assay method affected; only with `interferes`. */
  method: string | null;
  /** Live revision on this natural key when the form was loaded, or null for a new key. */
  expectedRevisionId: number | null;
  /**
   * The `digest` of the `NoEffectPreview` the reviewer saw (#321); the service refuses with
   * `no_effect_changed` when the write would now differ. Null: no preview was seen (older service).
   */
  expectedNoEffectDigest: string | null;
}

/** One open (not yet fully ruled) machine reading of a label's lab-effect statement. */
export interface LabEffectReading {
  /** Direction the label states. */
  direction: LabEffectDirection;
  /** Role the reader inferred; `not_read` when no role rule fired. */
  roleRead: string;
  /** Co-medication the label names. */
  coMedication: CoMedication;
  /** Display name of the co-medication. */
  coMedicationName: string | null;
  /** Query directions (high / low) still unruled for this reading. */
  openDirections: string[];
  /** The strongest label section supporting it, e.g. `warnings_and_cautions`. */
  strongestSection: string;
  /** Rank of the best label section supporting it (lower is stronger). */
  sectionRank: number;
  /** Number of labels supporting it. */
  labelCount: number;
}

/** One quoted label occurrence behind a lab-effect claim. */
export interface LabEffectEvidence {
  /** Label set identifier. */
  setId: string;
  /** Label version. */
  version: string;
  /** Label section. */
  section: string;
  /** Matched vocabulary term. */
  termId: string;
  /** Role the reader inferred (also `not_read` or `not_an_effect`). */
  roleRead: string;
  /** Role rule that fired, when one did. */
  roleRule: string | null;
  /** Direction the label states. */
  direction: LabEffectDirection;
  /** Co-medication the label names. */
  coMedication: CoMedication;
  /** Label text around the match. */
  quoteText: string | null;
  /** Offset of the match inside `quoteText`, in characters. */
  spanStartInQuote: number | null;
  /** Length of the match, in characters. */
  spanLength: number;
}

/** One immutable lab-effect ruling revision. */
export interface LabEffectRuling {
  /** Immutable revision identifier (its own sequence; collides with decision ids). */
  revisionId: number;
  /** Direction ruled on. */
  direction: LabEffectDirection;
  /** Role ruled on. */
  role: LabEffectRole;
  /** Co-medication condition ruled on. */
  coMedication: CoMedication;
  /** Display name of the co-medication. */
  coMedicationName: string | null;
  /** The finding. */
  verdict: LabEffectVerdict;
  /** Earliest onset in days. */
  onsetMinDays: number | null;
  /** Latest onset in days. */
  onsetMaxDays: number | null;
  /** Assay method affected, for interference. */
  method: string | null;
  /** Reviewer display label. */
  reviewedBy: string;
  /** Release the ruling was made against. */
  reviewedAgainst: string;
  /** RFC 3339 review time. */
  reviewedAt: string;
  /** Later revision that replaced this one; null while live. */
  supersededBy: number | null;
  /** Detached-signature status. */
  signatureStatus: SignatureStatus;
}

/** A live class `holds` ruling that reaches a drug on its analyte (#311). */
export interface ReachingClassRuling {
  /** Revision of the class ruling. */
  revisionId: number;
  /** The ruling's class. */
  classUuid: string;
  /** Display name of the class. */
  className: string;
  /** Source vocabulary of the class. */
  classSource: string;
  /** Direction ruled on. */
  direction: LabEffectDirection;
  /** Role ruled on. */
  role: LabEffectRole;
  /** Co-medication condition ruled on. */
  coMedication: CoMedication;
  /** Display name of the co-medication. */
  coMedicationName: string | null;
  /** Whether the drug's own `does_not_hold` on the same key carves it out of the class ruling. */
  carvedOut: boolean;
  /** The class ruling's finding. Null or absent: an older service did not send it, meaning `holds`. */
  verdict?: LabEffectVerdict | null;
}

/** Everything the reviewer needs to rule on one drug and analyte. */
export interface LabEffectRecord {
  /** Canonical target key. */
  targetKey: string;
  /** The drug. */
  moietyUuid: string;
  /** Display name of the drug. */
  subjectName: string;
  /** Analyte vocabulary code. */
  analyteCode: string;
  /** Display name of the analyte. */
  analyteName: string;
  /** Open-question UUID the rulings answer. */
  questionUuid: string;
  /** Release a new ruling would be made against; null when the pair has no readings left. */
  nextReviewedAgainst: string | null;
  /** Readings still awaiting a ruling. */
  openReadings: LabEffectReading[];
  /** Quoted label evidence in section-rank order, possibly truncated. */
  evidence: LabEffectEvidence[];
  /** Whether `evidence` was cut short. */
  evidenceTruncated: boolean;
  /** Every ruling, live and superseded, in `reviewedAt` order. */
  rulings: LabEffectRuling[];
  /**
   * Live class rulings reaching this drug on this analyte (#311), shown read-only.
   * `null` means UNKNOWN: the service is older than #311 and did not report them (#322).
   * An empty list means the service looked and none reach the drug.
   */
  classRulings: ReachingClassRuling[] | null;
}
