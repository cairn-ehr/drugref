/**
 * The class screen's pure guards (#322): the typed member count a large class needs before
 * Submit enables, the co-medication choices a revision must be able to show, and the pending
 * list's `LABCLASS:` key split.
 */

import { describe, expect, it } from "vitest";
import {
  COUNT_CONFIRMATION_THRESHOLD,
  carvedOut,
  classCoMedicationChoices,
  classFormFromRuling,
  classKeyParts,
  classRevisionLine,
  classRulingRequest,
  classVerdictOf,
  countConfirmed,
  extendOffered,
  joinerNotice,
  memberStance,
  needsCountConfirmation,
  stanceText,
  uncoveredFor,
} from "./classLabEffects";
import type { ClassLabEffectRecord, ClassMemberEvidence } from "./classLabEffectTypes";
import type { CoMedication } from "./labEffectTypes";
import { classRuling, noEffectPreview, ruling } from "./labEffectTestData";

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

  it("a holds draft supported by a reading, as before", () => {
    expect(memberStance(memberReading({ kind: "none" }), { ...key, verdict: "holds" })).toBe("supports");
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

describe("carved out, and the stance the member table shows", () => {
  const key = { direction: "high", role: "causes", coMedication: { kind: "none" } } as const;
  const ownNo = { ...memberReading({ kind: "none" }), readings: [], ownRulings: [{ ...key, verdict: "does_not_hold" as const }] };
  const plain = { ...memberReading({ kind: "none" }), readings: [] };

  it("a member's own does_not_hold carves it out of a holds draft only", () => {
    expect(carvedOut(ownNo, { ...key, verdict: "holds" })).toBe(true);
    expect(carvedOut(ownNo, { ...key, verdict: "does_not_hold" })).toBe(false);
  });

  it.each([
    ["holds", ownNo, "contradicts (carved out)"],
    ["does_not_hold", ownNo, "supports"],
    ["holds", plain, "neither"],
    ["does_not_hold", memberReading({ kind: "none" }), "contradicts"],
  ] as const)("a %s draft shows %#", (verdict, member, expected) => {
    expect(stanceText(member, { ...key, verdict })).toBe(expected);
  });
});

describe("the class form's verdict", () => {
  it.each([
    ["does_not_hold", "does_not_hold"],
    ["holds", "holds"],
    [null, "holds"],
    ["withdrawn", "holds"],
  ] as const)("a form verdict of %j drafts %s", (verdict, expected) => {
    const form = { direction: "high", role: "causes", coMedication: { kind: "none" }, verdict, onsetMinDays: null, onsetMaxDays: null, method: "" } as const;
    expect(classVerdictOf(form)).toBe(expected);
  });

  it.each([
    ["holds", "holds"],
    ["does_not_hold", "does_not_hold"],
    ["withdrawn", "holds"],
  ] as const)("revising (or extending) a live %s opens the form with verdict %s and the ruling's values", (verdict, expected) => {
    const live = ruling({ verdict, role: "monitoring", direction: "low", onsetMinDays: 2, method: null });
    expect(classFormFromRuling(live)).toEqual({
      direction: "low",
      role: "monitoring",
      coMedication: { kind: "none" },
      verdict: expected,
      onsetMinDays: 2,
      onsetMaxDays: null,
      method: "",
    });
  });
});

describe("joinerNotice", () => {
  const no = ruling({ revisionId: 5, verdict: "does_not_hold" });
  const members = [
    { moietyUuid: "m1", displayName: "M1" },
    { moietyUuid: "m2", displayName: "M2" },
  ];

  it("names the members a live class does_not_hold does not cover", () => {
    expect(joinerNotice(classRecord({ uncovered: [{ revisionId: 5, members }] }), no)).toEqual({
      text: "2 members joined after this ruling and are not covered",
      members,
    });
  });

  it("says one member in the singular", () => {
    const one = joinerNotice(classRecord({ uncovered: [{ revisionId: 5, members: members.slice(0, 1) }] }), no);
    expect(one?.text).toBe("1 member joined after this ruling and is not covered");
  });

  it("says the check is unavailable when an older service sent no cover", () => {
    expect(joinerNotice(classRecord({ uncovered: null }), no)).toEqual({
      text: "Whether members joined after this ruling is unavailable from this review service.",
      members: [],
    });
  });

  it.each([
    ["no member is uncovered", classRecord({ uncovered: [] }), no],
    ["the ruling is a holds", classRecord({ uncovered: [{ revisionId: 5, members }] }), ruling({ revisionId: 5 })],
    ["the ruling is superseded", classRecord({ uncovered: null }), ruling({ revisionId: 5, verdict: "does_not_hold", supersededBy: 6 })],
  ])("is null when %s", (_what, record, live) => {
    expect(joinerNotice(record, live)).toBeNull();
  });
});

describe("classRevisionLine", () => {
  it.each([
    [7, 7, null, "This takes back revision #7."],
    [null, null, null, "This is the first class ruling on this direction, role and co-medication."],
    // No answer yet (still checking, or the answer was for another request): nothing is claimed.
    [null, 7, null, "This is on the same direction, role and co-medication as revision #7."],
    [null, 7, { preview: noEffectPreview() }, "This will supersede revision #7 on the same direction, role and co-medication."],
    // An older service has no preview and cannot say "unchanged": a class write supersedes.
    [null, 7, { preview: null }, "This will supersede revision #7 on the same direction, role and co-medication."],
    [
      null,
      7,
      { preview: noEffectPreview({ unchanged: true }) },
      "The service checked: this matches revision #7 field for field, so nothing new is written.",
    ],
  ] as const)("withdrawing %j, live %j: %j", (withdrawingRevision, expected, answer, line) => {
    expect(classRevisionLine(withdrawingRevision, expected, answer)).toBe(line);
  });
});

describe("extendOffered", () => {
  const members = [{ moietyUuid: "m1", displayName: "M1" }];

  it("offers the extension only under a notice that names uncovered members", () => {
    expect(extendOffered({ text: "1 member joined after this ruling and is not covered", members })).toBe(true);
    // An older service cannot say who joined: there is nobody to extend to.
    expect(extendOffered({ text: "unavailable", members: [] })).toBe(false);
    expect(extendOffered(null)).toBe(false);
  });
});
