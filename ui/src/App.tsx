"use client";

import { useCallback, useEffect, useState } from "react";
import { WarningCircle } from "@phosphor-icons/react/dist/csr/WarningCircle";
import { createBackend, isDesktopEnvironment, type SearchBackend } from "./backend";
import {
  getInitialTheme,
  hasPersistedTheme,
  persistThemeChoice,
  syncThemeAttribute,
  type ThemeMode,
} from "./constants";
import type { CatalogStatus } from "./types";
import { SearchWorkbench } from "./components/SearchWorkbench";
import { ShowcasePage } from "./components/ShowcasePage";

interface BootState {
  backend: SearchBackend;
  status: CatalogStatus;
}

export function App() {
  const [isDesktop] = useState<boolean>(() => isDesktopEnvironment());
  const [theme, setTheme] = useState<ThemeMode>(() => getInitialTheme());
  const [boot, setBoot] = useState<BootState | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);

  useEffect(() => {
    syncThemeAttribute(theme);
  }, [theme]);

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
      return;
    }
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const handleChange = (ev: MediaQueryListEvent) => {
      const explicitUrlTheme = new URLSearchParams(window.location.search).get("theme");
      if (explicitUrlTheme === "light" || explicitUrlTheme === "dark") {
        return;
      }
      if (!hasPersistedTheme()) {
        setTheme(ev.matches ? "light" : "dark");
      }
    };
    mq.addEventListener("change", handleChange);
    return () => {
      mq.removeEventListener("change", handleChange);
    };
  }, []);

  const toggleTheme = useCallback(() => {
    setTheme((prev) => {
      const next: ThemeMode = prev === "dark" ? "light" : "dark";
      persistThemeChoice(next);
      return next;
    });
  }, []);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const backend = await createBackend();
        const status = await backend.status();
        if (!cancelled) {
          setBoot({ backend, status });
        }
      } catch (err) {
        if (!cancelled) {
          setBootError(String(err));
        }
      }
    })();

    return () => {
      cancelled = true;
    };
  }, []);

  if (isDesktop) {
    if (bootError) {
      return (
        <main className="mx-auto flex h-[100dvh] max-w-[1320px] items-center justify-center px-4 py-6">
          <div
            role="alert"
            className="flex w-full max-w-xl items-start gap-3 rounded-xl border p-5 font-mono text-xs"
            style={{
              backgroundColor: "var(--fault-bg)",
              borderColor: "var(--fault-border)",
              color: "var(--fault-text)",
            }}
          >
            <WarningCircle size={18} weight="regular" aria-hidden="true" className="mt-0.5 shrink-0" />
            <div className="space-y-1">
              <div className="font-semibold">Failed to initialize Quarry desktop catalog</div>
              <div>{bootError}</div>
            </div>
          </div>
        </main>
      );
    }

    return (
      <main className="mx-auto flex h-[100dvh] max-w-[1320px] flex-col overflow-hidden px-4 py-3 sm:px-5">
        <SearchWorkbench
          backend={boot?.backend ?? null}
          initialStatus={boot?.status ?? null}
          modeHint="desktop"
          theme={theme}
          onToggleTheme={toggleTheme}
        />
      </main>
    );
  }

  return (
    <ShowcasePage
      backend={boot?.backend ?? null}
      initialStatus={boot?.status ?? null}
      bootError={bootError}
      theme={theme}
      onToggleTheme={toggleTheme}
    />
  );
}
