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
  countConfirmed,
  needsCountConfirmation,
} from "./classLabEffects";
import type { ClassLabEffectRecord, ClassMemberEvidence } from "./classLabEffectTypes";
import type { CoMedication } from "./labEffectTypes";
import { ruling } from "./labEffectTestData";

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
