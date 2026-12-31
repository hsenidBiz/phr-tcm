// Rows and a mocked app for the new repo's Export dialog and Sync. Every
// value is made up.

import { mockIPC } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import type { ReactNode } from "react";
import type { NewSyncRow, PrepareResult } from "../../../src/bindings";

export const CLONE = "D:\\new-clone";

export function row(case_id: number, over: Partial<NewSyncRow> = {}): NewSyncRow {
  return {
    case_id,
    title: `Case ${case_id}`,
    state: { kind: "NotInRepo" },
    prepared_at: null,
    has_script: true,
    can_prepare: true,
    problem: null,
    notes: [],
    prompt: null,
    files: [],
    ...over,
  };
}

export const ROWS: NewSyncRow[] = [
  row(10, { title: "Add a shift", notes: ["Publishes in step 6", "Needs 2 records built first"] }),
  row(11, { title: "Copy a shift", state: { kind: "HandedOver" }, prompt: "/qa-test-gen 11" }),
  row(12, { title: "Print a shift", state: { kind: "UpToDate" } }),
  row(13, { title: "Rename a shift", state: { kind: "ScriptChanged", why: "changed: steps" } }),
  row(14, { title: "Lock a shift", state: { kind: "NotLinked" } }),
  row(15, { title: "Old shift", state: { kind: "NoScript" }, has_script: false, can_prepare: false, prepared_at: "2026-10-01T10:00:00Z" }),
  row(16, { title: "Broken shift", can_prepare: false, problem: "Its script could not be read. Open it in Auto Test." }),
  row(17, { title: "Moved shift", problem: "Its area is no longer recorded in Auto Test, so the file gets no menu path." }),
  row(18, { title: "Edited shift" }),
];

export type Call = { cmd: string; args: Record<string, unknown> };

export type Opts = {
  rows?: NewSyncRow[] | (() => NewSyncRow[]);
  statesError?: () => string | null;
  /** The cases Auto Test would mark Case changed. */
  changed?: number[];
  changesFail?: boolean;
  casesFail?: boolean | (() => boolean);
  /** Deleted in Azure DevOps: a read that names one fails as a whole. */
  gone?: number[];
  settingsFail?: boolean;
  running?: unknown;
  fields?: unknown[];
  fieldsFail?: boolean;
  /** The whole answer of the case comparison, in place of `changed`. */
  compare?: () => unknown;
  prepare?: (ids: number[]) => PrepareResult | Promise<PrepareResult>;
  prepareError?: string;
  openError?: string;
  copyFails?: boolean;
  newClone?: string;
  /** Saved settings beside the new folder. */
  settings?: Record<string, unknown>;
  /** What choosing a folder saves. */
  chosen?: (path: string) => { playwright_new_clone: string };
};

export function mount(ui: ReactNode, opts: Opts = {}) {
  const calls: Call[] = [];
  const copied: string[] = [];
  let settings = { playwright_clone: "", playwright_new_clone: opts.newClone ?? CLONE, ...opts.settings };
  mockIPC(
    (cmd, raw) => {
      const args = (raw ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args });
      if (cmd === "get_app_settings") {
        if (opts.settingsFail) throw "no settings";
        return settings;
      }
      if (cmd === "pw_repo_running") return opts.running ?? null;
      if (cmd === "choose_playwright_folder") {
        settings = { ...settings, ...(opts.chosen?.(args.path as string) ?? { playwright_new_clone: args.path as string }) };
        return settings;
      }
      if (cmd === "pw_new_sync_states") {
        const why = opts.statesError?.();
        if (why) throw why;
        const rows = typeof opts.rows === "function" ? opts.rows() : (opts.rows ?? ROWS);
        const ids = args.caseIds as number[] | null;
        return ids ? rows.filter((r) => ids.includes(r.case_id)) : rows;
      }
      if (cmd === "list_test_case_fields") {
        if (opts.fieldsFail) throw { kind: "Network", message: "offline" };
        return opts.fields ?? [];
      }
      if (cmd === "test_cases_by_ids") {
        if (typeof opts.casesFail === "function" ? opts.casesFail() : opts.casesFail) throw { kind: "Network", message: "offline" };
        if ((args.ids as number[]).some((id) => opts.gone?.includes(id))) throw { kind: "NotFound" };
        return (args.ids as number[]).map((id) => ({ id, title: `Case ${id}`, steps: [], module_value: "", preconditions: "" }));
      }
      if (cmd === "auto_run_case_changes") {
        if (opts.changesFail) throw "no";
        if (opts.compare) return opts.compare();
        const asked = (args.cases as { id: number }[]).map((c) => c.id);
        return {
          changes: (opts.changed ?? []).filter((id) => asked.includes(id)).map((case_id) => ({ case_id, steps: [], preconditions: null })),
          unread: [],
          more: false,
        };
      }
      if (cmd === "pw_new_prepare") {
        if (opts.prepareError) throw opts.prepareError;
        const ids = args.caseIds as number[];
        return (
          opts.prepare?.(ids) ?? {
            cases: ids.map((id) => ({ case_id: id, title: `Case ${id}`, update: id === 13, prompt: `/qa-test-gen ${id}`, notes: [] })),
            record_error: null,
          }
        );
      }
      if (cmd === "pw_new_open_handover") {
        if (opts.openError) throw opts.openError;
        return null;
      }
      if (cmd === "plugin:clipboard-manager|write_text") {
        if (opts.copyFails) throw "denied";
        copied.push(args.text as string);
        return null;
      }
      if (cmd === "env_list") return { active: "e1", playwright_export: "e1", environments: [] };
      if (cmd === "pw_export_env") return { id: "e1", name: "Automation", is_active: true };
      return null;
    },
    { shouldMockEvents: true },
  );
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrap = (node: ReactNode) => <QueryClientProvider client={qc}>{node}</QueryClientProvider>;
  const view = render(wrap(ui));
  return { calls, copied, qc, unmount: view.unmount, rerender: (node: ReactNode) => view.rerender(wrap(node)), show: (node: ReactNode) => render(wrap(node)), of: (cmd: string) => calls.filter((c) => c.cmd === cmd) };
}
