/** Wire types of class lab-effect rulings (#294), mirroring `reviewer-domain/src/class_lab_effects.rs`
 * under camelCase. A class target key is `LABCLASS:<class uuid>:<analyte code>`. */

import type {
  CoMedication,
  LabEffectDirection,
  LabEffectRole,
  LabEffectRuling,
  LabEffectVerdict,
  ReachingClassRuling,
} from "./labEffectTypes";
import type { UncoveredMembers } from "./noEffectTypes";

/** One class found by a search. */
export interface ClassSearchResult {
  /** The class. */
  classUuid: string;
  /** Display name. */
  className: string;
  /** Source vocabulary the class comes from. */
  source: string;
  /** The source's concept type, when it has one. */
  conceptType: string | null;
  /** Number of member drugs. */
  memberCount: number;
}

/** Class search results. */
export interface ClassSearchResponse {
  /** Matching classes. */
  classes: ClassSearchResult[];
  /** Whether more matched than were returned. */
  truncated: boolean;
}

/** What a member's labels say about the analyte. The two absence states are never a contradiction. */
export type MemberState = "has_readings" | "labels_read_nothing_found" | "no_label_read";

/** One label reading of a member, collapsed to what the class reviewer needs. */
export interface MemberReading {
  /** Direction the label states. */
  direction: LabEffectDirection;
  /** Role the reader inferred. */
  roleRead: string;
  /** Co-medication the label names. */
  coMedication: CoMedication;
  /** Number of labels supporting it. */
  labelCount: number;
  /** The strongest label section supporting it. */
  strongestSection: string;
}

/** A member's own live ruling. */
export interface MemberRuling {
  /** Direction ruled on. */
  direction: LabEffectDirection;
  /** Role ruled on. */
  role: LabEffectRole;
  /** Co-medication condition ruled on. */
  coMedication: CoMedication;
  /** The finding. */
  verdict: LabEffectVerdict;
}

/** Everything known about one class member for one analyte. */
export interface ClassMemberEvidence {
  /** The member drug. */
  moietyUuid: string;
  /** Display name. */
  displayName: string;
  /** What the member's labels say. */
  state: MemberState;
  /** Its label readings. */
  readings: MemberReading[];
  /** Its own live rulings (a withdrawn one states nothing and is left out). */
  ownRulings: MemberRuling[];
  /** Other classes' live rulings that reach it. */
  otherClassRulings: ReachingClassRuling[];
  /** The registered `LABEFFECT:` key, when the member's question exists (opens the drug panel). */
  drugTargetKey: string | null;
}

/** One analyte the class picker offers. */
export interface AnalyteChoice {
  /** Analyte vocabulary code. */
  analyteCode: string;
  /** Display name. */
  analyteName: string;
  /** Members with at least one label reading of it. */
  membersWithReadings: number;
}

/** Everything the reviewer needs to rule on one class and analyte. */
export interface ClassLabEffectRecord {
  /** Canonical `LABCLASS:` key. */
  targetKey: string;
  /** The class. */
  classUuid: string;
  /** Display name. */
  className: string;
  /** Source vocabulary of the class. */
  classSource: string;
  /** The source's concept type, when it has one. */
  conceptType: string | null;
  /** Analyte vocabulary code. */
  analyteCode: string;
  /** Display name of the analyte. */
  analyteName: string;
  /** The analyte picker's choices. */
  analytes: AnalyteChoice[];
  /** Number of members. */
  memberCount: number;
  /** Every member (uncapped: the summary counts them all; the screen pages the table). */
  members: ClassMemberEvidence[];
  /** Digest of the membership a `holds` ruling must have seen (sent back as `expectedReachDigest`). */
  reachDigest: string;
  /** Release a new ruling would be made against. */
  nextReviewedAgainst: string | null;
  /** Ruling history, oldest first. */
  rulings: LabEffectRuling[];
  /**
   * Members each live class `does_not_hold` does not cover (they joined after it was written),
   * one entry per ruling that has any. Null or absent: an older service did not send it (#321).
   */
  uncovered?: UncoveredMembers[] | null;
}

/** A class ruling: `holds`, or taking one back (`withdrawn`). */
export interface CreateClassLabEffectRulingRequest {
  /** The class. */
  classUuid: string;
  /** Analyte vocabulary code. */
  analyteCode: string;
  /** Direction ruled on. */
  direction: LabEffectDirection;
  /** Role ruled on. */
  role: LabEffectRole;
  /** Co-medication condition ruled on. */
  coMedication: CoMedication;
  /** The verdicts the service accepts for a class (#321): `holds`, `does_not_hold` or `withdrawn`. */
  verdict: "holds" | "does_not_hold" | "withdrawn";
  /** Earliest onset, in days. */
  onsetMinDays: number | null;
  /** Latest onset, in days. */
  onsetMaxDays: number | null;
  /** Assay method affected; only with `interferes`. */
  method: string | null;
  /** Live revision on the key when the form was loaded; required to withdraw. */
  expectedRevisionId: number | null;
  /** The record's `reachDigest` the preview showed; required for `holds`. */
  expectedReachDigest: string | null;
  /**
   * The `digest` of the `NoEffectPreview` the reviewer saw (#321); the service refuses with
   * `no_effect_changed` when the write would now differ. Null: no preview was seen (older service).
   */
  expectedNoEffectDigest: string | null;
}
