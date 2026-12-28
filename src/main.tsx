import React, { lazy, Suspense } from "react";
import ReactDOM from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import App from "./App";
import { TooltipLayer } from "./components/ui/tooltip";
import { initRunnerTheme, initTheme } from "./lib/theme";
import { initUiClickLog, logUi } from "./lib/uiLog";
import { initExternalLinks } from "./lib/externalLinks";
import "./index.css";
import ErrorBoundary, { installGlobalErrorLog } from "./components/ErrorBoundary";
import { hideSplash } from "./lib/splash";
import { initCache } from "./lib/cache";
import { clearUnsavedWorkAtStart } from "./lib/unsavedWork";

// refetchOnWindowFocus off: a desktop app loses/regains focus constantly
// (alt-tab to the browser and back), and the default would refire every
// mounted ADO query each time - the app's single largest source of
// silent API traffic. Screens that need freshness refetch explicitly.
const queryClient = new QueryClient({
  defaultOptions: { queries: { refetchOnWindowFocus: false } },
});
if (window.location.hash === "#runner") initRunnerTheme();
else initTheme();
initUiClickLog();
initExternalLinks();

// Suppress the browser context menu (back / refresh / inspect) everywhere
// except editable fields, where the native cut/copy/paste menu stays useful.
// Applies to both the main and runner windows (same bundle).
window.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement | null;
  if (!t?.closest?.('input, textarea, [contenteditable="true"]')) e.preventDefault();
});

// Dev builds only: demo-data mode patches every ADO command with an
// in-memory fake org BEFORE anything fetches. The dynamic import inside a
// statically-false branch keeps the module out of release bundles.
if (import.meta.env.DEV && import.meta.env.MODE !== "test") {
  const { maybeEnableDemoMode } = await import("./dev/demo");
  maybeEnableDemoMode();
  // Fault injection wraps next, so an injected failure replaces whichever
  // implementation is live - real IPC or the demo fakes.
  const { applyDevFaults } = await import("./dev/faults");
  applyDevFaults();
  // Latency wraps LAST, so it is the outermost layer: a fake failure
  // arrives after the fake delay, the order a real one would.
  const { applyDevLatency } = await import("./dev/latency");
  applyDevLatency();
}

// The webview cache lives in IndexedDB with a copy in memory (lib/cache).
// Loading it before the first render lets the first queries seed from it,
// as they did when it was in localStorage. It never rejects; a database
// that takes too long only costs this launch its head start.
await Promise.race([initCache(), new Promise((resolve) => setTimeout(resolve, 1500))]);

// A reload starts with nothing unsaved. The main window only: the runner
// window has no editor, and must not clear what the main one holds.
if (window.location.hash !== "#runner") clearUnsavedWorkAtStart();

// The compact always-on-top runner opens as a second webview window on the
// same bundle, routed by hash (see RunTests -> openRunnerWindow). Loaded
// on demand, so the main window does not parse it at startup.
const RunnerWindow = lazy(() => import("./screens/RunnerWindow"));
const Root = window.location.hash === "#runner" ? RunnerWindow : App;

// Errors outside render (handlers, promises) never reach a boundary; the
// hooks write them to the app log so a bug report carries them.
installGlobalErrorLog();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <QueryClientProvider client={queryClient}>
      {/* A render that throws shows a fallback with a Reload instead of
          taking the whole window white, and logs what threw. */}
      <ErrorBoundary>
        <Suspense fallback={null}>
          <Root />
        </Suspense>
      </ErrorBoundary>
      {/* One per window: turns every `title` in the tree into the app's
          own tooltip. See components/ui/tooltip.tsx. */}
      <TooltipLayer />
    </QueryClientProvider>
  </React.StrictMode>,
);

// The main window is created hidden and Rust setup shows it straight away,
// before this page loads, painted the splash colour (tauri.conf.json) -
// unless the app started in the tray (`--hidden`), when it stays hidden
// until opened from there. So the splash covers the load instead of an
// invisible window hiding it. The main window keeps it until App knows who
// is signed in; the runner window has nothing to wait for.
if (Root !== App) requestAnimationFrame(hideSplash);
// Whatever happens - a command that never answers, a crash the boundary
// shows - the loading screen never outstays this.
setTimeout(hideSplash, 10_000);

requestAnimationFrame(() => {
  // Pairs with the Rust side's "set up" and "page loaded" lines: together
  // they say where a slow launch spent its time. performance.now() counts
  // from when this page started loading.
  if (Root === App) logUi(`startup: first screen drawn ${Math.round(performance.now())} ms after the page began loading`);
});
