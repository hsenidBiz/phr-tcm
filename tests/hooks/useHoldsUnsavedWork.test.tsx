import { renderHook } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { useHoldsUnsavedWork } from "../../src/hooks/useHoldsUnsavedWork";
import { unsavedWorkHeld } from "../../src/lib/unsavedWork";

vi.mock("../../src/bindings", () => ({ commands: { setUnsavedWork: vi.fn(async () => null), logUi: vi.fn(async () => null) } }));

describe("useHoldsUnsavedWork", () => {
  it("holds while there is something unsaved and lets go on unmount", () => {
    const h = renderHook(({ unsaved }) => useHoldsUnsavedWork(unsaved), { initialProps: { unsaved: false } });
    expect(unsavedWorkHeld()).toBe(false);
    h.rerender({ unsaved: true });
    expect(unsavedWorkHeld()).toBe(true);
    h.rerender({ unsaved: false });
    expect(unsavedWorkHeld()).toBe(false);
    h.rerender({ unsaved: true });
    h.unmount();
    expect(unsavedWorkHeld()).toBe(false);
  });
});
