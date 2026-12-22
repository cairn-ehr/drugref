/** Wire types of the "no effect" preview (#321), mirroring `reviewer-domain/src/no_effect.rs`
 * under camelCase. Before a `does_not_hold` ruling is written the service names every drug the
 * write would leave ruled out on all four roles (drugref's only "no effect"). */

import type { LabEffectDirection, LabEffectRole } from "./labEffectTypes";

/** How well one drug and direction are covered across the four roles. */
export type CoverageState =
  | "stated" // a direction is stated for at least one role
  | "cannot_establish" // a ruling says the effect cannot be established
  | "ruled_no_effect" // all four roles are ruled out: drugref's "no effect"
  | "examined_nothing_found" // labels were read and nothing was found
  | "not_examined"; // no label for the drug has been read

/** Where a ruled-out role comes from, tagged by `kind` on the wire. */
export type RoleSource =
  | { kind: "this_ruling" } // the ruling being previewed
  | { kind: "own_ruling"; revisionId: number } // the drug's own live ruling
  | { kind: "class_ruling"; revisionId: number; classUuid: string; className: string }; // a class the drug belongs to

/** One role found ruled out for a drug, and why. */
export interface RoleRuledOut {
  /** The role ruled out. */
  role: LabEffectRole;
  /** The ruling that rules it out. */
  source: RoleSource;
}

/** A drug the write would leave with a state it did not have. */
export interface NoEffectGain {
  /** The drug. */
  moietyUuid: string;
  /** Display name of the drug. */
  displayName: string;
  /** Direction concerned: `high` or `low` only. */
  direction: LabEffectDirection;
  /** The drug's state after the write: `ruled_no_effect` means "no effect" at once; anything else
   * means the roles are ruled out but something masks the result. */
  stateAfter: CoverageState;
  /** False when no label was read for this drug. */
  labelRead: boolean;
  /**
   * One entry per ruling that rules a role out: a role ruled out by two rulings appears twice, so
   * no ruling is hidden. Ordered by role, then within a role this ruling, own rulings, class
   * rulings, then revision id.
   */
  roles: RoleRuledOut[];
}

/** A drug that stops being "no effect" because of the write. */
export interface NoEffectLoss {
  /** The drug. */
  moietyUuid: string;
  /** Display name of the drug. */
  displayName: string;
  /** Direction concerned: `high` or `low` only. */
  direction: LabEffectDirection;
}

/** What a class already has ruled out in one direction. */
export interface ClassStanding {
  /** Direction concerned. */
  direction: LabEffectDirection;
  /** Roles the class's live rulings already rule out in that direction. */
  ruledOutRoles: LabEffectRole[];
}

/** The consequence of a `does_not_hold` ruling, computed before anything is written. */
export interface NoEffectPreview {
  /** True for a `does_not_hold` with no co-medication, the only kind that counts. */
  counts: boolean;
  /** True when the write would write nothing. */
  unchanged: boolean;
  /** Class previews only (also when `unchanged`): the standing for high and low; null for a drug preview. */
  standing: ClassStanding[] | null;
  /** Drugs the write newly leaves ruled out. */
  gains: NoEffectGain[];
  /**
   * Drugs whose four roles were ALREADY ruled out and which the write leaves reading "no effect"
   * by taking away what masked them (#395). A (drug, direction) pair is never also in `gains`,
   * but one drug can be, once per direction. Null from an older service, which cannot list them.
   */
  unmasked: NoEffectGain[] | null;
  /** Drugs that stop being "no effect". */
  losses: NoEffectLoss[];
  /** Digest the write must echo back as `expectedNoEffectDigest`. */
  digest: string;
}

/** A class member a `does_not_hold` would not cover. */
export interface UncoveredMember {
  /** The member. */
  moietyUuid: string;
  /** Display name of the member. */
  displayName: string;
}

/** Members that joined a class after one of its live `does_not_hold` rulings was written. */
export interface UncoveredMembers {
  /** Revision of the class `does_not_hold` ruling. */
  revisionId: number;
  /** The members it does not cover. */
  members: UncoveredMember[];
}
