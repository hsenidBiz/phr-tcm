import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, test, vi } from "vitest";
import AssistantEnvSwitch from "../../src/components/AssistantEnvSwitch";
import { toast } from "../../src/lib/toast";

vi.mock("../../src/lib/toast", () => ({ toast: { error: vi.fn() } }));

afterEach(() => {
  clearMocks();
  vi.clearAllMocks();
});

const NAME = "Let the assistant switch environments";
const settings = (on: boolean) => ({ close_to_tray: true, assistant_env_switch: on });

function renderIt() {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <AssistantEnvSwitch />
    </QueryClientProvider>,
  );
  return screen.getByRole("switch", { name: NAME });
}

test("cannot be used until the settings have loaded, then shows the saved value", async () => {
  mockIPC((cmd) => (cmd === "get_app_settings" ? settings(false) : null));
  const toggle = renderIt();
  expect(toggle).toBeDisabled();
  expect(toggle).toHaveClass("invisible");
  await waitFor(() => expect(toggle).toBeEnabled());
  expect(toggle).not.toHaveClass("invisible");
  expect(toggle).toHaveAttribute("aria-checked", "false");
  expect(
    screen.getByText(
      "Only to environments marked Test environment. The assistant can't create, edit or delete them.",
    ),
  ).toBeInTheDocument();
});

test("saves the choice on click", async () => {
  const saved: boolean[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "get_app_settings") return settings(true);
    if (cmd === "set_assistant_env_switch") {
      saved.push((args as { on: boolean }).on);
      return settings((args as { on: boolean }).on);
    }
  });
  const toggle = renderIt();
  await waitFor(() => expect(toggle).toBeEnabled());
  expect(toggle).toHaveAttribute("aria-checked", "true");
  fireEvent.click(toggle);
  await waitFor(() => expect(toggle).toHaveAttribute("aria-checked", "false"));
  expect(saved).toEqual([false]);
  expect(toast.error).not.toHaveBeenCalled();
});

test("goes back and says why when saving fails", async () => {
  mockIPC((cmd) => {
    if (cmd === "get_app_settings") return settings(true);
    if (cmd === "set_assistant_env_switch") throw "The setting could not be saved.";
  });
  const toggle = renderIt();
  await waitFor(() => expect(toggle).toBeEnabled());
  expect(toggle).toHaveAttribute("aria-checked", "true");
  fireEvent.click(toggle);
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith("The setting could not be saved."));
  expect(toggle).toHaveAttribute("aria-checked", "true");
});

test("says so in the row when the settings cannot be read", async () => {
  mockIPC((cmd) => {
    if (cmd === "get_app_settings") throw "settings unreadable";
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <AssistantEnvSwitch />
    </QueryClientProvider>,
  );
  expect(await screen.findByText("Could not read this setting.")).toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: NAME })).not.toBeInTheDocument();
});
