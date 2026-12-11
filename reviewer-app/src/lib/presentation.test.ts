/**
 * Shared wording helpers (#322): one wire-spelling label, one co-medication phrase, and the
 * ruling preview's "Reviewed against" line, which must not promise a release the service will
 * refuse to record against.
 */

import { describe, expect, it } from "vitest";
import { coMedicationText, reviewedAgainstText, wireLabel } from "./presentation";

describe("wireLabel", () => {
  it.each([
    ["does_not_hold", "does not hold"],
    ["warnings_and_cautions", "warnings and cautions"],
    ["not_read", "role not read"],
  ])("renders %s as %j", (wire, expected) => {
    expect(wireLabel(wire)).toBe(expected);
  });
});

describe("coMedicationText", () => {
  it("says 'drug alone' for no co-medication", () => {
    expect(coMedicationText({ kind: "none" }, null)).toBe("drug alone");
  });

  it("names the co-medication, or falls back to its UUID", () => {
    expect(coMedicationText({ kind: "moiety", uuid: "u-1" }, "warfarin")).toBe("with warfarin (moiety)");
    expect(coMedicationText({ kind: "class", uuid: "u-2" }, null)).toBe("with u-2 (class)");
  });
});

describe("reviewedAgainstText", () => {
  const noReadings = "this pair has no label readings left";

  it("names the release when there are readings", () => {
    expect(reviewedAgainstText("release-7", null, noReadings)).toBe("release-7");
  });

  it("falls back to the live ruling's release when revising a key with no readings left", () => {
    expect(reviewedAgainstText(null, 12, noReadings)).toBe(`the live ruling's release (${noReadings})`);
  });

  it("is null when a first ruling has nothing to review against (the service refuses it)", () => {
    expect(reviewedAgainstText(null, null, noReadings)).toBeNull();
  });
});
