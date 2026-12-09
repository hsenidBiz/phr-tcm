import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import ExperimentalSetting from "../../../src/components/settings/ExperimentalSetting";
import { toast } from "../../../src/lib/toast";

vi.mock("../../../src/lib/toast", () => ({
  toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() },
}));

beforeEach(() => vi.clearAllMocks());
afterEach(() => {
  vi.unstubAllEnvs();
  localStorage.removeItem("tcm-v2-dev-capture");
});

function renderIt() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <ExperimentalSetting />
    </QueryClientProvider>,
  );
  return qc;
}

test("shows the switch, off by default", async () => {
  mockIPC((cmd) => (cmd === "get_app_settings" ? { experimental: false } : undefined));
  renderIt();
  const sw = await screen.findByRole("switch", { name: "Experimental features" });
  await waitFor(() => expect(sw).not.toBeDisabled());
  expect(sw).toHaveAttribute("aria-checked", "false");
  expect(screen.getAllByText("Experimental features").length).toBeGreaterThan(0);
});

test("turning it on saves through Rust and updates the cached settings", async () => {
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "get_app_settings") return { experimental: false };
    return null;
  });
  const qc = renderIt();
  const sw = await screen.findByRole("switch", { name: "Experimental features" });
  await waitFor(() => expect(sw).not.toBeDisabled());
  fireEvent.click(sw);
  await waitFor(() => expect(calls.some((c) => c.cmd === "set_experimental")).toBe(true));
  expect(calls.find((c) => c.cmd === "set_experimental")?.args).toEqual({ on: true });
  await waitFor(() =>
    expect((qc.getQueryData(["app-settings"]) as { experimental?: boolean }).experimental).toBe(true),
  );
});

test("a refused save puts the switch back and says why", async () => {
  const why = "The setting could not be saved. Settings → Logs has the details.";
  mockIPC((cmd) => {
    if (cmd === "get_app_settings") return { experimental: false };
    if (cmd === "set_experimental") throw why;
  });
  renderIt();
  const sw = await screen.findByRole("switch", { name: "Experimental features" });
  await waitFor(() => expect(sw).not.toBeDisabled());
  fireEvent.click(sw);
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(why));
  await waitFor(() => expect(sw).toHaveAttribute("aria-checked", "false"));
});

test("hidden in capture mode", () => {
  vi.stubEnv("DEV", true);
  vi.stubEnv("VITE_DOCS_CAPTURE", "1");
  localStorage.setItem("tcm-v2-dev-capture", "on");
  mockIPC((cmd) => (cmd === "get_app_settings" ? { experimental: false } : undefined));
  renderIt();
  expect(screen.queryByRole("switch", { name: "Experimental features" })).toBeNull();
});
