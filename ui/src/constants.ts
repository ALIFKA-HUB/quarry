export type ThemeMode = "dark" | "light";

/**
 * Systemic z-index scale (Section 6.F).
 * Avoids arbitrary z-index values across components.
 */
export const Z_LAYERS = {
  focusItem: "z-10",
  stickyHeader: "z-30",
} as const;

export const REPO_URL = "https://github.com/ALIFKA-HUB/quarry";

export const SAMPLE_QUERIES = [
  "termodnamika",
  '"hukum termodinamika kedua"',
  "handleUserLogin",
  "mmap ext:md",
  "konkurensi -kuantum",
] as const;

export const MAX_DROP_BYTES = 50 * 1024 * 1024;
export const MAX_WASM_SESSION_BYTES = 64 * 1024 * 1024;
export const WASM_INGEST_CHUNK_BYTES = 4 * 1024 * 1024;

/**
 * Measured metrics from BENCHMARK_REPORT.md (10,000-document deterministic suite).
 */
export const VERIFIED_BENCHMARKS = [
  {
    id: "latency",
    metric: "2.80 ms",
    title: "Median p50 Query Latency",
    detail:
      "Reaches 5.37 ms at p95 and 5.60 ms at p99 across ten thousand indexed files, staying well inside the 15.00 ms budget.",
  },
  {
    id: "throughput",
    metric: "5,643 docs/s",
    title: "Parallel Indexing Throughput",
    detail:
      "Extracts, tokenizes, and flushes 10,000 mixed UTF-8 documents (8.22 MiB raw corpus) in 1.77 seconds across worker threads.",
  },
  {
    id: "footprint",
    metric: "10.17 MiB",
    title: "Binary .qseg Index Footprint",
    detail:
      "Packs sorted term dictionaries, Delta-VarInt positional postings, 3-gram tables, and LZ4 snippet blocks into self-contained files.",
  },
  {
    id: "integrity",
    metric: "12-Byte CRC32",
    title: "Crash-Truncation Seal",
    detail:
      "Simulates torn writes during sudden power loss and rejects corrupted segment tails before mounting into the active catalog.",
  },
] as const;

export const QSEG_LAYOUT_BLOCKS = [
  { offset: "0x00", name: "Header", format: "64 B magic + offsets" },
  { offset: "0x40", name: "DocStore", format: "LZ4 compressed blocks" },
  { offset: "sect_1", name: "TermDict", format: "Lexicographic binary array" },
  { offset: "sect_2", name: "Postings", format: "Delta + VarInt positions" },
  { offset: "sect_3", name: "Trigrams", format: "3-byte Jaccard inverted map" },
  { offset: "tail", name: "Footer", format: "12 B length + CRC32 seal" },
] as const;

export function hasPersistedTheme(): boolean {
  try {
    const saved = localStorage.getItem("quarry-theme");
    return saved === "light" || saved === "dark";
  } catch {
    return false;
  }
}

export function getInitialTheme(): ThemeMode {
  if (typeof window !== "undefined") {
    const q = new URLSearchParams(window.location.search).get("theme");
    if (q === "light" || q === "dark") {
      return q;
    }
    try {
      const saved = localStorage.getItem("quarry-theme");
      if (saved === "light" || saved === "dark") {
        return saved;
      }
    } catch {
      // Ignore storage restriction in private/sandboxed contexts
    }
    if (typeof window.matchMedia === "function") {
      return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
    }
  }
  if (typeof document !== "undefined") {
    const attr = document.documentElement.dataset.theme;
    if (attr === "light" || attr === "dark") {
      return attr;
    }
  }
  return "dark";
}

export function syncThemeAttribute(mode: ThemeMode): void {
  if (typeof document !== "undefined") {
    document.documentElement.dataset.theme = mode;
  }
}

export function persistThemeChoice(mode: ThemeMode): void {
  syncThemeAttribute(mode);
  try {
    localStorage.setItem("quarry-theme", mode);
  } catch {
    // Ignore storage restriction in private/sandboxed contexts
  }
}
