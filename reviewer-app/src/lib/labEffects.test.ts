/**
 * The lab-effect form helpers decide what a reviewer's ruling sends to the service (#318):
 * the prefill must never pick a role the reader did not read, the request must carry only
 * what the reviewer entered, and the expected revision must be the live one on the key.
 */

import { describe, expect, it } from "vitest";
import {
  formToRequest,
  liveRevisionFor,
  onsetProblem,
  rulingFormFromReading,
  rulingFormFromRuling,
  type LabEffectRulingForm,
} from "./labEffects";
import { reading, ruling } from "./labEffectTestData";

/** A complete form a reviewer could submit: `holds` on ("high", `causes`, no co-medication). */
function form(overrides: Partial<LabEffectRulingForm> = {}): LabEffectRulingForm {
  return {
    direction: "high",
    role: "causes",
    coMedication: { kind: "none" },
    verdict: "holds",
    onsetMinDays: null,
    onsetMaxDays: null,
    method: "",
    ...overrides,
  };
}

describe("rulingFormFromReading", () => {
  it("copies direction, role and co-medication, and leaves the verdict unchosen", () => {
    const coMedication = { kind: "moiety", uuid: "drug-2" } as const;
    expect(rulingFormFromReading(reading({ direction: "low", roleRead: "monitoring", coMedication }))).toEqual({
      direction: "low",
      role: "monitoring",
      coMedication,
      verdict: null,
      onsetMinDays: null,
      onsetMaxDays: null,
      method: "",
    });
  });

  it("keeps an unspecified direction unspecified", () => {
    expect(rulingFormFromReading(reading({ direction: "unspecified" })).direction).toBe("unspecified");
  });

  // A `not_read` reading defaulting to a role would let one click record "causes".
  it.each(["not_read", "not_an_effect"])("leaves the role null for a %s reading", (roleRead) => {
    expect(rulingFormFromReading(reading({ roleRead })).role).toBeNull();
  });
});

describe("rulingFormFromRuling", () => {
  it("copies every field of a live ruling, with a null method as empty text", () => {
    const live = ruling({ verdict: "does_not_hold", onsetMinDays: 3, onsetMaxDays: 7 });
    expect(rulingFormFromRuling(live)).toEqual(
      form({ verdict: "does_not_hold", onsetMinDays: 3, onsetMaxDays: 7, method: "" }),
    );
  });

  it("leaves the verdict unchosen when revising a withdrawn ruling", () => {
    expect(rulingFormFromRuling(ruling({ verdict: "withdrawn" })).verdict).toBeNull();
  });

  it("copies the co-medication rather than sharing it", () => {
    const live = ruling({ coMedication: { kind: "class", uuid: "class-1" } });
    const prefilled = rulingFormFromRuling(live);
    expect(prefilled.coMedication).toEqual(live.coMedication);
    expect(prefilled.coMedication).not.toBe(live.coMedication);
  });
});

describe("onsetProblem", () => {
  it.each([
    ["both empty", null, null],
    ["zero", 0, 0],
    ["whole days", 2, 14],
    ["the i32 maximum", 2_147_483_647, null],
    ["an empty number input (NaN)", Number.NaN, null],
  ])("accepts %s", (_name, onsetMinDays, onsetMaxDays) => {
    expect(onsetProblem(form({ onsetMinDays, onsetMaxDays }))).toBeNull();
  });

  it.each([
    ["a fraction", 1.5, null],
    ["a negative number", null, -1],
    ["one past the i32 maximum", 2_147_483_648, null],
    // A safe JavaScript integer that Rust's i32 would refuse with a raw serde error (#315).
    ["3000000000", null, 3_000_000_000],
    ["infinity", Number.POSITIVE_INFINITY, null],
  ])("refuses %s", (_name, onsetMinDays, onsetMaxDays) => {
    expect(onsetProblem(form({ onsetMinDays, onsetMaxDays }))).toMatch(/whole number of days/);
  });
});

describe("formToRequest", () => {
  it("builds the wire request from a complete form", () => {
    expect(formToRequest(form({ onsetMinDays: 1, onsetMaxDays: 5 }), "LABEFFECT:drug-1:potassium", 4)).toEqual({
      targetKey: "LABEFFECT:drug-1:potassium",
      direction: "high",
      role: "causes",
      coMedication: { kind: "none" },
      verdict: "holds",
      onsetMinDays: 1,
      onsetMaxDays: 5,
      method: null,
      expectedRevisionId: 4,
    });
  });

  it.each([
    ["the role is unchosen", { role: null }],
    ["the verdict is unchosen", { verdict: null }],
    ["an onset is not a whole number", { onsetMinDays: 0.5 }],
  ])("returns null while %s", (_name, overrides) => {
    expect(formToRequest(form(overrides), "key", null)).toBeNull();
  });

  it("sends an empty number input as no onset", () => {
    expect(formToRequest(form({ onsetMinDays: Number.NaN }), "key", null)?.onsetMinDays).toBeNull();
  });

  it("drops the method unless the role is interferes", () => {
    expect(formToRequest(form({ role: "causes", method: "ISE" }), "key", null)?.method).toBeNull();
  });

  it("sends a trimmed method for an interferes ruling", () => {
    expect(formToRequest(form({ role: "interferes", method: "  ISE  " }), "key", null)?.method).toBe("ISE");
  });

  it("sends a blank method for an interferes ruling as no method", () => {
    expect(formToRequest(form({ role: "interferes", method: "   " }), "key", null)?.method).toBeNull();
  });

  it("copies the co-medication rather than sending the form's own object", () => {
    const filled = form({ coMedication: { kind: "moiety", uuid: "drug-2" } });
    expect(formToRequest(filled, "key", null)?.coMedication).not.toBe(filled.coMedication);
  });
});

describe("liveRevisionFor", () => {
  const key = { direction: "high", role: "causes", coMedication: { kind: "none" } } as const;

  it("returns null when the key has no ruling", () => {
    expect(liveRevisionFor({ rulings: [] }, key)).toBeNull();
  });

  it("returns the live revision, not a superseded one", () => {
    const rulings = [ruling({ revisionId: 1, supersededBy: 2 }), ruling({ revisionId: 2 })];
    expect(liveRevisionFor({ rulings }, key)).toBe(2);
  });

  it("returns null when every ruling on the key is superseded", () => {
    expect(liveRevisionFor({ rulings: [ruling({ supersededBy: 9 })] }, key)).toBeNull();
  });

  it.each([
    ["direction", { direction: "low" }],
    ["role", { role: "monitoring" }],
    ["co-medication", { coMedication: { kind: "moiety", uuid: "drug-2" } }],
  ] as const)("ignores a live ruling on another %s", (_name, overrides) => {
    expect(liveRevisionFor({ rulings: [ruling(overrides)] }, key)).toBeNull();
  });

  it("tells a moiety co-medication from a class with the same uuid", () => {
    const rulings = [ruling({ coMedication: { kind: "class", uuid: "x" } })];
    expect(liveRevisionFor({ rulings }, { ...key, coMedication: { kind: "moiety", uuid: "x" } })).toBeNull();
  });
});
