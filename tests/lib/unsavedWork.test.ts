import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { clearUnsavedWorkAtStart, holdUnsavedWork, unsavedWorkHeld } from "../../src/lib/unsavedWork";

let said: boolean[] = [];
let logged: string[] = [];
let fail = false;

beforeEach(() => {
  said = [];
  logged = [];
  fail = false;
  mockIPC((cmd, args) => {
    if (cmd === "set_unsaved_work") {
      if (fail) throw new Error("no window");
      said.push((args as { open: boolean }).open);
    }
    if (cmd === "log_ui") logged.push((args as { message: string }).message);
    return null;
  });
});
afterEach(() => clearMocks());

describe("unsaved work", () => {
  it("is told to Rust only as the first holder arrives and the last one goes", async () => {
    const one = holdUnsavedWork();
    const two = holdUnsavedWork();
    one();
    one();
    expect(unsavedWorkHeld()).toBe(true);
    await vi.waitFor(() => expect(said).toEqual([true]));
    two();
    expect(unsavedWorkHeld()).toBe(false);
    await vi.waitFor(() => expect(said).toEqual([true, false]));
  });

  it("says false as the window starts", async () => {
    clearUnsavedWorkAtStart();
    await vi.waitFor(() => expect(said).toEqual([false]));
  });

  it("logs a send that failed and goes on to the next", async () => {
    fail = true;
    const release = holdUnsavedWork();
    await vi.waitFor(() => expect(logged.length).toBe(1));
    fail = false;
    release();
    await vi.waitFor(() => expect(said).toEqual([false]));
  });
});
