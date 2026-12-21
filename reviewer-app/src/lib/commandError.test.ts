/**
 * `errorText` (#322): every screen shows a thrown value through it, so a native Tauri rejection
 * (a plain string) and a thrown Error read the same, without an "Error:" name prefix.
 */

import { describe, expect, it } from "vitest";
import { CommandError, errorText, isNoEffectChanged, isRecordedNotReloaded } from "./commandError";

describe("errorText", () => {
  it.each([
    ["an Error", new Error("boom"), "boom"],
    ["a CommandError", new CommandError("refused", { code: "stale_form" }), "refused"],
    ["a native string rejection", "boom", "boom"],
  ])("shows %s as its message alone", (_case, thrown, expected) => {
    expect(errorText(thrown)).toBe(expected);
  });
});

describe("isNoEffectChanged", () => {
  it("is true only for a CommandError carrying the no_effect_changed code", () => {
    expect(isNoEffectChanged(new CommandError("m", { code: "no_effect_changed" }))).toBe(true);
    expect(isNoEffectChanged(new CommandError("m", { code: "stale_form" }))).toBe(false);
    expect(isNoEffectChanged(new CommandError("m"))).toBe(false);
    expect(isNoEffectChanged(new Error("no_effect_changed"))).toBe(false);
  });
});

describe("isRecordedNotReloaded", () => {
  it("is true only for a CommandError carrying the recorded_not_reloaded code", () => {
    expect(isRecordedNotReloaded(new CommandError("m", { code: "recorded_not_reloaded" }))).toBe(true);
    expect(isRecordedNotReloaded(new CommandError("m", { code: "stale_form" }))).toBe(false);
    expect(isRecordedNotReloaded(new CommandError("m", { unconfirmed: true }))).toBe(false);
    expect(isRecordedNotReloaded(new Error("recorded_not_reloaded"))).toBe(false);
  });
});
