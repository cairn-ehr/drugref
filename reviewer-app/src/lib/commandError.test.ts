/**
 * `errorText` (#322): every screen shows a thrown value through it, so a native Tauri rejection
 * (a plain string) and a thrown Error read the same, without an "Error:" name prefix.
 */

import { describe, expect, it } from "vitest";
import { CommandError, errorText } from "./commandError";

describe("errorText", () => {
  it.each([
    ["an Error", new Error("boom"), "boom"],
    ["a CommandError", new CommandError("refused", { code: "stale_form" }), "refused"],
    ["a native string rejection", "boom", "boom"],
  ])("shows %s as its message alone", (_case, thrown, expected) => {
    expect(errorText(thrown)).toBe(expected);
  });
});
