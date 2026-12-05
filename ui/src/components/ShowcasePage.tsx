"use client";

import { useRef } from "react";
import { ArrowDown } from "@phosphor-icons/react/dist/csr/ArrowDown";
import { ArrowUpRight } from "@phosphor-icons/react/dist/csr/ArrowUpRight";
import { Cpu } from "@phosphor-icons/react/dist/csr/Cpu";
import { FileArchive } from "@phosphor-icons/react/dist/csr/FileArchive";
import { HardDrive } from "@phosphor-icons/react/dist/csr/HardDrive";
import { Keyboard } from "@phosphor-icons/react/dist/csr/Keyboard";
import { Moon } from "@phosphor-icons/react/dist/csr/Moon";
import { SlidersHorizontal } from "@phosphor-icons/react/dist/csr/SlidersHorizontal";
import { Sun } from "@phosphor-icons/react/dist/csr/Sun";
import { TerminalWindow } from "@phosphor-icons/react/dist/csr/TerminalWindow";
import heroInstrumentImg from "../assets/hero-instrument.jpg";
import segmentStrataImg from "../assets/segment-strata.jpg";
import workstationDeskImg from "../assets/workstation-desk.jpg";
import type { SearchBackend } from "../backend";
import {
  QSEG_LAYOUT_BLOCKS,
  REPO_URL,
  VERIFIED_BENCHMARKS,
  Z_LAYERS,
  type ThemeMode,
} from "../constants";
import type { CatalogStatus } from "../types";
import { HeroEntrance, SectionReveal } from "./MotionPrimitives";
import { SearchWorkbench } from "./SearchWorkbench";

interface ShowcasePageProps {
  backend: SearchBackend | null;
  initialStatus: CatalogStatus | null;
  bootError?: string | null;
  theme: ThemeMode;
  onToggleTheme: () => void;
}

export function ShowcasePage({
  backend,
  initialStatus,
  bootError,
  theme,
  onToggleTheme,
}: ShowcasePageProps) {
  const workbenchInputRef = useRef<HTMLInputElement | null>(null);

  const jumpToWorkbench = () => {
    const section = document.getElementById("workbench");
    section?.scrollIntoView({ behavior: "smooth", block: "start" });
    window.setTimeout(() => {
      workbenchInputRef.current?.focus({ preventScroll: true });
    }, 320);
  };

  return (
    <div className="min-h-[100dvh] bg-[var(--bg-canvas)] text-[var(--fg-primary)]">
      {/* Top Navigation (Single line on desktop, height 64px <= 80px cap) */}
      <header
        className={`sticky top-0 ${Z_LAYERS.stickyHeader} h-16 border-b border-[var(--border-seam)] bg-[var(--bg-canvas)]/92 backdrop-blur-md`}
      >
        <div className="mx-auto flex h-full max-w-7xl items-center justify-between gap-4 px-4 sm:px-6 lg:px-8">
          <a
            href="#"
            className="q-focus-ring inline-flex items-center gap-2.5 rounded-md py-1 text-sm font-semibold tracking-tight text-[var(--fg-primary)]"
          >
            <span
              aria-hidden="true"
              className="inline-block h-3.5 w-3.5 rounded-md border border-[var(--accent)] bg-[var(--accent-tint)]"
            />
            <span className="font-mono">Quarry</span>
          </a>

          <nav aria-label="Primary sections" className="hidden items-center gap-6 md:flex">
            <a
              href="#workbench"
              className="q-focus-ring rounded-md text-sm text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
            >
              Workbench
            </a>
            <a
              href="#architecture"
              className="q-focus-ring rounded-md text-sm text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
            >
              Architecture
            </a>
            <a
              href="#benchmarks"
              className="q-focus-ring rounded-md text-sm text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
            >
              Benchmarks
            </a>
            <a
              href="#desktop"
              className="q-focus-ring rounded-md text-sm text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
            >
              Desktop
            </a>
          </nav>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onToggleTheme}
              aria-label="Switch color theme"
              className="q-interactive q-focus-ring inline-flex items-center gap-1.5 rounded-md border border-[var(--border-strong)] bg-[var(--bg-chamber)] px-2.5 py-1.5 text-xs font-medium text-[var(--fg-primary)] hover:bg-[var(--bg-hover)]"
            >
              {theme === "light" ? (
                <Moon size={15} weight="regular" aria-hidden="true" />
              ) : (
                <Sun size={15} weight="regular" aria-hidden="true" />
              )}
              <span>{theme === "light" ? "Dark" : "Light"}</span>
            </button>

            <a
              href={REPO_URL}
              target="_blank"
              rel="noreferrer"
              className="q-interactive q-focus-ring inline-flex items-center gap-1.5 rounded-md border border-[var(--border-strong)] bg-[var(--bg-chamber)] px-3 py-1.5 text-xs font-medium whitespace-nowrap text-[var(--fg-primary)] hover:bg-[var(--bg-hover)]"
            >
              <span>Source Code</span>
              <ArrowUpRight size={14} weight="regular" aria-hidden="true" />
            </a>
          </div>
        </div>
      </header>

      <main>
        {/* Section 1: Asymmetric Split Hero (Fits 1366x768 initial viewport, pt <= pt-24, 4 text elements) */}
        <section className="mx-auto max-w-7xl px-4 pt-10 pb-14 sm:px-6 lg:px-8 lg:pt-16 lg:pb-20">
          <div className="grid w-full grid-cols-1 items-center gap-8 lg:grid-cols-12 lg:gap-12">
            <div className="flex flex-col items-start gap-5 lg:col-span-7">
              <HeroEntrance step={0}>
                <p className="font-mono text-[11px] font-medium uppercase tracking-[0.16em] text-[var(--accent-text)]">
                  Rust + WebAssembly Search Engine
                </p>
              </HeroEntrance>

              <HeroEntrance step={1}>
                <h1 className="max-w-[16ch] text-4xl font-semibold tracking-tighter text-[var(--fg-primary)] sm:text-5xl lg:text-[3.4rem] lg:leading-[1.06]">
                  Local full-text search in under{" "}
                  <span className="inline-block pb-1 italic leading-[1.12] text-[var(--accent-text)]">
                    six milliseconds.
                  </span>
                </h1>
              </HeroEntrance>

              <HeroEntrance step={2}>
                <p className="max-w-[54ch] text-base leading-relaxed text-[var(--fg-secondary)]">
                  Pure-Rust positional inverted index with binary .qseg segments, trigram typo
                  recovery, and BM25 ranking for Windows and WebAssembly.
                </p>
              </HeroEntrance>

              <HeroEntrance step={3}>
                <div className="flex flex-wrap items-center gap-3 pt-1">
                  <button
                    type="button"
                    onClick={jumpToWorkbench}
                    className="q-interactive q-focus-ring inline-flex items-center gap-2 rounded-md border border-transparent bg-[var(--accent)] px-4 py-2.5 text-sm font-medium whitespace-nowrap text-[var(--accent-fg)]"
                  >
                    <span>Open Workbench</span>
                    <ArrowDown size={15} weight="regular" aria-hidden="true" />
                  </button>

                  <a
                    href={REPO_URL}
                    target="_blank"
                    rel="noreferrer"
                    className="q-interactive q-focus-ring inline-flex items-center gap-1.5 rounded-md border border-[var(--border-strong)] bg-[var(--bg-chamber)] px-4 py-2.5 text-sm font-medium whitespace-nowrap text-[var(--fg-primary)] hover:bg-[var(--bg-hover)]"
                  >
                    <span>Source Code</span>
                    <ArrowUpRight size={15} weight="regular" aria-hidden="true" />
                  </a>
                </div>
              </HeroEntrance>
            </div>

            <div className="w-full lg:col-span-5">
              <HeroEntrance step={2}>
                <div
                  className="overflow-hidden rounded-xl border border-[var(--border-seam)] bg-[var(--bg-chamber)]"
                  style={{ boxShadow: "var(--shadow-panel)" }}
                >
                  <img
                    src={heroInstrumentImg}
                    alt="Quarried obsidian stone aligned beside a precision-machined charcoal aluminum optical index block"
                    width={1280}
                    height={960}
                    fetchPriority="high"
                    className="aspect-[4/3] h-auto w-full object-cover"
                  />
                </div>
              </HeroEntrance>
            </div>
          </div>
        </section>

        {/* Section 2: Interactive WebAssembly Workbench (Layout Family #2) */}
        <section
          id="workbench"
          className="scroll-mt-20 border-t border-[var(--border-seam)] py-16 lg:py-20"
        >
          <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
            <SectionReveal className="mb-8 max-w-[62ch] space-y-2.5">
              <h2 className="text-2xl font-semibold tracking-tight text-[var(--fg-primary)] sm:text-3xl">
                Inspect every query in microseconds.
              </h2>
              <p className="text-base leading-relaxed text-[var(--fg-secondary)]">
                Compiled from quarry-core to wasm32-unknown-unknown. Test typo recovery, inspect
                BM25 math, or drop local files directly into browser memory.
              </p>
            </SectionReveal>

            <SectionReveal delay={0.05}>
              <SearchWorkbench
                backend={backend}
                initialStatus={initialStatus}
                modeHint="wasm"
                bootError={bootError}
                inputRef={workbenchInputRef}
              />
            </SectionReveal>
          </div>
        </section>

        {/* Section 3: 5-Cell Asymmetric Architecture Bento (Layout Family #3) */}
        <section
          id="architecture"
          className="scroll-mt-20 border-t border-[var(--border-seam)] py-16 lg:py-20"
        >
          <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
            <SectionReveal className="mb-10 max-w-[62ch] space-y-2.5">
              <h2 className="text-2xl font-semibold tracking-tight text-[var(--fg-primary)] sm:text-3xl">
                Engineered around immutable binary segments.
              </h2>
              <p className="text-base leading-relaxed text-[var(--fg-secondary)]">
                Every subsystem in quarry-core and quarry-ingest avoids heap bloat, lock
                contention, and silent corruption under sudden power loss.
              </p>
            </SectionReveal>

            {/* 5 items -> 5 exact cells (7+5 row 1, 4+4+4 row 2), 0 empty cells */}
            <div className="grid w-full grid-cols-1 gap-4 md:grid-cols-12">
              {/* Cell 1: Real Macro Photography + Segment Framing */}
              <SectionReveal className="flex flex-col overflow-hidden rounded-xl border border-[var(--border-seam)] bg-[var(--bg-chamber)] md:col-span-7">
                <img
                  src={segmentStrataImg}
                  alt="Stacked dark anodized aluminum plates with a single warm ochre segment mounted in a slotted rail"
                  width={1280}
                  height={720}
                  loading="lazy"
                  className="aspect-[16/9] h-auto w-full border-b border-[var(--border-seam)] object-cover"
                />
                <div className="flex flex-1 flex-col justify-between gap-2 p-6">
                  <h3 className="text-lg font-semibold tracking-tight text-[var(--fg-primary)]">
                    Immutable .qseg Segment Framing
                  </h3>
                  <p className="max-w-[60ch] text-sm leading-relaxed text-[var(--fg-secondary)]">
                    Each flush writes a 64-byte header, LZ4 document store, sorted term dictionary,
                    Delta-VarInt postings, and a 12-byte CRC32 footer.
                  </p>
                </div>
              </SectionReveal>

              {/* Cell 2: Tinted Ochre Surface + Byte Offset Layout */}
              <SectionReveal
                delay={0.05}
                className="flex flex-col justify-between gap-5 rounded-xl border border-[var(--accent-border)] bg-[var(--accent-wash)] p-6 md:col-span-5"
              >
                <div className="space-y-2">
                  <div className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-[var(--accent-border)] bg-[var(--bg-chamber)] text-[var(--accent-text)]">
                    <Cpu size={18} weight="regular" aria-hidden="true" />
                  </div>
                  <h3 className="text-lg font-semibold tracking-tight text-[var(--fg-primary)]">
                    Zero-Copy ByteSource Trait
                  </h3>
                  <p className="text-sm leading-relaxed text-[var(--fg-secondary)]">
                    One OS-free Rust engine reads 4 KB kernel mmap pages on Windows Desktop and
                    linear memory buffers in WebAssembly.
                  </p>
                </div>

                <div className="grid grid-cols-2 gap-2">
                  {QSEG_LAYOUT_BLOCKS.map((blk) => (
                    <div
                      key={blk.name}
                      className="rounded-md border border-[var(--border-seam)] bg-[var(--bg-chamber)] px-3 py-2"
                    >
                      <div className="flex items-center justify-between gap-1 font-mono text-xs">
                        <span className="font-medium text-[var(--fg-primary)]">{blk.name}</span>
                        <span className="text-[11px] text-[var(--accent-text)]">{blk.offset}</span>
                      </div>
                      <div className="mt-0.5 font-mono text-[11px] text-[var(--fg-muted)]">
                        {blk.format}
                      </div>
                    </div>
                  ))}
                </div>
              </SectionReveal>

              {/* Cell 3: Code-Aware Tokenizer */}
              <SectionReveal className="flex flex-col justify-between gap-4 rounded-xl border border-[var(--border-seam)] bg-[var(--bg-chamber)] p-6 md:col-span-4">
                <div className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-[var(--border-seam)] bg-[var(--bg-canvas)] text-[var(--accent-text)]">
                  <TerminalWindow size={18} weight="regular" aria-hidden="true" />
                </div>
                <div className="space-y-1.5">
                  <h3 className="text-base font-semibold tracking-tight text-[var(--fg-primary)]">
                    Code-Aware Tokenizer
                  </h3>
                  <p className="text-sm leading-relaxed text-[var(--fg-secondary)]">
                    Splits camelCase and snake_case symbols into sub-tokens while preserving full
                    identifiers and exact positional offsets for phrases.
                  </p>
                </div>
              </SectionReveal>

              {/* Cell 4: Patterned Matrix Surface + Trigram Recovery */}
              <SectionReveal
                delay={0.05}
                className="q-matrix-surface flex flex-col justify-between gap-4 rounded-xl border border-[var(--border-seam)] p-6 md:col-span-4"
              >
                <div className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-[var(--border-seam)] bg-[var(--bg-canvas)] text-[var(--accent-text)]">
                  <SlidersHorizontal size={18} weight="regular" aria-hidden="true" />
                </div>
                <div className="space-y-1.5">
                  <h3 className="text-base font-semibold tracking-tight text-[var(--fg-primary)]">
                    Trigram + Levenshtein Recovery
                  </h3>
                  <p className="text-sm leading-relaxed text-[var(--fg-secondary)]">
                    Prunes vocabulary candidates via 3-gram Jaccard similarity before verifying
                    Damerau-Levenshtein edit distance within two keystrokes.
                  </p>
                </div>
              </SectionReveal>

              {/* Cell 5: Tombstone Bitmaps & Compaction */}
              <SectionReveal
                delay={0.08}
                className="flex flex-col justify-between gap-4 rounded-xl border border-[var(--border-seam)] bg-[var(--bg-chamber)] p-6 md:col-span-4"
              >
                <div className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-[var(--border-seam)] bg-[var(--bg-canvas)] text-[var(--accent-text)]">
                  <HardDrive size={18} weight="regular" aria-hidden="true" />
                </div>
                <div className="space-y-1.5">
                  <h3 className="text-base font-semibold tracking-tight text-[var(--fg-primary)]">
                    Tombstone Bitmaps &amp; Compaction
                  </h3>
                  <p className="text-sm leading-relaxed text-[var(--fg-secondary)]">
                    Debounced filesystem events mark stale documents in .del bitmaps and merge
                    fragmented segments atomically in background threads.
                  </p>
                </div>
              </SectionReveal>
            </div>
          </div>
        </section>

        {/* Section 4: Verified 10,000-Document Benchmarks (Layout Family #4: Open Hairline Typographic Ledger, zero card boxes) */}
        <section
          id="benchmarks"
          className="scroll-mt-20 border-t border-[var(--border-seam)] py-16 lg:py-20"
        >
          <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
            <SectionReveal className="mb-10 max-w-[62ch] space-y-2.5">
              <h2 className="text-2xl font-semibold tracking-tight text-[var(--fg-primary)] sm:text-3xl">
                Measured on ten thousand documents.
              </h2>
              <p className="text-base leading-relaxed text-[var(--fg-secondary)]">
                Deterministic quarry-bench harness indexing 8.22 MiB of mixed source code and prose
                with reproducible fixed-seed corpus generation.
              </p>
            </SectionReveal>

            <div className="grid w-full grid-cols-1 border-t border-[var(--border-seam)] md:grid-cols-2">
              {VERIFIED_BENCHMARKS.map((item, idx) => {
                const isRightCol = idx % 2 === 1;
                return (
                  <SectionReveal
                    key={item.id}
                    delay={idx * 0.04}
                    className={`flex flex-col justify-between gap-4 border-b border-[var(--border-seam)] py-7 ${
                      isRightCol ? "md:border-l md:pl-10" : "md:pr-10"
                    }`}
                  >
                    <div className="tabular-nums-mono text-3xl font-semibold tracking-tight text-[var(--accent-text)] sm:text-4xl">
                      {item.metric}
                    </div>
                    <div className="space-y-1.5">
                      <h3 className="text-base font-semibold text-[var(--fg-primary)]">
                        {item.title}
                      </h3>
                      <p className="max-w-[56ch] text-sm leading-relaxed text-[var(--fg-secondary)]">
                        {item.detail}
                      </p>
                    </div>
                  </SectionReveal>
                );
              })}
            </div>
          </div>
        </section>

        {/* Section 5: Native Windows Desktop Launcher (Layout Family #5: Hardware + Hairline Spec Rows, zero 3-equal cards) */}
        <section
          id="desktop"
          className="scroll-mt-20 border-t border-[var(--border-seam)] py-16 lg:py-20"
        >
          <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
            <div className="grid w-full grid-cols-1 items-center gap-8 lg:grid-cols-12 lg:gap-12">
              <SectionReveal className="lg:col-span-5">
                <div
                  className="overflow-hidden rounded-xl border border-[var(--border-seam)] bg-[var(--bg-chamber)]"
                  style={{ boxShadow: "var(--shadow-panel)" }}
                >
                  <img
                    src={workstationDeskImg}
                    alt="Compact mechanical keyboard with matte charcoal keycaps and warm ochre modifier keys on a dark felt desk mat"
                    width={1200}
                    height={800}
                    loading="lazy"
                    className="aspect-[3/2] h-auto w-full object-cover"
                  />
                </div>
              </SectionReveal>

              <SectionReveal delay={0.05} className="flex flex-col items-start gap-6 lg:col-span-7">
                <div className="space-y-2.5">
                  <h2 className="text-2xl font-semibold tracking-tight text-[var(--fg-primary)] sm:text-3xl">
                    Summon local search with Alt+Space.
                  </h2>

                  <p className="max-w-[60ch] text-base leading-relaxed text-[var(--fg-secondary)]">
                    Quarry runs silently in the Windows system tray, extracting PDF page numbers,
                    Word archives, and git-respected repositories offline.
                  </p>
                </div>

                <dl className="w-full divide-y divide-[var(--border-seam)] border-y border-[var(--border-seam)]">
                  <div className="grid grid-cols-1 gap-1 py-3.5 sm:grid-cols-[210px_minmax(0,1fr)] sm:items-baseline sm:gap-6">
                    <dt className="inline-flex shrink-0 items-center gap-2.5 font-mono text-xs font-medium whitespace-nowrap text-[var(--fg-primary)]">
                      <Keyboard size={16} weight="regular" aria-hidden="true" className="shrink-0 text-[var(--accent-text)]" />
                      <span>Alt + Space Launcher</span>
                    </dt>
                    <dd className="text-sm leading-relaxed text-[var(--fg-secondary)]">
                      Instant global hotkey from system tray with Enter to open and Ctrl+Enter to reveal.
                    </dd>
                  </div>

                  <div className="grid grid-cols-1 gap-1 py-3.5 sm:grid-cols-[210px_minmax(0,1fr)] sm:items-baseline sm:gap-6">
                    <dt className="inline-flex shrink-0 items-center gap-2.5 font-mono text-xs font-medium whitespace-nowrap text-[var(--fg-primary)]">
                      <FileArchive size={16} weight="regular" aria-hidden="true" className="shrink-0 text-[var(--accent-text)]" />
                      <span>PDF &amp; DOCX Extraction</span>
                    </dt>
                    <dd className="text-sm leading-relaxed text-[var(--fg-secondary)]">
                      Page-tracked PDF text parsing and ZIP XML extraction alongside UTF-8 source trees.
                    </dd>
                  </div>

                  <div className="grid grid-cols-1 gap-1 py-3.5 sm:grid-cols-[210px_minmax(0,1fr)] sm:items-baseline sm:gap-6">
                    <dt className="inline-flex shrink-0 items-center gap-2.5 font-mono text-xs font-medium whitespace-nowrap text-[var(--fg-primary)]">
                      <Cpu size={16} weight="regular" aria-hidden="true" className="shrink-0 text-[var(--accent-text)]" />
                      <span>Tauri v2 + Kernel mmap</span>
                    </dt>
                    <dd className="text-sm leading-relaxed text-[var(--fg-secondary)]">
                      10.6 MiB release binary holding under 50 MiB idle RAM via zero-copy memory maps.
                    </dd>
                  </div>
                </dl>

                <a
                  href={REPO_URL}
                  target="_blank"
                  rel="noreferrer"
                  className="q-interactive q-focus-ring inline-flex items-center gap-1.5 rounded-md border border-[var(--border-strong)] bg-[var(--bg-chamber)] px-4 py-2.5 text-sm font-medium whitespace-nowrap text-[var(--fg-primary)] hover:bg-[var(--bg-hover)]"
                >
                  <span>Source Code</span>
                  <ArrowUpRight size={15} weight="regular" aria-hidden="true" />
                </a>
              </SectionReveal>
            </div>
          </div>
        </section>
      </main>

      {/* Section 6: Minimal Architectural Footer (Layout Family #6) */}
      <footer className="border-t border-[var(--border-seam)] py-8">
        <div className="mx-auto flex max-w-7xl flex-col items-start justify-between gap-4 px-4 text-xs text-[var(--fg-muted)] sm:flex-row sm:items-center sm:px-6 lg:px-8">
          <p className="font-mono">Quarry by Alifka · MIT License</p>
          <div className="flex flex-wrap items-center gap-5">
            <a href="#workbench" className="q-focus-ring rounded-md hover:text-[var(--fg-primary)]">
              Workbench
            </a>
            <a href="#architecture" className="q-focus-ring rounded-md hover:text-[var(--fg-primary)]">
              Architecture
            </a>
            <a href="#benchmarks" className="q-focus-ring rounded-md hover:text-[var(--fg-primary)]">
              Benchmarks
            </a>
            <a href="#desktop" className="q-focus-ring rounded-md hover:text-[var(--fg-primary)]">
              Desktop
            </a>
            <a
              href={REPO_URL}
              target="_blank"
              rel="noreferrer"
              className="q-focus-ring rounded-md hover:text-[var(--fg-primary)]"
            >
              Source Code
            </a>
          </div>
        </div>
      </footer>
    </div>
  );
}
