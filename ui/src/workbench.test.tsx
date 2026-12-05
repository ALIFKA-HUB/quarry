import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import * as backendModule from "./backend";
import type { SearchBackend } from "./backend";
import { App } from "./App";
import { SearchWorkbench } from "./components/SearchWorkbench";
import { ShowcasePage } from "./components/ShowcasePage";
import type { CatalogStatus, SearchResponse } from "./types";

function mockIntersectionObserver() {
  class MockIO {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  Object.defineProperty(window, "IntersectionObserver", {
    writable: true,
    configurable: true,
    value: MockIO,
  });
}

function makeSampleResponse(query: string, totalUs = 84): SearchResponse {
  if (query.trim() === "nomatch") {
    return {
      hits: [],
      explain: {
        parse_us: 4,
        lookup_us: 12,
        scoring_us: 0,
        snippet_us: 0,
        total_us: 16,
        ast: {
          terms: ["nomatch"],
          phrases: [],
          excluded: [],
          ext_filter: null,
          path_filter: null,
        },
        expansions: [],
        active_segments: 1,
        total_docs: 8,
        deleted_docs: 0,
        total_index_bytes: 4096,
        total_postings_bytes: 512,
      },
    };
  }

  return {
    hits: [
      {
        external_id: "kuliah/fisika/termodinamika-bab2.pdf",
        path: "kuliah/fisika/termodinamika-bab2.pdf",
        ext: "pdf",
        page_or_line: 14,
        is_page: true,
        score: 4.215,
        breakdown: {
          bm25_base: 4.437,
          proximity_bonus: 0,
          fuzzy_multiplier: 0.95,
          final_score: 4.215,
        },
        snippet: "Rumus hukum termodinamika kedua menyatakan entropi meningkat.",
        highlights: [{ start: 12, end: 25 }],
      },
      {
        external_id: "projects/quarry/src/auth.rs",
        path: "projects/quarry/src/auth.rs",
        ext: "rs",
        page_or_line: 1,
        is_page: false,
        score: 2.85,
        breakdown: {
          bm25_base: 2.5,
          proximity_bonus: 0.35,
          fuzzy_multiplier: 1.0,
          final_score: 2.85,
        },
        snippet: "pub fn handleUserLogin(token: &str) -> bool",
        highlights: [{ start: 7, end: 22 }],
      },
    ],
    explain: {
      parse_us: totalUs === 0 ? 0 : 8,
      lookup_us: totalUs === 0 ? 0 : 42,
      scoring_us: totalUs === 0 ? 0 : 19,
      snippet_us: totalUs === 0 ? 0 : 15,
      total_us: totalUs,
      ast: {
        terms: [query || "termodnamika"],
        phrases: [],
        excluded: [],
        ext_filter: null,
        path_filter: null,
      },
      expansions: [
        {
          raw_term: "termodnamika",
          matched_term: "termodinamika",
          edit_distance: 1,
          trigram_candidates_checked: 6,
          doc_freq: 1,
        },
      ],
      active_segments: 1,
      total_docs: 8,
      deleted_docs: 0,
      total_index_bytes: 6144,
      total_postings_bytes: 1024,
    },
  };
}

function ensureMockLocalStorage() {
  const store = new Map<string, string>();
  const mockStorage: Storage = {
    get length() {
      return store.size;
    },
    clear() {
      store.clear();
    },
    getItem(key: string) {
      return store.has(key) ? (store.get(key) ?? null) : null;
    },
    key(index: number) {
      return Array.from(store.keys())[index] ?? null;
    },
    removeItem(key: string) {
      store.delete(key);
    },
    setItem(key: string, value: string) {
      store.set(key, String(value));
    },
  };
  Object.defineProperty(window, "localStorage", {
    writable: true,
    configurable: true,
    value: mockStorage,
  });
  Object.defineProperty(globalThis, "localStorage", {
    writable: true,
    configurable: true,
    value: mockStorage,
  });
}

describe("ShowcasePage, App, and SearchWorkbench", () => {
  beforeEach(() => {
    mockIntersectionObserver();
    ensureMockLocalStorage();
    delete document.documentElement.dataset.theme;
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("renders ShowcasePage with zero em-dashes, valid WAI-ARIA listbox/combobox, coarse-tick telemetry, and PDF/binary drop guards", async () => {
    const status: CatalogStatus = {
      generation: 1,
      watched_roots: ["browser://starter-corpus"],
      active_segments: 1,
      live_documents: 8,
      skipped_counts: {},
    };
    const searchFn = vi.fn(async (q: string) => makeSampleResponse(q, 0));
    const getDocFn = vi.fn(async () => "Full extracted PDF chapter content");
    const ingestFn = vi.fn(async (files: { path: string; ext: string; text: string }[]) => files.length);

    const wasmBackend: SearchBackend = {
      mode: "wasm",
      search: searchFn,
      status: async () => status,
      getDocumentText: getDocFn,
      ingestDroppedFiles: ingestFn,
    };

    const toggleTheme = vi.fn();
    const { container } = render(
      <ShowcasePage
        backend={wasmBackend}
        initialStatus={status}
        theme="dark"
        onToggleTheme={toggleTheme}
      />,
    );

    await waitFor(() => {
      expect(screen.getByText("kuliah/fisika/termodinamika-bab2.pdf")).toBeTruthy();
    });

    // Mechanical Pre-Flight checks on rendered DOM
    const visibleText = container.textContent ?? "";
    expect(visibleText.includes("\u2014")).toBe(false);
    expect(visibleText.includes("\u2013")).toBe(false);

    // Coarse <100 us browser clock tick renders honest <0.10 ms instead of 0.00 ms
    expect(document.getElementById("q-latency")?.textContent).toContain("<0.10 ms");

    // WAI-ARIA 1.2: zero nested interactive buttons/links inside role="option", valid aria-activedescendant
    const input = screen.getByLabelText(/Query indexed corpus/i) as HTMLInputElement;
    expect(input.value).toBe("termodnamika");
    expect(input.getAttribute("aria-activedescendant")).toBeTruthy();
    expect(container.querySelectorAll('[role="option"] button, [role="option"] a').length).toBe(0);

    // Image attributes check (CLS protection & alt text)
    const images = Array.from(container.querySelectorAll("img"));
    expect(images.length).toBe(3);
    for (const img of images) {
      expect(img.getAttribute("alt")?.trim().length).toBeGreaterThan(10);
      expect(Number(img.getAttribute("width"))).toBeGreaterThan(0);
      expect(Number(img.getAttribute("height"))).toBeGreaterThan(0);
    }

    // Document preview and Escape cycle
    const inspectButtons = screen.getAllByRole("button", { name: /Preview /i });
    fireEvent.click(inspectButtons[0]);
    await waitFor(() => {
      expect(screen.getByText("Full extracted PDF chapter content")).toBeTruthy();
    });

    fireEvent.keyDown(input, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByText("Full extracted PDF chapter content")).toBeNull();
    });
    expect(input.value).toBe("termodnamika");

    fireEvent.keyDown(input, { key: "Escape" });
    await waitFor(() => {
      expect(input.value).toBe("");
    });

    // Binary, ASCII-header PDF, and valid text file drop filtering
    const fileInput = container.querySelector('input[type="file"]') as HTMLInputElement;
    const validFile = new File(["fn main() {}"], "main.rs", { type: "text/plain" });
    const binaryBytes = new Uint8Array([0x50, 0x4b, 0x00, 0x04]);
    const binaryFile = new File([binaryBytes], "archive.bin", { type: "application/octet-stream" });
    const asciiPdfFile = new File(["%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj"], "paper.pdf", {
      type: "application/pdf",
    });

    fireEvent.change(fileInput, { target: { files: [validFile, binaryFile, asciiPdfFile] } });
    await waitFor(() => {
      expect(ingestFn).toHaveBeenCalledTimes(1);
    });
    expect(ingestFn.mock.calls[0][0]).toEqual([
      { path: "local/main.rs", ext: "rs", text: "fn main() {}" },
    ]);
    expect(screen.getByText(/skipped 1 binary or oversized/i)).toBeTruthy();
    expect(screen.getByText(/skipped 1 PDF\/DOCX archive/i)).toBeTruthy();

    // Theme toggle callback
    fireEvent.click(screen.getByRole("button", { name: /Switch color theme/i }));
    expect(toggleTheme).toHaveBeenCalledTimes(1);
  });

  it("supports Desktop keyboard navigation, Ctrl+Enter reveal, out-of-order async race protection, and error alerts", async () => {
    let docsCount = 0;
    const openHitFn = vi.fn(async () => {});
    const hideFn = vi.fn(async () => {});
    const addFolderFn = vi.fn(async (): Promise<CatalogStatus> => {
      docsCount = 8;
      return {
        generation: 2,
        watched_roots: ["C:\\Notes"],
        active_segments: 1,
        live_documents: 8,
        skipped_counts: { locked: 1 },
      };
    });

    let resolveSlowQuery: ((resp: SearchResponse) => void) | null = null;

    const desktopBackend: SearchBackend = {
      mode: "desktop",
      search: async (q) => {
        if (q === "FAULT_TRIGGER") {
          throw new Error("corrupt segment simulation");
        }
        if (q === "SLOW_STALE") {
          return new Promise<SearchResponse>((resolve) => {
            resolveSlowQuery = resolve;
          });
        }
        if (docsCount === 0) {
          return {
            hits: [],
            explain: {
              parse_us: 1,
              lookup_us: 1,
              scoring_us: 0,
              snippet_us: 0,
              total_us: 2,
              ast: {
                terms: [],
                phrases: [],
                excluded: [],
                ext_filter: null,
                path_filter: null,
              },
              expansions: [],
              active_segments: 0,
              total_docs: 0,
              deleted_docs: 0,
              total_index_bytes: 0,
              total_postings_bytes: 0,
            },
          };
        }
        return makeSampleResponse(q);
      },
      status: async () => ({
        generation: 1,
        watched_roots: docsCount ? ["C:\\Notes"] : [],
        active_segments: docsCount ? 1 : 0,
        live_documents: docsCount,
        skipped_counts: {},
      }),
      addFolder: addFolderFn,
      openHit: openHitFn,
      hideWindow: hideFn,
    };

    render(
      <SearchWorkbench
        backend={desktopBackend}
        initialStatus={{
          generation: 1,
          watched_roots: [],
          active_segments: 0,
          live_documents: 0,
          skipped_counts: {},
        }}
      />,
    );

    await waitFor(() => {
      expect(screen.getByText(/No workspace folders indexed yet/i)).toBeTruthy();
    });

    // Empty query + Escape hides desktop launcher
    fireEvent.keyDown(window, { key: "Escape" });
    expect(hideFn).toHaveBeenCalledTimes(1);

    // Add Folder indexes workspace and populates results
    const addButtons = screen.getAllByRole("button", { name: /Add Folder/i });
    fireEvent.click(addButtons[0]);
    await waitFor(() => {
      expect(screen.getByText("projects/quarry/src/auth.rs")).toBeTruthy();
      expect(screen.getByText("1 skipped")).toBeTruthy();
    });

    // ArrowDown moves selection from index 0 to index 1, Ctrl+Enter reveals in Explorer
    fireEvent.keyDown(window, { key: "ArrowDown" });
    fireEvent.keyDown(window, { key: "Enter", ctrlKey: true });
    await waitFor(() => {
      expect(openHitFn).toHaveBeenCalledWith("projects/quarry/src/auth.rs", true);
    });

    // Out-of-order async race: SLOW_STALE resolves after nomatch and must be discarded
    const input = screen.getByLabelText(/Query indexed corpus/i);
    fireEvent.change(input, { target: { value: "SLOW_STALE" } });
    fireEvent.change(input, { target: { value: "nomatch" } });
    await waitFor(() => {
      expect(screen.getByText(/No matching documents found/i)).toBeTruthy();
    });

    await act(async () => {
      resolveSlowQuery?.(makeSampleResponse("SLOW_STALE"));
    });
    expect(screen.getByText(/No matching documents found/i)).toBeTruthy();

    // Backend fault surfaces inline alert
    fireEvent.change(input, { target: { value: "FAULT_TRIGGER" } });
    await waitFor(() => {
      expect(screen.getByRole("alert").textContent).toContain("corrupt segment simulation");
    });
  });

  it("paints ShowcasePage immediately before Wasm resolves and preserves OS prefers-color-scheme reactivity until user toggles", async () => {
    let mqChangeHandler: ((ev: MediaQueryListEvent) => void) | null = null;
    Object.defineProperty(window, "matchMedia", {
      writable: true,
      configurable: true,
      value: vi.fn().mockImplementation(() => ({
        matches: false,
        media: "(prefers-color-scheme: light)",
        addEventListener: (_ev: string, cb: (ev: MediaQueryListEvent) => void) => {
          mqChangeHandler = cb;
        },
        removeEventListener: () => {},
      })),
    });

    let resolveBackend: ((b: SearchBackend) => void) | null = null;
    vi.spyOn(backendModule, "createBackend").mockImplementation(
      () =>
        new Promise<SearchBackend>((resolve) => {
          resolveBackend = resolve;
        }),
    );

    render(<App />);

    // Above-the-fold Hero renders synchronously before Wasm initializes
    expect(screen.getByText(/Local full-text search in under/i)).toBeTruthy();
    expect(localStorage.getItem("quarry-theme")).toBeNull();
    expect(document.documentElement.dataset.theme).toBe("dark");

    // OS theme switch updates document theme automatically while localStorage is unset
    act(() => {
      mqChangeHandler?.({ matches: true } as MediaQueryListEvent);
    });
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(localStorage.getItem("quarry-theme")).toBeNull();

    // Explicit manual toggle persists user choice to localStorage
    fireEvent.click(screen.getByRole("button", { name: /Switch color theme/i }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(localStorage.getItem("quarry-theme")).toBe("dark");

    // Resolve backend cleanly
    await act(async () => {
      resolveBackend?.({
        mode: "wasm",
        search: async (q) => makeSampleResponse(q),
        status: async () => ({
          generation: 1,
          watched_roots: ["browser://starter-corpus"],
          active_segments: 1,
          live_documents: 8,
          skipped_counts: {},
        }),
      });
    });

    await waitFor(() => {
      expect(screen.getByText("kuliah/fisika/termodinamika-bab2.pdf")).toBeTruthy();
    });
  });
});
