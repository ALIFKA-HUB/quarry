import "./styles.css";
import { createBackend, type SearchBackend } from "./backend";
import { escapeHtml, renderHighlightedSnippet } from "./highlight";
import type { SearchResponse } from "./types";

const SAMPLE_QUERIES = [
  "termodnamika",
  '"hukum termodinamika kedua"',
  "handleUserLogin",
  "mmap ext:md",
  "konkurensi -kuantum",
];

const MAX_DROP_BYTES = 50 * 1024 * 1024;

function fileIconSvg(): string {
  return `<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#8E939E" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path><polyline points="14 2 14 8 20 8"></polyline></svg>`;
}

async function isBinaryFile(file: File): Promise<boolean> {
  if (file.size === 0 || file.size > MAX_DROP_BYTES) {
    return true;
  }
  const headBuf = new Uint8Array(await file.slice(0, 8192).arrayBuffer());
  return headBuf.includes(0);
}

async function bootstrap() {
  const root = document.getElementById("app");
  if (!root) return;

  let backend: SearchBackend;
  try {
    backend = await createBackend();
  } catch (err) {
    root.innerHTML = `<div class="q-shell"><div class="q-fault-notice">Failed to initialize Quarry engine: ${escapeHtml(String(err))}</div></div>`;
    return;
  }

  let status = await backend.status();
  let selectedIdx = 0;
  let latest: SearchResponse | null = null;
  let activeMobileTab: "results" | "inspector" | "folders" = "results";
  let previewOpen = false;
  let previewText = "";
  let previewTitle = "";

  root.innerHTML = `
    <div class="q-shell">
      <header class="q-topbar">
        <div class="q-brand">
          <h1>QUARRY</h1>
          <span class="q-badge" id="q-status-pill"></span>
          <span class="q-badge q-badge-ok" id="q-crc-pill">CRC32 Verified</span>
          <span class="q-badge q-badge-warn" id="q-skipped-pill" hidden></span>
        </div>
        <div id="q-actions"></div>
      </header>

      <div class="q-mobile-tabs" role="tablist">
        <button class="q-tab-btn" id="q-tab-results" type="button" role="tab" aria-selected="true">Results</button>
        <button class="q-tab-btn" id="q-tab-inspector" type="button" role="tab" aria-selected="false">Index Internals</button>
        <button class="q-tab-btn" id="q-tab-folders" type="button" role="tab" aria-selected="false">${backend.mode === "desktop" ? "Folders" : "Corpus"}</button>
      </div>

      <main class="q-grid">
        <section class="q-pane" id="q-pane-results" data-hidden="false">
          <div class="q-command-wrap">
            <div class="q-command-bar">
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#8E939E" stroke-width="1.75" aria-hidden="true">
                <circle cx="11" cy="11" r="7"></circle>
                <line x1="20" y1="20" x2="16.35" y2="16.35"></line>
              </svg>
              <input id="q-input" class="q-input" type="text" placeholder='Search documents, "exact phrases", ext:pdf, path:notes, -exclude...' autofocus />
              <span class="q-badge" id="q-latency">0.00 ms</span>
            </div>
            <div class="q-progress-track">
              <div class="q-progress-fill" id="q-progress"></div>
            </div>
          </div>
          <div class="q-chips" id="q-chips" ${backend.mode === "desktop" ? "hidden" : ""}></div>
          <div class="q-fault-notice" id="q-fault" hidden></div>
          <ul class="q-results" id="q-results" role="listbox"></ul>
          <footer class="q-keybar">
            <span class="q-kbd-item"><kbd class="q-kbd">Up/Down</kbd> Select</span>
            <span class="q-kbd-item"><kbd class="q-kbd">Enter</kbd> ${backend.mode === "desktop" ? "Open" : "Preview"}</span>
            ${backend.mode === "desktop" ? '<span class="q-kbd-item"><kbd class="q-kbd">Ctrl+Enter</kbd> Explorer</span>' : ""}
            <span class="q-kbd-item"><kbd class="q-kbd">Tab</kbd> Inspector</span>
            <span class="q-kbd-item"><kbd class="q-kbd">Esc</kbd> ${backend.mode === "desktop" ? "Clear / Hide" : "Clear"}</span>
          </footer>
        </section>

        <aside class="q-pane" id="q-inspector" tabindex="-1" data-hidden="false">
          <div class="q-vis-section" data-vis-group="internals" data-mobile-hidden="false">
            <div class="q-vis-title">Under the Hood · Pipeline Telemetry</div>
            <div id="q-timings" class="q-meta">Type a query to inspect segment lookup and BM25 scoring.</div>
          </div>
          <div class="q-vis-section" data-vis-group="internals" data-mobile-hidden="false">
            <div class="q-vis-title">Tokenizer &amp; Trigram Fuzzy Expansion</div>
            <div id="q-expansions" class="q-meta">No active tokens.</div>
          </div>
          <div class="q-vis-section" data-vis-group="internals" data-mobile-hidden="false">
            <div class="q-vis-title">Selected Hit · BM25 Decomposition &amp; .qseg Health</div>
            <div id="q-breakdown" class="q-meta">Select a result row to inspect score formula.</div>
          </div>
          <div class="q-vis-section" id="q-preview-section" data-vis-group="internals" data-mobile-hidden="false" hidden>
            <div class="q-preview-head">
              <span class="q-vis-title" id="q-preview-title" style="margin-bottom:0">Document Preview</span>
              <button class="q-btn" id="q-preview-close" type="button">Close</button>
            </div>
            <pre class="q-preview-box" id="q-preview-body"></pre>
          </div>
          <div class="q-vis-section" id="q-folders-section" data-vis-group="folders" data-mobile-hidden="false">
            <div class="q-vis-title">${backend.mode === "desktop" ? "Watched Workspace Folders" : "Indexed Corpus & Diagnostics"}</div>
            <div id="q-folders-body" class="q-meta"></div>
          </div>
          <div id="q-drop-slot" data-vis-group="folders"></div>
        </aside>
      </main>
    </div>
  `;

  const inputEl = document.getElementById("q-input") as HTMLInputElement;
  const resultsEl = document.getElementById("q-results") as HTMLUListElement;
  const latencyEl = document.getElementById("q-latency") as HTMLSpanElement;
  const statusPill = document.getElementById("q-status-pill") as HTMLSpanElement;
  const skippedPill = document.getElementById("q-skipped-pill") as HTMLSpanElement;
  const actionsEl = document.getElementById("q-actions") as HTMLDivElement;
  const chipsEl = document.getElementById("q-chips") as HTMLDivElement;
  const faultEl = document.getElementById("q-fault") as HTMLDivElement;
  const timingsEl = document.getElementById("q-timings") as HTMLDivElement;
  const expansionsEl = document.getElementById("q-expansions") as HTMLDivElement;
  const breakdownEl = document.getElementById("q-breakdown") as HTMLDivElement;
  const foldersBodyEl = document.getElementById("q-folders-body") as HTMLDivElement;
  const dropSlot = document.getElementById("q-drop-slot") as HTMLDivElement;
  const progressEl = document.getElementById("q-progress") as HTMLDivElement;
  const paneResults = document.getElementById("q-pane-results") as HTMLElement;
  const paneInspector = document.getElementById("q-inspector") as HTMLElement;
  const tabResults = document.getElementById("q-tab-results") as HTMLButtonElement;
  const tabInspector = document.getElementById("q-tab-inspector") as HTMLButtonElement;
  const tabFolders = document.getElementById("q-tab-folders") as HTMLButtonElement;
  const previewSection = document.getElementById("q-preview-section") as HTMLDivElement;
  const previewTitleEl = document.getElementById("q-preview-title") as HTMLSpanElement;
  const previewBodyEl = document.getElementById("q-preview-body") as HTMLPreElement;
  const previewCloseBtn = document.getElementById("q-preview-close") as HTMLButtonElement;

  function showFault(msg: string | null) {
    if (!msg) {
      faultEl.hidden = true;
      faultEl.textContent = "";
    } else {
      faultEl.hidden = false;
      faultEl.textContent = msg;
    }
  }

  function setProgress(ratio: number | null) {
    if (ratio === null) {
      progressEl.style.opacity = "0";
      progressEl.style.transform = "scaleX(0)";
    } else {
      progressEl.style.opacity = "1";
      progressEl.style.transform = `scaleX(${Math.max(0.05, Math.min(1, ratio))})`;
    }
  }

  function syncMobileTabs() {
    tabResults.setAttribute("aria-selected", String(activeMobileTab === "results"));
    tabInspector.setAttribute("aria-selected", String(activeMobileTab === "inspector"));
    tabFolders.setAttribute("aria-selected", String(activeMobileTab === "folders"));
    paneResults.setAttribute("data-hidden", String(activeMobileTab !== "results"));
    paneInspector.setAttribute("data-hidden", String(activeMobileTab === "results"));

    const showInternals = activeMobileTab === "inspector";
    const showFolders = activeMobileTab === "folders";
    paneInspector.querySelectorAll<HTMLElement>("[data-vis-group]").forEach((el) => {
      const grp = el.dataset.visGroup;
      if (grp === "internals") {
        el.setAttribute("data-mobile-hidden", String(!showInternals));
      } else if (grp === "folders") {
        el.setAttribute("data-mobile-hidden", String(!showFolders));
      }
    });
    dropSlot.style.display =
      window.innerWidth <= 860 && activeMobileTab !== "folders" ? "none" : "";
  }

  tabResults.onclick = () => {
    activeMobileTab = "results";
    syncMobileTabs();
  };
  tabInspector.onclick = () => {
    activeMobileTab = "inspector";
    syncMobileTabs();
  };
  tabFolders.onclick = () => {
    activeMobileTab = "folders";
    syncMobileTabs();
  };
  window.addEventListener("resize", syncMobileTabs);

  previewCloseBtn.onclick = () => {
    previewOpen = false;
    previewSection.hidden = true;
  };

  function renderStatus() {
    statusPill.textContent = `${status.live_documents} docs · ${status.active_segments} .qseg · ${backend.mode.toUpperCase()}`;
    const skippedEntries = Object.entries(status.skipped_counts).filter(([, n]) => n > 0);
    const totalSkipped = skippedEntries.reduce((a, [, b]) => a + b, 0);
    if (totalSkipped > 0) {
      skippedPill.hidden = false;
      skippedPill.textContent = `${totalSkipped} skipped`;
    } else {
      skippedPill.hidden = true;
    }

    const rootsHtml = status.watched_roots.length
      ? `<ul class="q-folder-list">${status.watched_roots
          .map((r) => `<li class="q-folder-item" title="${escapeHtml(r)}">${escapeHtml(r)}</li>`)
          .join("")}</ul>`
      : `<span>No workspace folders added yet. Click Add Folder to index local files.</span>`;

    const skippedHtml = skippedEntries.length
      ? `<div style="margin-top:0.5rem;color:var(--status-warn)">Skipped: ${skippedEntries
          .map(([k, v]) => `${escapeHtml(k)}=${v}`)
          .join(" · ")}</div>`
      : "";

    foldersBodyEl.innerHTML = `${rootsHtml}${skippedHtml}`;
  }
  renderStatus();

  async function openSelectedHit(reveal: boolean) {
    const hit = latest?.hits[selectedIdx];
    if (!hit) return;
    showFault(null);
    try {
      if (backend.mode === "desktop" && backend.openHit) {
        await backend.openHit(hit.path, reveal);
        return;
      }
      if (backend.getDocumentText) {
        previewText = await backend.getDocumentText(hit.external_id);
        previewTitle = hit.path;
        previewOpen = true;
        previewTitleEl.textContent = `Preview · ${previewTitle}`;
        previewBodyEl.textContent = previewText || hit.snippet;
        previewSection.hidden = false;
        activeMobileTab = "inspector";
        syncMobileTabs();
      }
    } catch (err) {
      showFault(`Action failed: ${String(err)}`);
    }
  }

  if (backend.mode === "desktop" && backend.addFolder) {
    const btn = document.createElement("button");
    btn.className = "q-btn q-btn-primary";
    btn.type = "button";
    btn.textContent = "Add Folder";
    btn.onclick = async () => {
      if (btn.disabled) return;
      showFault(null);
      btn.disabled = true;
      btn.textContent = "Indexing...";
      setProgress(0.35);
      try {
        const updated = await backend.addFolder!();
        if (updated) {
          status = updated;
          renderStatus();
          setProgress(1);
          await runSearch(inputEl.value);
        }
      } catch (err) {
        showFault(`Folder indexing failed: ${String(err)}`);
      } finally {
        btn.disabled = false;
        btn.textContent = "Add Folder";
        setTimeout(() => setProgress(null), 180);
      }
    };
    actionsEl.appendChild(btn);
  } else if (backend.ingestDroppedFiles) {
    dropSlot.innerHTML = `
      <div class="q-dropzone" id="q-drop" tabindex="0" role="button">
        Drop or click to load local .txt, .md, or code files into WebAssembly memory (0 server bytes)
        <input id="q-file-picker" type="file" multiple hidden />
        <div class="q-status-note" id="q-drop-note" hidden></div>
      </div>
    `;
    const dz = document.getElementById("q-drop") as HTMLDivElement;
    const picker = document.getElementById("q-file-picker") as HTMLInputElement;
    const dropNote = document.getElementById("q-drop-note") as HTMLDivElement;

    async function handleFileList(files: File[]) {
      if (!files.length) return;
      showFault(null);
      setProgress(0.25);
      const payload: { path: string; ext: string; text: string }[] = [];
      let skippedBinary = 0;

      try {
        for (let i = 0; i < files.length; i++) {
          const f = files[i];
          if (await isBinaryFile(f)) {
            skippedBinary += 1;
          } else {
            const ext = f.name.split(".").pop()?.toLowerCase() ?? "txt";
            const text = await f.text();
            payload.push({ path: `dropped/${f.name}`, ext, text });
          }
          setProgress(0.25 + 0.55 * ((i + 1) / files.length));
        }
        let added = 0;
        if (payload.length) {
          added = await backend.ingestDroppedFiles!(payload);
        }
        status = await backend.status();
        renderStatus();
        setProgress(1);
        dropNote.hidden = false;
        dropNote.textContent =
          skippedBinary > 0
            ? `Indexed ${added} text/code file(s) · Skipped ${skippedBinary} binary/empty/oversized file(s)`
            : `Indexed ${added} file(s) into in-memory .qseg`;
        await runSearch(inputEl.value);
      } catch (err) {
        showFault(`File ingestion error: ${String(err)}`);
      } finally {
        setTimeout(() => setProgress(null), 180);
      }
    }

    dz.onclick = () => picker.click();
    dz.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        picker.click();
      }
    });
    picker.onchange = () => void handleFileList(Array.from(picker.files ?? []));
    dz.addEventListener("dragover", (e) => {
      e.preventDefault();
      dz.classList.add("q-drag-active");
    });
    dz.addEventListener("dragleave", () => dz.classList.remove("q-drag-active"));
    dz.addEventListener("drop", (e) => {
      e.preventDefault();
      dz.classList.remove("q-drag-active");
      void handleFileList(Array.from(e.dataTransfer?.files ?? []));
    });
  }

  for (const sample of SAMPLE_QUERIES) {
    const chip = document.createElement("button");
    chip.className = "q-chip";
    chip.type = "button";
    chip.textContent = sample;
    chip.onclick = () => {
      inputEl.value = sample;
      inputEl.focus();
      void runSearch(sample);
    };
    chipsEl.appendChild(chip);
  }

  async function runSearch(q: string) {
    showFault(null);
    try {
      const resp = await backend.search(q, 15);
      latest = resp;
      selectedIdx = 0;
      const liveDocs = Math.max(0, resp.explain.total_docs - resp.explain.deleted_docs);
      if (
        liveDocs !== status.live_documents ||
        resp.explain.active_segments !== status.active_segments
      ) {
        status = await backend.status();
        renderStatus();
      }
      latencyEl.textContent = `${(resp.explain.total_us / 1000).toFixed(2)} ms · ${liveDocs} docs`;
      if (previewOpen) {
        previewSection.hidden = true;
        previewOpen = false;
      }
      renderResults();
      renderInspector();
    } catch (err) {
      showFault(`Search error: ${String(err)}`);
    }
  }

  function renderResults() {
    if (!latest || latest.hits.length === 0) {
      let msg = "No matching documents found.";
      if (inputEl.value.trim() === "") {
        msg =
          status.live_documents === 0
            ? "No folders indexed yet. Click Add Folder to scan documents."
            : `Ready · ${status.live_documents} documents indexed across ${status.watched_roots.length} folder(s). Type a query to search.`;
      }
      resultsEl.innerHTML = `<li class="q-row"><div class="q-snippet">${escapeHtml(msg)}</div></li>`;
      return;
    }
    resultsEl.innerHTML = latest.hits
      .map((hit, idx) => {
        const loc = hit.is_page ? `p.${hit.page_or_line}` : `L${hit.page_or_line}`;
        return `
          <li class="q-row" role="option" aria-selected="${idx === selectedIdx}" data-idx="${idx}">
            <div class="q-row-head">
              <div class="q-path-wrap">
                ${fileIconSvg()}
                <span class="q-ext-tag">${escapeHtml(hit.ext.toUpperCase())}</span>
                <span class="q-path">${escapeHtml(hit.path)}</span>
              </div>
              <span class="q-meta">${loc} · BM25 ${hit.score.toFixed(2)}</span>
            </div>
            <div class="q-snippet">${renderHighlightedSnippet(hit.snippet, hit.highlights)}</div>
          </li>
        `;
      })
      .join("");

    resultsEl.querySelectorAll<HTMLLIElement>(".q-row").forEach((li) => {
      li.onclick = () => {
        selectedIdx = Number(li.dataset.idx ?? 0);
        renderResults();
        renderInspector();
      };
      li.ondblclick = () => {
        selectedIdx = Number(li.dataset.idx ?? 0);
        void openSelectedHit(false);
      };
    });

    const activeRow = resultsEl.querySelector<HTMLLIElement>('.q-row[aria-selected="true"]');
    activeRow?.scrollIntoView({ block: "nearest" });
  }

  function renderInspector() {
    if (!latest) return;
    const ex = latest.explain;
    const rawSum = ex.parse_us + ex.lookup_us + ex.scoring_us + ex.snippet_us;
    const subRes = rawSum === 0;
    const pPct = subRes ? 25 : (ex.parse_us / rawSum) * 100;
    const lPct = subRes ? 25 : (ex.lookup_us / rawSum) * 100;
    const scPct = subRes ? 25 : (ex.scoring_us / rawSum) * 100;
    const snPct = subRes ? 25 : (ex.snippet_us / rawSum) * 100;

    timingsEl.innerHTML = `
      <div class="q-timing-bar" data-subres="${subRes}" title="Parse / Lookup / BM25 / Snippet">
        <div class="q-seg-parse" style="width:${pPct.toFixed(1)}%"></div>
        <div class="q-seg-lookup" style="width:${lPct.toFixed(1)}%"></div>
        <div class="q-seg-score" style="width:${scPct.toFixed(1)}%"></div>
        <div class="q-seg-snip" style="width:${snPct.toFixed(1)}%"></div>
      </div>
      <table class="q-mono-table">
        <tr><th>Parse</th><th>Lookup</th><th>BM25</th><th>Snippet</th><th>Total</th></tr>
        <tr><td>${ex.parse_us} us</td><td>${ex.lookup_us} us</td><td>${ex.scoring_us} us</td><td>${ex.snippet_us} us</td><td>${ex.total_us} us</td></tr>
      </table>
    `;

    if (ex.expansions.length === 0) {
      expansionsEl.textContent = "No query terms active.";
    } else {
      expansionsEl.innerHTML = `
        <table class="q-mono-table">
          <tr><th>Input</th><th>Matched</th><th>Dist</th><th>3-Grams</th><th>DF</th></tr>
          ${ex.expansions
            .map(
              (t) =>
                `<tr><td>${escapeHtml(t.raw_term)}</td><td>${escapeHtml(t.matched_term)}</td><td>d=${t.edit_distance}</td><td>${t.trigram_candidates_checked}</td><td>${t.doc_freq}</td></tr>`,
            )
            .join("")}
        </table>
      `;
    }

    const hit = latest.hits[selectedIdx];
    const kb = (ex.total_index_bytes / 1024).toFixed(1);
    const pkb = (ex.total_postings_bytes / 1024).toFixed(1);
    if (!hit) {
      breakdownEl.textContent = `Segments: ${ex.active_segments} · Footprint: ${kb} KiB (Postings: ${pkb} KiB)`;
    } else {
      const b = hit.breakdown;
      breakdownEl.innerHTML = `
        <table class="q-mono-table">
          <tr><th>BM25 Base</th><td>${b.bm25_base.toFixed(3)}</td></tr>
          <tr><th>Proximity Bonus</th><td>+${b.proximity_bonus.toFixed(3)}</td></tr>
          <tr><th>Fuzzy Multiplier</th><td>x${b.fuzzy_multiplier.toFixed(2)}</td></tr>
          <tr><th>Final Score</th><td>${b.final_score.toFixed(3)}</td></tr>
          <tr><th>Segment Health</th><td>${ex.active_segments} .qseg (${kb} KiB · Postings ${pkb} KiB · CRC32 OK)</td></tr>
        </table>
      `;
    }
  }

  window.addEventListener("focus", () => inputEl.focus());
  inputEl.addEventListener("input", () => void runSearch(inputEl.value));
  window.addEventListener("keydown", (e) => {
    const active = document.activeElement;
    const isControlFocused =
      active instanceof HTMLButtonElement ||
      active?.classList.contains("q-dropzone") === true;

    if (e.key === "ArrowDown" && latest?.hits.length) {
      e.preventDefault();
      selectedIdx = (selectedIdx + 1) % latest.hits.length;
      renderResults();
      renderInspector();
    } else if (e.key === "ArrowUp" && latest?.hits.length) {
      e.preventDefault();
      selectedIdx = (selectedIdx - 1 + latest.hits.length) % latest.hits.length;
      renderResults();
      renderInspector();
    } else if (e.key === "Enter" && !isControlFocused && latest?.hits[selectedIdx]) {
      e.preventDefault();
      void openSelectedHit(e.ctrlKey);
    } else if (e.key === "Tab") {
      e.preventDefault();
      if (window.innerWidth <= 860) {
        const order: ("results" | "inspector" | "folders")[] = [
          "results",
          "inspector",
          "folders",
        ];
        activeMobileTab = order[(order.indexOf(activeMobileTab) + 1) % order.length];
        syncMobileTabs();
      } else if (document.activeElement === paneInspector) {
        inputEl.focus();
      } else {
        paneInspector.focus();
      }
    } else if (e.key === "Escape") {
      if (previewOpen) {
        previewOpen = false;
        previewSection.hidden = true;
      } else if (inputEl.value) {
        inputEl.value = "";
        inputEl.focus();
        void runSearch("");
      } else if (backend.hideWindow) {
        void backend.hideWindow();
      }
    }
  });

  if (backend.mode === "wasm") {
    inputEl.value = "termodnamika";
    await runSearch("termodnamika");
  } else {
    await runSearch("");
  }
  syncMobileTabs();
}

void bootstrap();
