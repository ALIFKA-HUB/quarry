import { WASM_INGEST_CHUNK_BYTES } from "./constants";
import type { CatalogStatus, SearchResponse } from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: {
      invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
    };
  }
}

export interface SearchBackend {
  readonly mode: "desktop" | "wasm";
  search(query: string, limit: number): Promise<SearchResponse>;
  status(): Promise<CatalogStatus>;
  addFolder?(): Promise<CatalogStatus | null>;
  openHit?(path: string, reveal: boolean): Promise<void>;
  hideWindow?(): Promise<void>;
  getDocumentText?(externalId: string): Promise<string>;
  ingestDroppedFiles?(files: { path: string; ext: string; text: string }[]): Promise<number>;
}

export function isDesktopEnvironment(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export async function createBackend(): Promise<SearchBackend> {
  const tauri = window.__TAURI_INTERNALS__;
  if (tauri) {
    return {
      mode: "desktop",
      search: (query, limit) => tauri.invoke<SearchResponse>("search_query", { query, limit }),
      status: () => tauri.invoke<CatalogStatus>("get_catalog_status"),
      addFolder: () => tauri.invoke<CatalogStatus | null>("add_workspace_folder"),
      openHit: (path, reveal) => tauri.invoke<void>("open_target_path", { path, reveal }),
      hideWindow: () => tauri.invoke<void>("hide_launcher"),
      getDocumentText: (externalId) =>
        tauri.invoke<string>("get_document_text", { externalId }),
    };
  }

  // Dynamic import of wasm-pack output built into src/wasm-pkg
  const wasmMod = await import("./wasm-pkg/quarry_wasm.js");
  await wasmMod.default();
  const engine = new wasmMod.WasmQuarryEngine();
  let liveDocs = 8;
  let segments = 1;
  let generation = 1;
  const uploadedPaths = new Set<string>();

  const syncFromExplain = (parsed: SearchResponse) => {
    liveDocs = Math.max(0, parsed.explain.total_docs - parsed.explain.deleted_docs);
    segments = parsed.explain.active_segments;
  };

  return {
    mode: "wasm",
    async search(query, limit) {
      const raw = engine.search_json(query, limit);
      const parsed = JSON.parse(raw) as SearchResponse;
      syncFromExplain(parsed);
      return parsed;
    },
    async status() {
      const roots = ["browser://starter-corpus"];
      if (uploadedPaths.size > 0) {
        roots.push(`browser://local-uploads (${uploadedPaths.size} file${uploadedPaths.size === 1 ? "" : "s"})`);
      }
      return {
        generation,
        watched_roots: roots,
        active_segments: segments,
        live_documents: liveDocs,
        skipped_counts: {},
      };
    },
    async getDocumentText(externalId) {
      return engine.get_document_text(externalId);
    },
    async ingestDroppedFiles(files) {
      if (files.length === 0) {
        return 0;
      }

      let totalMounted = 0;
      let chunk: { path: string; ext: string; text: string }[] = [];
      let chunkBytes = 0;

      const flushChunk = () => {
        if (chunk.length === 0) return;
        totalMounted += engine.add_documents_json(JSON.stringify(chunk));
        generation += 1;
        chunk = [];
        chunkBytes = 0;
      };

      for (const file of files) {
        const approxBytes = file.text.length * 2 + file.path.length;
        if (chunk.length > 0 && chunkBytes + approxBytes > WASM_INGEST_CHUNK_BYTES) {
          flushChunk();
        }
        chunk.push(file);
        chunkBytes += approxBytes;
        uploadedPaths.add(file.path);
      }
      flushChunk();

      const probe = JSON.parse(engine.search_json("", 1)) as SearchResponse;
      syncFromExplain(probe);
      return totalMounted;
    },
  };
}
