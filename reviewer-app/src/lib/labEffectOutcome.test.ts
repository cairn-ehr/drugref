/**
 * `rulingOutcome` tells the reviewer what a submitted ruling did, by diffing the record the
 * panel showed before submitting against the one the service returned (#318). It must not
 * claim a change when the service wrote nothing, and must report readings a withdrawal
 * reopened and the classes that still state the effect.
 */

import { describe, expect, it } from "vitest";
import { classRulingVerdict, classesRulingOnKey, closedReadings, formAnchorPresent, readingKey, rulingOutcome } from "./labEffectOutcome";
import type { CreateLabEffectRulingRequest } from "./labEffectTypes";
import { classRuling, reading, record, ruling } from "./labEffectTestData";

/** A `holds` request on ("high", `causes`, no co-medication) for a new key. */
function request(overrides: Partial<CreateLabEffectRulingRequest> = {}): CreateLabEffectRulingRequest {
  return {
    targetKey: "LABEFFECT:drug-1:potassium",
    direction: "high",
    role: "causes",
    coMedication: { kind: "none" },
    verdict: "holds",
    onsetMinDays: null,
    onsetMaxDays: null,
    method: null,
    expectedRevisionId: null,
    expectedNoEffectDigest: null,
    ...overrides,
  };
}

const highCauses = reading({ openDirections: ["high", "low"] });
const lowMonitoring = reading({ direction: "low", roleRead: "monitoring", openDirections: ["low"] });

describe("closedReadings", () => {
  it("reports a reading that left the open list as wholly closed", () => {
    const before = record({ openReadings: [highCauses, lowMonitoring] });
    const after = record({ openReadings: [lowMonitoring] });
    expect(closedReadings(before, after)).toEqual([
      { reading: highCauses, closedDirections: ["high", "low"], partly: false },
    ]);
  });

  it("reports a reading that lost one direction as partly closed", () => {
    const before = record({ openReadings: [highCauses] });
    const after = record({ openReadings: [{ ...highCauses, openDirections: ["low"] }] });
    expect(closedReadings(before, after)).toEqual([
      { reading: highCauses, closedDirections: ["high"], partly: true },
    ]);
  });

  it("matches readings by what they claim, not by list position", () => {
    const before = record({ openReadings: [highCauses, lowMonitoring] });
    const after = record({ openReadings: [lowMonitoring, highCauses] });
    expect(closedReadings(before, after)).toEqual([]);
  });

  it("tells apart two readings that differ only in co-medication", () => {
    const withDrug2 = reading({ coMedication: { kind: "moiety", uuid: "drug-2" } });
    const alone = reading();
    const before = record({ openReadings: [alone, withDrug2] });
    const after = record({ openReadings: [withDrug2] });
    expect(closedReadings(before, after)).toEqual([
      { reading: alone, closedDirections: ["high"], partly: false },
    ]);
  });
});

describe("classesRulingOnKey", () => {
  const key = { direction: "high", role: "causes", coMedication: { kind: "none" } } as const;

  // #322: a service older than class rulings sends no list (`null`). No class can be
  // named then; the panel's own notice tells the reviewer that the list is unavailable.
  it("names no class when the service did not report class rulings", () => {
    expect(classesRulingOnKey(record({ classRulings: null }), key)).toEqual([]);
  });

  // A class ruling stated only "with drug X", or for another role, must not be reported as
  // stating the effect for the drug alone.
  it("names only the classes on the same direction, role and co-medication", () => {
    const after = record({
      classRulings: [
        classRuling({ className: "Same key" }),
        classRuling({ className: "Other direction", direction: "low" }),
        classRuling({ className: "Other role", role: "monitoring" }),
        classRuling({ className: "With drug-2", coMedication: { kind: "moiety", uuid: "drug-2" } }),
      ],
    });
    expect(classesRulingOnKey(after, key)).toEqual(["Same key"]);
  });

  // #321: a class "does not hold" now reaches the list too; it states no effect for the drug.
  it("does not name a class whose ruling on the key does not hold", () => {
    const after = record({
      classRulings: [classRuling({ className: "Says no", verdict: "does_not_hold" }), classRuling({ className: "Older service", verdict: null })],
    });
    expect(classesRulingOnKey(after, key)).toEqual(["Older service"]);
  });
});

describe("classRulingVerdict", () => {
  // #321: a service older than class "no" rulings sends no verdict; every class ruling it knows is a holds.
  it.each([[undefined], [null]])("reads a missing verdict (%j) as holds", (verdict) => {
    expect(classRulingVerdict(classRuling({ verdict }))).toBe("holds");
  });

  it("keeps the verdict the service sent", () => {
    expect(classRulingVerdict(classRuling({ verdict: "does_not_hold" }))).toBe("does_not_hold");
  });
});

describe("rulingOutcome", () => {
  it("reports the readings a new ruling closed", () => {
    const before = record({ openReadings: [highCauses, lowMonitoring] });
    const after = record({ openReadings: [lowMonitoring], rulings: [ruling()] });
    expect(rulingOutcome(before, after, request())).toEqual({
      unchangedRevisionId: null,
      closed: [{ reading: highCauses, closedDirections: ["high", "low"], partly: false }],
      withdrawn: false,
      reopened: [],
      statedByClasses: [],
      stillOpen: true,
    });
  });

  it("reports no change, and nothing closed, when the expected revision is still live", () => {
    // A colleague closed `highCauses` in between; an unchanged write must not claim it.
    const before = record({ openReadings: [highCauses], rulings: [ruling({ revisionId: 7 })] });
    const after = record({ rulings: [ruling({ revisionId: 7 })] });
    const outcome = rulingOutcome(before, after, request({ expectedRevisionId: 7 }));
    expect(outcome.unchangedRevisionId).toBe(7);
    expect(outcome.closed).toEqual([]);
    expect(outcome.reopened).toEqual([]);
    expect(outcome.stillOpen).toBe(false);
  });

  it("reports a change when the expected revision was superseded", () => {
    const after = record({ rulings: [ruling({ revisionId: 7, supersededBy: 8 }), ruling({ revisionId: 8 })] });
    expect(rulingOutcome(record(), after, request({ expectedRevisionId: 7 })).unchangedRevisionId).toBeNull();
  });

  it("reports what a withdrawal reopened and the classes that still state the effect", () => {
    const before = record({ rulings: [ruling({ revisionId: 3 })] });
    const after = record({
      openReadings: [highCauses],
      rulings: [ruling({ revisionId: 3, supersededBy: 4 }), ruling({ revisionId: 4, verdict: "withdrawn" })],
      classRulings: [classRuling(), classRuling({ className: "Other key", direction: "low" })],
    });
    const outcome = rulingOutcome(before, after, request({ verdict: "withdrawn", expectedRevisionId: 3 }));
    expect(outcome.withdrawn).toBe(true);
    expect(outcome.reopened).toEqual([
      { reading: highCauses, closedDirections: ["high", "low"], partly: false },
    ]);
    expect(outcome.statedByClasses).toEqual(["ACE inhibitors"]);
    expect(outcome.closed).toEqual([]);
  });

  it("names no stating classes for a ruling that is not a withdrawal", () => {
    const after = record({ rulings: [ruling()], classRulings: [classRuling()] });
    expect(rulingOutcome(record(), after, request()).statedByClasses).toEqual([]);
  });
});

// #315 item 4: a reload can take away the reading or ruling an open form sits under; the panel
// must notice, close the form and say so, not leave a hidden draft.
describe("formAnchorPresent", () => {
  it("finds a reading the record still lists as open", () => {
    expect(formAnchorPresent(record({ openReadings: [highCauses] }), readingKey(highCauses))).toBe(true);
  });

  it("misses a reading that left the open list", () => {
    expect(formAnchorPresent(record({ openReadings: [lowMonitoring] }), readingKey(highCauses))).toBe(false);
  });

  it("finds a ruling that is still live", () => {
    expect(formAnchorPresent(record({ rulings: [ruling({ revisionId: 7 })] }), "ruling:7")).toBe(true);
  });

  it("misses a ruling a colleague superseded, and one the record no longer lists", () => {
    const superseded = record({ rulings: [ruling({ revisionId: 7, supersededBy: 8 }), ruling({ revisionId: 8 })] });
    expect(formAnchorPresent(superseded, "ruling:7")).toBe(false);
    expect(formAnchorPresent(record(), "ruling:7")).toBe(false);
  });
});
