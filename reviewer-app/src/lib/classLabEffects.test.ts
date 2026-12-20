/**
 * The class screen's pure guards (#322): the typed member count a large class needs before
 * Submit enables, the co-medication choices a revision must be able to show, and the pending
 * list's `LABCLASS:` key split.
 */

import { describe, expect, it } from "vitest";
import {
  COUNT_CONFIRMATION_THRESHOLD,
  classCoMedicationChoices,
  classKeyParts,
  classRulingRequest,
  countConfirmed,
  memberStance,
  needsCountConfirmation,
  uncoveredFor,
} from "./classLabEffects";
import type { ClassLabEffectRecord, ClassMemberEvidence } from "./classLabEffectTypes";
import type { CoMedication } from "./labEffectTypes";
import { classRuling, ruling } from "./labEffectTestData";

/** A class record with no members and no rulings; tests add what they are about. */
function classRecord(overrides: Partial<ClassLabEffectRecord> = {}): ClassLabEffectRecord {
  return {
    targetKey: "LABCLASS:class-1:potassium",
    classUuid: "class-1",
    className: "ACE inhibitors",
    classSource: "MED-RT",
    conceptType: "EPC",
    analyteCode: "potassium",
    analyteName: "Potassium",
    analytes: [],
    memberCount: 0,
    members: [],
    reachDigest: "digest-1",
    nextReviewedAgainst: "release-1",
    rulings: [],
    ...overrides,
  };
}

describe("the typed member count above the threshold", () => {
  it.each([
    [COUNT_CONFIRMATION_THRESHOLD - 1, false],
    [COUNT_CONFIRMATION_THRESHOLD, false],
    [COUNT_CONFIRMATION_THRESHOLD + 1, true],
  ])("a class of %i members needs it typed: %s", (memberCount, expected) => {
    expect(needsCountConfirmation(memberCount)).toBe(expected);
  });

  it.each([
    ["201", true],
    [" 201 ", true],
    ["200", false],
    ["2010", false],
    ["", false],
  ])("typing %j for 201 members confirms: %s", (typed, expected) => {
    expect(countConfirmed(201, typed)).toBe(expected);
  });
});

/** A member whose one reading names `coMedication`. */
function memberReading(coMedication: CoMedication): ClassMemberEvidence {
  return {
    moietyUuid: "member-1",
    displayName: "lisinopril",
    state: "has_readings",
    readings: [{ direction: "high", roleRead: "causes", coMedication, labelCount: 1, strongestSection: "warnings" }],
    ownRulings: [],
    otherClassRulings: [],
    drugTargetKey: null,
  };
}

describe("classCoMedicationChoices", () => {
  const warfarin: CoMedication = { kind: "moiety", uuid: "warfarin-1" };

  it("offers a class ruling's co-medication that no member reading carries, by its name", () => {
    const withWarfarin = ruling({ coMedication: warfarin, coMedicationName: "warfarin" });
    const choices = classCoMedicationChoices(classRecord({ rulings: [withWarfarin] }));
    expect(choices.map((choice) => choice.label)).toEqual(["None — the drug alone", "With warfarin (moiety)"]);
  });

  // The form's <select> is keyed on the co-medication: a duplicate would stop it rendering.
  it.each([
    ["a reading and a ruling share it", [memberReading(warfarin)], [ruling({ coMedication: warfarin, coMedicationName: "warfarin" })], ["None — the drug alone", "With warfarin (moiety)"]],
    ["a ruling names no co-medication", [], [ruling({ coMedication: { kind: "none" } })], ["None — the drug alone"]],
  ])("lists each co-medication once when %s", (_case, members, rulings, expected) => {
    const choices = classCoMedicationChoices(classRecord({ members, rulings }));
    expect(choices.map((choice) => choice.label)).toEqual(expected);
  });
});

describe("classKeyParts", () => {
  it("splits a LABCLASS key into class and analyte", () => {
    expect(classKeyParts("LABCLASS:class-1:potassium")).toEqual({ classUuid: "class-1", analyteCode: "potassium" });
  });
});

describe("memberStance by the drafted verdict", () => {
  const key = { direction: "high", role: "causes", coMedication: { kind: "none" } } as const;
  const own = (verdict: "holds" | "does_not_hold") => ({ ...key, verdict });
  const member = (overrides: Partial<ClassMemberEvidence>): ClassMemberEvidence => ({
    ...memberReading({ kind: "none" }),
    readings: [],
    ...overrides,
  });

  it.each([
    ["its own holds", { ownRulings: [own("holds")] }, "contradicts"],
    ["another class's holds", { otherClassRulings: [classRuling({ ...key, verdict: "holds" })] }, "contradicts"],
    ["its own does_not_hold", { ownRulings: [own("does_not_hold")] }, "supports"],
    ["another class's does_not_hold", { otherClassRulings: [classRuling({ ...key, verdict: "does_not_hold" })] }, "supports"],
    ["a holds on another role", { ownRulings: [{ ...own("holds"), role: "monitoring" as const }] }, "neither"],
    ["nothing", {}, "neither"],
  ])("a does_not_hold draft: %s is %s", (_what, overrides, expected) => {
    expect(memberStance(member(overrides), { ...key, verdict: "does_not_hold" })).toBe(expected);
  });

  describe("a does_not_hold draft against a label reading", () => {
    const reads = (overrides: Partial<ClassMemberEvidence["readings"][number]>) =>
      member({ readings: [{ ...memberReading({ kind: "none" }).readings[0], ...overrides }] });
    const no = { ...key, verdict: "does_not_hold" } as const;

    it.each([
      ["a reading on the key", {}, "contradicts"],
      ["an unspecified reading", { direction: "unspecified" as const }, "contradicts"],
      ["a reading in the opposite direction", { direction: "low" as const }, "neither"],
      ["a reading under another co-medication", { coMedication: { kind: "moiety", uuid: "w" } as const }, "neither"],
      ["a reading in another role (role is not matched, as for a holds draft)", { roleRead: "monitoring" }, "contradicts"],
    ])("%s is %s", (_what, overrides, expected) => {
      expect(memberStance(reads(overrides), no)).toBe(expected);
    });

    it("an unspecified draft matches a reading in either direction", () => {
      expect(memberStance(reads({ direction: "low" }), { ...no, direction: "unspecified" })).toBe("contradicts");
    });

    it("the member's own does_not_hold on the key still supports, reading or not", () => {
      expect(memberStance({ ...reads({}), ownRulings: [own("does_not_hold")] }, no)).toBe("supports");
    });
  });

  it("a holds draft is contradicted by another class's does_not_hold on its key", () => {
    const other = member({ otherClassRulings: [classRuling({ ...key, verdict: "does_not_hold" })] });
    expect(memberStance(other, { ...key, verdict: "holds" })).toBe("contradicts");
  });

  it("a draft with no verdict is a holds draft, as before", () => {
    expect(memberStance(memberReading({ kind: "none" }), key)).toBe("supports");
  });
});

describe("classRulingRequest", () => {
  const form = { direction: "high", role: "causes", coMedication: { kind: "none" }, verdict: null, onsetMinDays: null, onsetMaxDays: null, method: "" } as const;

  it.each(["holds", "does_not_hold"] as const)("builds a %s request with a null digest", (verdict) => {
    const request = classRulingRequest(form, classRecord(), verdict, null);
    expect(request).toMatchObject({ verdict, classUuid: "class-1", expectedReachDigest: "digest-1", expectedNoEffectDigest: null });
  });

  it("is null while the role is unchosen", () => {
    expect(classRulingRequest({ ...form, role: null }, classRecord(), "holds", null)).toBeNull();
  });
});

describe("uncoveredFor", () => {
  const members = [{ moietyUuid: "m", displayName: "M" }];

  it("finds the members one ruling does not cover", () => {
    expect(uncoveredFor(classRecord({ uncovered: [{ revisionId: 5, members }] }), 5)).toEqual(members);
  });

  it.each([[undefined], [null], [[]]])("is empty when the record carries %j", (uncovered) => {
    expect(uncoveredFor(classRecord({ uncovered }), 5)).toEqual([]);
  });
});
