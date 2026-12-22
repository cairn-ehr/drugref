/**
 * The "unmasked" list of a "no effect" preview (issue 395): drugs whose four roles were ALREADY
 * ruled out and which a write leaves reading "no effect" by taking away what masked them. They
 * are listed, counted with the gains in the typed count, shown on the drug form, and an older
 * service that cannot list them (`unmasked: null`) is said to be unable to.
 */

import { describe, expect, it } from "vitest";
import { countPrompt, drugBlockShown, drugWithdrawCopy, gainGroups, previewCopy, recordEnabled, requiredCount, withdrawCopy } from "./noEffect";
import { gain, noEffectPreview } from "./labEffectTestData";

const drugB = gain({ moietyUuid: "b", displayName: "drug B" });

describe("the unmasked list", () => {
  it("is grouped per drug like the gains, in its own group", () => {
    const groups = gainGroups(noEffectPreview({ gains: [gain()], unmasked: [drugB, { ...drugB, direction: "low" }] }));
    expect(groups.atOnce.map((d) => d.displayName)).toEqual(["drug A"]);
    expect(groups.unmasked.map((d) => [d.displayName, d.directions, d.masked])).toEqual([["drug B", ["high", "low"], false]]);
  });

  it("is empty for a preview with none, and for an older service that sends null", () => {
    expect(gainGroups(noEffectPreview()).unmasked).toEqual([]);
    expect(gainGroups(noEffectPreview({ unmasked: null })).unmasked).toEqual([]);
  });

  it("has its own sentence, naming how many drugs", () => {
    expect(previewCopy(noEffectPreview({ unmasked: [drugB] }), "withdrawn", null).unmasked).toBe(
      'This ruling leaves 1 drug reading "no effect" whose four roles were already ruled out: it takes away what still stated an effect, or said the effect cannot be established.',
    );
    expect(previewCopy(noEffectPreview({ unmasked: [gain(), drugB] }), "does_not_hold", 87).unmasked).toBe(
      'This ruling leaves 2 drugs reading "no effect" whose four roles were already ruled out: it takes away what still stated an effect, or said the effect cannot be established.',
    );
  });

  it("says nothing when no drug is unmasked or nothing is written", () => {
    expect(previewCopy(noEffectPreview(), "withdrawn", null).unmasked).toBeNull();
    expect(previewCopy(noEffectPreview({ unmasked: null, unchanged: true }), "holds", null).unmasked).toBeNull();
    expect(previewCopy(null, "holds", null).unmasked).toBeNull();
  });

  it("says an older service cannot list such drugs", () => {
    expect(previewCopy(noEffectPreview({ unmasked: null }), "withdrawn", null).unmasked).toBe(
      'This review service is older than the app: it cannot list a drug whose four roles are already ruled out and which this ruling would leave reading "no effect". Check the record after recording.',
    );
  });
});

describe("the typed count with unmasked drugs", () => {
  it("counts each distinct drug once across gains and unmasked", () => {
    expect(requiredCount(noEffectPreview({ unmasked: [drugB, { ...drugB, direction: "low" }] }), 5)).toBe(1);
    expect(requiredCount(noEffectPreview({ gains: [gain()], unmasked: [drugB] }), 250)).toBe(2);
    expect(requiredCount(noEffectPreview({ unmasked: null }), 5)).toBeNull();
  });

  it("says what is counted", () => {
    expect(countPrompt(noEffectPreview({ gains: [gain()], unmasked: [drugB] }), 5, "Record class ruling")).toBe(
      'This ruling leaves 2 drugs ruled out on all four roles or newly reading "no effect" (listed above). Type 2 to enable "Record class ruling".',
    );
  });

  it("names the drugs, not the member count, when only unmasked drugs are listed", () => {
    expect(countPrompt(noEffectPreview({ unmasked: [drugB] }), 5, "Record withdrawal")).toBe(
      'This ruling leaves 1 drug ruled out on all four roles or newly reading "no effect" (listed above). Type 1 to enable "Record withdrawal".',
    );
  });

  it("keeps Record disabled until that count is typed", () => {
    const request = { verdict: "withdrawn" };
    const answer = { request, preview: noEffectPreview({ counts: false, unmasked: [drugB] }) };
    expect(recordEnabled(answer, request, 5, "")).toBe(false);
    expect(recordEnabled(answer, request, 5, "1")).toBe(true);
  });
});

describe("the drug form with an unmasked drug", () => {
  const answer = (preview: ReturnType<typeof noEffectPreview>) => ({ request: {}, preview });

  it("shows the block for an unmasked drug, and for an older service that cannot list one", () => {
    expect(drugBlockShown(answer(noEffectPreview({ unmasked: [drugB] })), false, false)).toBe(true);
    expect(drugBlockShown(answer(noEffectPreview({ unmasked: null })), false, false)).toBe(true);
  });

  it("stays hidden when an older service would write nothing", () => {
    expect(drugBlockShown(answer(noEffectPreview({ unmasked: null, unchanged: true })), false, false)).toBe(false);
  });
});

describe("the withdrawal sentences", () => {
  it("point at the check instead of saying the preview lists no such drug", () => {
    expect(withdrawCopy("holds")).toBe(
      'Members lose this class ruling. The withdrawal does not touch members\' own rulings or label readings. A member whose four roles are ruled out, for which this ruling was all that stated an effect and which has no "cannot be established" ruling of its own, will read "no effect" afterwards; the check below names every such member.',
    );
    expect(drugWithdrawCopy(7)).toBe(
      'This takes back revision #7. Afterwards this drug has no ruling of its own on this direction, role and co-medication; what it reads then follows the other rulings and label readings on it. If other rulings still rule out all four roles, nothing states an effect and no "cannot be established" ruling of its own stands, it will read "no effect": the check below says so when that is the case. Label readings the ruling had answered go back on the worklist.',
    );
  });
});
