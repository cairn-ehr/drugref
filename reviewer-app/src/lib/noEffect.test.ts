/**
 * The pure helpers behind the "no effect" previews (#321): grouping gains per drug, the standing
 * lines, the role-source text, the typed count, the preview-matches-request check and the
 * request's digest. `previewRuling` / `previewClassRuling` only forward to the native shell.
 */

import { describe, expect, it } from "vitest";
import { COUNT_CONFIRMATION_THRESHOLD } from "./classLabEffects";
import {
  countPrompt,
  distinctDrugCount,
  gainGroups,
  maskReason,
  previewCopy,
  previewIsFor,
  recordEnabled,
  requiredCount,
  roleSourceText,
  standingLines,
  withDigest,
  withdrawCopy,
} from "./noEffect";
import type { ClassStanding, NoEffectGain } from "./noEffectTypes";
import { gain, noEffectPreview, roleOut } from "./labEffectTestData";

const classSource = (revisionId: number, classUuid = "class-a", className = "Class A") =>
  ({ kind: "class_ruling", revisionId, classUuid, className }) as const;

describe("gainGroups", () => {
  it("lists a drug gained on high and low once, with both directions, in name order", () => {
    const { atOnce } = gainGroups(
      noEffectPreview({
        gains: [
          gain({ moietyUuid: "b", displayName: "drug B" }),
          gain({ direction: "low" }),
          gain({ direction: "high" }),
        ],
      }),
    );
    expect(atOnce.map((d) => [d.displayName, d.directions])).toEqual([
      ["drug A", ["high", "low"]],
      ["drug B", ["high"]],
    ]);
  });

  it("puts a state after the write other than ruled_no_effect under masked", () => {
    const { atOnce, masked } = gainGroups(
      noEffectPreview({ gains: [gain(), gain({ moietyUuid: "c", displayName: "drug C", stateAfter: "stated" })] }),
    );
    expect(atOnce.map((d) => d.displayName)).toEqual(["drug A"]);
    expect(masked.map((d) => [d.displayName, d.masked])).toEqual([["drug C", true]]);
  });

  it("keeps every entry of a role ruled out by two rulings, in the service's order", () => {
    const roles = [roleOut("causes"), roleOut("causes", classSource(41))];
    const { atOnce } = gainGroups(noEffectPreview({ gains: [gain({ roles })] }));
    expect(atOnce[0].roles).toEqual(roles);
  });

  it("merges the two directions when their role lists are equal", () => {
    const { atOnce } = gainGroups(noEffectPreview({ gains: [gain({ direction: "high" }), gain({ direction: "low" })] }));
    expect(atOnce).toHaveLength(1);
  });

  it("keeps one entry per direction when the role lists differ, losing none", () => {
    const high = [roleOut("causes"), roleOut("monitoring")];
    const low = [roleOut("causes")];
    const { atOnce } = gainGroups(
      noEffectPreview({ gains: [gain({ direction: "high", roles: high }), gain({ direction: "low", roles: low })] }),
    );
    expect(atOnce.map((d) => [d.directions, d.roles])).toEqual([
      [["high"], high],
      [["low"], low],
    ]);
  });

  it("lists a drug gained on high at once and on low masked in both groups, counted once", () => {
    const preview = noEffectPreview({ gains: [gain({ direction: "high" }), gain({ direction: "low", stateAfter: "stated" })] });
    const { atOnce, masked } = gainGroups(preview);
    expect([atOnce.length, masked.length]).toEqual([1, 1]);
    expect(requiredCount(preview, 10)).toBe(1);
  });

  it("gives two empty lists for no gains", () => {
    expect(gainGroups(noEffectPreview())).toEqual({ atOnce: [], masked: [] });
  });

  it("keeps a drug masked by a statement apart from one masked by a cannot_establish", () => {
    const { masked } = gainGroups(
      noEffectPreview({ gains: [gain({ direction: "high", stateAfter: "stated" }), gain({ direction: "low", stateAfter: "cannot_establish" })] }),
    );
    expect(masked.map((d) => [d.directions, d.stateAfter])).toEqual([
      [["high"], "stated"],
      [["low"], "cannot_establish"],
    ]);
  });

  it("carries labelRead", () => {
    const { atOnce } = gainGroups(noEffectPreview({ gains: [gain({ labelRead: false })] }));
    expect(atOnce[0].labelRead).toBe(false);
  });
});

describe("standingLines", () => {
  const standing: ClassStanding[] = [
    { direction: "high", ruledOutRoles: ["monitoring", "causes", "more_dangerous"] },
    { direction: "low", ruledOutRoles: [] },
  ];

  it("names the roles ruled out, in role order, and the one remaining", () => {
    expect(standingLines(noEffectPreview({ standing }))).toEqual([
      "High: 3 of 4 roles ruled out (causes, more dangerous, monitoring). Remaining: interferes.",
      "Low: 0 of 4 roles ruled out.",
    ]);
  });

  it("names no remaining role when all four are out", () => {
    const all: ClassStanding[] = [{ direction: "low", ruledOutRoles: ["causes", "more_dangerous", "monitoring", "interferes"] }];
    expect(standingLines(noEffectPreview({ standing: all }))).toEqual([
      "Low: 4 of 4 roles ruled out (causes, more dangerous, monitoring, interferes).",
    ]);
  });

  it("is empty when the preview does not count", () => {
    expect(standingLines(noEffectPreview({ counts: false, standing }))).toEqual([]);
  });

  it("is empty for a drug preview (no standing)", () => {
    expect(standingLines(noEffectPreview())).toEqual([]);
  });

  it("still gives the lines when the write would write nothing", () => {
    expect(standingLines(noEffectPreview({ unchanged: true, standing }))).toHaveLength(2);
  });
});

describe("roleSourceText", () => {
  it.each([
    [roleOut("causes", classSource(41)), "causes: this class #41"],
    [roleOut("more_dangerous", { kind: "own_ruling", revisionId: 17 }), "more dangerous: its own ruling #17"],
    [roleOut("monitoring"), "monitoring: this ruling"],
    [roleOut("interferes", classSource(29, "class-b", "Class B")), "interferes: Class B #29"],
  ])("%j reads %s", (role, expected) => {
    expect(roleSourceText(role, "class-a")).toBe(expected);
  });

  it("calls every class ruling by its class name on a drug form (no own class)", () => {
    expect(roleSourceText(roleOut("causes", classSource(41)), null)).toBe("causes: Class A #41");
  });
});

describe("requiredCount", () => {
  const drugs = (n: number) =>
    Array.from({ length: n }, (_, i) => gain({ moietyUuid: `d${i}`, displayName: `drug ${i}` }));

  it("is the number of gained drugs, whatever the class size", () => {
    expect(requiredCount(noEffectPreview({ gains: drugs(3) }), 250)).toBe(3);
    expect(requiredCount(noEffectPreview({ gains: drugs(3) }), 5)).toBe(3);
  });

  it("counts a drug gained on high and low once", () => {
    const gains = [gain({ direction: "high" }), gain({ direction: "low" })];
    expect(requiredCount(noEffectPreview({ gains }), 10)).toBe(1);
  });

  it("counts a masked drug", () => {
    expect(requiredCount(noEffectPreview({ gains: [gain({ stateAfter: "stated" })] }), 10)).toBe(1);
  });

  it("counts a drug once when two directions carry different role lists", () => {
    const gains = [gain({ direction: "high", roles: [roleOut("causes")] }), gain({ direction: "low", roles: [roleOut("monitoring")] })];
    expect(requiredCount(noEffectPreview({ gains }), 10)).toBe(1);
  });

  it("is the member count above the threshold when there are no gains", () => {
    expect(requiredCount(noEffectPreview(), 250)).toBe(250);
    expect(requiredCount(noEffectPreview(), 87)).toBeNull();
    expect(requiredCount(noEffectPreview(), COUNT_CONFIRMATION_THRESHOLD)).toBeNull();
  });

  it("falls back to the member-count rule alone against an older service (null preview)", () => {
    expect(requiredCount(null, 250)).toBe(250);
    expect(requiredCount(null, 87)).toBeNull();
  });
});

describe("previewIsFor", () => {
  const base = {
    classUuid: "c",
    direction: "high",
    coMedication: { kind: "none" },
    verdict: "does_not_hold",
    expectedNoEffectDigest: null,
  };

  it("is true for an equal request, ignoring the digest and property order", () => {
    const reordered = { verdict: "does_not_hold", coMedication: { kind: "none" }, direction: "high", classUuid: "c", expectedNoEffectDigest: "d" };
    expect(previewIsFor(base, reordered)).toBe(true);
  });

  it.each([
    ["a field", { ...base, direction: "low" }],
    ["a nested field", { ...base, coMedication: { kind: "moiety", uuid: "x" } }],
    ["an added field", { ...base, method: "m" }],
  ])("is false after %s changes", (_what, changed) => {
    expect(previewIsFor(base, changed)).toBe(false);
  });

  it("is false when a field was dropped", () => {
    const { classUuid: _dropped, ...rest } = base;
    expect(previewIsFor(base, rest)).toBe(false);
  });

  it("compares arrays element by element, in order", () => {
    const a = { ...base, items: [{ k: 1 }, { k: 2 }] };
    expect(previewIsFor(a, { ...base, items: [{ k: 1 }, { k: 2 }] })).toBe(true);
    expect(previewIsFor(a, { ...base, items: [{ k: 1 }, { k: 3 }] })).toBe(false);
    expect(previewIsFor(a, { ...base, items: [{ k: 2 }, { k: 1 }] })).toBe(false);
  });

  it("is false for a null previewed request", () => {
    expect(previewIsFor(null, base)).toBe(false);
  });
});

describe("withDigest", () => {
  it("sets the preview's digest, leaving the rest and the original untouched", () => {
    const request = { a: 1, expectedNoEffectDigest: null };
    expect(withDigest(request, noEffectPreview({ digest: "xyz" }))).toEqual({ a: 1, expectedNoEffectDigest: "xyz" });
    expect(request.expectedNoEffectDigest).toBeNull();
  });

  it("sends null when there is no preview", () => {
    expect(withDigest({ expectedNoEffectDigest: "stale" }, null).expectedNoEffectDigest).toBeNull();
  });
});

describe("distinctDrugCount", () => {
  it("counts a drug once in a group where it has two rows, and once in each group it is in", () => {
    const twoRows = gainGroups(
      noEffectPreview({ gains: [gain({ direction: "high" }), gain({ direction: "low", roles: [roleOut("monitoring")] })] }),
    );
    expect(twoRows.atOnce).toHaveLength(2);
    expect(distinctDrugCount(twoRows.atOnce)).toBe(1);
    const bothGroups = gainGroups(
      noEffectPreview({ gains: [gain({ direction: "high" }), gain({ direction: "low", stateAfter: "stated" })] }),
    );
    expect([distinctDrugCount(bothGroups.atOnce), distinctDrugCount(bothGroups.masked)]).toEqual([1, 1]);
    // Neither group's number exceeds the count the reviewer types.
    expect(requiredCount(noEffectPreview({ gains: [gain({ direction: "high" }), gain({ direction: "low", stateAfter: "stated" })] }), 87)).toBe(1);
  });
});

describe("withdrawCopy", () => {
  it("has its own wording for a class does_not_hold", () => {
    expect(withdrawCopy("does_not_hold")).toBe(
      'Members lose this class-level "does not hold"; any "no effect" it completed is lost (the list follows). The withdrawal does not touch members\' own rulings or label readings.',
    );
  });

  it("has the plain wording for any other verdict", () => {
    expect(withdrawCopy("holds")).toBe(
      'Members lose this class ruling. The withdrawal does not touch members\' own rulings or label readings. A member whose four roles are ruled out, for which this ruling was all that stated an effect and which has no "cannot be established" ruling of its own, will read "no effect" afterwards; this preview does not list such members, so check the members after recording.',
    );
  });
});

describe("maskReason", () => {
  const drug = (stateAfter: NoEffectGain["stateAfter"]) => gainGroups(noEffectPreview({ gains: [gain({ stateAfter })] }));

  it("is null for a drug given no effect at once", () => {
    expect(maskReason(drug("ruled_no_effect").atOnce[0])).toBeNull();
  });

  it.each([
    ["stated", 'a label reading or a "holds" ruling states an effect; it reads "no effect" only once nothing states one'],
    ["cannot_establish", 'its own ruling says the effect cannot be established; it reads "no effect" only once no such ruling of its own stands'],
  ] as const)("says what masks a %s drug", (stateAfter, expected) => {
    expect(maskReason(drug(stateAfter).masked[0])).toBe(expected);
  });
});

describe("previewCopy", () => {
  const drugs = (n: number) =>
    Array.from({ length: n }, (_, i) => gain({ moietyUuid: `d${i}`, displayName: `drug ${i}` }));

  it("says the check is unavailable without a preview, and that a class no cannot be recorded", () => {
    expect(previewCopy(null, "does_not_hold", 87).unavailable).toBe(
      'The check of which drugs this would give "no effect" is unavailable: this review service is older than the app. A class "does not hold" cannot be recorded until the service is updated.',
    );
    expect(previewCopy(null, "holds", 87).unavailable).toBe(
      'The check of which drugs this would give "no effect" is unavailable: this review service is older than the app.',
    );
    expect(previewCopy(null, "does_not_hold", null).unavailable).toBe(
      'The check of which drugs this would give "no effect" is unavailable: this review service is older than the app.',
    );
    expect(previewCopy(noEffectPreview(), "does_not_hold", 87).unavailable).toBeNull();
  });

  it("counts the drugs ruled out on all four roles, each once", () => {
    expect(previewCopy(noEffectPreview({ gains: drugs(3) }), "does_not_hold", 87).gains).toBe(
      "This ruling rules out all four roles for 3 drugs.",
    );
    expect(previewCopy(noEffectPreview({ gains: [gain(), gain({ direction: "low" })] }), "holds", 87).gains).toBe(
      "This ruling rules out all four roles for 1 drug.",
    );
  });

  it("says a counting no with no gains rules no drug out on all four roles, and says nothing for another verdict", () => {
    expect(previewCopy(noEffectPreview(), "does_not_hold", 87).gains).toBe(
      "No drug becomes ruled out on all four roles by this ruling.",
    );
    expect(previewCopy(noEffectPreview({ counts: false }), "holds", 87).gains).toBeNull();
    expect(previewCopy(noEffectPreview({ unchanged: true }), "does_not_hold", 87).gains).toBeNull();
  });

  it("says a co-medication no never counts, only for a no", () => {
    const line = 'This "no" is for a co-medication, so it never counts toward "no effect".';
    expect(previewCopy(noEffectPreview({ counts: false }), "does_not_hold", 87).coMedication).toBe(line);
    expect(previewCopy(noEffectPreview({ counts: false }), "does_not_hold", 87).gains).toBeNull();
    expect(previewCopy(noEffectPreview({ counts: false }), "holds", 87).coMedication).toBeNull();
    expect(previewCopy(noEffectPreview(), "does_not_hold", 87).coMedication).toBeNull();
  });

  it("heads the losses only when there are some", () => {
    const losses = [{ moietyUuid: "x", displayName: "X", direction: "high" as const }];
    expect(previewCopy(noEffectPreview({ losses }), "withdrawn", 87).losses).toBe(
      "These drugs are no longer ruled out on all four roles:",
    );
    expect(previewCopy(noEffectPreview(), "withdrawn", 87).losses).toBeNull();
  });

  it("gives the cover sentence for a class no only", () => {
    expect(previewCopy(noEffectPreview(), "does_not_hold", 87).cover).toBe(
      "Covers the 87 members listed below as they are now. A drug that joins this class later is not covered until the ruling is extended to it.",
    );
    expect(previewCopy(null, "does_not_hold", 87).cover).toBeNull();
    expect(previewCopy(noEffectPreview(), "holds", 87).cover).toBeNull();
    expect(previewCopy(noEffectPreview(), "does_not_hold", null).cover).toBeNull();
  });

  it("says member, not members, for a one-member class", () => {
    expect(previewCopy(noEffectPreview(), "does_not_hold", 1).cover).toBe(
      "Covers the 1 member listed below as it is now. A drug that joins this class later is not covered until the ruling is extended to it.",
    );
  });
});

describe("countPrompt", () => {
  const drugs = (n: number) =>
    Array.from({ length: n }, (_, i) => gain({ moietyUuid: `d${i}`, displayName: `drug ${i}` }));

  it("asks for the number of drugs ruled out on all four roles when there are any", () => {
    expect(countPrompt(noEffectPreview({ gains: drugs(3) }), 250, "Record class ruling")).toBe(
      'This ruling leaves 3 drugs ruled out on all four roles (listed above). Type 3 to enable "Record class ruling".',
    );
    expect(countPrompt(noEffectPreview({ gains: drugs(1) }), 5, "Record class ruling")).toBe(
      'This ruling leaves 1 drug ruled out on all four roles (listed above). Type 1 to enable "Record class ruling".',
    );
  });

  it("asks for the member count of a large class otherwise", () => {
    expect(countPrompt(noEffectPreview(), 250, "Record withdrawal")).toBe(
      `This class has more than ${COUNT_CONFIRMATION_THRESHOLD} members. Type the member count (250) to enable "Record withdrawal".`,
    );
    expect(countPrompt(null, 250, "Record class ruling")).toContain("Type the member count (250)");
  });

  it("is null when nothing has to be typed", () => {
    expect(countPrompt(noEffectPreview(), 87, "Record class ruling")).toBeNull();
    expect(countPrompt(null, 87, "Record class ruling")).toBeNull();
  });
});

describe("recordEnabled", () => {
  const request = { classUuid: "c", verdict: "does_not_hold", expectedNoEffectDigest: null } as const;
  const holds = { ...request, verdict: "holds" } as const;
  const answer = (preview = noEffectPreview()) => ({ request, preview });

  it("is true once the preview of this very request answered and nothing has to be typed", () => {
    expect(recordEnabled(answer(), request, 87, "")).toBe(true);
  });

  it("is false before any preview answered", () => {
    expect(recordEnabled(null, request, 87, "")).toBe(false);
  });

  it("is false when the preview was for another request", () => {
    expect(recordEnabled(answer(), { ...request, classUuid: "other" }, 87, "")).toBe(false);
    expect(recordEnabled(answer(), null, 87, "")).toBe(false);
  });

  it("needs the typed count to equal the required count", () => {
    const three = answer(noEffectPreview({ gains: ["a", "b", "c"].map((id) => gain({ moietyUuid: id })) }));
    expect(recordEnabled(three, request, 87, "")).toBe(false);
    expect(recordEnabled(three, request, 87, "87")).toBe(false);
    expect(recordEnabled(three, request, 87, " 3 ")).toBe(true);
  });

  it("refuses a class no against an older service (no preview), but not a holds", () => {
    expect(recordEnabled({ request, preview: null }, request, 87, "")).toBe(false);
    expect(recordEnabled({ request: holds, preview: null }, holds, 87, "")).toBe(true);
    expect(recordEnabled({ request: holds, preview: null }, holds, 250, "")).toBe(false);
    expect(recordEnabled({ request: holds, preview: null }, holds, 250, "250")).toBe(true);
  });
});
