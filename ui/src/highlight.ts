import type { HighlightSpan } from "./types";

export function escapeHtml(raw: string): string {
  return raw
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

export function renderHighlightedSnippet(snippet: string, spans: HighlightSpan[]): string {
  if (!spans.length) {
    return escapeHtml(snippet);
  }
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const bytes = encoder.encode(snippet);

  const sorted = [...spans].sort((a, b) => a.start - b.start || a.end - b.end);
  const merged: HighlightSpan[] = [];
  for (const sp of sorted) {
    const start = Math.max(0, Math.min(bytes.length, sp.start));
    const end = Math.max(start, Math.min(bytes.length, sp.end));
    const prev = merged[merged.length - 1];
    if (prev && start <= prev.end) {
      prev.end = Math.max(prev.end, end);
    } else if (end > start) {
      merged.push({ start, end });
    }
  }

  let cursor = 0;
  let html = "";
  for (const sp of merged) {
    if (sp.start > cursor) {
      html += escapeHtml(decoder.decode(bytes.subarray(cursor, sp.start)));
    }
    html += `<mark class="q-mark">${escapeHtml(decoder.decode(bytes.subarray(sp.start, sp.end)))}</mark>`;
    cursor = sp.end;
  }
  if (cursor < bytes.length) {
    html += escapeHtml(decoder.decode(bytes.subarray(cursor)));
  }
  return html;
}
