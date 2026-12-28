// The assistant's proposed sign-in: nothing without one, the parts it
// changes marked, the reset tick box only when offered, and Approve /
// Reject reaching the right commands.

import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { setActiveEnvId } from "../../../src/lib/activeEnv";
import { afterEach, expect, test, vi } from "vitest";
import type { SignInProposalView } from "../../../src/bindings";
import { resetAppSimpleModeStore, setAppSimpleModeForTest } from "../../../src/lib/appSimpleMode";
import { toast } from "../../../src/lib/toast";
import SignInProposalNotice from "../../../src/screens/AutoRun/SignInProposalNotice";

vi.mock("../../../src/lib/toast", () => ({ toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() } }));
afterEach(() => {
  clearMocks();
  vi.clearAllMocks();
});

const VIEW: SignInProposalView = {
  address: "/login",
  steps: ['Type into textbox "Email"', 'Click button "Sign in"'],
  signed_in: 'link "Kim"',
  signed_in_in_menu: true,
  password_reset: null,
  account: "sup",
  changes: ["steps"],
  offer_reset_switch: false,
  environment: "env-a",
  proposed_ms: 5,
};

const STALE = "the sign-in recipe changed after the assistant proposed this one. Ask for a new proposal.";

type Calls = { cmd: string; args: Record<string, unknown> }[];

function mount(
  proposal: SignInProposalView | null,
  approve: () => unknown = () => null,
  reject: () => unknown = () => null,
) {
  const calls: Calls = [];
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd: String(cmd), args: a });
    if (cmd === "auto_run_sign_in_proposal") return proposal;
    if (cmd === "auto_run_approve_sign_in_proposal") return approve();
    if (cmd === "auto_run_reject_sign_in_proposal") return reject();
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <SignInProposalNotice org="acme" project="Web" />
    </QueryClientProvider>,
  );
  return calls;
}

test("renders nothing when there is no proposal", async () => {
  const calls = mount(null);
  await waitFor(() => expect(calls.some((c) => c.cmd === "auto_run_sign_in_proposal")).toBe(true));
  await new Promise((r) => setTimeout(r, 0));
  expect(screen.queryByLabelText("Proposed sign-in")).toBeNull();
});

test("shows the steps, the menu note, the account and a changes mark", async () => {
  mount(VIEW);
  expect(await screen.findByText("Proposed by the assistant")).toBeInTheDocument();
  expect(screen.getByText('Type into textbox "Email"')).toBeInTheDocument();
  expect(screen.getByText('Click button "Sign in"')).toBeInTheDocument();
  expect(screen.getByText(/inside a menu/)).toBeInTheDocument();
  expect(screen.getByText(/Tried with sup/)).toBeInTheDocument();
  expect(screen.getByTestId("changes-steps")).toHaveTextContent("changes");
  expect(screen.queryByTestId("changes-address")).toBeNull();
});

test("no reset tick box unless offered", async () => {
  mount(VIEW);
  await screen.findByText("Proposed by the assistant");
  expect(screen.queryByRole("checkbox", { name: "Also turn on Reset expired passwords" })).toBeNull();
});

test("Approve passes the tick box: true when ticked, false when not", async () => {
  const calls = mount({ ...VIEW, offer_reset_switch: true });
  const box = await screen.findByRole("checkbox", { name: "Also turn on Reset expired passwords" });
  expect(box).not.toBeChecked();
  fireEvent.click(box);
  fireEvent.click(screen.getByRole("button", { name: "Approve" }));
  await waitFor(() =>
    expect(calls.find((c) => c.cmd === "auto_run_approve_sign_in_proposal")?.args).toEqual({
      organization: "acme",
      project: "Web",
      turnOnReset: true,
      environment: "env-a",
      proposedMs: 5,
    }),
  );
});

test("Approve without ticking sends false", async () => {
  const calls = mount({ ...VIEW, offer_reset_switch: true });
  await screen.findByRole("checkbox", { name: "Also turn on Reset expired passwords" });
  fireEvent.click(screen.getByRole("button", { name: "Approve" }));
  await waitFor(() =>
    expect(calls.find((c) => c.cmd === "auto_run_approve_sign_in_proposal")?.args.turnOnReset).toBe(false),
  );
});

test("Reject calls the reject command", async () => {
  const calls = mount(VIEW);
  await screen.findByText("Proposed by the assistant");
  fireEvent.click(screen.getByRole("button", { name: "Reject" }));
  await waitFor(() =>
    expect(calls.find((c) => c.cmd === "auto_run_reject_sign_in_proposal")?.args).toEqual({
      organization: "acme",
      project: "Web",
      environment: "env-a",
      proposedMs: 5,
    }),
  );
});

test("a stale Approve shows its sentence in a toast and keeps the notice", async () => {
  mount(VIEW, () => {
    throw STALE;
  });
  await screen.findByText("Proposed by the assistant");
  fireEvent.click(screen.getByRole("button", { name: "Approve" }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(expect.stringContaining("changed after the assistant proposed")));
  expect(screen.getByText("Proposed by the assistant")).toBeInTheDocument();
});

test("an Approve that saved but could not turn the switch on shows its toast and reads the proposal again", async () => {
  const calls = mount({ ...VIEW, offer_reset_switch: true }, () => {
    throw "the sign-in was saved, but Reset expired passwords could not be turned on - turn it on in the Environments dialog";
  });
  await screen.findByText("Proposed by the assistant");
  fireEvent.click(screen.getByRole("button", { name: "Approve" }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(expect.stringContaining("could not be turned on")));
  // Saved all the same: the proposal and recipe are read again.
  await waitFor(() => expect(calls.filter((c) => c.cmd === "auto_run_sign_in_proposal").length).toBeGreaterThan(1));
});

test("Reject failing shows its toast and keeps the notice", async () => {
  mount(VIEW, undefined, () => {
    throw "the proposal could not be cleared";
  });
  await screen.findByText("Proposed by the assistant");
  fireEvent.click(screen.getByRole("button", { name: "Reject" }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(expect.stringContaining("could not be cleared")));
  expect(screen.getByText("Proposed by the assistant")).toBeInTheDocument();
});

test("the buttons and tick box are disabled while a call is pending", async () => {
  let release: () => void = () => {};
  const gate = new Promise<void>((r) => (release = r));
  mockIPC(async (cmd) => {
    if (cmd === "auto_run_sign_in_proposal") return { ...VIEW, offer_reset_switch: true };
    if (cmd === "auto_run_approve_sign_in_proposal") await gate;
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <SignInProposalNotice org="acme" project="Web" />
    </QueryClientProvider>,
  );
  await screen.findByText("Proposed by the assistant");
  fireEvent.click(screen.getByRole("button", { name: "Approve" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Approve" })).toBeDisabled());
  expect(screen.getByRole("button", { name: "Reject" })).toBeDisabled();
  expect(screen.getByRole("checkbox", { name: "Also turn on Reset expired passwords" })).toHaveAttribute("aria-disabled", "true");
  release();
});

test("a failed proposal read shows a one-line danger state", async () => {
  mockIPC((cmd) => {
    if (cmd === "auto_run_sign_in_proposal") throw "no";
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <SignInProposalNotice org="acme" project="Web" />
    </QueryClientProvider>,
  );
  expect(await screen.findByText(/could not be read/)).toBeInTheDocument();
});

test("in Basic mode the notice has no reset box, because the view does not offer it", async () => {
  setAppSimpleModeForTest(true);
  try {
    mount({ ...VIEW, offer_reset_switch: false });
    await screen.findByText("Proposed by the assistant");
    expect(screen.queryByRole("checkbox", { name: "Also turn on Reset expired passwords" })).toBeNull();
  } finally {
    resetAppSimpleModeStore();
  }
});

test("a switch of environment unticks Reset expired passwords, so it is not turned on for the new one", async () => {
  setActiveEnvId("env-a");
  mount({
    address: "https://hr.example.internal/", steps: ["Click Sign in"], signed_in: "link Kim",
    signed_in_in_menu: false, password_reset: null, account: "hr.admin", changes: [], offer_reset_switch: true,
  } as unknown as SignInProposalView);
  const box = await screen.findByRole("checkbox", { name: "Also turn on Reset expired passwords" });
  fireEvent.click(box);
  expect(box).toHaveAttribute("aria-checked", "true");
  act(() => setActiveEnvId("env-b"));
  await waitFor(() => expect(box).toHaveAttribute("aria-checked", "false"));
  localStorage.removeItem("tcm-v2-active-env");
});

// Rust may have switched before this notice has read the other environment:
// what goes back names the proposal that is on screen, and a refusal reads it
// again.
test("Approve names the proposal on screen, and a refusal reads it again", async () => {
  setActiveEnvId("env-b");
  const said = "The environment changed, so nothing was changed. Look at it again first.";
  const calls = mount(VIEW, () => {
    throw said;
  });
  await screen.findByText("Proposed by the assistant");
  fireEvent.click(screen.getByRole("button", { name: "Approve" }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(said));
  expect(calls.find((c) => c.cmd === "auto_run_approve_sign_in_proposal")?.args.environment).toBe("env-a");
  await waitFor(() => expect(calls.filter((c) => c.cmd === "auto_run_sign_in_proposal")).toHaveLength(2));
  localStorage.removeItem("tcm-v2-active-env");
});
