/**
 * The helpers both ruling forms use around the "no effect" preview (#321): which answer is still
 * current, the out-of-date notice, when the drug form shows the block, its revision sentence
 * ("nothing new is written" only from the service), and the browser stand-in's null answer.
 */

import { describe, expect, it, vi } from "vitest";
import type { CreateLabEffectRulingRequest } from "./labEffectTypes";
import {
  STALE_PREVIEW_TEXT,
  currentAnswer,
  drugBlockShown,
  drugRevisionLine,
  drugWithdrawCopy,
  previewOutOfDate,
  previewRuling,
} from "./noEffect";
import { gain, noEffectPreview } from "./labEffectTestData";

describe("currentAnswer", () => {
  const request = { targetKey: "k", verdict: "does_not_hold", expectedNoEffectDigest: null } as const;
  const answer = { request, preview: noEffectPreview() };

  it("is the answer when it was for this very request", () => {
    expect(currentAnswer(answer, { ...request })).toBe(answer);
  });

  it("is null before anything answered, or when the request is gone", () => {
    expect(currentAnswer(null, request)).toBeNull();
    expect(currentAnswer(answer, null)).toBeNull();
  });

  // The record reloaded (the live revision moved) or the draft changed after the preview: the
  // answer on screen no longer speaks for what Record would send.
  it("is null when the answer was for another request", () => {
    expect(currentAnswer(answer, { ...request, targetKey: "other" })).toBeNull();
  });

  it("is out of date only when an answer is on screen for another request", () => {
    expect(previewOutOfDate(answer, { ...request, targetKey: "other" })).toBe(true);
    expect(previewOutOfDate(answer, null)).toBe(true);
    expect(previewOutOfDate(answer, { ...request })).toBe(false);
    expect(previewOutOfDate(null, request)).toBe(false);
  });

  it("has a must-read text for an out-of-date preview", () => {
    expect(STALE_PREVIEW_TEXT).toBe("The record changed since this preview; preview again.");
  });
});

describe("drugBlockShown", () => {
  const answer = (preview: ReturnType<typeof noEffectPreview> | null) => ({ request: {}, preview });
  const losses = [{ moietyUuid: "x", displayName: "X", direction: "high" as const }];

  it("shows while the service checks", () => {
    expect(drugBlockShown(null, true, false)).toBe(true);
  });

  it("shows nothing before an answer", () => {
    expect(drugBlockShown(null, false, false)).toBe(false);
  });

  it("hides the block when the drug gains and loses nothing (spec 5.4, drug form)", () => {
    expect(drugBlockShown(answer(noEffectPreview()), false, false)).toBe(false);
    expect(drugBlockShown(answer(noEffectPreview({ counts: false })), false, false)).toBe(false);
  });

  it("shows a gain or a loss", () => {
    expect(drugBlockShown(answer(noEffectPreview({ gains: [gain()] })), false, false)).toBe(true);
    expect(drugBlockShown(answer(noEffectPreview({ losses })), false, false)).toBe(true);
  });

  it("shows the unavailable notice against an older service", () => {
    expect(drugBlockShown(answer(null), false, false)).toBe(true);
  });

  it("shows the changed notice after a refused write, even if the fresh preview has nothing", () => {
    expect(drugBlockShown(answer(noEffectPreview()), false, true)).toBe(true);
  });
});

describe("drugRevisionLine", () => {
  const answered = (preview: ReturnType<typeof noEffectPreview> | null) => ({ request: {}, preview });
  const supersede = "This will supersede revision #7 on the same direction, role and co-medication.";

  it("names a first ruling", () => {
    expect(drugRevisionLine(null, answered(noEffectPreview()), false)).toBe(
      "This is the first ruling on this direction, role and co-medication.",
    );
  });

  it("says nothing new is written only when the service's preview says unchanged", () => {
    expect(drugRevisionLine(7, answered(noEffectPreview({ unchanged: true })), false)).toBe(
      "The service checked: this matches revision #7 field for field, so nothing new is written.",
    );
    // The fields match the live ruling, but the service found something to write: it wins.
    expect(drugRevisionLine(7, answered(noEffectPreview()), true)).toBe(supersede);
  });

  it("keeps today's field comparison against an older service (no preview)", () => {
    expect(drugRevisionLine(7, answered(null), true)).toBe(
      "This matches revision #7 field for field as this panel last loaded it; if the service agrees, nothing new is written.",
    );
    expect(drugRevisionLine(7, answered(null), false)).toBe(supersede);
  });

  it("claims neither a supersession nor \"unchanged\" while no answer is in", () => {
    const pending = "This is on the same direction, role and co-medication as revision #7.";
    expect(drugRevisionLine(7, null, true)).toBe(pending);
    expect(drugRevisionLine(7, null, false)).toBe(pending);
  });
});

describe("previewRuling", () => {
  // The browser stand-in (no native shell) has no dry run: it answers like an older service, so
  // the drug form says the check is unavailable and still records against its stand-in record.
  const request: CreateLabEffectRulingRequest = {
    targetKey: "LABEFFECT:drug-1:potassium",
    direction: "high",
    role: "causes",
    coMedication: { kind: "none" },
    verdict: "does_not_hold",
    onsetMinDays: null,
    onsetMaxDays: null,
    method: null,
    expectedRevisionId: null,
    expectedNoEffectDigest: null,
  };

  it("answers null outside the native shell", async () => {
    expect(await previewRuling(request)).toBeNull();
  });

  // `isTauri` is read once, when the module loads: so stub the shell, then load a fresh copy.
  it("forwards to the native shell's preview command inside it", async () => {
    const shown = noEffectPreview();
    const invoke = vi.fn(async (): Promise<unknown> => shown);
    vi.stubGlobal("window", { __TAURI_INTERNALS__: { invoke } });
    vi.resetModules();
    try {
      const native = await import("./noEffect");
      expect(await native.previewRuling(request)).toBe(shown);
      expect(invoke).toHaveBeenCalledWith("preview_lab_effect_ruling", { input: request }, undefined);
    } finally {
      vi.unstubAllGlobals();
      vi.resetModules();
    }
  });
});

describe("drugWithdrawCopy", () => {
  it("does not claim the drug reads neither \"no effect\" nor \"cannot be established\" afterwards", () => {
    expect(drugWithdrawCopy(7)).toBe(
      'This takes back revision #7. Afterwards this drug has no ruling of its own on this direction, role and co-medication; what it reads then follows the other rulings and label readings on it. If other rulings still rule out all four roles, nothing states an effect and no "cannot be established" ruling of its own stands, it will read "no effect": this preview does not list that case, so check the drug\'s record after recording. Label readings the ruling had answered go back on the worklist.',
    );
  });
});
