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

  return {
    mode: "wasm",
    async search(query, limit) {
      const raw = engine.search_json(query, limit);
      const parsed = JSON.parse(raw) as SearchResponse;
      liveDocs = parsed.explain.total_docs - parsed.explain.deleted_docs;
      segments = parsed.explain.active_segments;
      return parsed;
    },
    async status() {
      return {
        generation: segments,
        watched_roots: ["browser://starter-corpus"],
        active_segments: segments,
        live_documents: liveDocs,
        skipped_counts: {},
      };
    },
    async getDocumentText(externalId) {
      return engine.get_document_text(externalId);
    },
    async ingestDroppedFiles(files) {
      const added = engine.add_documents_json(JSON.stringify(files));
      liveDocs += added;
      segments += 1;
      return added;
    },
  };
}
