import { describe, expect, it } from "vitest";
import { escapeHtml, renderHighlightedSnippet } from "./highlight";

describe("renderHighlightedSnippet", () => {
  it("highlights UTF-8 byte spans and escapes HTML safely", () => {
    const text = "Rumus <x> termodinamika kedua";
    const out = renderHighlightedSnippet(text, [{ start: 10, end: 23 }]);
    expect(out).toBe('Rumus &lt;x&gt; <mark class="q-mark">termodinamika</mark> kedua');
  });

  it("merges overlapping and unsorted spans and handles multibyte UTF-8 offsets", () => {
    const text = "αβ termodinamika"; // α (2 bytes) + β (2 bytes) + space (1 byte) = 5 bytes
    const out = renderHighlightedSnippet(text, [
      { start: 9, end: 18 },
      { start: 5, end: 12 },
    ]);
    expect(out).toBe('αβ <mark class="q-mark">termodinamika</mark>');
  });

  it("clamps invalid spans and escapes empty-span text cleanly", () => {
    expect(escapeHtml('a & "b"')).toBe("a &amp; &quot;b&quot;");
    expect(renderHighlightedSnippet("plain <text>", [])).toBe("plain &lt;text&gt;");
    expect(renderHighlightedSnippet("abc", [{ start: 50, end: 100 }])).toBe("abc");
  });
});
