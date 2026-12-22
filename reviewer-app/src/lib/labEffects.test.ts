/**
 * The lab-effect form helpers decide what a reviewer's ruling sends to the service (#318):
 * the prefill must never pick a role the reader did not read, the request must carry only
 * what the reviewer entered, and the expected revision must be the live one on the key.
 */

import { describe, expect, it } from "vitest";
import {
  formToRequest,
  liveRevisionFor,
  previewLabEffectSignatureFields,
  onsetLabel,
  onsetProblem,
  repeatsLiveRuling,
  rulingFormFromReading,
  rulingFormFromRuling,
  rulingGroups,
  withdrawRequest,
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
      expectedNoEffectDigest: null,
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
    const sent = formToRequest(filled, "key", null)?.coMedication;
    expect(sent).toEqual({ kind: "moiety", uuid: "drug-2" });
    expect(sent).not.toBe(filled.coMedication);
  });
});

describe("withdrawRequest", () => {
  // The live revision id is what stops a stale panel withdrawing a newer ruling.
  it("withdraws exactly the live revision on its key, with no onset or method", () => {
    const live = ruling({
      revisionId: 6,
      role: "interferes",
      coMedication: { kind: "moiety", uuid: "drug-2" },
      onsetMinDays: 2,
      method: "ISE",
    });
    expect(withdrawRequest(live, "LABEFFECT:drug-1:potassium")).toEqual({
      targetKey: "LABEFFECT:drug-1:potassium",
      direction: "high",
      role: "interferes",
      coMedication: { kind: "moiety", uuid: "drug-2" },
      verdict: "withdrawn",
      onsetMinDays: null,
      onsetMaxDays: null,
      method: null,
      expectedRevisionId: 6,
      expectedNoEffectDigest: null,
    });
  });
});

describe("repeatsLiveRuling", () => {
  // The request `formToRequest` builds from an unchanged prefill of `ruling()`.
  const same = formToRequest(form(), "key", 1)!;

  it("is true when every compared field matches the live ruling", () => {
    expect(repeatsLiveRuling(same, ruling(), "Dr Reviewer", "release-1")).toBe(true);
  });

  it("falls back to the live release when the record names no next release", () => {
    expect(repeatsLiveRuling(same, ruling(), "Dr Reviewer", null)).toBe(true);
  });

  it("is false when the key has no live ruling", () => {
    expect(repeatsLiveRuling(same, undefined, "Dr Reviewer", "release-1")).toBe(false);
  });

  // Each row changes one compared field; the panel must then say "supersede", not "identical".
  it.each([
    ["verdict", { ...same, verdict: "does_not_hold" }, "Dr Reviewer", "release-1"],
    ["onset minimum", { ...same, onsetMinDays: 1 }, "Dr Reviewer", "release-1"],
    ["onset maximum", { ...same, onsetMaxDays: 9 }, "Dr Reviewer", "release-1"],
    ["method", { ...same, method: "ISE" }, "Dr Reviewer", "release-1"],
    ["reviewer", same, "Dr Colleague", "release-1"],
    ["release", same, "Dr Reviewer", "release-2"],
  ] as const)("is false when the %s differs", (_name, request, reviewer, release) => {
    expect(repeatsLiveRuling(request, ruling(), reviewer, release)).toBe(false);
  });
});

describe("rulingGroups", () => {
  it("groups by key, live ruling first, then older revisions newest first", () => {
    const r1 = ruling({ revisionId: 1, supersededBy: 2 });
    const r2 = ruling({ revisionId: 2, supersededBy: 3 });
    const r3 = ruling({ revisionId: 3 });
    const otherRole = ruling({ revisionId: 4, role: "monitoring" });
    const otherCoMed = ruling({ revisionId: 5, coMedication: { kind: "moiety", uuid: "drug-2" } });
    const groups = rulingGroups({ rulings: [r1, r2, r3, otherRole, otherCoMed] });
    expect(groups).toHaveLength(3);
    expect(groups).toContainEqual([r3, r2, r1]);
    expect(groups).toContainEqual([otherRole]);
    expect(groups).toContainEqual([otherCoMed]);
  });
});

describe("onsetLabel", () => {
  it.each([
    [null, null, "not stated"],
    [null, 7, "up to 7 days"],
    [3, null, "from 3 days"],
    [3, 7, "3–7 days"],
  ])("renders %s..%s as %s", (min, max, label) => {
    expect(onsetLabel(min, max)).toBe(label);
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

describe("previewLabEffectSignatureFields", () => {
  it("lists the version-two fields: a drug ruling signs no member list (issue 394)", () => {
    const fields = previewLabEffectSignatureFields(
      {
        kind: "lab_effect",
        targetKey: "LABEFFECT:8d1f6a43-7c20-5b9e-a4d5-0e3b7c92f168:potassium",
        revisionId: 2,
        keyFingerprint: "f".repeat(64),
      },
      "2026-12-22T00:00:00.000000Z",
    );
    expect(fields).toHaveLength(23);
    expect(fields.slice(19).map((field) => field.name)).toEqual([
      "reviewed_at",
      "reach_members_sha256",
      "signer_key_fingerprint",
      "signed_at",
    ]);
    expect(fields[20].value).toBeNull();
  });
});
