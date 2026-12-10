import type { Module } from "../../src/bindings";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, test, vi } from "vitest";
import {
  ALL_MODULES,
  hydrateModules,
  leaveTarget,
  modulesHydratedSnapshot,
  modulesSnapshot,
  resetModulesStore,
  sectionModule,
  sectionShown,
  setModule,
  SIMPLE_HIDDEN_SECTIONS,
  shouldLeaveHidden,
  subscribeModules,
  UNLOCK_ONLY_MODULES,
} from "../../src/lib/modules";
import { resetAppSimpleModeStore, setAppSimpleModeForTest } from "../../src/lib/appSimpleMode";
import { experimentalSettled, resetExperimentalStore, setExperimentalForTest } from "../../src/lib/experimental";

afterEach(() => {
  clearMocks();
  resetModulesStore();
  resetAppSimpleModeStore();
  resetExperimentalStore();
  localStorage.removeItem("tcm-v2-dev-capture");
});

test("both held-back modules are unlock-only", () => {
  expect([...UNLOCK_ONLY_MODULES].sort()).toEqual(["crystal_reports", "seeder"]);
  expect(ALL_MODULES).toContain("seeder");
  expect(sectionModule("autorun")).toBe("auto_run");
});

test("nothing is on, and nothing is hydrated, until Rust has answered", () => {
  expect(modulesSnapshot().size).toBe(0);
  expect(modulesHydratedSnapshot()).toBe(false);
});

test("hydrating reads the modules from Rust and flips hydrated", async () => {
  mockIPC((cmd) => (cmd === "modules_get" ? ["db_access", "writing_style"] : undefined));
  await hydrateModules();
  expect([...modulesSnapshot()].sort()).toEqual(["db_access", "writing_style"]);
  expect(modulesHydratedSnapshot()).toBe(true);
});

test("without the app behind it, hydrating leaves none on but still flips hydrated", async () => {
  mockIPC(() => {
    throw new Error("no IPC here");
  });
  await hydrateModules();
  expect(modulesSnapshot().size).toBe(0);
  expect(modulesHydratedSnapshot()).toBe(true);
});

test("setting a module publishes Rust's answer, cascade included, and tells subscribers", async () => {
  mockIPC((cmd) => (cmd === "modules_get" ? ["db_access", "auto_run", "playwright"] : cmd === "modules_set" ? { on: ["writing_style"], recommended: null } : undefined));
  await hydrateModules();
  const seen = vi.fn();
  const off = subscribeModules(seen);
  await setModule("db_access", false);
  // Rust answered that Auto Test and Playwright went with it.
  expect([...modulesSnapshot()]).toEqual(["writing_style"]);
  expect(seen).toHaveBeenCalledTimes(1);
  off();
});

test("a refusal from Rust is thrown and changes nothing", async () => {
  mockIPC((cmd) => {
    if (cmd === "modules_get") return ["db_access", "auto_run"];
    if (cmd === "modules_set") throw "Auto Test can't be switched off while a run is going - stop the run first.";
    return undefined;
  });
  await hydrateModules();
  await expect(setModule("auto_run", false)).rejects.toThrow("stop the run first");
  expect([...modulesSnapshot()].sort()).toEqual(["auto_run", "db_access"]);
});

test("a read that answers after a save does not undo it", async () => {
  let answer!: (v: string[]) => void;
  const pending = new Promise<string[]>((r) => {
    answer = r;
  });
  mockIPC((cmd) => (cmd === "modules_get" ? pending : cmd === "modules_set" ? { on: ["db_access"], recommended: null } : undefined));
  const read = hydrateModules();
  await setModule("db_access", true);
  answer([]);
  await read;
  expect([...modulesSnapshot()]).toEqual(["db_access"]);
});

test("capture mode reports every module on but the held-back one, hydrated, whatever Rust says", () => {
  localStorage.setItem("tcm-v2-dev-capture", "on");
  expect([...modulesSnapshot()].sort()).toEqual(ALL_MODULES.filter((m) => !UNLOCK_ONLY_MODULES.includes(m)).sort());
  expect(modulesSnapshot().has("crystal_reports")).toBe(false);
  expect(modulesSnapshot().has("seeder")).toBe(false);
  expect(modulesHydratedSnapshot()).toBe(true);
});

// Rust's answer is the effective set: a module saved on but held back on a
// machine that has not unlocked it is simply absent, so no section shows.
test("a held-back module saved on shows no section while Rust leaves it out", async () => {
  mockIPC((cmd) => (cmd === "modules_get" ? ["db_access"] : undefined));
  await hydrateModules();
  expect(sectionShown("crystal-reports")).toBe(false);
  mockIPC((cmd) => (cmd === "modules_get" ? ["db_access", "crystal_reports"] : undefined));
  await hydrateModules();
  expect(sectionShown("crystal-reports")).toBe(true);
});

test("each section belongs to its module", () => {
  expect(sectionModule("autorun")).toBe("auto_run");
  expect(sectionModule("apitemplates")).toBe("api_templates");
  expect(sectionModule("playwright")).toBe("playwright");
  expect(sectionModule("crystal-reports")).toBe("crystal_reports");
  expect(sectionModule("manual")).toBeNull();
  expect(sectionModule("settings")).toBeNull();
});

test("a section hides with its module and no other", () => {
  const some = new Set(["db_access", "auto_run"] as const);
  expect(sectionShown("autorun", some)).toBe(true);
  expect(sectionShown("apitemplates", some)).toBe(false);
  expect(sectionShown("playwright", some)).toBe(false);
  expect(sectionShown("crystal-reports", some)).toBe(false);
  expect(sectionShown("crystal-reports", new Set(["crystal_reports"] as const))).toBe(true);
  expect(sectionShown("ai", new Set())).toBe(true);
});

// A saved last tab of an off module is redirected only after the modules
// have loaded - before that the set is empty, the same as a fresh install.
test("the redirect waits for hydration before it fires", () => {
  expect(shouldLeaveHidden("autorun", false, false)).toBe(false);
  expect(shouldLeaveHidden("autorun", true, false)).toBe(false);
  expect(shouldLeaveHidden("autorun", false, true)).toBe(true);
  expect(shouldLeaveHidden("autorun", true, true)).toBe(false);
  expect(shouldLeaveHidden("manual", false, true)).toBe(false);
});

test("the redirect leaves API Templates, Playwright and Crystal Reports too, once hydration settles", () => {
  for (const s of ["apitemplates", "playwright", "crystal-reports"]) {
    expect(shouldLeaveHidden(s, false, true)).toBe(true);
    expect(shouldLeaveHidden(s, false, false)).toBe(false);
    expect(shouldLeaveHidden(s, true, true)).toBe(false);
  }
  expect(shouldLeaveHidden("ai", false, true)).toBe(false);
});

// A save that fails while the first read is still in flight must not leave
// the store unhydrated for good (the saved-tab redirect would never fire).
test("a refused save during the first hydrate still ends hydrated, with Rust's answer", async () => {
  let answer!: (v: string[]) => void;
  const pending = new Promise<string[]>((r) => {
    answer = r;
  });
  let reads = 0;
  mockIPC((cmd) => {
    if (cmd === "modules_get") {
      reads += 1;
      return reads === 1 ? pending : ["db_access"];
    }
    if (cmd === "modules_set") throw "refused";
    return undefined;
  });
  const read = hydrateModules();
  await expect(setModule("auto_run", true)).rejects.toThrow("refused");
  answer([]);
  await read;
  expect(modulesHydratedSnapshot()).toBe(true);
  expect([...modulesSnapshot()]).toEqual(["db_access"]);
});

const HIDDEN = ["manual", "import", "edit", "suites", "manage", "apitemplates", "playwright"];

test("Basic mode hides exactly seven screens, and off shows them as before", () => {
  expect([...SIMPLE_HIDDEN_SECTIONS].sort()).toEqual([...HIDDEN].sort());
  const all = new Set(ALL_MODULES);
  for (const id of HIDDEN) {
    expect(sectionShown(id, all, true)).toBe(false);
    expect(sectionShown(id, all, false)).toBe(true);
  }
  for (const id of ["view", "run", "ai", "autorun", "settings"]) {
    expect(sectionShown(id, all, true)).toBe(true);
    expect(sectionShown(id, all, false)).toBe(true);
  }
});

test("sectionShown reads the Simple store when not told", () => {
  const all = new Set(ALL_MODULES);
  expect(sectionShown("import", all)).toBe(true);
  setAppSimpleModeForTest(true);
  expect(sectionShown("import", all)).toBe(false);
});

test("leaveTarget sends a Simple-hidden screen to Auto Test and an off module to Manual Entry", () => {
  expect(leaveTarget("import", false, true, true)).toBe("autorun");
  expect(leaveTarget("import", false, false, true)).toBeNull();
  expect(leaveTarget("import", true, true, false)).toBeNull();
  expect(leaveTarget("playwright", false, true, false)).toBe("manual");
  expect(leaveTarget("playwright", false, false, false)).toBeNull();
  expect(leaveTarget("manual", true, true, true)).toBe("autorun");
  expect(leaveTarget("manual", true, true, false)).toBeNull();
  expect(leaveTarget("autorun", false, true, true)).toBe("run");
  // A remembered Playwright tab opens Auto Test in Basic mode, even with the module on.
  expect(leaveTarget("playwright", true, true, true)).toBe("autorun");
  expect(leaveTarget("playwright", true, true, false)).toBeNull();
});

test("an experimental section shows only with Experimental on and Basic mode off", () => {
  const stub = ["stub-experimental"] as const;
  const mods = new Set<Module>();
  expect(sectionShown("stub-experimental", mods, false, false, stub)).toBe(false);
  expect(sectionShown("stub-experimental", mods, false, true, stub)).toBe(true);
  expect(sectionShown("stub-experimental", mods, true, true, stub)).toBe(false);
  expect(sectionShown("manual", mods, false, false, stub)).toBe(true);
});

test("by default sectionShown reads the Experimental store", () => {
  // EXPERIMENTAL_SECTIONS is empty in Phase 1, so nothing changes for real ids.
  setExperimentalForTest(false);
  expect(sectionShown("manual")).toBe(true);
});

test("a saved generator tab leaves when Experimental is off", () => {
  setExperimentalForTest(false);
  const shown = sectionShown("test-case-generator");
  expect(shown).toBe(false);
  expect(leaveTarget("test-case-generator", shown, true, false)).toBe("manual");
  expect(leaveTarget("test-case-generator", shown, false, false)).toBeNull();
  setExperimentalForTest(true);
  expect(sectionShown("test-case-generator")).toBe(true);
  expect(leaveTarget("test-case-generator", true, true, false)).toBeNull();
  resetExperimentalStore();
});

test("a saved Skill previews tab leaves when Experimental is off", () => {
  setExperimentalForTest(false);
  const shown = sectionShown("skill-previews");
  expect(shown).toBe(false);
  expect(leaveTarget("skill-previews", shown, true, false)).toBe("manual");
  expect(leaveTarget("skill-previews", shown, false, false)).toBeNull();
  setExperimentalForTest(true);
  expect(sectionShown("skill-previews")).toBe(true);
  expect(leaveTarget("skill-previews", true, true, false)).toBeNull();
  expect(sectionShown("skill-previews", new Set(ALL_MODULES), true, true)).toBe(false);
  expect(shouldLeaveHidden("skill-previews", false, true)).toBe(true);
  resetExperimentalStore();
});

test("a saved Skill Finder tab leaves when Experimental is off", () => {
  setExperimentalForTest(false);
  const shown = sectionShown("skill-finder");
  expect(shown).toBe(false);
  expect(leaveTarget("skill-finder", shown, true, false)).toBe("manual");
  expect(leaveTarget("skill-finder", shown, false, false)).toBeNull();
  setExperimentalForTest(true);
  expect(sectionShown("skill-finder")).toBe(true);
  expect(leaveTarget("skill-finder", true, true, false)).toBeNull();
  expect(sectionShown("skill-finder", new Set(ALL_MODULES), true, true)).toBe(false);
  expect(shouldLeaveHidden("skill-finder", false, true)).toBe(true);
  resetExperimentalStore();
});

test("a saved generator tab waits for the settings", () => {
  resetExperimentalStore();
  expect(experimentalSettled()).toBe(false);
  setExperimentalForTest(false);
  expect(experimentalSettled()).toBe(true);
  resetExperimentalStore();
});
