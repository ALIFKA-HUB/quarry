"use client";

import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type DragEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  type RefObject,
} from "react";
import { ArrowSquareOut } from "@phosphor-icons/react/dist/csr/ArrowSquareOut";
import { CheckCircle } from "@phosphor-icons/react/dist/csr/CheckCircle";
import { FolderOpen } from "@phosphor-icons/react/dist/csr/FolderOpen";
import { FolderPlus } from "@phosphor-icons/react/dist/csr/FolderPlus";
import { Lightning } from "@phosphor-icons/react/dist/csr/Lightning";
import { MagnifyingGlass } from "@phosphor-icons/react/dist/csr/MagnifyingGlass";
import { Moon } from "@phosphor-icons/react/dist/csr/Moon";
import { SlidersHorizontal } from "@phosphor-icons/react/dist/csr/SlidersHorizontal";
import { Sun } from "@phosphor-icons/react/dist/csr/Sun";
import { UploadSimple } from "@phosphor-icons/react/dist/csr/UploadSimple";
import { WarningCircle } from "@phosphor-icons/react/dist/csr/WarningCircle";
import { X } from "@phosphor-icons/react/dist/csr/X";
import type { SearchBackend } from "../backend";
import {
  MAX_DROP_BYTES,
  MAX_WASM_SESSION_BYTES,
  SAMPLE_QUERIES,
  Z_LAYERS,
  type ThemeMode,
} from "../constants";
import { renderHighlightedSnippet } from "../highlight";
import type { CatalogStatus, SearchResponse } from "../types";
import { FileExtIcon } from "./FileExtIcon";
import { ActiveTabPill } from "./MotionPrimitives";

type MobileTab = "results" | "inspector" | "folders";

const ARCHIVE_OR_BINARY_DOC_EXTS = new Set([
  "pdf",
  "docx",
  "doc",
  "xlsx",
  "pptx",
  "zip",
  "gz",
  "tar",
  "7z",
  "rar",
  "png",
  "jpg",
  "jpeg",
  "webp",
  "gif",
  "exe",
  "dll",
  "wasm",
]);

interface SearchWorkbenchProps {
  backend: SearchBackend | null;
  initialStatus: CatalogStatus | null;
  modeHint?: "desktop" | "wasm";
  bootError?: string | null;
  inputRef?: RefObject<HTMLInputElement | null>;
  theme?: ThemeMode;
  onToggleTheme?: () => void;
}

type FileDropCheck = "ok" | "binary_or_oversized" | "desktop_only_format";

async function classifyBrowserFile(file: File, ext: string): Promise<FileDropCheck> {
  if (file.size === 0 || file.size > MAX_DROP_BYTES) {
    return "binary_or_oversized";
  }
  if (ARCHIVE_OR_BINARY_DOC_EXTS.has(ext)) {
    return ext === "pdf" || ext === "docx" || ext === "doc"
      ? "desktop_only_format"
      : "binary_or_oversized";
  }

  const slice = file.slice(0, 8192);
  const bytes =
    typeof slice.arrayBuffer === "function"
      ? new Uint8Array(await slice.arrayBuffer())
      : new Uint8Array(await new Response(slice).arrayBuffer());

  // Reject %PDF- header even when the first 8 KiB contain no 0x00 bytes
  if (
    bytes.length >= 5 &&
    bytes[0] === 0x25 &&
    bytes[1] === 0x50 &&
    bytes[2] === 0x44 &&
    bytes[3] === 0x46 &&
    bytes[4] === 0x2d
  ) {
    return "desktop_only_format";
  }

  // Reject ZIP/DOCX PK\x03\x04 archive signatures and raw null-byte binaries
  if (
    (bytes.length >= 4 &&
      bytes[0] === 0x50 &&
      bytes[1] === 0x4b &&
      bytes[2] === 0x03 &&
      bytes[3] === 0x04) ||
    bytes.includes(0)
  ) {
    return "binary_or_oversized";
  }

  return "ok";
}

function makeDefaultStatus(isDesktop: boolean): CatalogStatus {
  return {
    generation: 0,
    watched_roots: isDesktop ? [] : ["browser://starter-corpus"],
    active_segments: isDesktop ? 0 : 1,
    live_documents: isDesktop ? 0 : 8,
    skipped_counts: {},
  };
}

export function SearchWorkbench({
  backend,
  initialStatus,
  modeHint,
  bootError,
  inputRef,
  theme,
  onToggleTheme,
}: SearchWorkbenchProps) {
  const internalInputRef = useRef<HTMLInputElement | null>(null);
  const resolvedInputRef = inputRef ?? internalInputRef;
  const workbenchRef = useRef<HTMLDivElement | null>(null);
  const inspectorRef = useRef<HTMLElement | null>(null);
  const filePickerRef = useRef<HTMLInputElement | null>(null);
  const activeRowRef = useRef<HTMLLIElement | null>(null);
  const tabButtonRefs = useRef<Record<MobileTab, HTMLButtonElement | null>>({
    results: null,
    inspector: null,
    folders: null,
  });
  const searchSeqRef = useRef<number>(0);
  const sessionBytesRef = useRef<number>(0);
  const tabGroupId = useId();

  const effectiveMode = backend?.mode ?? modeHint ?? "wasm";
  const isDesktop = effectiveMode === "desktop";

  const [query, setQuery] = useState<string>(isDesktop ? "" : "termodnamika");
  const [status, setStatus] = useState<CatalogStatus>(
    () => initialStatus ?? makeDefaultStatus(isDesktop),
  );
  const statusRef = useRef<CatalogStatus>(status);
  statusRef.current = status;

  const [latest, setLatest] = useState<SearchResponse | null>(null);
  const [selectedIdx, setSelectedIdx] = useState<number>(0);
  const [activeTab, setActiveTab] = useState<MobileTab>("results");
  const [fault, setFault] = useState<string | null>(null);
  const [dropNotice, setDropNotice] = useState<string | null>(null);
  const [dragActive, setDragActive] = useState<boolean>(false);
  const [progressRatio, setProgressRatio] = useState<number | null>(null);
  const [isBusy, setIsBusy] = useState<boolean>(true);
  const [preview, setPreview] = useState<{ title: string; text: string } | null>(null);

  useEffect(() => {
    if (initialStatus) {
      setStatus(initialStatus);
    }
  }, [initialStatus]);

  const runSearch = useCallback(
    async (nextQuery: string) => {
      if (!backend) return;
      const seq = ++searchSeqRef.current;
      setFault(null);
      try {
        const resp = await backend.search(nextQuery, 15);
        if (seq !== searchSeqRef.current) return;
        setLatest(resp);
        setSelectedIdx(0);
        setPreview(null);

        const liveDocs = Math.max(0, resp.explain.total_docs - resp.explain.deleted_docs);
        const curStatus = statusRef.current;
        if (
          liveDocs !== curStatus.live_documents ||
          resp.explain.active_segments !== curStatus.active_segments
        ) {
          void backend
            .status()
            .then((nextStatus) => {
              if (seq === searchSeqRef.current) {
                setStatus(nextStatus);
              }
            })
            .catch(() => {});
        }
      } catch (err) {
        if (seq === searchSeqRef.current) {
          setFault(`Search error: ${String(err)}`);
        }
      } finally {
        if (seq === searchSeqRef.current) {
          setIsBusy(false);
        }
      }
    },
    [backend],
  );

  useEffect(() => {
    if (!backend) {
      setIsBusy(!bootError);
      return;
    }
    const seq = ++searchSeqRef.current;
    const initialQuery = backend.mode === "wasm" ? query : "";
    setIsBusy(true);
    void (async () => {
      try {
        const resp = await backend.search(initialQuery, 15);
        if (seq === searchSeqRef.current) {
          setLatest(resp);
          setSelectedIdx(0);
        }
      } catch (err) {
        if (seq === searchSeqRef.current) {
          setFault(`Search error: ${String(err)}`);
        }
      } finally {
        if (seq === searchSeqRef.current) {
          setIsBusy(false);
        }
      }
    })();

    return () => {
      searchSeqRef.current += 1;
    };
    // Intentionally run once per backend instance mount
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend, bootError]);

  useEffect(() => {
    if (!isDesktop) return;
    resolvedInputRef.current?.focus();
    const handleWindowFocus = () => {
      resolvedInputRef.current?.focus();
    };
    window.addEventListener("focus", handleWindowFocus);
    return () => {
      window.removeEventListener("focus", handleWindowFocus);
    };
  }, [isDesktop, resolvedInputRef]);

  const openHitAtIndex = useCallback(
    async (idx: number, revealInExplorer: boolean) => {
      if (!backend) return;
      const hit = latest?.hits[idx];
      if (!hit) return;
      setFault(null);
      try {
        if (isDesktop && backend.openHit) {
          await backend.openHit(hit.path, revealInExplorer);
          return;
        }
        if (backend.getDocumentText) {
          const fullText = await backend.getDocumentText(hit.external_id);
          setPreview({
            title: hit.path,
            text: fullText || hit.snippet,
          });
          setActiveTab("inspector");
        }
      } catch (err) {
        setFault(`Action failed: ${String(err)}`);
      }
    },
    [backend, isDesktop, latest],
  );

  const handleKeyNavigation = useCallback(
    (
      key: string,
      ctrlKey: boolean,
      target: EventTarget | null,
      preventDefault: () => void,
    ) => {
      const el = target as HTMLElement | null;
      const isActionControl =
        el instanceof HTMLButtonElement ||
        el instanceof HTMLAnchorElement ||
        (el instanceof HTMLElement && el.dataset.dropzone === "true");

      const hitCount = latest?.hits.length ?? 0;

      if (key === "ArrowDown" && hitCount > 0 && !isActionControl) {
        preventDefault();
        setSelectedIdx((prev) => (prev + 1) % hitCount);
        return;
      }
      if (key === "ArrowUp" && hitCount > 0 && !isActionControl) {
        preventDefault();
        setSelectedIdx((prev) => (prev - 1 + hitCount) % hitCount);
        return;
      }
      if (key === "Enter" && !isActionControl && latest?.hits[selectedIdx]) {
        preventDefault();
        void openHitAtIndex(selectedIdx, ctrlKey);
        return;
      }
      if (key === "Escape") {
        if (preview) {
          preventDefault();
          setPreview(null);
        } else if (query.length > 0) {
          preventDefault();
          setQuery("");
          resolvedInputRef.current?.focus();
          void runSearch("");
        } else if (isDesktop && backend?.hideWindow) {
          preventDefault();
          void backend.hideWindow();
        }
      }
    },
    [backend, isDesktop, latest, openHitAtIndex, preview, query, resolvedInputRef, runSearch, selectedIdx],
  );

  useEffect(() => {
    if (!isDesktop) return;
    const onWindowKeyDown = (e: globalThis.KeyboardEvent) => {
      handleKeyNavigation(e.key, e.ctrlKey, e.target, () => e.preventDefault());
    };
    window.addEventListener("keydown", onWindowKeyDown);
    return () => {
      window.removeEventListener("keydown", onWindowKeyDown);
    };
  }, [handleKeyNavigation, isDesktop]);

  useEffect(() => {
    if (typeof activeRowRef.current?.scrollIntoView === "function") {
      activeRowRef.current.scrollIntoView({ block: "nearest" });
    }
  }, [selectedIdx]);

  const handleWorkbenchKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (isDesktop) return;
    handleKeyNavigation(e.key, e.ctrlKey, e.target, () => e.preventDefault());
  };

  const handleTabListKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    const order: MobileTab[] = ["results", "inspector", "folders"];
    const idx = order.indexOf(activeTab);
    let nextIdx = idx;
    if (e.key === "ArrowRight") {
      nextIdx = (idx + 1) % order.length;
    } else if (e.key === "ArrowLeft") {
      nextIdx = (idx - 1 + order.length) % order.length;
    } else if (e.key === "Home") {
      nextIdx = 0;
    } else if (e.key === "End") {
      nextIdx = order.length - 1;
    } else {
      return;
    }
    e.preventDefault();
    const nextTab = order[nextIdx];
    setActiveTab(nextTab);
    tabButtonRefs.current[nextTab]?.focus();
  };

  const handleAddFolder = async () => {
    if (!backend?.addFolder || isBusy) return;
    setFault(null);
    setIsBusy(true);
    setProgressRatio(0.35);
    try {
      const updated = await backend.addFolder();
      if (updated) {
        statusRef.current = updated;
        setStatus(updated);
        setProgressRatio(1);
        await runSearch(query);
      } else {
        setIsBusy(false);
      }
    } catch (err) {
      setFault(`Folder indexing failed: ${String(err)}`);
      setIsBusy(false);
    } finally {
      window.setTimeout(() => setProgressRatio(null), 200);
    }
  };

  const handleIngestFiles = async (files: File[]) => {
    if (!files.length || !backend?.ingestDroppedFiles) return;
    setFault(null);
    setDropNotice(null);
    setIsBusy(true);
    setProgressRatio(0.2);

    const payload: { path: string; ext: string; text: string }[] = [];
    let skippedBinaryCount = 0;
    let skippedDesktopFormatCount = 0;
    let skippedCapCount = 0;

    try {
      for (let i = 0; i < files.length; i += 1) {
        const file = files[i];
        const ext = file.name.includes(".")
          ? (file.name.split(".").pop()?.toLowerCase() ?? "txt")
          : "txt";
        const verdict = await classifyBrowserFile(file, ext);

        if (verdict === "desktop_only_format") {
          skippedDesktopFormatCount += 1;
        } else if (verdict === "binary_or_oversized") {
          skippedBinaryCount += 1;
        } else if (sessionBytesRef.current + file.size > MAX_WASM_SESSION_BYTES) {
          skippedCapCount += 1;
        } else {
          const text = await file.text();
          sessionBytesRef.current += file.size;
          payload.push({ path: `local/${file.name}`, ext, text });
        }
        setProgressRatio(0.2 + 0.6 * ((i + 1) / files.length));
      }

      let added = 0;
      if (payload.length > 0) {
        added = await backend.ingestDroppedFiles(payload);
      }
      const nextStatus = await backend.status();
      statusRef.current = nextStatus;
      setStatus(nextStatus);
      setProgressRatio(1);

      const skipNotes: string[] = [];
      if (skippedBinaryCount > 0) {
        skipNotes.push(`skipped ${skippedBinaryCount} binary or oversized file(s)`);
      }
      if (skippedDesktopFormatCount > 0) {
        skipNotes.push(
          `skipped ${skippedDesktopFormatCount} PDF/DOCX archive(s) (supported in Quarry Desktop)`,
        );
      }
      if (skippedCapCount > 0) {
        skipNotes.push(`skipped ${skippedCapCount} file(s) beyond 64 MiB browser RAM cap`);
      }

      if (skipNotes.length > 0) {
        setDropNotice(`Mounted ${added} file(s) in WebAssembly memory, ${skipNotes.join("; ")}.`);
      } else {
        setDropNotice(`Mounted ${added} file(s) into a new in-memory .qseg segment.`);
      }
      await runSearch(query);
    } catch (err) {
      setFault(`File ingestion error: ${String(err)}`);
      setIsBusy(false);
    } finally {
      window.setTimeout(() => setProgressRatio(null), 220);
    }
  };

  const onDropFiles = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setDragActive(false);
    const list = Array.from(e.dataTransfer?.files ?? []);
    void handleIngestFiles(list);
  };

  const activeError = bootError ? `Engine initialization failed: ${bootError}` : fault;
  const skippedEntries = Object.entries(status.skipped_counts).filter(([, count]) => count > 0);
  const totalSkipped = skippedEntries.reduce((acc, [, count]) => acc + count, 0);
  const liveDocs = latest
    ? Math.max(0, latest.explain.total_docs - latest.explain.deleted_docs)
    : status.live_documents;

  const explain = latest?.explain ?? null;
  const isCoarseZeroTick = Boolean(!isDesktop && explain && explain.total_us === 0);
  const latencyDisplay = !explain
    ? "0.00 ms"
    : isCoarseZeroTick
      ? "<0.10 ms"
      : `${(explain.total_us / 1000).toFixed(2)} ms`;
  const totalUsDisplay = !explain
    ? backend
      ? "Idle"
      : "Loading Wasm..."
    : isCoarseZeroTick
      ? "<100 us (1 tick)"
      : `${explain.total_us} us total`;

  const selectedHit = latest?.hits[selectedIdx] ?? null;
  const activeOptionId =
    latest && latest.hits[selectedIdx] ? `${tabGroupId}-hit-${selectedIdx}` : undefined;
  const resultsPanelId = `${tabGroupId}-panel-results`;
  const sidePanelId = `${tabGroupId}-panel-side`;

  const rawTimingSum = explain
    ? explain.parse_us + explain.lookup_us + explain.scoring_us + explain.snippet_us
    : 0;
  const isSubResolution = rawTimingSum === 0;
  const parsePct = !explain || isSubResolution ? 25 : (explain.parse_us / rawTimingSum) * 100;
  const lookupPct = !explain || isSubResolution ? 25 : (explain.lookup_us / rawTimingSum) * 100;
  const scorePct = !explain || isSubResolution ? 25 : (explain.scoring_us / rawTimingSum) * 100;
  const snipPct = !explain || isSubResolution ? 25 : (explain.snippet_us / rawTimingSum) * 100;

  return (
    <div
      ref={workbenchRef}
      onKeyDown={handleWorkbenchKeyDown}
      className={isDesktop ? "flex min-h-0 flex-1 flex-col gap-2.5" : "flex flex-col gap-3"}
    >
      {/* Instrument Telemetry Strip */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--border-seam)] bg-[var(--bg-chamber)] px-4 py-2.5">
        <div className="flex flex-wrap items-center gap-2.5">
          {isDesktop ? (
            <span className="font-mono text-sm font-semibold tracking-tight text-[var(--fg-primary)]">
              Quarry
            </span>
          ) : (
            <span className="inline-flex items-center gap-1.5 font-mono text-xs font-medium text-[var(--fg-primary)]">
              <Lightning size={14} weight="regular" className="text-[var(--accent-text)]" aria-hidden="true" />
              wasm32-unknown-unknown
            </span>
          )}
          <span aria-hidden="true" className="h-3.5 w-px bg-[var(--border-seam)]" />
          <span className="tabular-nums-mono rounded-md border border-[var(--border-seam)] bg-[var(--bg-canvas)] px-2 py-0.5 text-xs text-[var(--fg-secondary)]">
            {liveDocs} docs
          </span>
          <span className="tabular-nums-mono rounded-md border border-[var(--border-seam)] bg-[var(--bg-canvas)] px-2 py-0.5 text-xs text-[var(--fg-secondary)]">
            {status.active_segments} .qseg
          </span>
          <span className="inline-flex items-center gap-1 rounded-md border border-[var(--accent-border)] bg-[var(--accent-wash)] px-2 py-0.5 font-mono text-xs text-[var(--accent-text)]">
            <CheckCircle size={13} weight="regular" aria-hidden="true" />
            CRC32 Verified
          </span>
          {totalSkipped > 0 && (
            <span className="tabular-nums-mono rounded-md border border-[var(--accent-border)] bg-[var(--accent-wash)] px-2 py-0.5 text-xs text-[var(--accent-text)]">
              {totalSkipped} skipped
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          {isDesktop && onToggleTheme && (
            <button
              type="button"
              onClick={onToggleTheme}
              aria-label="Switch color theme"
              className="q-interactive q-focus-ring inline-flex items-center gap-1.5 rounded-md border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-xs font-medium text-[var(--fg-primary)] hover:bg-[var(--bg-hover)]"
            >
              {theme === "light" ? (
                <Moon size={14} weight="regular" aria-hidden="true" />
              ) : (
                <Sun size={14} weight="regular" aria-hidden="true" />
              )}
              <span>{theme === "light" ? "Dark" : "Light"}</span>
            </button>
          )}
          {isDesktop ? (
            <button
              type="button"
              disabled={!backend?.addFolder || isBusy}
              onClick={() => void handleAddFolder()}
              className="q-interactive q-focus-ring inline-flex items-center gap-1.5 rounded-md border border-transparent bg-[var(--accent)] px-3 py-1.5 text-xs font-medium text-[var(--accent-fg)] disabled:opacity-55"
            >
              <FolderPlus size={15} weight="regular" aria-hidden="true" />
              <span>{isBusy && progressRatio !== null ? "Indexing..." : "Add Folder"}</span>
            </button>
          ) : (
            <span className="font-mono text-xs text-[var(--fg-muted)]">
              Zero network calls · In-browser index
            </span>
          )}
        </div>
      </div>

      {/* Compact Viewport Segmented Tabs (< 1024px) */}
      <div
        role="tablist"
        aria-label="Search workbench views"
        onKeyDown={handleTabListKeyDown}
        className="grid shrink-0 grid-cols-3 gap-1.5 rounded-xl border border-[var(--border-seam)] bg-[var(--bg-chamber)] p-1 lg:hidden"
      >
        {(
          [
            { id: "results", label: "Results", controls: resultsPanelId },
            { id: "inspector", label: "Internals", controls: sidePanelId },
            { id: "folders", label: isDesktop ? "Folders" : "Local Files", controls: sidePanelId },
          ] as const
        ).map((tab) => {
          const selected = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              ref={(el) => {
                tabButtonRefs.current[tab.id] = el;
              }}
              id={`${tabGroupId}-tab-${tab.id}`}
              type="button"
              role="tab"
              tabIndex={selected ? 0 : -1}
              aria-selected={selected}
              aria-controls={tab.controls}
              onClick={() => setActiveTab(tab.id)}
              className="q-interactive q-focus-ring relative rounded-md px-2.5 py-2 font-mono text-xs font-medium whitespace-nowrap text-[var(--fg-primary)]"
            >
              {selected && <ActiveTabPill layoutId={`tab-pill-${tabGroupId}`} />}
              <span className={`relative ${Z_LAYERS.focusItem}`}>{tab.label}</span>
            </button>
          );
        })}
      </div>

      {/* Bounded Dual-Pane Instrument Grid */}
      <div
        className={`grid grid-cols-1 gap-px overflow-hidden rounded-xl border border-[var(--border-seam)] bg-[var(--border-seam)] lg:grid-cols-[minmax(0,1.35fr)_minmax(350px,0.85fr)] ${
          isDesktop ? "min-h-0 flex-1" : "lg:h-[580px]"
        }`}
        style={{ boxShadow: "var(--shadow-panel)" }}
      >
        {/* Left Pane: Command Input + Result Stream */}
        <section
          id={resultsPanelId}
          aria-label="Search results"
          className={`min-h-0 min-w-0 flex-col bg-[var(--bg-chamber)] ${
            activeTab !== "results" ? "hidden lg:flex" : "flex"
          }`}
        >
          {/* Command Input Block (Label ABOVE input, helper & error BELOW input) */}
          <div className="relative flex shrink-0 flex-col gap-2 border-b border-[var(--border-seam)] border-t-2 border-t-[var(--accent)] px-4 py-3">
            <div className="flex items-center justify-between gap-2">
              <label
                htmlFor="q-input"
                className="min-w-0 truncate text-xs font-medium text-[var(--fg-secondary)]"
              >
                Query indexed corpus
              </label>
              <span
                id="q-latency"
                className="tabular-nums-mono shrink-0 rounded-md border border-[var(--border-seam)] bg-[var(--bg-canvas)] px-2 py-0.5 text-xs whitespace-nowrap text-[var(--fg-secondary)]"
              >
                {latencyDisplay} · {liveDocs} docs
              </span>
            </div>

            <div className="flex items-center gap-2.5 rounded-md border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-3 py-2 focus-within:border-[var(--accent)]">
              <MagnifyingGlass
                size={18}
                weight="regular"
                aria-hidden="true"
                className="shrink-0 text-[var(--fg-secondary)]"
              />
              <input
                ref={resolvedInputRef}
                id="q-input"
                type="text"
                role="combobox"
                aria-autocomplete="list"
                aria-expanded={Boolean(latest && latest.hits.length > 0)}
                aria-controls="q-results"
                aria-activedescendant={activeOptionId}
                aria-describedby="q-input-helper"
                value={query}
                onChange={(e) => {
                  const next = e.target.value;
                  setQuery(next);
                  void runSearch(next);
                }}
                placeholder='Search terms, "exact phrase", ext:rs, path:notes, -exclude'
                className="min-w-0 flex-1 bg-transparent text-base font-medium leading-snug tracking-tight text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] focus:outline-none"
              />
              {query.length > 0 && (
                <button
                  type="button"
                  aria-label="Clear search query"
                  onClick={() => {
                    setQuery("");
                    resolvedInputRef.current?.focus();
                    void runSearch("");
                  }}
                  className="q-interactive q-focus-ring inline-flex h-6 w-6 items-center justify-center rounded-md text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]"
                >
                  <X size={14} weight="regular" aria-hidden="true" />
                </button>
              )}
            </div>

            <p id="q-input-helper" className="text-xs text-[var(--fg-muted)]">
              Operators: quotes for exact order, ext: for format, path: for directory, hyphen to exclude.
            </p>

            {activeError && (
              <div
                id="q-fault"
                role="alert"
                className="flex items-start gap-2 rounded-md border px-3 py-2 font-mono text-xs"
                style={{
                  backgroundColor: "var(--fault-bg)",
                  borderColor: "var(--fault-border)",
                  color: "var(--fault-text)",
                }}
              >
                <WarningCircle size={15} weight="regular" aria-hidden="true" className="mt-0.5 shrink-0" />
                <span>{activeError}</span>
              </div>
            )}

            {/* Determinate Linear Progress Bar (transform scaleX & opacity only) */}
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-x-0 bottom-0 h-0.5 overflow-hidden"
            >
              <div
                className="h-full w-full origin-left bg-[var(--accent)]"
                style={{
                  opacity: progressRatio === null ? 0 : 1,
                  transform: `scaleX(${progressRatio === null ? 0 : Math.max(0.06, Math.min(1, progressRatio))})`,
                  transition: "transform 120ms cubic-bezier(0.22, 1, 0.36, 1), opacity 120ms ease",
                }}
              />
            </div>
          </div>

          {/* Starter Query Chips (WebAssembly Mode) */}
          {!isDesktop && (
            <div className="flex shrink-0 flex-wrap items-center gap-1.5 border-b border-[var(--border-seam)] px-4 py-2">
              <span className="mr-1 font-mono text-xs text-[var(--fg-muted)]">Presets:</span>
              {SAMPLE_QUERIES.map((sample) => {
                const active = query === sample;
                return (
                  <button
                    key={sample}
                    type="button"
                    disabled={!backend}
                    onClick={() => {
                      setQuery(sample);
                      resolvedInputRef.current?.focus();
                      void runSearch(sample);
                    }}
                    className={`q-interactive q-focus-ring rounded-md border px-2.5 py-1 font-mono text-xs disabled:opacity-50 ${
                      active
                        ? "border-[var(--accent)] bg-[var(--accent-tint)] text-[var(--accent-text)]"
                        : "border-[var(--border-seam)] bg-[var(--bg-canvas)] text-[var(--fg-secondary)] hover:border-[var(--accent-border)] hover:text-[var(--fg-primary)]"
                    }`}
                  >
                    {sample}
                  </button>
                );
              })}
            </div>
          )}

          {/* Result List / Skeletal Loader / Empty State (Strict WAI-ARIA Listbox separation) */}
          {isBusy && !latest ? (
            <>
              <ul id="q-results" role="listbox" aria-label="Matched documents" hidden />
              <div
                aria-busy="true"
                aria-label="Loading search results"
                className="q-scroll min-h-0 flex-1 overflow-y-auto"
              >
                {[0, 1, 2, 3].map((slot) => (
                  <div
                    key={slot}
                    aria-hidden="true"
                    className="q-skeleton-pulse border-b border-[var(--border-seam)] px-4 py-3.5"
                  >
                    <div className="mb-2 flex items-center justify-between gap-4">
                      <div className="h-3.5 w-48 rounded-md bg-[var(--bg-elevated)]" />
                      <div className="h-3 w-20 rounded-md bg-[var(--bg-elevated)]" />
                    </div>
                    <div className="h-3 w-full max-w-[52ch] rounded-md bg-[var(--bg-elevated)]" />
                  </div>
                ))}
              </div>
            </>
          ) : !latest || latest.hits.length === 0 ? (
            <>
              <ul id="q-results" role="listbox" aria-label="Matched documents" hidden />
              <div className="q-scroll flex min-h-0 flex-1 flex-col items-start justify-center gap-3 overflow-y-auto px-5 py-8">
                <div className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-[var(--border-seam)] bg-[var(--bg-canvas)] text-[var(--fg-secondary)]">
                  {isDesktop && status.live_documents === 0 ? (
                    <FolderOpen size={18} weight="regular" aria-hidden="true" />
                  ) : (
                    <MagnifyingGlass size={18} weight="regular" aria-hidden="true" />
                  )}
                </div>
                <div className="max-w-[54ch] space-y-1">
                  <p className="text-sm font-medium text-[var(--fg-primary)]">
                    {query.trim() === ""
                      ? status.live_documents === 0
                        ? "No workspace folders indexed yet"
                        : `Catalog ready across ${status.live_documents} indexed documents`
                      : "No matching documents found"}
                  </p>
                  <p className="text-xs leading-relaxed text-[var(--fg-secondary)]">
                    {query.trim() === ""
                      ? status.live_documents === 0
                        ? "Add a local folder containing source code, Markdown, PDF, or Word documents to build your first .qseg segment."
                        : "Enter a keyword, phrase, or extension filter above to inspect ranked snippets and BM25 telemetry."
                      : "Check excluded terms or path filters. Quarry automatically tolerates up to two character edits on words of seven or more letters."}
                  </p>
                </div>
                {isDesktop && status.live_documents === 0 && backend?.addFolder && (
                  <button
                    type="button"
                    onClick={() => void handleAddFolder()}
                    className="q-interactive q-focus-ring inline-flex items-center gap-1.5 rounded-md border border-transparent bg-[var(--accent)] px-3 py-1.5 text-xs font-medium text-[var(--accent-fg)]"
                  >
                    <FolderPlus size={15} weight="regular" aria-hidden="true" />
                    <span>Add Folder</span>
                  </button>
                )}
              </div>
            </>
          ) : (
            <ul
              id="q-results"
              role="listbox"
              aria-label="Matched documents"
              className={`q-scroll min-h-0 flex-1 overflow-y-auto ${
                !isDesktop ? "max-h-[420px] lg:max-h-none" : ""
              }`}
            >
              {latest.hits.map((hit, idx) => {
                const isSelected = idx === selectedIdx;
                const loc = hit.is_page ? `p.${hit.page_or_line}` : `L${hit.page_or_line}`;
                return (
                  <li
                    key={`${hit.external_id}-${hit.page_or_line}-${idx}`}
                    id={`${tabGroupId}-hit-${idx}`}
                    ref={isSelected ? activeRowRef : null}
                    role="option"
                    aria-selected={isSelected}
                    onClick={() => setSelectedIdx(idx)}
                    onDoubleClick={() => void openHitAtIndex(idx, false)}
                    className={`cursor-pointer border-b border-[var(--border-seam)] border-l-2 px-4 py-3 ${
                      isSelected
                        ? "border-l-[var(--accent)] bg-[var(--bg-hover)]"
                        : "border-l-transparent hover:bg-[var(--bg-hover)]"
                    }`}
                  >
                    <div className="mb-1 flex items-center justify-between gap-3">
                      <div className="flex min-w-0 items-center gap-2">
                        <FileExtIcon ext={hit.ext} />
                        <span className="shrink-0 rounded-md border border-[var(--border-seam)] bg-[var(--bg-canvas)] px-1.5 py-0.5 font-mono text-[11px] font-medium text-[var(--fg-secondary)]">
                          {hit.ext.toUpperCase()}
                        </span>
                        <span
                          title={hit.path}
                          className="truncate font-mono text-xs font-medium text-[var(--fg-primary)]"
                        >
                          {hit.path}
                        </span>
                      </div>
                      <span className="tabular-nums-mono shrink-0 text-xs text-[var(--fg-secondary)]">
                        {loc} · {hit.score.toFixed(2)}
                      </span>
                    </div>
                    <div
                      className="line-clamp-2 max-w-[65ch] text-[13px] leading-relaxed text-[var(--fg-secondary)]"
                      dangerouslySetInnerHTML={{
                        __html: renderHighlightedSnippet(hit.snippet, hit.highlights),
                      }}
                    />
                  </li>
                );
              })}
            </ul>
          )}

          {/* Keyboard Hints & Selected Hit Action Bar (Outside role="listbox" for strict WAI-ARIA validity) */}
          <footer className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-[var(--border-seam)] px-4 py-2 text-xs text-[var(--fg-muted)]">
            <div className="flex flex-wrap items-center gap-x-3.5 gap-y-1">
              <span className="inline-flex items-center gap-1.5">
                <kbd className="rounded-md border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--fg-secondary)]">
                  Up/Down
                </kbd>
                <span>Select</span>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <kbd className="rounded-md border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--fg-secondary)]">
                  Enter
                </kbd>
                <span>{isDesktop ? "Open" : "Preview"}</span>
              </span>
              {isDesktop && (
                <span className="inline-flex items-center gap-1.5">
                  <kbd className="rounded-md border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--fg-secondary)]">
                    Ctrl+Enter
                  </kbd>
                  <span>Reveal</span>
                </span>
              )}
              <span className="inline-flex items-center gap-1.5">
                <kbd className="rounded-md border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--fg-secondary)]">
                  Esc
                </kbd>
                <span>{isDesktop ? "Clear / hide" : "Clear"}</span>
              </span>
            </div>

            {selectedHit && (
              <div className="flex items-center gap-1.5">
                {isDesktop && backend?.openHit && (
                  <button
                    type="button"
                    onClick={() => void openHitAtIndex(selectedIdx, true)}
                    aria-label={`Reveal ${selectedHit.path} in Explorer`}
                    className="q-interactive q-focus-ring inline-flex items-center gap-1 rounded-md border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2 py-1 font-mono text-[11px] font-medium text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
                  >
                    <FolderOpen size={12} weight="regular" aria-hidden="true" />
                    <span>Reveal</span>
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void openHitAtIndex(selectedIdx, false)}
                  aria-label={`${isDesktop ? "Open" : "Preview"} ${selectedHit.path}`}
                  className="q-interactive q-focus-ring inline-flex items-center gap-1 rounded-md border border-[var(--accent-border)] bg-[var(--accent-wash)] px-2.5 py-1 font-mono text-[11px] font-medium text-[var(--accent-text)] hover:bg-[var(--accent-tint)]"
                >
                  <span>{isDesktop ? "Open File" : "Preview Text"}</span>
                  <ArrowSquareOut size={12} weight="regular" aria-hidden="true" />
                </button>
              </div>
            )}
          </footer>
        </section>

        {/* Right Pane: Under the Hood Index Visualizer & Corpus Controls */}
        <aside
          ref={inspectorRef}
          id={sidePanelId}
          aria-label="Engine internals and segment telemetry"
          className={`q-scroll min-h-0 min-w-0 flex-col overflow-y-auto bg-[var(--bg-chamber)] ${
            activeTab === "results" ? "hidden lg:flex" : "flex"
          }`}
        >
          {/* Internals Group */}
          <div
            id="q-inspector"
            className={`flex flex-col ${
              activeTab === "folders" ? "hidden lg:flex" : "flex"
            }`}
          >
            {/* 1. Pipeline Stage Timings (Flat hairline-divided strip, no nested card soup) */}
            <div className="border-b border-[var(--border-seam)] px-4 py-3.5">
              <div className="mb-2.5 flex items-center justify-between gap-2">
                <span className="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--fg-primary)]">
                  <SlidersHorizontal size={14} weight="regular" className="text-[var(--accent-text)]" aria-hidden="true" />
                  Pipeline Stage Telemetry
                </span>
                <span className="tabular-nums-mono text-xs text-[var(--fg-muted)]">
                  {totalUsDisplay}
                </span>
              </div>

              {/* Proportional stage strip without filled track */}
              <div
                aria-hidden="true"
                className="mb-3 flex h-1.5 w-full gap-1"
                style={{ opacity: isSubResolution ? 0.55 : 1 }}
              >
                <div
                  className="rounded-md"
                  style={{ width: `${parsePct.toFixed(1)}%`, backgroundColor: "var(--seg-3)" }}
                />
                <div
                  className="rounded-md"
                  style={{ width: `${lookupPct.toFixed(1)}%`, backgroundColor: "var(--seg-1)" }}
                />
                <div
                  className="rounded-md"
                  style={{ width: `${scorePct.toFixed(1)}%`, backgroundColor: "var(--seg-2)" }}
                />
                <div
                  className="rounded-md"
                  style={{ width: `${snipPct.toFixed(1)}%`, backgroundColor: "var(--seg-4)" }}
                />
              </div>

              <div className="grid grid-cols-4 divide-x divide-[var(--border-seam)] border-t border-[var(--border-seam)] pt-2.5">
                {(
                  [
                    { label: "Parse", val: explain?.parse_us ?? 0 },
                    { label: "Lookup", val: explain?.lookup_us ?? 0 },
                    { label: "BM25", val: explain?.scoring_us ?? 0 },
                    { label: "Snippet", val: explain?.snippet_us ?? 0 },
                  ] as const
                ).map((stage, idx) => (
                  <div key={stage.label} className={idx === 0 ? "pr-2" : "px-2"}>
                    <div className="text-[11px] text-[var(--fg-muted)]">{stage.label}</div>
                    <div className="tabular-nums-mono mt-0.5 text-xs font-medium text-[var(--fg-primary)]">
                      {isCoarseZeroTick ? "<100 us" : `${stage.val} us`}
                    </div>
                  </div>
                ))}
              </div>
            </div>

            {/* 2. Query AST & Trigram Fuzzy Expansion */}
            <div className="border-b border-[var(--border-seam)] px-4 py-3.5">
              <div className="mb-2 text-xs font-medium text-[var(--fg-primary)]">
                Tokenizer &amp; Trigram Fuzzy Expansion
              </div>

              {explain &&
                (explain.ast.ext_filter ||
                  explain.ast.path_filter ||
                  explain.ast.phrases.length > 0 ||
                  explain.ast.excluded.length > 0) && (
                  <div className="mb-2.5 flex flex-wrap gap-1.5">
                    {explain.ast.ext_filter && (
                      <span className="rounded-md border border-[var(--accent-border)] bg-[var(--accent-wash)] px-2 py-0.5 font-mono text-[11px] text-[var(--accent-text)]">
                        ext:{explain.ast.ext_filter}
                      </span>
                    )}
                    {explain.ast.path_filter && (
                      <span className="rounded-md border border-[var(--accent-border)] bg-[var(--accent-wash)] px-2 py-0.5 font-mono text-[11px] text-[var(--accent-text)]">
                        path:{explain.ast.path_filter}
                      </span>
                    )}
                    {explain.ast.phrases.map((ph, i) => (
                      <span
                        key={`ph-${i}`}
                        className="rounded-md border border-[var(--accent-border)] bg-[var(--accent-wash)] px-2 py-0.5 font-mono text-[11px] text-[var(--accent-text)]"
                      >
                        &quot;{ph.join(" ")}&quot;
                      </span>
                    ))}
                    {explain.ast.excluded.map((exTerm) => (
                      <span
                        key={`ex-${exTerm}`}
                        className="rounded-md border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2 py-0.5 font-mono text-[11px] text-[var(--fg-secondary)]"
                      >
                        -{exTerm}
                      </span>
                    ))}
                  </div>
                )}

              {!explain || explain.expansions.length === 0 ? (
                <p className="font-mono text-xs text-[var(--fg-muted)]">
                  No active query tokens. Filter-only queries rank matching documents by recency.
                </p>
              ) : (
                <div className="divide-y divide-[var(--border-seam)] border-t border-[var(--border-seam)]">
                  {explain.expansions.map((exp, idx) => (
                    <div
                      key={`${exp.raw_term}-${exp.matched_term}-${idx}`}
                      className="flex flex-wrap items-center justify-between gap-2 py-1.5 font-mono text-xs"
                    >
                      <div className="min-w-0 truncate">
                        <span className="text-[var(--fg-secondary)]">{exp.raw_term}</span>
                        <span className="mx-1.5 text-[var(--fg-muted)]">-&gt;</span>
                        <span className="font-medium text-[var(--accent-text)]">
                          {exp.matched_term}
                        </span>
                      </div>
                      <div className="tabular-nums-mono flex shrink-0 items-center gap-2.5 text-[11px] text-[var(--fg-muted)]">
                        <span>d={exp.edit_distance}</span>
                        <span>3g={exp.trigram_candidates_checked}</span>
                        <span>df={exp.doc_freq}</span>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>

            {/* 3. Selected Hit BM25 Decomposition */}
            <div className="border-b border-[var(--border-seam)] px-4 py-3.5">
              <div className="mb-2 flex items-center justify-between gap-2">
                <span className="text-xs font-medium text-[var(--fg-primary)]">
                  BM25 Ranking &amp; Segment Health
                </span>
                {explain && (
                  <span className="tabular-nums-mono text-[11px] text-[var(--fg-muted)]">
                    {(explain.total_index_bytes / 1024).toFixed(1)} KiB index
                  </span>
                )}
              </div>

              {selectedHit ? (
                <dl className="grid grid-cols-2 gap-x-4 gap-y-2 border-t border-[var(--border-seam)] pt-2.5">
                  <div>
                    <dt className="text-[11px] text-[var(--fg-muted)]">BM25 Base</dt>
                    <dd className="tabular-nums-mono mt-0.5 text-xs font-medium text-[var(--fg-primary)]">
                      {selectedHit.breakdown.bm25_base.toFixed(3)}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-[11px] text-[var(--fg-muted)]">Proximity Boost</dt>
                    <dd className="tabular-nums-mono mt-0.5 text-xs font-medium text-[var(--fg-primary)]">
                      +{selectedHit.breakdown.proximity_bonus.toFixed(3)}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-[11px] text-[var(--fg-muted)]">Fuzzy Multiplier</dt>
                    <dd className="tabular-nums-mono mt-0.5 text-xs font-medium text-[var(--fg-primary)]">
                      x{selectedHit.breakdown.fuzzy_multiplier.toFixed(2)}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-[11px] text-[var(--accent-text)]">Final Score</dt>
                    <dd className="tabular-nums-mono mt-0.5 text-xs font-semibold text-[var(--accent-text)]">
                      {selectedHit.breakdown.final_score.toFixed(3)}
                    </dd>
                  </div>
                </dl>
              ) : (
                <p className="font-mono text-xs text-[var(--fg-muted)]">
                  Select a matched document to inspect its Okapi BM25 and positional proximity formula.
                </p>
              )}

              {explain && (
                <div className="tabular-nums-mono mt-2.5 border-t border-[var(--border-seam)] pt-2 text-[11px] text-[var(--fg-muted)]">
                  Postings {(explain.total_postings_bytes / 1024).toFixed(1)} KiB across{" "}
                  {explain.active_segments} immutable .qseg file(s)
                  {explain.deleted_docs > 0 ? ` (${explain.deleted_docs} tombstoned)` : ""}.
                </div>
              )}
            </div>

            {/* 4. Document Reader Drawer */}
            {preview && (
              <div className="border-b border-[var(--border-seam)] px-4 py-3.5">
                <div className="mb-2 flex items-center justify-between gap-2">
                  <span
                    title={preview.title}
                    className="truncate font-mono text-xs font-medium text-[var(--fg-primary)]"
                  >
                    {preview.title}
                  </span>
                  <button
                    type="button"
                    onClick={() => setPreview(null)}
                    className="q-interactive q-focus-ring inline-flex items-center gap-1 rounded-md border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2 py-0.5 text-xs text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
                  >
                    <X size={12} weight="regular" aria-hidden="true" />
                    <span>Close</span>
                  </button>
                </div>
                <pre className="q-scroll max-h-44 overflow-y-auto rounded-md border border-[var(--border-seam)] bg-[var(--bg-canvas)] p-3 font-mono text-xs leading-relaxed whitespace-pre-wrap text-[var(--fg-primary)]">
                  {preview.text}
                </pre>
              </div>
            )}
          </div>

          {/* Corpus / Watched Folders Group */}
          <div
            className={`flex flex-1 flex-col px-4 py-3.5 ${
              activeTab === "inspector" ? "hidden lg:flex" : "flex"
            }`}
          >
            <div className="mb-2 text-xs font-medium text-[var(--fg-primary)]">
              {isDesktop ? "Watched Workspace Folders" : "Mounted Browser Corpus"}
            </div>

            {status.watched_roots.length > 0 ? (
              <ul className="mb-3 divide-y divide-[var(--border-seam)] border-y border-[var(--border-seam)]">
                {status.watched_roots.map((rootPath) => (
                  <li
                    key={rootPath}
                    title={rootPath}
                    className="truncate py-1.5 font-mono text-xs text-[var(--fg-secondary)]"
                  >
                    {rootPath}
                  </li>
                ))}
              </ul>
            ) : (
              <p className="mb-3 text-xs text-[var(--fg-muted)]">
                No folders watched yet. Use Add Folder above to index local files.
              </p>
            )}

            {skippedEntries.length > 0 && (
              <p className="mb-3 font-mono text-xs text-[var(--accent-text)]">
                Skipped: {skippedEntries.map(([reason, n]) => `${reason}=${n}`).join(", ")}
              </p>
            )}

            {!isDesktop && (
              <div
                role="button"
                tabIndex={0}
                data-dropzone="true"
                aria-disabled={!backend?.ingestDroppedFiles}
                onClick={() => {
                  if (backend?.ingestDroppedFiles) filePickerRef.current?.click();
                }}
                onKeyDown={(e) => {
                  if ((e.key === "Enter" || e.key === " ") && backend?.ingestDroppedFiles) {
                    e.preventDefault();
                    filePickerRef.current?.click();
                  }
                }}
                onDragOver={(e) => {
                  e.preventDefault();
                  setDragActive(true);
                }}
                onDragLeave={() => setDragActive(false)}
                onDrop={onDropFiles}
                className={`q-interactive q-focus-ring mt-auto flex cursor-pointer flex-col items-center justify-center gap-1.5 rounded-md border border-dashed px-3 py-3.5 text-center ${
                  dragActive
                    ? "border-[var(--accent)] bg-[var(--accent-wash)] text-[var(--accent-text)]"
                    : "border-[var(--border-strong)] bg-[var(--bg-canvas)] text-[var(--fg-secondary)] hover:border-[var(--accent-border)]"
                }`}
              >
                <UploadSimple size={18} weight="regular" aria-hidden="true" className="text-[var(--accent-text)]" />
                <span className="text-xs font-medium text-[var(--fg-primary)]">
                  Drop or select local text and code files
                </span>
                <span className="font-mono text-[11px] text-[var(--fg-muted)]">
                  Indexed in WebAssembly RAM (0 bytes sent over network)
                </span>
                <input
                  ref={filePickerRef}
                  type="file"
                  multiple
                  hidden
                  onChange={(e) => {
                    const picked = Array.from(e.target.files ?? []);
                    void handleIngestFiles(picked);
                    e.target.value = "";
                  }}
                />
                {dropNotice && (
                  <p className="mt-1 font-mono text-[11px] text-[var(--accent-text)]">
                    {dropNotice}
                  </p>
                )}
              </div>
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}
