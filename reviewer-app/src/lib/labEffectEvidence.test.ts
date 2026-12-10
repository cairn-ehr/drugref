/**
 * `quoteParts` decides which words of a label quote the reviewer sees highlighted. The
 * ingest counts offsets in Unicode code points (Postgres characters); JavaScript strings
 * count UTF-16 units. A character outside the Basic Multilingual Plane (an emoji, a
 * mathematical letter) is one code point but two UTF-16 units, so a UTF-16 slice would
 * highlight the wrong words after it: the case with clinical weight (#318).
 */

import { describe, expect, it } from "vitest";
import { quoteParts } from "./labEffectEvidence";
import { evidence } from "./labEffectTestData";

describe("quoteParts", () => {
  it("splits an ASCII quote around its span", () => {
    expect(quoteParts(evidence())).toEqual({ before: "Potassium may ", span: "rise", after: "." });
  });

  it("counts offsets in code points, not UTF-16 units", () => {
    // "𝐊" (U+1D40A) is one code point and two UTF-16 units; the span "rise" starts at
    // code point 6 ("𝐊 may " is 6 code points). A UTF-16 slice would give " ris".
    const parts = quoteParts(evidence({ quoteText: "𝐊 may rise.", spanStartInQuote: 6, spanLength: 4 }));
    expect(parts).toEqual({ before: "𝐊 may ", span: "rise", after: "." });
  });

  it("keeps a span that is itself outside the BMP whole", () => {
    const parts = quoteParts(evidence({ quoteText: "a 𝐊 b", spanStartInQuote: 2, spanLength: 1 }));
    expect(parts).toEqual({ before: "a ", span: "𝐊", after: " b" });
  });

  it("allows a span that ends exactly at the end of the quote", () => {
    const parts = quoteParts(evidence({ quoteText: "rise", spanStartInQuote: 0, spanLength: 4 }));
    expect(parts).toEqual({ before: "", span: "rise", after: "" });
  });

  it.each([
    ["no quote text", { quoteText: null }],
    ["no offset", { spanStartInQuote: null }],
    ["a negative offset", { spanStartInQuote: -1 }],
    ["an empty span", { spanLength: 0 }],
    ["a span running past the quote", { spanStartInQuote: 16, spanLength: 4 }],
    // 11 code points but 12 UTF-16 units: a UTF-16 length check would wrongly accept it.
    ["a span past the code-point end", { quoteText: "𝐊 may rise.", spanStartInQuote: 8, spanLength: 4 }],
  ])("returns null for %s", (_name, overrides) => {
    expect(quoteParts(evidence(overrides))).toBeNull();
  });
});
