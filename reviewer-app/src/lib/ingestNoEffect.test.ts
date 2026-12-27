/** The pure helpers behind the ingest-made "no effect" screen (#406). */

import { describe, expect, it } from "vitest";
import { CommandError } from "./commandError";
import {
  confirmEnabled,
  confirmIngestNoEffect,
  confirmPrompt,
  confirmedText,
  failedText,
  findingRuns,
  listHint,
  listedDrugCount,
  loadIngestNoEffect,
  type IngestNoEffectFinding,
  type IngestNoEffectList,
} from "./ingestNoEffect";

/** One finding; `over` replaces any field. */
function finding(findingId: number, over: Partial<IngestNoEffectFinding> = {}): IngestNoEffectFinding {
  return {
    findingId,
    ingestRunId: 1,
    source: "MED-RT",
    upstreamRelease: "r1",
    foundAt: "2026-12-20T00:00:00Z",
    moietyUuid: `drug-${findingId}`,
    displayName: `drug ${findingId}`,
    analyteCode: "potassium",
    analyteName: "Potassium",
    direction: "high",
    labelRead: true,
    drugTargetKey: null,
    ...over,
  };
}

const listOf = (...findings: IngestNoEffectFinding[]): IngestNoEffectList => ({ findings, digest: "d" });

/** Drug 1 on two directions and again from a second run, plus drug 2: 4 entries, 2 drugs. */
const twoDrugs = listOf(
  finding(1),
  finding(2, { moietyUuid: "drug-1", direction: "low" }),
  finding(3, { moietyUuid: "drug-2" }),
  finding(4, { moietyUuid: "drug-1", ingestRunId: 2, source: "SPL_LAB", upstreamRelease: "r2" }),
);

describe("findingRuns", () => {
  it("groups by run, loses no entry and keeps the service's order", () => {
    const runs = findingRuns(twoDrugs);
    expect(runs.map((run) => [run.ingestRunId, run.source, run.upstreamRelease])).toEqual([
      [1, "MED-RT", "r1"],
      [2, "SPL_LAB", "r2"],
    ]);
    expect(runs.map((run) => run.findings.map((item) => item.findingId))).toEqual([[1, 2, 3], [4]]);
  });
});

describe("the typed count", () => {
  it("counts a drug once, however many entries it has", () => {
    expect(listedDrugCount(twoDrugs)).toBe(2);
    expect(listHint(twoDrugs)).toBe("2 drugs in 4 entries, oldest ingest first. Scroll to read them all.");
    expect(confirmPrompt(twoDrugs)).toContain("type 2 to enable");
    expect(listHint(listOf(finding(1)))).toContain("1 drug in 1 entry,");
  });

  it("enables the button only for exactly that number", () => {
    expect(confirmEnabled(twoDrugs, " 2 ")).toBe(true);
    for (const typed of ["", "4", "2.0", "two"]) expect(confirmEnabled(twoDrugs, typed)).toBe(false);
  });

  it("never lets an empty list be confirmed", () => {
    expect(confirmEnabled(listOf(), "0")).toBe(false);
    expect(confirmEnabled(listOf(), "")).toBe(false);
  });
});

describe("what a confirmation says", () => {
  it("names who was recorded and how many entries", () => {
    expect(confirmedText({ recorded: 1, seenBy: "Dr X" })).toContain("Dr X has read 1 entry.");
  });

  it("says nothing was recorded only when that is known", () => {
    expect(failedText(new CommandError("the list changed", { code: "stale_form" }))).toBe(
      "the list changed. The list below was loaded again.",
    );
    expect(failedText(new CommandError("refused"))).toBe("Nothing was recorded: refused");
    const lost = failedText(new CommandError("timed out", { unconfirmed: true }));
    expect(lost).toContain("It is not known whether");
    expect(lost).not.toContain("Nothing was recorded");
  });
});

describe("the browser preview", () => {
  it("empties the list on confirmation and then refuses a second one", async () => {
    const shown = await loadIngestNoEffect();
    expect(shown.findings.length).toBeGreaterThan(0);
    expect((await confirmIngestNoEffect(shown.digest)).recorded).toBe(shown.findings.length);
    expect((await loadIngestNoEffect()).findings).toEqual([]);
    await expect(confirmIngestNoEffect(shown.digest)).rejects.toMatchObject({ code: "stale_form" });
  });
});
