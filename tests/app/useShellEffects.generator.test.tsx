// A saved Test Case Generator tab is not moved while Experimental is still
// loading, and leaves for Manual Entry once it has loaded off.
import { renderHook } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { useModuleGuards } from "../../src/app/useShellEffects";
import { resetExperimentalStore, setExperimentalForTest } from "../../src/lib/experimental";
import { resetModulesStore } from "../../src/lib/modules";
import type { Module } from "../../src/lib/modules";

afterEach(() => {
  resetExperimentalStore();
  resetModulesStore();
});

test("a saved generator tab is not moved while Experimental is still loading", () => {
  resetExperimentalStore();
  const setSection = vi.fn();
  const modules = new Set<Module>();
  const { rerender } = renderHook(() =>
    useModuleGuards("test-case-generator", modules, true, false, false, setSection, false, true),
  );
  expect(setSection).not.toHaveBeenCalled();
  setExperimentalForTest(false);
  rerender();
  expect(setSection).toHaveBeenCalledWith("manual");
});
