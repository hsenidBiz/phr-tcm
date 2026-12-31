import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { envKeys } from "../../src/lib/environments";
import { setActiveEnvId } from "../../src/lib/activeEnv";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Toaster } from "../../src/components/ui/toaster";
import { TooltipLayer } from "../../src/components/ui/tooltip";
import { disabledToolsSnapshot, MCP_TOOLS, saveDisabledTools } from "../../src/lib/mcpTools";
import AiBridge from "../../src/screens/AiBridge";
import { useAutoDbCheck } from "../../src/app/useAutoDbCheck";
import { selectedDbSnapshot, subscribeDbSettings } from "../../src/lib/dbServer";
import { ALL_MODULES, resetModulesStore, setModulesForTest } from "../../src/lib/modules";
import { resetAppSimpleModeStore, setAppSimpleModeForTest } from "../../src/lib/appSimpleMode";

afterEach(() => {
  clearMocks();
  localStorage.clear();
  resetModulesStore();
  resetAppSimpleModeStore();
});

// A fresh store has no module on. Most of this file is about a card or a row
// a module owns, so it starts with every module on; the tests about a module
// being off set their own.
beforeEach(() => {
  setModulesForTest(ALL_MODULES);
});

// jsdom has no Clipboard API - stub one that returns real Promises so
// `.then()/.catch()` chains in the component resolve/reject like the browser.
let writeText: ReturnType<typeof vi.fn>;
beforeEach(() => {
  writeText = vi.fn(() => Promise.resolve());
  Object.assign(navigator, { clipboard: { writeText } });
});

// Every existing test assumes the tab is usable, which now needs a working
// repository. The gating tests below clear it themselves.
beforeEach(() => {
  localStorage.setItem("tcm-v2-working-dir", "D:\\repo");
});

/** App mounts the automatic database check beside the tab (through the
 * bridge sync); the tab itself no longer asks. */
function AppLevelCheck() {
  useAutoDbCheck(true);
  return null;
}

function renderBridge(qc: QueryClient) {
  return render(
    <QueryClientProvider client={qc}>
      <AppLevelCheck />
      <AiBridge />
    </QueryClientProvider>,
  );
}

test("lists installed AI tools with their registered state", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [
        { id: "claude-code", name: "Claude Code", installed: true, registered_servers: ["tcm"], scope: "global" },
        { id: "vscode", name: "VS Code", installed: true, registered_servers: [], scope: "global" },
      ];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  expect(await screen.findByText("Claude Code")).toBeInTheDocument();
  expect(screen.getByText("Registered ✓")).toBeInTheDocument();
  expect(screen.getByText("VS Code")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Register" })).toBeInTheDocument();
});

test("Register invokes register_ai_tool with the tool's id", async () => {
  let registeredId: string | undefined;
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "vscode", name: "VS Code", installed: true, registered_servers: [], scope: "global" }];
    if (cmd === "register_ai_tool") {
      registeredId = (args as { id: string }).id;
      return null;
    }
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  fireEvent.click(await screen.findByRole("button", { name: "Register" }));
  await waitFor(() => expect(registeredId).toBe("vscode"));
});

test("Unregister invokes unregister_ai_tool for a registered tool", async () => {
  let unregisteredId: string | undefined;
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "claude-desktop", name: "Claude Desktop", installed: true, registered_servers: ["tcm"], scope: "global" }];
    if (cmd === "unregister_ai_tool") {
      unregisteredId = (args as { id: string }).id;
      return null;
    }
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  fireEvent.click(await screen.findByRole("button", { name: "Unregister" }));
  await waitFor(() => expect(unregisteredId).toBe("claude-desktop"));
});

test("Rescan re-runs detection and picks up a newly installed tool", async () => {
  let scans = 0;
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") {
      scans += 1;
      // Second scan sees a tool that wasn't installed at mount.
      return scans === 1
        ? [{ id: "vscode", name: "VS Code", installed: false, registered: false }]
        : [{ id: "vscode", name: "VS Code", installed: true, registered_servers: [], scope: "global" }];
    }
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  // The button reads "Scanning" mid-fetch, so its "Rescan" label is the
  // signal that the first scan finished.
  expect(
    await screen.findByText("No supported AI tools detected on this machine."),
  ).toBeInTheDocument();

  fireEvent.click(await screen.findByRole("button", { name: /Rescan/ }));
  expect(await screen.findByText("VS Code")).toBeInTheDocument();
  expect(scans).toBe(2);
});

test("the AI Tools Breakdown card names every MCP tool", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  const card = (await screen.findByText("AI Tools Breakdown")).closest("section")!;
  // The card explains what you can DECIDE. Every entry has a switch above
  // it, and the tools with no switch are not described here - a paragraph
  // about a control that does not exist is the thing this screen keeps
  // getting rid of.
  // "Find a PBI", not "Find a work item": the query filters on work item
  // type = Product Backlog Item, so it never returns a bug or a task.
  for (const label of ["Test Suites", "Run results", "Project tags", "Find a PBI", "Project wiki", "Auto Test scripts", "API templates", "Database Access"]) {
    expect(within(card).getByText(label)).toBeInTheDocument();
  }
  for (const label of [
    "Start a writing job",
    "Writing guide",
    "Bulk edits",
    "Build the run sheet",
    "Check a draft",
    "Merge slice files",
    "Auto Test guide",
  ]) {
    expect(within(card).queryByText(label), label).not.toBeInTheDocument();
  }
  // And no identifiers anywhere in it.
  expect(card.textContent).not.toMatch(/[a-z]+_[a-z]/);
});

test("the AI Tools Breakdown states the recommended way to write test cases once, before the tool list", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  const card = (await screen.findByText("AI Tools Breakdown")).closest("section")!;
  const text = card.textContent ?? "";
  expect(text).toMatch(/The best way to write test cases: ask the assistant to read the writing guide/);
  expect(text.match(/The best way to write test cases/g)).toHaveLength(1);
  // Near the top: ahead of the first tool entry.
  expect(text.indexOf("The best way to write test cases")).toBeLessThan(text.indexOf("Test Suites"));
  // Plain words: none of the internal terms the old text used.
  expect(text).not.toMatch(/(bridge|route|MCP|schema|lease|CDP|HAR|locator|endpoints?)/i);
  // The fact that nothing writes to Azure DevOps is said once, not twice.
  expect(text.match(/Azure DevOps/g)).toHaveLength(1);
});

// The AI Tools tab's own display gate, toolShown() (the module is on and not
// capture mode, for the Auto Test and API template tools), hides every render
// site - the breakdown-card entry and the numbered-list bullet - in capture
// mode. It stays out of what gets saved and registered (see
// mcpTools.test.ts). This is a documented, captured screen; off, the tests
// above and below pin that this build's ordinary behaviour is unchanged.
//
// The API templates row names no tool, and the help site documents it, so
// capture mode shows its card - with the Environment card - as every module
// on does. Only the breakdown entries stay hidden.
test("capture mode hides every mention of the Auto Test tools on the AI Tools tab, but shows the Environment card and the API templates row", async () => {
  localStorage.setItem("tcm-v2-dev-capture", "on");
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
    return [];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  await screen.findByText("Tools an assistant may use");
  expect(screen.queryByLabelText("Auto Test scripts")).not.toBeInTheDocument();
  expect(screen.queryByText("Auto Test scripts")).not.toBeInTheDocument();
  expect(screen.queryByText(/Auto Test stays something you drive by hand/)).not.toBeInTheDocument();
  // The tool row's switch is named "API templates"; the card's is not.
  expect(screen.queryByLabelText("API templates")).not.toBeInTheDocument();
  expect(screen.queryByText(/^API templates:/)).not.toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "API and network access" })).toBeInTheDocument();
  expect(screen.getByRole("switch", { name: "Change data with API templates" })).toBeInTheDocument();
  // The Network tools row is about Auto Test's tools: hidden with them.
  expect(screen.queryByRole("switch", { name: "Network tools" })).not.toBeInTheDocument();
  // Capture mode reports every module on, so the writing style card shows;
  // the old trial switch is gone.
  expect(screen.getByRole("heading", { name: "Writing style" })).toBeInTheDocument();
  expect(screen.queryByText("Test design rules")).not.toBeInTheDocument();
  // Environments exist for Auto Test, which capture mode shows, so their card
  // shows with it.
  expect(screen.getByRole("heading", { name: "Environment" })).toBeInTheDocument();
});

// Each card, and the tool rows, follow their module. Nothing is deleted:
// the cards are only hidden.
test("with every module off, only the always-there cards and tools remain", async () => {
  setModulesForTest([]);
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
    return [];
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await screen.findByText("Tools an assistant may use");
  expect(screen.queryByRole("heading", { name: "Database Access" })).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Writing style" })).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Environment" })).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "API and network access" })).not.toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Change data with API templates" })).not.toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Network tools" })).not.toBeInTheDocument();
  // No tool row of any module, and no breakdown entry for one.
  expect(screen.queryByLabelText("Auto Test scripts")).not.toBeInTheDocument();
  expect(screen.queryByLabelText("API templates")).not.toBeInTheDocument();
  expect(screen.queryByLabelText("Database Access")).not.toBeInTheDocument();
  expect(screen.queryByText(/Auto Test stays something you drive by hand/)).not.toBeInTheDocument();
  expect(screen.queryByText(/^Database Access:/)).not.toBeInTheDocument();
  // The reading tools that need no module are still switchable.
  expect(screen.getByLabelText("Project wiki")).toBeInTheDocument();
});

// A module's own card appears with the module. Its tools get no row in the
// "Tools an assistant may use" list at any point: the module being on is
// their switch.
test("each card appears with its own module and no other, and no module adds a tool row", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
    return [];
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByText("Tools an assistant may use");

  act(() => setModulesForTest(["db_access"]));
  expect(screen.getByRole("heading", { name: "Database Access" })).toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Database Access" })).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Writing style" })).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Environment" })).not.toBeInTheDocument();

  act(() => setModulesForTest(["db_access", "writing_style"]));
  expect(screen.getByRole("heading", { name: "Writing style" })).toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Environment" })).not.toBeInTheDocument();

  act(() => setModulesForTest(["db_access", "writing_style", "auto_run"]));
  expect(screen.getByRole("heading", { name: "Environment" })).toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Auto Test scripts" })).not.toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Change data with API templates" })).not.toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "API templates" })).not.toBeInTheDocument();

  act(() => setModulesForTest(["db_access", "writing_style", "auto_run", "api_templates"]));
  expect(screen.getByRole("switch", { name: "Change data with API templates" })).toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "API templates" })).not.toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Auto Test scripts" })).not.toBeInTheDocument();
});

test("the copy button writes the registration command to the clipboard", async () => {
  // copyText goes through the Tauri clipboard plugin first - capture that
  // invoke rather than the navigator fallback.
  let copied = "";
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
    if (String(cmd).startsWith("plugin:clipboard-manager|")) {
      copied = JSON.stringify(args);
      return null;
    }
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  fireEvent.click(await screen.findByText("Other tools"));
  // The exe path is filled in only once the bridge_status query resolves -
  // wait for it so the copied command isn't captured with an empty path.
  // (The path is split across sibling text nodes by JSX interpolation, so
  // match on the element's full textContent rather than a single node.)
  await waitFor(() =>
    expect(
      document.querySelector("code")?.textContent?.includes("v2.exe"),
    ).toBe(true),
  );
  // The two Copy buttons are named for what they copy.
  expect(screen.getByRole("button", { name: "Copy config" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Copy command" }));

  await waitFor(() =>
    expect(copied).toContain(
      'claude mcp add --scope project tcm -- \\"C:\\\\apps\\\\tcm\\\\v2.exe\\" --mcp',
    ),
  );
});

// The server is registered as `tcm`: assistants show its tools as
// "tcm: <tool>", so the manual-setup snippets must use the same key.
test("the manual-setup snippets name the server tcm", async () => {
  let copied = "";
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
    if (String(cmd).startsWith("plugin:clipboard-manager|")) {
      copied = JSON.stringify(args);
      return null;
    }
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  fireEvent.click(await screen.findByText("Other tools"));
  await waitFor(() =>
    expect(document.querySelector("code")?.textContent?.includes("v2.exe")).toBe(true),
  );
  expect(document.querySelector("code")?.textContent).toBe(
    'claude mcp add --scope project tcm -- "C:\\apps\\tcm\\v2.exe" --mcp',
  );
  const config = JSON.parse(document.querySelector("pre")?.textContent ?? "{}");
  expect(config).toEqual({ tcm: { command: "C:\\apps\\tcm\\v2.exe", args: ["--mcp"] } });

  fireEvent.click(screen.getByRole("button", { name: "Copy config" }));
  await waitFor(() => expect(copied).toContain('\\"tcm\\"'));
  expect(copied).not.toContain("tcm-testcases");
});

// A registration an earlier version made under the server's old name is
// not "Registered": it needs updating, and Register is what updates it.
test("a tool registered under the old name reads as needing an update", async () => {
  let registeredId: unknown;
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [
        {
          id: "claude-code", name: "Claude Code", installed: true,
          registered_servers: ["tcm-testcases"], scope: "project",
          global_registered_servers: [],
        },
      ];
    if (cmd === "register_ai_tool") {
      registeredId = (args as { id: string }).id;
      return null;
    }
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  expect(await screen.findByText("Needs updating")).toBeInTheDocument();
  expect(screen.queryByText("Registered ✓")).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Register" }));
  await waitFor(() => expect(registeredId).toBe("claude-code"));
});

// Both names in one config offer every tool twice. A scan removes nothing:
// the row stays registered, says it needs updating, and Register fixes it.
test("a tool registered under both names is flagged as needing an update", async () => {
  let registeredId: unknown;
  const calls: string[] = [];
  mockIPC((cmd, args) => {
    calls.push(String(cmd));
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [
        {
          id: "claude-code", name: "Claude Code", installed: true,
          registered_servers: ["tcm", "tcm-testcases"], scope: "project",
          global_registered_servers: [],
        },
      ];
    if (cmd === "register_ai_tool") {
      registeredId = (args as { id: string }).id;
      return null;
    }
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  expect(await screen.findByText("Registered ✓")).toBeInTheDocument();
  expect(screen.getByText("Needs updating")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Unregister" })).toBeInTheDocument();
  expect(calls).not.toContain("register_ai_tool");
  expect(calls).not.toContain("unregister_ai_tool");
  fireEvent.click(screen.getByRole("button", { name: "Register" }));
  await waitFor(() => expect(registeredId).toBe("claude-code"));
});

// An entry still in the repository's shared .mcp.json (project scope) is
// registered, but Claude Code may never start it: Register moves it to the
// person's own local scope, and the toast says what to reload.
test("a project-scope entry reads as needing an update, and Register says to restart", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [
        {
          id: "claude-code", name: "Claude Code", installed: true,
          registered_servers: ["tcm"], scope: "project",
          global_registered_servers: [], project_scope_servers: ["tcm"],
        },
      ];
    if (cmd === "register_ai_tool") return null;
  });
  render(<Toaster />);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  expect(await screen.findByText("Needs updating")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Register" }));
  expect(
    await screen.findByText("Registered. Restart Claude Code, or reload VS Code, to see the tools."),
  ).toBeInTheDocument();
});

test("a tool registered only under the current name is not flagged", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "claude-code", name: "Claude Code", installed: true, registered_servers: ["tcm"], scope: "project" }];
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  expect(await screen.findByText("Registered ✓")).toBeInTheDocument();
  expect(screen.queryByText("Needs updating")).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Register" })).not.toBeInTheDocument();
});

test("a global copy under the old name is offered for retiring too", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [
        {
          id: "claude-code", name: "Claude Code", installed: true,
          registered_servers: ["tcm"], scope: "project",
          global_registered_servers: ["tcm-testcases"],
        },
      ];
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  expect(await screen.findByText("also registered globally")).toBeInTheDocument();
  expect(screen.queryByText("Needs updating")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Retire global copies" })).toBeInTheDocument();
});

// The bridge's state itself is the badge beside the tab title
// (BridgeStatusBadge.test.tsx); the tab only has to stay usable without it.
test("the tab still renders when the status query fails", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") throw "bridge failed to start";
    if (cmd === "detect_ai_tools") return [];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  expect(await screen.findByText("Connect your AI tools")).toBeInTheDocument();
  expect(screen.queryByText("Status")).not.toBeInTheDocument();
});

// ------------------------------------------------- company database

const DB_TOOLS = [{ id: "vscode", name: "VS Code", installed: true, registered_servers: [], scope: "global" }];

/// What `db_databases` answers: who signs in and whether a password is
/// saved - never the password or a connection string.
const DATABASES = [
  {
    id: "dev-read", label: "Dev - read only", shipped: true, server: "sgdev01db02.cloud", port: null,
    database: "hrmmain", user: "sgdev01db02_readonly", trust_cert: true, has_password: true, customised: false,
  },
  {
    id: "dev-login", label: "Dev - dev login", shipped: true, server: "sgdev01db01.cloud", port: null,
    database: "hrmmain", user: "sgdev01db01_devlogin", trust_cert: true, has_password: true, customised: false,
  },
  {
    id: "qa-read", label: "QA - read only", shipped: true, server: "sgqa01db01.cloud", port: null,
    database: "hrmmain", user: "sgqa01db01_readonly", trust_cert: true, has_password: true, customised: false,
  },
  {
    id: "own", label: "Your own database", shipped: false, server: "", port: null,
    database: "", user: "", trust_cert: false, has_password: false, customised: false,
  },
];

/// What the server said about each login (`db_write_verdicts`): the dev login
/// can create, update and delete, the others can only read. A name proves
/// nothing - these answers are what the switch follows.
const CHECKED_AT = Date.parse("2026-11-23T09:00:00Z");
const verdict = (can_write: boolean) => ({
  can_write,
  checked_at: CHECKED_AT,
  reason: can_write ? "This login can create, update and delete." : "This login can only read this database.",
});
const VERDICTS: { id: string; check: ReturnType<typeof verdict> }[] = [
  { id: "dev-login", check: verdict(true) },
  { id: "dev-read", check: verdict(false) },
  { id: "qa-read", check: verdict(false) },
];

/// `db_write_verdicts` and `db_check_write` answered from `VERDICTS`.
function verdictAnswer(cmd: string, args: unknown): unknown {
  if (cmd === "db_write_verdicts") return VERDICTS;
  if (cmd === "db_check_write") return VERDICTS.find((v) => v.id === (args as { id: string }).id)?.check;
  return undefined;
}

function dbMocks(extra: (cmd: string, args: unknown) => unknown = () => undefined) {
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") return DB_TOOLS;
    if (cmd === "db_databases") return extra(cmd, args) ?? DATABASES;
    if (cmd.startsWith("db_") && verdictAnswer(cmd, args) !== undefined) return verdictAnswer(cmd, args);
    return extra(cmd, args);
  });
}

function dbCard(): HTMLElement {
  return screen.getByRole("heading", { name: "Database Access" }).closest("section")!;
}

/// Opens Manage databases from the card and answers its dialog.
async function openManage(): Promise<HTMLElement> {
  fireEvent.click(await within(dbCard()).findByRole("button", { name: /^Manage databases/ }));
  return screen.findByRole("dialog", { name: "Manage databases" });
}

/// The database tools have no row in the tool list, so the card must not send
/// a person looking for one.
test("the database card says its tools are on with the module, not with a row in the tool list", async () => {
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByRole("combobox", { name: "Database" });
  const text = dbCard().textContent ?? "";
  expect(text).toMatch(/on while the Database Access module is on/);
  expect(text).not.toMatch(/tool list/);
});

/// The card is which database, its login, whether it may write, and the way
/// into the list. The login itself lives in Rust: nothing on the card can
/// show or take one.
test("the database card is a picker, a login line, the write switch and a Manage databases button", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  const picker = await screen.findByRole("combobox", { name: "Database" });
  await waitFor(() => expect(picker).toHaveTextContent("Dev - read only"));
  const card = dbCard();
  expect(within(card).getByText("Signs in as sgdev01db02_readonly")).toBeInTheDocument();
  // The button counts the saved databases.
  expect(within(card).getByRole("button", { name: `Manage databases (${DATABASES.length})` })).toBeInTheDocument();
  // The list itself is not on the card: no row, no Edit, no Add.
  for (const d of DATABASES) {
    expect(within(card).queryByRole("button", { name: `Edit ${d.label}` })).not.toBeInTheDocument();
  }
  expect(within(card).queryByRole("button", { name: "Add database" })).not.toBeInTheDocument();
  expect(within(card).queryByRole("button", { name: "Manage credentials" })).not.toBeInTheDocument();
  // dev-read can only read, so the write switch is not on the card at all.
  expect(within(card).queryByRole("switch", { name: "Create, update and delete" })).not.toBeInTheDocument();

  expect(within(card).queryByText("Edit as one string")).not.toBeInTheDocument();
  expect(within(card).queryByText("CONNECTION_STRING")).not.toBeInTheDocument();
  for (const gone of [
    "Database host",
    "Database port",
    "Database name",
    "Database user",
    "Database password",
    "Connection string",
  ]) {
    expect(screen.queryByLabelText(gone)).not.toBeInTheDocument();
  }
  expect(card.querySelector('input[type="password"]')).toBeNull();
});

/// One compact row per database: the name, then database and server, then
/// what the server said the login may do, with the time on hover.
test("Manage databases lists every database with its status and Recheck", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  const calls = ownDbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const dialog = await openManage();
  expect(await within(dialog).findByText("Staging")).toBeInTheDocument();
  expect(within(dialog).getByText("HR · sql.staging")).toBeInTheDocument();
  expect(within(dialog).getByText("hrmmain · sgdev01db02.cloud")).toBeInTheDocument();
  expect(within(dialog).getByText("Not set up yet")).toBeInTheDocument();

  // Statuses: the dev login can write, the others only read, and one never
  // asked says so. The checked time is on hover.
  const row = (name: string) => within(dialog).getByText(name).closest("li")!;
  await waitFor(() => expect(within(row("Dev - dev login")).getByText("Can write")).toBeInTheDocument());
  expect(within(row("Dev - read only")).getByText("Read only")).toBeInTheDocument();
  expect(within(row("Staging")).getByText("Not checked")).toBeInTheDocument();
  expect(within(row("Dev - dev login")).getByText("Can write")).toHaveAttribute(
    "title",
    `Checked ${new Date(CHECKED_AT).toLocaleString()}`,
  );

  // Recheck asks the server about that database only.
  fireEvent.click(within(dialog).getByRole("button", { name: "Recheck Dev - read only" }));
  await waitFor(() => expect(calls.filter((c) => c.cmd === "db_check_write")).toHaveLength(1));
  expect(calls.find((c) => c.cmd === "db_check_write")!.args).toEqual({ id: "dev-read" });
});

test("Manage databases filters by name or server", async () => {
  ownDbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const dialog = await openManage();
  await within(dialog).findByText("Staging");
  const filter = within(dialog).getByRole("textbox", { name: "Filter databases" });
  fireEvent.change(filter, { target: { value: "sql.stag" } });
  expect(within(dialog).getByText("Staging")).toBeInTheDocument();
  expect(within(dialog).queryByText("Dev - read only")).not.toBeInTheDocument();
  fireEvent.change(filter, { target: { value: "QA" } });
  expect(within(dialog).getByText("QA - read only")).toBeInTheDocument();
  expect(within(dialog).queryByText("Staging")).not.toBeInTheDocument();
  fireEvent.change(filter, { target: { value: "zzz" } });
  expect(within(dialog).getByText("No database matches that filter.")).toBeInTheDocument();
});

test("a database with no login saved says so", async () => {
  localStorage.setItem("tcm-v2-db-selected", "own");
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  expect(await screen.findByText("No login saved")).toBeInTheDocument();
});

/// Choosing a database is what decides which one the tools run on, so it
/// has to reach the store App pushes from.
test("choosing a database stores its id and tells the bridge subscribers", async () => {
  const told = vi.fn();
  const stop = subscribeDbSettings(told);
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  fireEvent.click(await screen.findByRole("combobox", { name: "Database" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA - read only" }));

  expect(localStorage.getItem("tcm-v2-db-selected")).toBe("qa-read");
  expect(selectedDbSnapshot()).toBe("qa-read");
  expect(told).toHaveBeenCalled();
  expect(await screen.findByText("Signs in as sgqa01db01_readonly")).toBeInTheDocument();
  stop();
});

test("a shipped database's Edit opens its login, with no name to change", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  const manage = await openManage();
  fireEvent.click(await within(manage).findByRole("button", { name: "Edit Dev - dev login" }));
  const dialog = await screen.findByRole("dialog", { name: "Credentials for Dev - dev login" });
  expect(within(dialog).queryByRole("textbox", { name: "Name" })).not.toBeInTheDocument();
  // Editing a database does not choose it.
  expect(selectedDbSnapshot()).toBe("dev-read");
});

test("with no database chosen every login can still be edited", async () => {
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const edit = await within(await openManage()).findByRole("button", { name: "Edit QA - read only" });
  expect(edit).not.toBeDisabled();
  fireEvent.click(edit);
  expect(await screen.findByRole("dialog", { name: "Credentials for QA - read only" })).toBeInTheDocument();
});

// ------------------------------------------------- your own databases

const STAGING = {
  id: "custom-1a2b3c4d", label: "Staging", shipped: false, server: "sql.staging", port: null,
  database: "HR", user: "tester", trust_cert: false, has_password: true, customised: true,
};

function ownDbMocks(extra: (cmd: string, args: unknown) => unknown = () => undefined) {
  const calls: { cmd: string; args: unknown }[] = [];
  let list = [...DATABASES, STAGING];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") return DB_TOOLS;
    if (cmd === "db_databases") return list;
    if (cmd.startsWith("db_") && verdictAnswer(cmd, args) !== undefined) return verdictAnswer(cmd, args);
    const answer = extra(cmd, args);
    if (cmd === "db_remove_custom") list = list.filter((d) => d.id !== (args as { id: string }).id);
    return answer;
  });
  return calls;
}

/// Each of your own databases is listed with Edit and Delete, so neither
/// needs it chosen above - choosing one moves the active environment to it.
test("your own databases are listed in the dialog with Edit and Delete", async () => {
  ownDbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const card = await openManage();
  expect(await within(card).findByText("Staging")).toBeInTheDocument();
  expect(within(card).getByRole("button", { name: "Edit Staging" })).toBeInTheDocument();
  expect(within(card).getByRole("button", { name: "Delete Staging" })).toBeInTheDocument();
  // A shipped one is listed with Edit, but can never be deleted.
  expect(within(card).getByRole("button", { name: "Edit Dev - read only" })).toBeInTheDocument();
  expect(within(card).queryByRole("button", { name: "Delete Dev - read only" })).not.toBeInTheDocument();

  fireEvent.click(within(card).getByRole("button", { name: "Edit Staging" }));
  const dialog = await screen.findByRole("dialog", { name: "Credentials for Staging" });
  expect(within(dialog).getByRole("textbox", { name: "Name" })).toHaveValue("Staging");
});

/// A saved login may be allowed to do something the old one was not, so the
/// server is asked again about that database as soon as the save lands.
test("saving a login in Manage databases asks the server about it again", async () => {
  const calls = ownDbMocks((cmd) => {
    if (cmd === "save_db_credentials") return STAGING;
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const manage = await openManage();
  fireEvent.click(await within(manage).findByRole("button", { name: "Edit Staging" }));
  const dialog = await screen.findByRole("dialog", { name: "Credentials for Staging" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(calls.filter((c) => c.cmd === "db_check_write")).toHaveLength(1));
  expect(calls.find((c) => c.cmd === "db_check_write")!.args).toEqual({ id: STAGING.id });
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Credentials for Staging" })).not.toBeInTheDocument());
});

test("Add database opens an empty form whose name the command requires, said inline", async () => {
  const calls = ownDbMocks((cmd) => {
    if (cmd === "db_add_custom") throw "Enter a name for the database.";
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  fireEvent.click(await within(await openManage()).findByRole("button", { name: "Add database" }));
  const dialog = await screen.findByRole("dialog", { name: "Add a database" });
  expect(within(dialog).getByRole("textbox", { name: "Name" })).toHaveValue("");
  fireEvent.change(within(dialog).getByRole("textbox", { name: "Server" }), { target: { value: "h" } });
  fireEvent.change(within(dialog).getByRole("textbox", { name: "Database" }), { target: { value: "d" } });
  fireEvent.change(within(dialog).getByRole("textbox", { name: "User" }), { target: { value: "u" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Add" }));
  expect(await within(dialog).findByText("Enter a name for the database.")).toBeInTheDocument();
  expect(screen.getByRole("dialog", { name: "Add a database" })).toBeInTheDocument();
  expect(calls.find((c) => c.cmd === "db_add_custom")!.args).toMatchObject({ label: "" });
});

test("an added database joins the list without being chosen", async () => {
  let added = false;
  const calls = ownDbMocks((cmd) => {
    if (cmd === "db_add_custom") {
      added = true;
      return { ...STAGING, id: "custom-99999999", label: "QA box" };
    }
  });
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  fireEvent.click(await within(await openManage()).findByRole("button", { name: "Add database" }));
  const dialog = await screen.findByRole("dialog", { name: "Add a database" });
  fireEvent.change(within(dialog).getByRole("textbox", { name: "Name" }), { target: { value: "QA box" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Add" }));
  await waitFor(() => expect(added).toBe(true));
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Add a database" })).not.toBeInTheDocument());
  // The list is asked again; the choice above is untouched.
  await waitFor(() => expect(calls.filter((c) => c.cmd === "db_databases").length).toBeGreaterThan(1));
  expect(localStorage.getItem("tcm-v2-db-selected")).toBe("dev-read");
});

test("Delete asks first, and a database an environment uses shows the refusal inline", async () => {
  const refusal = '"Staging" is used by the environment "QA" - pick another database for it first';
  const calls = ownDbMocks((cmd) => {
    if (cmd === "db_remove_custom") throw refusal;
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const card = await openManage();
  fireEvent.click(await within(card).findByRole("button", { name: "Delete Staging" }));
  expect(await within(card).findByText(/Its saved login is deleted from this machine/)).toBeInTheDocument();
  expect(calls.some((c) => c.cmd === "db_remove_custom")).toBe(false);

  fireEvent.click(within(card).getByRole("button", { name: "Remove" }));
  expect(await within(card).findByText(refusal)).toBeInTheDocument();
  expect(calls.find((c) => c.cmd === "db_remove_custom")!.args).toEqual({ id: STAGING.id });
  // Refused means still there.
  expect(within(card).getByText("Staging")).toBeInTheDocument();
});

test("Keep backs out of deleting a database without sending anything", async () => {
  const calls = ownDbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const card = await openManage();
  fireEvent.click(await within(card).findByRole("button", { name: "Delete Staging" }));
  fireEvent.click(await within(card).findByRole("button", { name: "Keep" }));
  expect(within(card).queryByRole("button", { name: "Remove" })).not.toBeInTheDocument();
  expect(calls.some((c) => c.cmd === "db_remove_custom")).toBe(false);
});

/// A choice naming a database that is gone would point the tools at an id
/// nothing knows: removing the chosen one leaves no database chosen.
test("removing the chosen database clears the card's choice", async () => {
  ownDbMocks((cmd) => (cmd === "db_remove_custom" ? null : undefined));
  localStorage.setItem("tcm-v2-db-selected", STAGING.id);
  const told = vi.fn();
  const stop = subscribeDbSettings(told);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const picker = await screen.findByRole("combobox", { name: "Database" });
  await waitFor(() => expect(picker).toHaveTextContent("Staging"));

  const manage = await openManage();
  fireEvent.click(within(manage).getByRole("button", { name: "Delete Staging" }));
  fireEvent.click(await within(manage).findByRole("button", { name: "Remove" }));
  await waitFor(() => expect(selectedDbSnapshot()).toBe(""));
  expect(localStorage.getItem("tcm-v2-db-selected")).toBeNull();
  expect(told).toHaveBeenCalled();
  await waitFor(() => expect(within(manage).queryByText("HR · sql.staging")).not.toBeInTheDocument());
  expect(within(dbCard()).queryByText(/^Signs in as /)).not.toBeInTheDocument();
  stop();
});

test("removing another database leaves the card's choice alone", async () => {
  ownDbMocks((cmd) => (cmd === "db_remove_custom" ? null : undefined));
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const manage = await openManage();
  fireEvent.click(await within(manage).findByRole("button", { name: "Delete Staging" }));
  fireEvent.click(await within(manage).findByRole("button", { name: "Remove" }));
  await waitFor(() => expect(within(manage).queryByText("HR · sql.staging")).not.toBeInTheDocument());
  expect(selectedDbSnapshot()).toBe("dev-read");
});

// ------------------------------------------------- working repository gate

/// Several repositories can be saved; the dot picks the CURRENT one, and
/// switching it re-detects against that repository's own configs.
test("saved repositories are listed and switching the current one re-detects", async () => {
  localStorage.removeItem("tcm-v2-working-dir");
  localStorage.setItem(
    "tcm-v2-repositories",
    JSON.stringify([
      { path: "D:\\repo", enabled: true },
      { path: "E:\\other", enabled: true },
    ]),
  );
  localStorage.setItem("tcm-v2-current-repo", "D:\\repo");
  const detectArgs: Array<{ workingDir: string | null }> = [];
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") {
      detectArgs.push(args as { workingDir: string | null });
      return [{ id: "cursor", name: "Cursor", installed: true, registered_servers: [], scope: "project" }];
    }
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);
  expect(await screen.findByText("Cursor")).toBeInTheDocument();
  expect(screen.getByText("D:\\repo")).toBeInTheDocument();
  expect(screen.getByText("E:\\other")).toBeInTheDocument();
  expect(screen.getByRole("radio", { name: "Use D:\\repo" })).toHaveAttribute("aria-checked", "true");
  expect(detectArgs.map((a) => a.workingDir)).toEqual(["D:\\repo"]);

  fireEvent.click(screen.getByRole("radio", { name: "Use E:\\other" }));
  await waitFor(() => expect(detectArgs.map((a) => a.workingDir)).toContain("E:\\other"));
  expect(localStorage.getItem("tcm-v2-current-repo")).toBe("E:\\other");
});

/// The current repository's switch is the off switch for the AI tooling:
/// off closes the gate without forgetting the folder, on reopens it.
test("switching the current repository's AI tools off closes the gate", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "cursor", name: "Cursor", installed: true, registered_servers: [], scope: "project" }];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);
  expect(await screen.findByText("Cursor")).toBeInTheDocument();

  fireEvent.click(screen.getByLabelText("AI tools for D:\\repo"));
  await waitFor(() => expect(screen.queryByText("Cursor")).not.toBeInTheDocument());
  expect(screen.queryByRole("button", { name: "Register" })).not.toBeInTheDocument();
  // Still listed - paused, not forgotten.
  expect(screen.getByText("D:\\repo")).toBeInTheDocument();

  fireEvent.click(screen.getByLabelText("AI tools for D:\\repo"));
  expect(await screen.findByText("Cursor")).toBeInTheDocument();
});

test("Remove drops a repository from the list and deselects it", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "cursor", name: "Cursor", installed: true, registered_servers: [], scope: "project" }];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);
  expect(await screen.findByText("Cursor")).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Remove D:\\repo" }));
  await waitFor(() => expect(screen.queryByText("D:\\repo")).not.toBeInTheDocument());
  expect(screen.queryByText("Cursor")).not.toBeInTheDocument();
  expect(localStorage.getItem("tcm-v2-repositories")).toBeNull();
  expect(await screen.findByRole("button", { name: /add repository/i })).toBeInTheDocument();
});

test("without a working repository only the picker is offered", async () => {
  localStorage.removeItem("tcm-v2-working-dir");
  let detected = 0;
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") {
      detected += 1;
      return [{ id: "claude-code", name: "Claude Code", installed: true, registered_servers: [], scope: "global" }];
    }
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  expect(await screen.findByText("Working repositories")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /add repository/i })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Register" })).not.toBeInTheDocument();
  expect(screen.queryByText("Connect your AI tools")).not.toBeInTheDocument();
  expect(detected).toBe(0);
});

test("picking a folder unlocks the tab and detection runs against it", async () => {
  localStorage.removeItem("tcm-v2-working-dir");
  const detectArgs: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "plugin:dialog|open") return "D:\\repo";
    if (cmd === "detect_ai_tools") {
      detectArgs.push(args);
      return [{ id: "claude-code", name: "Claude Code", installed: true, registered_servers: [], scope: "project" }];
    }
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  fireEvent.click(await screen.findByRole("button", { name: /add repository/i }));
  expect(await screen.findByText("Claude Code")).toBeInTheDocument();
  expect(localStorage.getItem("tcm-v2-current-repo")).toBe("D:\\repo");
  expect(detectArgs[0]).toMatchObject({ workingDir: "D:\\repo" });
  expect(screen.getByText("in this repo")).toBeInTheDocument();
});

/// Registering writes this repository's command files, so it has to be told
/// which tools are switched off - otherwise registering hands back the
/// commands for tools the user turned off on this very tab.
/// Machine-wide registration is the pre-per-repo behaviour, kept as an
/// explicit choice for a machine that does not work from a repository:
/// Settings has to allow it, the card then offers it, and choosing it is
/// the one way past the repository gate.
test("with machine-wide allowed, choosing it lifts the gate and registers globally", async () => {
  localStorage.removeItem("tcm-v2-working-dir");
  localStorage.setItem("tcm-v2-ai-global-allowed", "on");
  const detectArgs: unknown[] = [];
  let registered: unknown;
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") {
      detectArgs.push(args);
      return [{ id: "claude-code", name: "Claude Code", installed: true, registered_servers: [], scope: "global" }];
    }
    if (cmd === "register_ai_tool") {
      registered = args;
      return null;
    }
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  // Still gated: the choice defaults to the repository.
  expect(await screen.findByRole("button", { name: "Machine-wide" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Register" })).not.toBeInTheDocument();
  expect(detectArgs).toHaveLength(0);

  fireEvent.click(screen.getByRole("button", { name: "Machine-wide" }));
  expect(await screen.findByText("Claude Code")).toBeInTheDocument();
  expect(detectArgs[0]).toMatchObject({ workingDir: null });
  expect(screen.getByText("global")).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Register" }));
  await waitFor(() =>
    expect(registered).toMatchObject({ id: "claude-code", workingDir: null, global: true }),
  );
  expect(localStorage.getItem("tcm-v2-ai-scope")).toBe("global");
});

test("without the Settings switch, the machine-wide choice is not offered", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "cursor", name: "Cursor", installed: true, registered_servers: [], scope: "project" }];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  expect(await screen.findByText("Cursor")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Machine-wide" })).not.toBeInTheDocument();
  expect(screen.queryByText("Register in:")).not.toBeInTheDocument();
});

test("Register passes the working repository and the disabled tools along", async () => {
  // A tool that can still be switched: optimize_cases is always on now,
  // so a saved list naming it is ignored on load.
  localStorage.setItem("tcm-v2-mcp-disabled", JSON.stringify(["get_tags"]));
  let seen: unknown;
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "cursor", name: "Cursor", installed: true, registered_servers: [], scope: "project" }];
    if (cmd === "register_ai_tool") {
      seen = args;
      return null;
    }
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  fireEvent.click(await screen.findByRole("button", { name: "Register" }));
  await waitFor(() =>
    expect(seen).toMatchObject({
      id: "cursor",
      workingDir: "D:\\repo",
      disabledTools: ["get_tags"],
    }),
  );
});

// ------------------------------------------- leftover global registrations

test("a leftover global registration is surfaced and can be retired", async () => {
  let retired: unknown;
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [
        {
          id: "claude-code", name: "Claude Code", installed: true,
          registered_servers: ["tcm"], scope: "project",
          global_registered_servers: ["tcm"],
        },
      ];
    if (cmd === "retire_global_registrations") {
      retired = args;
      return null;
    }
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  expect(await screen.findByText("also registered globally")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Retire global copies" }));
  await waitFor(() => expect(retired).toMatchObject({ id: "claude-code" }));
});

test("a tool with nothing left globally is not offered the retire button", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [
        {
          id: "claude-code", name: "Claude Code", installed: true,
          registered_servers: ["tcm"], scope: "project",
          global_registered_servers: [],
        },
      ];
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  expect(await screen.findByText("Claude Code")).toBeInTheDocument();
  expect(screen.queryByText("also registered globally")).not.toBeInTheDocument();
  expect(
    screen.queryByRole("button", { name: "Retire global copies" }),
  ).not.toBeInTheDocument();
});

test("a tool with no project config is labelled global", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "windsurf", name: "Windsurf", installed: true, registered_servers: ["tcm"], scope: "global" }];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  expect(await screen.findByText("Windsurf")).toBeInTheDocument();
  expect(screen.getByText("global")).toBeInTheDocument();
});

test("the tool list offers only the switchable tools, by their human names", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
    return [];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);
  await screen.findByText("Tools an assistant may use");
  const toolSection = screen.getByText("Tools an assistant may use").closest("section")!;
  // Not one identifier anywhere in this card: the screen names tools the
  // way a person would say them.
  expect(toolSection.textContent).not.toMatch(/[a-z]+_[a-z]/);
  // The always-on tools carry no switch, so they are not offered here. A
  // row that cannot be changed was a control that did nothing.
  expect(within(toolSection).queryByText("Start a writing job")).not.toBeInTheDocument();
  expect(within(toolSection).queryByText("Bulk edits")).not.toBeInTheDocument();
  expect(within(toolSection).queryByText("Build the run sheet")).not.toBeInTheDocument();
  expect(within(toolSection).queryByText("Check a draft")).not.toBeInTheDocument();
  expect(within(toolSection).queryByText("Merge slice files")).not.toBeInTheDocument();
  expect(screen.queryByText("always on")).not.toBeInTheDocument();
  // Five rows, with every module on: the wiki search and its page reader
  // share one switch, so do the suite search and its case reader. The tools
  // of a module (Auto Test, API templates, Database Access and the
  // rest) have no row: the module being on is their switch.
  expect(screen.getByLabelText("Project tags")).toBeInTheDocument();
  expect(screen.getByLabelText("Project wiki")).toBeInTheDocument();
  expect(screen.getByLabelText("Test Suites")).toBeInTheDocument();
  expect(screen.getByLabelText("Run results")).toBeInTheDocument();
  expect(screen.getByLabelText("Find a PBI")).toBeInTheDocument();
  for (const label of ["Auto Test scripts", "API templates", "Database Access", "Crystal Reports"]) {
    expect(within(toolSection).queryByText(label), label).not.toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: label }), label).not.toBeInTheDocument();
  }
  expect(within(toolSection).getAllByRole("switch")).toHaveLength(5);
  expect(within(toolSection).getByText("5 of 5 on")).toBeInTheDocument();
});

test("the breakdown names the Crystal Reports tools only while that module is on", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
    return [];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);
  await screen.findByText("Tools an assistant may use");
  const entry = [...document.querySelectorAll("li")].find((li) => li.textContent?.startsWith("Crystal Reports —"));
  expect(entry, "the breakdown has a Crystal Reports entry").toBeTruthy();
  expect(entry!.textContent).toMatch(/saved over the file at once/);
});

test("the API templates breakdown says the assistant maps a module's stages and checks the order before a run", async () => {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
    return [];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);
  await screen.findByText("Tools an assistant may use");
  const entry = [...document.querySelectorAll("li")].find((li) => li.textContent?.startsWith("API templates —"))!;
  expect(entry, "the API templates breakdown entry").toBeTruthy();
  expect(entry.textContent).toMatch(/flow/i);
  expect(entry.textContent).toMatch(/stage/i);
  // The stage checks read the database, so they need the Database Access module on.
  expect(entry.textContent).toMatch(/need the Database Access module on/);
  expect(entry.textContent).not.toMatch(/[a-z]+_[a-z]/);
});

/// Switching a row off sends every tool name the row carries, and only those.
test("switching the Project wiki row off sends both of its tool names in the disabled list", async () => {
  let seen: unknown;
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "cursor", name: "Cursor", installed: true, registered_servers: [], scope: "project" }];
    if (cmd === "register_ai_tool") {
      seen = args;
      return null;
    }
    return [];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);

  fireEvent.click(await screen.findByLabelText("Project wiki"));

  fireEvent.click(await screen.findByRole("button", { name: "Register" }));
  await waitFor(() =>
    expect(seen).toMatchObject({
      id: "cursor",
      workingDir: "D:\\repo",
    }),
  );
  const disabledTools = (seen as { disabledTools: string[] }).disabledTools;
  expect([...disabledTools].sort()).toEqual(["get_wiki_page", "search_wiki"]);
});

/// A list saved before a module's tools lost their switches can still name
/// them. Registering must not send them: a module that is on offers all its
/// tools, and there is no switch left to turn one back on.
test("a saved list naming a module's tools registers without them", async () => {
  localStorage.setItem(
    "tcm-v2-mcp-disabled",
    JSON.stringify(["db_query", "db_lookup", "save_autorun_script", "list_api_templates", "record_quirk", "get_tags"]),
  );
  let seen: unknown;
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "cursor", name: "Cursor", installed: true, registered_servers: [], scope: "project" }];
    if (cmd === "register_ai_tool") {
      seen = args;
      return null;
    }
    return [];
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  expect(await screen.findByLabelText("Project tags")).not.toBeChecked();
  fireEvent.click(await screen.findByRole("button", { name: "Register" }));
  await waitFor(() => expect(seen).toMatchObject({ id: "cursor" }));
  expect((seen as { disabledTools: string[] }).disabledTools).toEqual(["get_tags"]);
});

// --------------------------------------------- the database tools' switches

/// The card is about the database the app's OWN tools use, and nothing
/// else: no second server to point at, and no switch in Settings to bring
/// one back.
test("the database card offers no separate database server", async () => {
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  expect(await screen.findByRole("combobox", { name: "Database" })).toBeInTheDocument();
  const card = dbCard();
  for (const gone of ["Database server path", "Database type", "Schema filter"]) {
    expect(screen.queryByLabelText(gone)).not.toBeInTheDocument();
  }
  expect(within(card).queryByRole("button", { name: /register/i })).not.toBeInTheDocument();
  expect(card.textContent).not.toMatch(/MCP server|DBMCPServer|Unregister/);
  expect(within(card).getByRole("button", { name: "Forget login settings" })).toBeInTheDocument();
});

// ------------------------------------- the old database server's leftovers

type Removal = { id: string; workingDir: string | null; global: boolean };

/// Every command and log line the quiet cleanup produces, from one mock.
function legacyMocks(tools: unknown[], removal: (args: Removal) => unknown = () => null) {
  const removed: Removal[] = [];
  const logged: string[] = [];
  let scans = 0;
  mockIPC((cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") {
      scans += 1;
      return tools;
    }
    if (cmd === "db_databases") return DATABASES;
    if (cmd === "db_write_verdicts") return VERDICTS;
    if (cmd === "log_ui") {
      logged.push((args as { message: string }).message);
      return null;
    }
    if (cmd === "remove_legacy_db_server") {
      const a = args as Removal;
      removed.push({ id: a.id, workingDir: a.workingDir, global: a.global });
      return removal(a);
    }
  });
  return { removed, logged, scans: () => scans };
}

/// An earlier version could register a separate database server with a
/// tool. The tab removes that entry by itself - only from the tools that
/// still list it, through the repository config the scan read - logs it,
/// and says nothing about it anywhere on screen.
test("a tool still carrying the old database server has it removed quietly", async () => {
  const { removed, logged } = legacyMocks([
    { id: "claude-code", name: "Claude Code", installed: true, registered_servers: ["tcm", "phr-db-mcp"], scope: "project" },
    { id: "vscode", name: "VS Code", installed: true, registered_servers: ["tcm"], scope: "project" },
    { id: "cursor", name: "Cursor", installed: true, registered_servers: [], scope: "project" },
  ]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  render(<Toaster />);

  await waitFor(() => expect(removed).toEqual([{ id: "claude-code", workingDir: "D:\\repo", global: false }]));
  await waitFor(() =>
    expect(logged).toContain("AI tools: removed the old database server from claude-code (project config)"),
  );
  // Our own server is still shown as registered, on both tools that have it.
  expect(screen.getAllByText("Registered ✓")).toHaveLength(2);
  // Nothing on screen names the old server - no notice, no button, no toast,
  // not even an accessible name or a tooltip.
  expect(document.body.textContent).not.toMatch(/phr|old database server|still registered/i);
  for (const el of document.querySelectorAll("[aria-label], [title]")) {
    expect(`${el.getAttribute("aria-label") ?? ""} ${el.getAttribute("title") ?? ""}`).not.toMatch(/phr/i);
  }
  expect(removed).toHaveLength(1);
});

/// A failed removal is logged and left for the next scan: never retried in
/// a loop, and never shown. A new scan (Rescan) tries once more - once.
test("a failed removal is logged once per scan and never loops", async () => {
  const { removed, logged, scans } = legacyMocks(
    [{ id: "vscode", name: "VS Code", installed: true, registered_servers: ["phr-db-mcp"], scope: "project" }],
    () => {
      throw "failed to read D:\\repo\\.vscode\\mcp.json: access denied";
    },
  );
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  render(<Toaster />);

  await waitFor(() => expect(logged.some((m) => m.startsWith("AI tools: could not remove"))).toBe(true));
  // Give a loop every chance to show itself.
  await new Promise((r) => setTimeout(r, 300));
  expect(removed).toHaveLength(1);
  expect(scans()).toBe(1);
  expect(document.body.textContent).not.toMatch(/phr|could not remove|access denied/i);

  fireEvent.click(screen.getByRole("button", { name: /Rescan/ }));
  await waitFor(() => expect(scans()).toBe(2));
  await waitFor(() => expect(removed).toHaveLength(2));
  await new Promise((r) => setTimeout(r, 300));
  expect(removed).toHaveLength(2);
});

/// The cleanup happens once per tool and config. An entry that is back
/// after a removal that worked was added by hand - someone still runs that
/// server - and is theirs: later scans leave it alone.
test("an entry added back by hand after the cleanup is left alone", async () => {
  const { removed, scans } = legacyMocks([
    { id: "vscode", name: "VS Code", installed: true, registered_servers: ["phr-db-mcp"], scope: "project" },
  ]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await waitFor(() => expect(removed).toHaveLength(1));
  // The mock's scan still lists it, as a hand-added entry would.
  fireEvent.click(screen.getByRole("button", { name: /Rescan/ }));
  await waitFor(() => expect(scans()).toBe(2));
  await new Promise((r) => setTimeout(r, 300));
  expect(removed).toHaveLength(1);
});

/// The same leftover in the machine-wide config while the row reads the
/// repository's is removed from there - and it alone does not make the row
/// say "also registered globally", which is about our own server.
test("the old server's machine-wide copy is removed from the global config, unannounced", async () => {
  const { removed } = legacyMocks([
    {
      id: "cursor", name: "Cursor", installed: true,
      registered_servers: ["tcm"], scope: "project",
      global_registered_servers: ["phr-db-mcp"],
    },
  ]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await waitFor(() => expect(removed).toEqual([{ id: "cursor", workingDir: null, global: true }]));
  expect(screen.queryByText("also registered globally")).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Retire global copies" })).not.toBeInTheDocument();
});

/// A tool that is not installed is not touched: the cleanup follows the
/// installed tools the tab lists.
test("nothing is removed from a tool that is not installed", async () => {
  const { removed, scans } = legacyMocks([
    { id: "windsurf", name: "Windsurf", installed: false, registered_servers: ["phr-db-mcp"], scope: "global" },
  ]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByText("No supported AI tools detected on this machine.");
  await waitFor(() => expect(scans()).toBe(1));
  await new Promise((r) => setTimeout(r, 100));
  expect(removed).toEqual([]);
});

/// A login the server says can only read gets no write switches at all, and
/// the card says why. A saved "on" is kept, not cleared, while they are hidden.
test("a login the server says can only read shows no write switches, only the read-only line", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  localStorage.setItem("tcm-v2-db-writes", "1");
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await screen.findByText("Signs in as sgdev01db02_readonly");
  expect(await within(dbCard()).findByText("This login can only read this database.")).toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Create, update and delete" })).not.toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Run database changes without asking" })).not.toBeInTheDocument();
  expect(screen.queryByText("Create, update and delete")).not.toBeInTheDocument();
  expect(screen.queryByText("Run changes without asking")).not.toBeInTheDocument();
  expect(screen.queryByText(/Needs a login the server lets create/)).not.toBeInTheDocument();
  expect(screen.queryByText(/run database changes without stopping to ask/)).not.toBeInTheDocument();
  // Hiding changes nothing that was saved.
  expect(localStorage.getItem("tcm-v2-db-writes")).toBe("1");
});

/// For a login the server says can write it moves, and the stored flag is
/// what App pushes to the bridge beside the database id.
test("for a login the server says can write, the switch turns on and is stored", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await screen.findByText("Signs in as sgdev01db01_devlogin");
  // The switch appears once the verdict has arrived.
  const writes = await screen.findByRole("switch", { name: "Create, update and delete" });
  expect(writes).toHaveAttribute("aria-checked", "false");
  expect(writes).not.toBeDisabled();

  fireEvent.click(writes);
  expect(localStorage.getItem("tcm-v2-db-writes")).toBe("1");
  expect(
    await screen.findByRole("switch", { name: "Create, update and delete" }),
  ).toHaveAttribute("aria-checked", "true");
});

/// A mock where verdicts start empty and `db_check_write` answers `answer`
/// (a verdict, or a thrown sentence), recording each ask.
function uncheckedMocks(answer: () => unknown) {
  const calls: { cmd: string; args: unknown }[] = [];
  let have: typeof VERDICTS = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools") return DB_TOOLS;
    if (cmd === "db_databases") return DATABASES;
    if (cmd === "db_write_verdicts") return have;
    if (cmd === "db_check_write") {
      const got = answer() as ReturnType<typeof verdict>;
      have = [{ id: (args as { id: string }).id, check: got }];
      return got;
    }
  });
  return calls;
}

/// Chosen with no answer yet, the login is asked about once, and the switch
/// follows what the server says - a `_devlogin` name proves nothing.
test("a database chosen with no verdict is checked, and the switch follows the answer", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  const calls = uncheckedMocks(() => verdict(false));
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByText("Signs in as sgdev01db01_devlogin");
  await waitFor(() => expect(calls.filter((c) => c.cmd === "db_check_write")).toHaveLength(1));
  expect(calls.find((c) => c.cmd === "db_check_write")!.args).toEqual({ id: "dev-login" });
  // A devlogin-named user the server says can only read: no switch, with the reason.
  expect(await screen.findByText("This login can only read this database.")).toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Create, update and delete" })).not.toBeInTheDocument();
  // Asked once, not on every render.
  expect(calls.filter((c) => c.cmd === "db_check_write")).toHaveLength(1);
});

test("a check that is answered 'can write' turns the switch on for the chosen login", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  uncheckedMocks(() => verdict(true));
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const writes = await screen.findByRole("switch", { name: "Create, update and delete" });
  await waitFor(() => expect(writes).not.toBeDisabled());
  expect(screen.getByText("This login can create, update and delete.")).toBeInTheDocument();
});

test("a check that fails says so, names no server, and shows no write switches", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  uncheckedMocks(() => {
    throw "Could not check this login's permissions. Try Recheck, or see Settings → Logs.";
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  expect(
    await screen.findByText("Could not check this login's permissions. Try Recheck, or see Settings → Logs."),
  ).toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Create, update and delete" })).not.toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Run database changes without asking" })).not.toBeInTheDocument();
});

/// Before any verdict exists (and while one is being asked for) the card says
/// it is checking and shows no switches.
test("while the login is being checked the card says so and shows no write switches", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  let release: (v: unknown) => void = () => {};
  const gate = new Promise((r) => (release = r));
  mockIPC(async (cmd, args) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools") return DB_TOOLS;
    if (cmd === "db_databases") return DATABASES;
    if (cmd === "db_write_verdicts") return [];
    if (cmd === "db_check_write") {
      await gate;
      return verdict(true);
    }
    void args;
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByText("Signs in as sgdev01db01_devlogin");
  expect(await within(dbCard()).findByText("Checking whether this login can write…")).toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Create, update and delete" })).not.toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Run database changes without asking" })).not.toBeInTheDocument();
  release(undefined);
});

/// A saved "on" survives being hidden: the same stored value is what the
/// switch shows once the verdict is can-write.
test("a saved 'on' for writes is kept while hidden and shows again once the login can write", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  localStorage.setItem("tcm-v2-db-writes", "1");
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByText("Signs in as sgdev01db02_readonly");
  expect(screen.queryByRole("switch", { name: "Create, update and delete" })).not.toBeInTheDocument();
  expect(localStorage.getItem("tcm-v2-db-writes")).toBe("1");
  cleanup();

  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  expect(await screen.findByRole("switch", { name: "Create, update and delete" })).toHaveAttribute(
    "aria-checked",
    "true",
  );
});

/// The API templates switch is a separate decision from whether the four
/// tools are reachable at all (the "API templates" row further up the
/// tool list): off by default, and the stored flag is what App pushes to
/// the bridge as apiWrites, the same shape as the database write switch.
test("the API templates switch is off, and stored when turned on", async () => {
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  const writes = await screen.findByRole("switch", { name: "Change data with API templates" });
  expect(writes).toHaveAttribute("aria-checked", "false");
  expect(localStorage.getItem("tcm-v2-api-writes")).toBeNull();

  fireEvent.click(writes);
  expect(localStorage.getItem("tcm-v2-api-writes")).toBe("1");
  expect(
    await screen.findByRole("switch", { name: "Change data with API templates" }),
  ).toHaveAttribute("aria-checked", "true");
});

/// The Network tools switch is the active environment's own, off by
/// default, shown while Auto Test is on, and the stored flag is what App
/// pushes to the bridge as networkTools.
test("the Network tools switch is off, and stored when turned on", async () => {
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  const network = await screen.findByRole("switch", { name: "Network tools" });
  expect(network).toHaveAttribute("aria-checked", "false");
  expect(localStorage.getItem("tcm-v2-network-tools")).toBeNull();

  fireEvent.click(network);
  expect(localStorage.getItem("tcm-v2-network-tools")).toBe("1");
  expect(await screen.findByRole("switch", { name: "Network tools" })).toHaveAttribute("aria-checked", "true");
});

function accessCard(): HTMLElement {
  return screen.getByRole("heading", { name: "API and network access" }).closest("section")!;
}

/// One card holds both switches, under one heading that names the
/// environment once, with each full explanation behind its info button.
test("API templates and Network tools share one card naming the environment once", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  envMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByRole("switch", { name: "Network tools" });
  // The header says "on <name>", as the tools list's does - no sentence.
  const heading = screen.getByRole("heading", { name: "API and network access" });
  await waitFor(() => expect(heading.parentElement).toHaveTextContent("on Default"));
  expect(accessCard().textContent).not.toMatch(/For Default|each environment keeps its own\./);

  const card = within(accessCard());
  expect(screen.getAllByRole("heading", { name: "API and network access" })).toHaveLength(1);
  expect(card.getByRole("switch", { name: "Change data with API templates" })).toBeInTheDocument();
  expect(card.getByRole("switch", { name: "Network tools" })).toBeInTheDocument();
  expect(accessCard().textContent!.match(/Default/g)).toHaveLength(1);
  expect(card.getByText("Creates, edits and deletes as your Auto Test accounts.")).toBeInTheDocument();
  expect(
    card.getByText("Reads page requests with secrets hidden, uses HAR files, and sets test headers and cookies."),
  ).toBeInTheDocument();
  expect(accessCard().textContent).not.toMatch(/Off by default/);

  for (const [label, full] of [
    [
      "Change data with API templates",
      "Lets an assistant prove and run templates, which creates, edits and deletes test data. Templates run as your Auto Test accounts, against the environment's site address. Each environment keeps its own.",
    ],
    [
      "Network tools",
      "Lets an assistant read the requests the Auto Test browser's page made, with secrets hidden, save and load them as HAR files, and set test headers and cookies in a browser it opened. Each environment keeps its own.",
    ],
  ]) {
    expect(card.getByRole("button", { name: `About ${label}` })).toHaveAttribute("title", full);
    expect(card.getByRole("switch", { name: label })).toHaveAccessibleDescription(full);
  }
});

test("each switch in the shared card saves only its own setting", async () => {
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const writes = await screen.findByRole("switch", { name: "Change data with API templates" });
  const network = screen.getByRole("switch", { name: "Network tools" });

  fireEvent.click(writes);
  expect(localStorage.getItem("tcm-v2-api-writes")).toBe("1");
  expect(localStorage.getItem("tcm-v2-network-tools")).toBeNull();
  expect(network).toHaveAttribute("aria-checked", "false");

  fireEvent.click(network);
  fireEvent.click(writes);
  expect(localStorage.getItem("tcm-v2-api-writes")).toBeNull();
  expect(localStorage.getItem("tcm-v2-network-tools")).toBe("1");
  expect(network).toHaveAttribute("aria-checked", "true");
  expect(writes).toHaveAttribute("aria-checked", "false");
});

test("with Auto Test off the shared card has only the API templates row", async () => {
  setModulesForTest(["api_templates"]);
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByRole("switch", { name: "Change data with API templates" });
  expect(within(accessCard()).getAllByRole("switch")).toHaveLength(1);
  expect(within(accessCard()).queryByRole("separator")).not.toBeInTheDocument();
});

test("with API Templates off the shared card has only the Network tools row", async () => {
  setModulesForTest(["auto_run"]);
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByRole("switch", { name: "Network tools" });
  expect(within(accessCard()).getAllByRole("switch")).toHaveLength(1);
  expect(within(accessCard()).queryByRole("separator")).not.toBeInTheDocument();
});

/// "Run changes without asking" means something only while writes can
/// happen, and turning it on reports what each registered tool needs:
/// the ones the app set say nothing, the rest say what to do.
test("running changes without asking needs writes on, and says what each tool needs", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  const asked: unknown[] = [];
  // The choice is the active environment's own, kept on it by Rust.
  let dev = { ...ENV_DEFAULT, db_id: "dev-login", db_auto_approve: false };
  dbMocks((cmd, args) => {
    if (cmd === "env_list") return { active: dev.id, environments: [dev] };
    if (cmd === "set_db_auto_approve") {
      asked.push(args);
      dev = { ...dev, db_auto_approve: (args as { on: boolean }).on };
      return [
        { tool: "Claude Code", applied: true, note: "" },
        { tool: "VS Code", applied: false, note: "VS Code keeps this in its own window: when it asks about db_query, choose to always allow it (or use Chat: Manage Tool Approval)" },
      ];
    }
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByText("Signs in as sgdev01db01_devlogin");

  const noAsk = await screen.findByRole("switch", { name: "Run database changes without asking" });
  expect(noAsk).toBeDisabled();
  expect(noAsk).toHaveAttribute("aria-checked", "false");

  await waitFor(() => expect(screen.getByRole("switch", { name: "Create, update and delete" })).not.toBeDisabled());
  fireEvent.click(screen.getByRole("switch", { name: "Create, update and delete" }));
  await waitFor(() =>
    expect(screen.getByRole("switch", { name: "Run database changes without asking" })).not.toBeDisabled(),
  );
  fireEvent.click(screen.getByRole("switch", { name: "Run database changes without asking" }));

  await waitFor(() => expect(asked).toHaveLength(1));
  // For the environment the switch is shown for, by id.
  expect(asked[0]).toMatchObject({ envId: ENV_DEFAULT.id, on: true });
  expect(await screen.findByText(/VS Code keeps this in its own window/)).toBeInTheDocument();
  expect(screen.queryByText(/Claude Code keeps/)).not.toBeInTheDocument();
  await waitFor(() =>
    expect(screen.getByRole("switch", { name: "Run database changes without asking" })).toHaveAttribute(
      "aria-checked",
      "true",
    ),
  );
});

/// The Auto Test tools' "always allow" follows the Auto Test module, so the
/// tab says so only while Auto Test is on.
test("the tab says Claude Code and Cursor are told to allow the Auto Test tools only while Auto Test is on", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByText("Signs in as sgdev01db01_devlogin");
  const line =
    "With Auto Test on, Claude Code and Cursor are told to allow the Auto Test tools (and, with API Templates on, the template tools) without asking.";
  expect(screen.getByText(line)).toBeInTheDocument();

  act(() => setModulesForTest(["db_access", "writing_style"]));
  expect(screen.queryByText(line)).not.toBeInTheDocument();
  act(() => setModulesForTest(ALL_MODULES));
  expect(screen.getByText(line)).toBeInTheDocument();
});

/// What Forget changes: a database you added (removed, with its login) and a
/// built-in one with a login saved over it (back to the built-in login).
const ADDED_DB = {
  id: "custom-1a2b3c4d", label: "Staging", shipped: false, server: "stg.example.internal", port: null,
  database: "Hr", user: "stg_user", trust_cert: false, has_password: true, customised: true,
};
const FORGET_DBS = [
  ...DATABASES.map((d) => (d.id === "dev-login" ? { ...d, customised: true } : d)),
  ADDED_DB,
];

/// Forgetting takes the logins you saved, the choice and permission to write
/// with it, in every environment. Leaving writes standing would hand the next
/// database a decision nobody made about it.
test("Forget login settings wipes the saved logins, the choice, the write switches and Run changes without asking", async () => {
  localStorage.setItem("tcm-v2-db-writes", "1");
  localStorage.setItem("tcm-v2-db-writes:env-00000002", "1");
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  localStorage.setItem(
    "tcm-v2-db-mcp",
    JSON.stringify({ exe_path: "C:/x.exe", db_type: "mssql", schema_filter: "" }),
  );
  let forgot = 0;
  const approve: unknown[] = [];
  dbMocks((cmd, args) => {
    if (cmd === "db_databases") return FORGET_DBS;
    if (cmd === "env_list") {
      return {
        active: ENV_DEFAULT.id,
        environments: [
          { ...ENV_DEFAULT, db_id: "dev-login", db_auto_approve: true },
          { ...ENV_QA, db_auto_approve: true },
        ],
      };
    }
    if (cmd === "set_db_auto_approve") {
      approve.push(args);
      return [];
    }
    if (cmd === "forget_db_credentials") {
      forgot += 1;
      return null;
    }
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  render(<Toaster />);

  // The environments and the databases are both in before the dialog opens.
  await screen.findByRole("button", { name: "Manage databases (5)" });
  await waitFor(() => expect(envCard()).toHaveTextContent("Default"));
  fireEvent.click(await screen.findByRole("button", { name: "Forget login settings" }));
  const dialog = await screen.findByRole("dialog", { name: "Forget login settings for 2 databases?" });
  expect(forgot).toBe(0);
  fireEvent.click(within(dialog).getByRole("button", { name: "Forget" }));
  await waitFor(() => expect(forgot).toBe(1));
  expect(await screen.findByText("Database settings forgotten.")).toBeInTheDocument();
  expect(localStorage.getItem("tcm-v2-db-writes")).toBeNull();
  expect(localStorage.getItem("tcm-v2-db-writes:env-00000002")).toBeNull();
  expect(localStorage.getItem("tcm-v2-db-mcp")).toBeNull();
  expect(localStorage.getItem("tcm-v2-db-selected")).toBeNull();
  // Run changes without asking goes off in every environment that had it on.
  expect(approve).toHaveLength(2);
  expect(approve).toEqual(
    expect.arrayContaining([
      expect.objectContaining({ envId: ENV_DEFAULT.id, on: false }),
      expect.objectContaining({ envId: ENV_QA.id, on: false }),
    ]),
  );
});

// ------------------------------------------------------- writing style

const SAVED_STYLE = { enabled: false, text: "## House rules\nOne case per screen." };

function styleMocks(extra: (cmd: string, args: unknown) => unknown = () => undefined) {
  dbMocks((cmd, args) => {
    if (cmd === "writing_style_get") return SAVED_STYLE;
    return extra(cmd, args);
  });
}

async function styleCard(): Promise<HTMLElement> {
  return (await screen.findByRole("heading", { name: "Writing style" })).closest("section")!;
}

/// The card shows what is saved, and nothing is offered to save or discard
/// until something changes.
test("the writing style card renders the saved style", async () => {
  styleMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const card = await styleCard();
  const box = await within(card).findByRole("textbox", { name: "Writing style" });
  expect(box).toHaveValue(SAVED_STYLE.text);
  expect(within(card).getByRole("switch", { name: "Use custom writing style" })).toHaveAttribute("aria-checked", "false");
  expect(within(card).getByRole("button", { name: /^Save$/ })).toBeDisabled();
  expect(within(card).getByRole("button", { name: /Discard changes/ })).toBeDisabled();
  expect(card).toHaveTextContent(
    "Takes effect the next time the assistant reads the writing guide. The case format and import rules always apply.",
  );
  expect(screen.queryByRole("switch", { name: "Risk-tiered test design (trial)" })).not.toBeInTheDocument();
});

test("typing enables Save and Discard, and Discard goes back to the saved style", async () => {
  styleMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const card = await styleCard();
  const box = await within(card).findByRole("textbox", { name: "Writing style" });
  fireEvent.change(box, { target: { value: "## Changed" } });
  expect(within(card).getByRole("button", { name: /^Save$/ })).toBeEnabled();
  const discard = within(card).getByRole("button", { name: /Discard changes/ });
  expect(discard).toBeEnabled();

  fireEvent.click(discard);
  expect(box).toHaveValue(SAVED_STYLE.text);
  expect(discard).toBeDisabled();
  expect(within(card).getByRole("button", { name: /^Save$/ })).toBeDisabled();

  // Typing back to the saved text is no change either.
  fireEvent.change(box, { target: { value: "## Changed" } });
  fireEvent.change(box, { target: { value: SAVED_STYLE.text } });
  expect(discard).toBeDisabled();
});

/// With the text as saved, the switch saves at once, like the tab's other
/// switches - no Save needed.
test("the switch alone saves at once with the saved text", async () => {
  const saves: unknown[] = [];
  styleMocks((cmd, args) => {
    if (cmd === "writing_style_save") {
      saves.push((args as { style: unknown }).style);
      return null;
    }
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const card = await styleCard();
  await within(card).findByRole("textbox", { name: "Writing style" });
  const sw = within(card).getByRole("switch", { name: "Use custom writing style" });
  fireEvent.click(sw);

  await waitFor(() => expect(saves).toEqual([{ ...SAVED_STYLE, enabled: true }]));
  await waitFor(() => expect(sw).toHaveAttribute("aria-checked", "true"));
  expect(within(card).getByRole("button", { name: /^Save$/ })).toBeDisabled();
  expect(within(card).getByRole("button", { name: /Discard changes/ })).toBeDisabled();
  expect(within(card).queryByText("Save to apply the switch with your edits.")).not.toBeInTheDocument();

  // And off again, the same way.
  await waitFor(() => expect(sw).toBeEnabled());
  fireEvent.click(sw);
  await waitFor(() => expect(saves).toEqual([{ ...SAVED_STYLE, enabled: true }, SAVED_STYLE]));
  await waitFor(() => expect(sw).toHaveAttribute("aria-checked", "false"));
});

/// A switch-only save that Rust refuses puts the switch back and says why.
test("a refused switch save puts the switch back and shows the sentence", async () => {
  styleMocks((cmd) => {
    if (cmd === "writing_style_save") throw "the writing style is empty";
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const card = await styleCard();
  await within(card).findByRole("textbox", { name: "Writing style" });
  const sw = within(card).getByRole("switch", { name: "Use custom writing style" });
  fireEvent.click(sw);
  expect(await within(card).findByRole("alert")).toHaveTextContent("the writing style is empty");
  expect(sw).toHaveAttribute("aria-checked", "false");
});

/// With unsaved text edits, the switch joins the draft and waits for Save,
/// and the card says so.
test("with text edits, the switch waits for Save and Save sends both", async () => {
  const saves: unknown[] = [];
  styleMocks((cmd, args) => {
    if (cmd === "writing_style_save") {
      saves.push((args as { style: unknown }).style);
      return null;
    }
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  render(<Toaster />);
  const card = await styleCard();
  const box = await within(card).findByRole("textbox", { name: "Writing style" });
  fireEvent.change(box, { target: { value: "## Mine" } });
  const sw = within(card).getByRole("switch", { name: "Use custom writing style" });
  fireEvent.click(sw);
  expect(sw).toHaveAttribute("aria-checked", "true");
  expect(saves).toEqual([]);
  expect(within(card).getByText("Save to apply the switch with your edits.")).toBeInTheDocument();

  fireEvent.click(within(card).getByRole("button", { name: /^Save$/ }));
  await waitFor(() => expect(saves).toEqual([{ enabled: true, text: "## Mine" }]));
  expect(await screen.findByText("Writing style saved.")).toBeInTheDocument();
  // Saved: nothing left to save or discard, and the box keeps the new text.
  await waitFor(() => expect(within(card).getByRole("button", { name: /^Save$/ })).toBeDisabled());
  expect(box).toHaveValue("## Mine");
  expect(within(card).queryByText("Save to apply the switch with your edits.")).not.toBeInTheDocument();
});

test("Discard changes puts back a switch that was waiting with text edits", async () => {
  styleMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const card = await styleCard();
  const box = await within(card).findByRole("textbox", { name: "Writing style" });
  fireEvent.change(box, { target: { value: "## Mine" } });
  const sw = within(card).getByRole("switch", { name: "Use custom writing style" });
  fireEvent.click(sw);
  fireEvent.click(within(card).getByRole("button", { name: /Discard changes/ }));
  expect(sw).toHaveAttribute("aria-checked", "false");
  expect(box).toHaveValue(SAVED_STYLE.text);
  expect(within(card).queryByText("Save to apply the switch with your edits.")).not.toBeInTheDocument();
});

test("a refused save shows Rust's sentence and keeps the edit", async () => {
  styleMocks((cmd) => {
    if (cmd === "writing_style_save") throw "the writing style is empty";
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const card = await styleCard();
  const box = await within(card).findByRole("textbox", { name: "Writing style" });
  fireEvent.change(box, { target: { value: "   " } });
  fireEvent.click(within(card).getByRole("switch", { name: "Use custom writing style" }));
  fireEvent.click(within(card).getByRole("button", { name: /^Save$/ }));

  expect(await within(card).findByRole("alert")).toHaveTextContent("the writing style is empty");
  expect(box).toHaveValue("   ");
  expect(within(card).getByRole("button", { name: /Discard changes/ })).toBeEnabled();
});

test("Upload .md fills the box from the picked file without saving", async () => {
  let saves = 0;
  let readPath = "";
  styleMocks((cmd, args) => {
    if (cmd === "plugin:dialog|open") return "D:\\docs\\policy.md";
    if (cmd === "writing_style_read_file") {
      readPath = (args as { path: string }).path;
      return "## From the policy";
    }
    if (cmd === "writing_style_save") {
      saves += 1;
      return null;
    }
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const card = await styleCard();
  const box = await within(card).findByRole("textbox", { name: "Writing style" });
  fireEvent.click(within(card).getByRole("button", { name: /Upload \.md/ }));

  await waitFor(() => expect(box).toHaveValue("## From the policy"));
  expect(readPath).toBe("D:\\docs\\policy.md");
  expect(saves).toBe(0);
  expect(within(card).getByRole("button", { name: /^Save$/ })).toBeEnabled();
});

// ------------------------------------------------------- environments

const ENV_DEFAULT = {
  id: "env-00000001", name: "Default", start_url: "", allowed_origins: [],
  db_id: "dev-read", test_environment: false, has_default_password: false,
};
const ENV_QA = {
  id: "env-00000002", name: "QA", start_url: "https://qa.example.internal/", allowed_origins: [],
  db_id: "qa-read", test_environment: false, has_default_password: false,
};
const ENV_GONE = {
  id: "env-00000003", name: "Old custom", start_url: "", allowed_origins: [],
  db_id: "removed-login", test_environment: false, has_default_password: false,
};

/** Rust's side of the environments, enough for the card: a list, a switch
 * that moves `active`, and a save that replaces one entry. */
function envMocks(envs = [ENV_DEFAULT, ENV_QA, ENV_GONE]) {
  const calls: { cmd: string; args: unknown }[] = [];
  const state = { active: ENV_DEFAULT.id, envs };
  const view = () => ({ active: state.active, environments: state.envs });
  dbMocks((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "env_list") return view();
    if (cmd === "env_set_active") {
      state.active = (args as { id: string }).id;
      return { view: view(), allow: [] };
    }
    if (cmd === "env_save") {
      const env = (args as { env: (typeof envs)[number] }).env;
      state.envs = state.envs.map((e) => (e.id === env.id ? { ...e, ...env } : e));
      return view();
    }
    return undefined;
  });
  return calls;
}

function envCard(): HTMLElement {
  return screen.getByRole("heading", { name: "Environment" }).closest("section")!;
}

test("the Environment card lists the environments and shows the active one's address", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  envMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  const picker = await screen.findByRole("combobox", { name: "Environment" });
  await waitFor(() => expect(picker).toHaveTextContent("Default"));
  expect(within(envCard()).getByText("Using the sign-in recipe's address")).toBeInTheDocument();
  fireEvent.click(picker);
  expect(await screen.findByRole("option", { name: "QA" })).toBeInTheDocument();
  expect(screen.getByRole("option", { name: "Old custom" })).toBeInTheDocument();
});

test("choosing an environment switches it and the database card shows its database", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  const calls = envMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  fireEvent.click(await screen.findByRole("combobox", { name: "Environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA" }));

  await waitFor(() =>
    // With the working repository: Rust makes its AI tools' allow file match
    // the new environment before it answers.
    expect(calls.find((c) => c.cmd === "env_set_active")?.args).toEqual({ id: ENV_QA.id, workingDir: "D:\\repo" }),
  );
  await waitFor(() => expect(localStorage.getItem("tcm-v2-db-selected")).toBe("qa-read"));
  expect(await screen.findByText("Signs in as sgqa01db01_readonly")).toBeInTheDocument();
  expect(within(envCard()).getByText("qa.example.internal")).toBeInTheDocument();
});

test("an environment whose database is gone still switches, sets no database and says so", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  envMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  fireEvent.click(await screen.findByRole("combobox", { name: "Environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "Old custom" }));

  expect(
    await screen.findByText("the database this environment uses is not set up any more - pick one"),
  ).toBeInTheDocument();
  expect(localStorage.getItem("tcm-v2-db-selected")).toBeNull();
  expect(selectedDbSnapshot()).toBe("");
});

test("a refused switch is shown and nothing moves", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  dbMocks((cmd) => {
    if (cmd === "env_list") return { active: ENV_DEFAULT.id, environments: [ENV_DEFAULT, ENV_QA] };
    if (cmd === "env_set_active") throw "the environment cannot be switched while something is being recorded or run in Auto Test - finish or cancel it first";
    return undefined;
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  fireEvent.click(await screen.findByRole("combobox", { name: "Environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA" }));

  await waitFor(() => expect(localStorage.getItem("tcm-v2-db-selected")).toBe("dev-read"));
  expect(screen.getByRole("combobox", { name: "Environment" })).toHaveTextContent("Default");
});

test("changing the database card saves it into the active environment", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  const calls = envMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await waitFor(() => expect(screen.getByRole("combobox", { name: "Environment" })).toHaveTextContent("Default"));
  fireEvent.click(screen.getByRole("combobox", { name: "Database" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA - read only" }));

  await waitFor(() => expect(calls.some((c) => c.cmd === "env_save")).toBe(true));
  expect(calls.find((c) => c.cmd === "env_save")!.args).toEqual({
    env: {
      id: ENV_DEFAULT.id,
      name: "Default",
      start_url: "",
      allowed_origins: [],
      db_id: "qa-read",
      test_environment: false,
    },
  });
  expect(localStorage.getItem("tcm-v2-db-selected")).toBe("qa-read");
});

test("a refused save puts the database card back where it was", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  dbMocks((cmd) => {
    if (cmd === "env_list") return { active: ENV_DEFAULT.id, environments: [ENV_DEFAULT, ENV_QA] };
    if (cmd === "env_save") throw "\"Default\" uses a database that is not set up - pick one";
    return undefined;
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await waitFor(() => expect(screen.getByRole("combobox", { name: "Environment" })).toHaveTextContent("Default"));
  fireEvent.click(screen.getByRole("combobox", { name: "Database" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA - read only" }));

  await waitFor(() => expect(localStorage.getItem("tcm-v2-db-selected")).toBe("dev-read"));
  expect(await screen.findByText("Signs in as sgdev01db02_readonly")).toBeInTheDocument();
});

test("a switch forgets what was read for the environment before it", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  envMocks();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  // What another screen read while Default was active: its accounts (with
  // passwords), the assistant's proposals for it, and a template overview.
  qc.setQueryData(["autorun-accounts"], [{ key: "hr.sup", label: "Sup", username: "sup-default", password: "pw" }]);
  qc.setQueryData(["env-proposals"], [{ key: "hr.emp", label: "Emp", username: "emp", role: null }]);
  qc.setQueryData(["api-templates", "acme", "Web"], { templates: [] });
  renderBridge(qc);

  fireEvent.click(await screen.findByRole("combobox", { name: "Environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA" }));

  await waitFor(() => expect(screen.getByRole("combobox", { name: "Environment" })).toHaveTextContent("QA"));
  expect(qc.getQueryData(["autorun-accounts"])).toBeUndefined();
  expect(qc.getQueryData(["env-proposals"])).toBeUndefined();
  expect(qc.getQueryData(["api-templates", "acme", "Web"])).toBeUndefined();
});

test("a refused switch keeps what was read", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  let asked = false;
  dbMocks((cmd) => {
    if (cmd === "env_list") return { active: ENV_DEFAULT.id, environments: [ENV_DEFAULT, ENV_QA] };
    if (cmd === "env_set_active") {
      asked = true;
      throw "the environment cannot be switched while something is being recorded or run in Auto Test - finish or cancel it first";
    }
    return undefined;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const accounts = [{ key: "hr.sup", label: "Sup", username: "sup-default", password: "pw" }];
  qc.setQueryData(["autorun-accounts"], accounts);
  renderBridge(qc);

  fireEvent.click(await screen.findByRole("combobox", { name: "Environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA" }));
  await waitFor(() => expect(asked).toBe(true));
  await new Promise((r) => setTimeout(r, 0));
  expect(qc.getQueryData(["autorun-accounts"])).toEqual(accounts);
});

test("Edit environments opens the environments dialog", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  envMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  expect(screen.queryByRole("button", { name: "Manage environments" })).not.toBeInTheDocument();
  fireEvent.click(await screen.findByRole("button", { name: "Edit environments" }));
  expect(await screen.findByRole("heading", { name: "Environments" })).toBeInTheDocument();
});

test("the environments are asked for with the card's choice when it is a known database", async () => {
  localStorage.setItem("tcm-v2-db-selected", "qa-read");
  const calls = envMocks([ENV_QA]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "env_list")).toBe(true));
  expect(calls.find((c) => c.cmd === "env_list")!.args).toEqual({ currentDb: "qa-read", workingDir: "D:\\repo" });
});

test("a card choice that names no database is never handed to the environments", async () => {
  localStorage.setItem("tcm-v2-db-selected", "not-a-database");
  const calls = envMocks([ENV_DEFAULT]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "env_list")).toBe(true));
  expect(calls.find((c) => c.cmd === "env_list")!.args).toEqual({ currentDb: null, workingDir: "D:\\repo" });
  expect(calls.some((c) => c.cmd === "env_save")).toBe(false);
});

test("a Default made without the card's choice is brought in line with it once", async () => {
  localStorage.setItem("tcm-v2-db-selected", "qa-read");
  const calls = envMocks([ENV_DEFAULT]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await waitFor(() => expect(calls.some((c) => c.cmd === "env_save")).toBe(true));
  expect((calls.find((c) => c.cmd === "env_save")!.args as { env: { db_id: string } }).env.db_id).toBe("qa-read");
  expect(localStorage.getItem("tcm-v2-env-db-reconciled")).toBe("1");
});

test("once reconciled, a differing card choice is not forced onto the environment again", async () => {
  localStorage.setItem("tcm-v2-env-db-reconciled", "1");
  localStorage.setItem("tcm-v2-db-selected", "qa-read");
  const calls = envMocks([ENV_DEFAULT]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await waitFor(() => expect(calls.some((c) => c.cmd === "env_list")).toBe(true));
  await new Promise((r) => setTimeout(r, 50));
  expect(calls.some((c) => c.cmd === "env_save")).toBe(false);
});

// ------------------------------------------- switches per environment

function toolsCard(): HTMLElement {
  return screen.getByText("Tools an assistant may use").closest("section")!;
}

/// Each environment keeps its own tools, database writes and API template
/// writes: the tab shows the active one's, says whose they are, and a switch
/// of environment shows the other's.
test("the switches shown are the active environment's, and a switch shows the other's", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  localStorage.setItem(`tcm-v2-mcp-disabled:${ENV_QA.id}`, JSON.stringify(["get_tags"]));
  localStorage.setItem(`tcm-v2-api-writes:${ENV_QA.id}`, "1");
  envMocks([ENV_DEFAULT, ENV_QA]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await waitFor(() => expect(within(toolsCard()).getByText("Default")).toBeInTheDocument());
  expect(within(toolsCard()).getByRole("switch", { name: "Project tags" })).toHaveAttribute("aria-checked", "true");
  const api = () => screen.getByRole("switch", { name: "Change data with API templates" });
  expect(api()).toHaveAttribute("aria-checked", "false");

  fireEvent.click(await screen.findByRole("combobox", { name: "Environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA" }));

  await waitFor(() => expect(within(toolsCard()).getByText("QA")).toBeInTheDocument());
  expect(within(toolsCard()).getByRole("switch", { name: "Project tags" })).toHaveAttribute("aria-checked", "false");
  expect(api()).toHaveAttribute("aria-checked", "true");
  // The write cards name the environment too.
  const apiCard = api().closest("section")!;
  expect(within(apiCard).getByText("QA")).toBeInTheDocument();
  // dev-read can only read, so its card has no switches and so no per-environment
  // heading; the environment's name is on the write cards that remain.
  expect(within(dbCard()).queryByText("QA")).not.toBeInTheDocument();
});

test("Turn all on turns on the active environment's tools and leaves another's alone", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  localStorage.setItem(`tcm-v2-mcp-disabled:${ENV_DEFAULT.id}`, JSON.stringify(["get_tags"]));
  localStorage.setItem(`tcm-v2-mcp-disabled:${ENV_QA.id}`, JSON.stringify(["get_tags"]));
  envMocks([ENV_DEFAULT, ENV_QA]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  await waitFor(() => expect(within(toolsCard()).getByText("Default")).toBeInTheDocument());
  await waitFor(() =>
    expect(within(toolsCard()).getByRole("switch", { name: "Project tags" })).toHaveAttribute("aria-checked", "false"),
  );
  fireEvent.click(within(toolsCard()).getByRole("button", { name: "Turn all on" }));

  expect(within(toolsCard()).getByRole("switch", { name: "Project tags" })).toHaveAttribute("aria-checked", "true");
  expect(localStorage.getItem(`tcm-v2-mcp-disabled:${ENV_DEFAULT.id}`)).toBeNull();
  expect(localStorage.getItem(`tcm-v2-mcp-disabled:${ENV_QA.id}`)).toBe(JSON.stringify(["get_tags"]));
});

/// "Run database changes without asking" is the active environment's own
/// choice, kept on it by Rust: the tab shows it, and a switch shows the
/// other environment's.
test("running changes without asking shows the active environment's own choice", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  const dev = { ...ENV_DEFAULT, db_id: "dev-login", db_auto_approve: false };
  const qa = { ...ENV_QA, db_id: "dev-login", db_auto_approve: true };
  localStorage.setItem(`tcm-v2-db-writes:${dev.id}`, "1");
  localStorage.setItem(`tcm-v2-db-writes:${qa.id}`, "1");
  envMocks([dev, qa]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  const noAsk = () => screen.getByRole("switch", { name: "Run database changes without asking" });
  await waitFor(() => expect(noAsk()).not.toBeDisabled());
  expect(noAsk()).toHaveAttribute("aria-checked", "false");

  fireEvent.click(await screen.findByRole("combobox", { name: "Environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA" }));
  await waitFor(() => expect(noAsk()).toHaveAttribute("aria-checked", "true"));
});

/// A switch makes each AI tool's own "always allow" match the new
/// environment. One it could not update is named, as the switch itself
/// names them - an assistant could otherwise still be allowed to run
/// changes unasked.
test("a switch names an AI tool whose settings could not be updated", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  const calls = envMocks([ENV_DEFAULT, ENV_QA]);
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\\apps\\tcm\\v2.exe" };
    if (cmd === "detect_ai_tools") return DB_TOOLS;
    if (cmd === "db_databases") return DATABASES;
    if (cmd === "db_write_verdicts") return VERDICTS;
    if (cmd === "env_list") return { active: ENV_DEFAULT.id, environments: [ENV_DEFAULT, ENV_QA] };
    if (cmd === "env_set_active")
      return {
        view: { active: ENV_QA.id, environments: [ENV_DEFAULT, ENV_QA] },
        allow: [{ tool: "Claude Code", applied: false, note: "could not read the settings file" }],
      };
    return undefined;
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  render(<Toaster />);

  fireEvent.click(await screen.findByRole("combobox", { name: "Environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA" }));
  expect(await screen.findByText(/Could not update Claude Code/)).toBeInTheDocument();
  expect(within(dbCard()).getByText("could not read the settings file")).toBeInTheDocument();
});

// ------------------------------------------------------- tool explanations

function mockBridgeBasics() {
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    return [];
  });
}

test("each tool's explanation is behind its info button", async () => {
  mockBridgeBasics();
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <AiBridge />
      <TooltipLayer />
    </QueryClientProvider>,
  );
  await screen.findByText("Tools an assistant may use");
  const section = screen.getByText("Tools an assistant may use").closest("section")!;
  const tags = MCP_TOOLS.find((t) => t.label === "Project tags")!;

  // Not shown as a line under the name: the only copy in the DOM is the
  // visually hidden one the switch is described by.
  const copies = within(section).getAllByText(tags.summary);
  expect(copies).toHaveLength(1);
  expect(copies[0]).toHaveClass("sr-only");

  const about = within(section).getByRole("button", { name: "About Project tags" });
  fireEvent.pointerOver(about, { bubbles: true });
  expect(await screen.findByRole("tooltip")).toHaveTextContent(tags.summary);
  fireEvent.pointerOut(about, { bubbles: true, relatedTarget: document.body });
  await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
});

test("the switch is described by its tool's explanation", async () => {
  mockBridgeBasics();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByText("Tools an assistant may use");
  const tags = MCP_TOOLS.find((t) => t.label === "Project tags")!;
  expect(screen.getByRole("switch", { name: "Project tags" })).toHaveAccessibleDescription(tags.summary);
});

test("the Environment card shows an address that cannot be read as it was typed", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  envMocks([{ ...ENV_DEFAULT, start_url: "not an address" }, ENV_QA, ENV_GONE]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByRole("combobox", { name: "Environment" });
  expect(await within(envCard()).findByText("not an address")).toBeInTheDocument();
});

test("the Environment card shows only the site name of the full address", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  envMocks([
    { ...ENV_DEFAULT, start_url: "https://hrmmainslqaautom.phrsandbox.dev:8443/hr/home/index?x=1" },
    ENV_QA,
    ENV_GONE,
  ]);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByRole("combobox", { name: "Environment" });
  expect(await within(envCard()).findByText("hrmmainslqaautom.phrsandbox.dev")).toBeInTheDocument();
});

// "N of M on" and "Turn all on" cover only the rows that have a switch. A
// saved list that names nothing but a module's tools (an old one) is empty
// as far as this card is concerned: no row is off, so no Turn all on.
test("the count and Turn all on cover only the rows with a switch", async () => {
  localStorage.setItem("tcm-v2-mcp-disabled", JSON.stringify(["db_query", "save_autorun_script", "list_api_templates"]));
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
    return [];
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByText("Tools an assistant may use");
  const toolSection = screen.getByText("Tools an assistant may use").closest("section")!;

  expect(within(toolSection).getByText("5 of 5 on")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Turn all on" })).not.toBeInTheDocument();

  fireEvent.click(screen.getByLabelText("Project wiki"));
  expect(within(toolSection).getByText("4 of 5 on")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Turn all on" }));
  expect(screen.getByLabelText("Project wiki")).toBeChecked();
  expect(within(toolSection).getByText("5 of 5 on")).toBeInTheDocument();

  // Turn all on left nothing of a module's tools behind in storage either.
  expect(localStorage.getItem("tcm-v2-mcp-disabled")).toBeNull();

  // A module coming and going adds and removes no row.
  act(() => setModulesForTest(["db_access", "writing_style"]));
  expect(within(toolSection).getByText("5 of 5 on")).toBeInTheDocument();
  act(() => setModulesForTest(ALL_MODULES));
  expect(within(toolSection).getByText("5 of 5 on")).toBeInTheDocument();
});

// App Basic mode: the assistants get API templates and the network tools
// without their switches, and no writing, search or report tools. Only the
// view changes - nothing is saved.
function renderSimpleBridge(simple: boolean) {
  setAppSimpleModeForTest(simple);
  mockIPC((cmd) => {
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools") return [];
    return [];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return renderBridge(qc);
}

test("Basic mode hides the API and network access, tool list and breakdown cards and leaves the saved switches alone", async () => {
  saveDisabledTools(["search_pbis", "get_run_results"]);
  renderSimpleBridge(true);
  await screen.findByText("Connect your AI tools");
  expect(screen.queryByRole("heading", { name: "API and network access" })).not.toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Change data with API templates" })).not.toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Network tools" })).not.toBeInTheDocument();
  // Changed by "Basic mode hides the tool list": its card and the breakdown are gone,
  // so no row, and no sentence that points at a hidden switch, is on screen.
  expect(screen.queryByText("Tools an assistant may use")).not.toBeInTheDocument();
  expect(screen.queryByText("AI Tools Breakdown")).not.toBeInTheDocument();
  for (const label of ["Find a PBI", "Project wiki", "Project tags", "Test Suites", "Run results"]) {
    expect(screen.queryByRole("switch", { name: label }), label).not.toBeInTheDocument();
  }
  // A view, not a save: the switches the person made are still as they left them.
  expect(disabledToolsSnapshot()).toEqual(["search_pbis", "get_run_results"]);
});

test("out of Basic mode the cards, rows and writing intro are all there", async () => {
  renderSimpleBridge(false);
  await screen.findByText("Tools an assistant may use");
  expect(screen.getByRole("switch", { name: "Change data with API templates" })).toBeInTheDocument();
  expect(screen.getByRole("switch", { name: "Network tools" })).toBeInTheDocument();
  for (const label of ["Find a PBI", "Project wiki", "Project tags"]) {
    expect(screen.getByRole("switch", { name: label }), label).toBeInTheDocument();
  }
  const card = screen.getByText("AI Tools Breakdown").closest("section")!;
  expect(card.textContent).toMatch(/The best way to write test cases/);
  expect(within(card).getByText("Crystal Reports")).toBeInTheDocument();
  expect(card.textContent).toMatch(/Network tools switch, which is off by default/);
  expect(card.textContent).toMatch(/Change data with API templates switch above, which is off by default/);
});

test("Basic mode has no Turn all on button (the tool list is hidden) and saves nothing", async () => {
  saveDisabledTools(["get_run_results", "search_pbis"]);
  renderSimpleBridge(true);
  await screen.findByText("Connect your AI tools");
  expect(screen.queryByRole("button", { name: "Turn all on" })).not.toBeInTheDocument();
  expect(disabledToolsSnapshot()).toEqual(["get_run_results", "search_pbis"]);
});

// Basic mode has no Working repositories card and no Writing style card, and
// the assistants register machine-wide, so the tab is never gated on a repository.
function basicBridgeWithNoRepo() {
  localStorage.removeItem("tcm-v2-working-dir");
  setAppSimpleModeForTest(true);
  const calls: Array<{ cmd: string; args: Record<string, unknown> }> = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === "bridge_status") return { port: 51234, mcp_exe: "C:\apps\tcm\v2.exe" };
    if (cmd === "detect_ai_tools")
      return [{ id: "vscode", name: "VS Code", installed: true, registered_servers: [], scope: "global" }];
    if (cmd === "register_ai_tool" || cmd === "unregister_ai_tool") return null;
    return [];
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return { calls, ...renderBridge(qc) };
}

test("Basic mode with no repository shows Connect your AI tools, not the repository gate or the repository and writing cards, and no empty wrapper", async () => {
  const { container } = basicBridgeWithNoRepo();
  expect(await screen.findByText("Connect your AI tools")).toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Working repositories" })).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Writing style" })).not.toBeInTheDocument();
  expect(container.querySelector('[data-tour="ai-repos"]')).toBeNull();
  // The left column opens with the tools card: no empty wrapper before it.
  const left = container.querySelector('[data-tour="ai-tools"]')!.parentElement!;
  expect(left.firstElementChild).toBe(container.querySelector('[data-tour="ai-tools"]'));
});

test("Basic mode shows neither the tool list card nor the AI Tools Breakdown card; off shows both", async () => {
  const { container } = basicBridgeWithNoRepo();
  expect(await screen.findByText("Connect your AI tools")).toBeInTheDocument();
  expect(screen.queryByText("Tools an assistant may use")).not.toBeInTheDocument();
  expect(screen.queryByText("AI Tools Breakdown")).not.toBeInTheDocument();
  expect(container.querySelector('[data-tour="ai-toolset"]')).toBeNull();
  // Nothing in the right stack is the breakdown; the stack itself only holds module cards.
  expect(container.querySelector('[class*="2xl:contents"]')?.textContent ?? "").not.toContain("Each tool below has a switch above");
});

test("Basic mode detects and registers machine-wide without saving the scope choice", async () => {
  const { calls } = basicBridgeWithNoRepo();
  fireEvent.click(await screen.findByRole("button", { name: "Register" }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "register_ai_tool")).toBe(true));
  expect(calls.find((c) => c.cmd === "detect_ai_tools")!.args).toMatchObject({ workingDir: null });
  expect(calls.find((c) => c.cmd === "register_ai_tool")!.args).toMatchObject({ id: "vscode", workingDir: null, global: true });
  expect(localStorage.getItem("tcm-v2-ai-scope")).toBeNull();
  expect(localStorage.getItem("tcm-v2-ai-global-allowed")).toBeNull();
});

test("Basic mode keeps the repository card away even with a repository saved; off still shows it", async () => {
  setAppSimpleModeForTest(true);
  mockIPC((cmd) => (cmd === "bridge_status" ? { port: 1, mcp_exe: "x" } : []));
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const first = renderBridge(qc);
  await screen.findByText("Connect your AI tools");
  expect(screen.queryByRole("heading", { name: "Working repositories" })).not.toBeInTheDocument();
  first.unmount();
  act(() => setAppSimpleModeForTest(false));
  renderBridge(qc);
  expect(await screen.findByRole("heading", { name: "Working repositories" })).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Writing style" })).toBeInTheDocument();
  expect(screen.getByText("Tools an assistant may use")).toBeInTheDocument();
  expect(screen.getByText("AI Tools Breakdown")).toBeInTheDocument();
});

test("out of Basic mode with no repository, the tab is still only the repository card", async () => {
  localStorage.removeItem("tcm-v2-working-dir");
  mockIPC(() => []);
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  expect(await screen.findByRole("heading", { name: "Working repositories" })).toBeInTheDocument();
  expect(screen.queryByText("Connect your AI tools")).not.toBeInTheDocument();
});

test("the grid keeps three columns at 2xl with Basic mode off, two with it on, and one with no module card", async () => {
  localStorage.setItem("tcm-v2-working-dir", "C:\repo");
  renderSimpleBridge(false);
  await screen.findByText("Connect your AI tools");
  expect(screen.getByTestId("ai-bridge-grid").className).toBe(
    "grid max-w-lg gap-6 lg:max-w-6xl lg:grid-cols-2 lg:items-start 2xl:max-w-none 2xl:grid-cols-3",
  );
  cleanup();
  renderSimpleBridge(true);
  await screen.findByText("Connect your AI tools");
  const basic = screen.getByTestId("ai-bridge-grid").className;
  expect(basic).toContain("2xl:grid-cols-2");
  expect(basic).not.toContain("2xl:grid-cols-3");
  cleanup();
  act(() => setModulesForTest([]));
  renderSimpleBridge(true);
  await screen.findByText("Connect your AI tools");
  const none = screen.getByTestId("ai-bridge-grid").className;
  expect(none).toContain("lg:grid-cols-1");
  expect(none).not.toContain("lg:grid-cols-2");
});

// Basic mode gives the Database Access card the width and shows what it is
// connected to (never a password or a connection string); Advanced keeps
// the notes Basic drops.
function renderDbBridge(simple: boolean, selected = "dev-read") {
  setAppSimpleModeForTest(simple);
  localStorage.setItem("tcm-v2-db-selected", selected);
  dbMocks((cmd) => {
    if (cmd === "env_list") return { active: ENV_DEFAULT.id, environments: [ENV_DEFAULT, ENV_QA] };
    return undefined;
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
}

test("Basic mode shows the chosen database's connection on the Database Access card", async () => {
  renderDbBridge(true);
  const card = (await screen.findByRole("heading", { name: "Database Access" })).closest("section")!;
  expect(card.className).toContain("lg:col-span-full");
  await within(card).findByText("sgdev01db02.cloud");
  const conn = within(card).getByTestId("db-connection");
  expect(within(conn).getByText("Server")).toBeInTheDocument();
  expect(within(conn).getByText("sgdev01db02.cloud")).toBeInTheDocument();
  expect(within(conn).getByText("hrmmain")).toBeInTheDocument();
  expect(within(conn).getByText("Default")).toBeInTheDocument();
  expect(within(conn).queryByText("QA")).not.toBeInTheDocument();
  expect(within(conn).getByText("sgdev01db02_readonly")).toBeInTheDocument();
  expect(conn.textContent).not.toMatch(/password|Password=|Server=/i);
});

test("Basic mode says to pick a database when none is chosen", async () => {
  renderDbBridge(true, "");
  expect(await screen.findByText("Pick a database to see its connection.")).toBeInTheDocument();
});

test("Basic mode drops the read-only note and the Auto Test allow note; Advanced keeps both", async () => {
  const line = /With Auto Test on, Claude Code and Cursor are told to allow the Auto Test tools/;
  renderDbBridge(true);
  await screen.findByText("Server");
  expect(screen.queryByText("This login can only read this database.")).not.toBeInTheDocument();
  expect(screen.queryByText(line)).not.toBeInTheDocument();
  cleanup();
  renderDbBridge(false);
  expect(await screen.findByText("This login can only read this database.")).toBeInTheDocument();
  expect(screen.getByText(line)).toBeInTheDocument();
  expect(screen.queryByTestId("db-connection")).not.toBeInTheDocument();
});

test("the bottom row of the card has Forget login settings on the left and Manage databases on the right", async () => {
  renderDbBridge(false);
  const card = (await screen.findByRole("heading", { name: "Database Access" })).closest("section")!;
  const forget = await within(card).findByRole("button", { name: "Forget login settings" });
  const manage = within(card).getByRole("button", { name: /^Manage databases/ });
  expect(forget.parentElement).toBe(manage.parentElement);
  expect(forget.compareDocumentPosition(manage) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

test("Forget login settings asks first, says what is removed and what is not, and Cancel changes nothing", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  let forgot = 0;
  dbMocks((cmd) => {
    if (cmd === "db_databases") return FORGET_DBS;
    // QA uses the added database, so it will need another picked.
    if (cmd === "env_list") {
      return { active: ENV_DEFAULT.id, environments: [{ ...ENV_DEFAULT, db_id: "dev-login" }, { ...ENV_QA, db_id: ADDED_DB.id }] };
    }
    if (cmd === "forget_db_credentials") {
      forgot += 1;
      return null;
    }
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  // The environments and the databases are both in before the dialog opens.
  await screen.findByRole("button", { name: "Manage databases (5)" });
  await waitFor(() => expect(envCard()).toHaveTextContent("Default"));
  fireEvent.click(await screen.findByRole("button", { name: "Forget login settings" }));
  const dialog = await screen.findByRole("dialog", { name: "Forget login settings for 2 databases?" });
  // Added: removed with its login. Customised built-in: back to built-in.
  expect(dialog.textContent).toMatch(/Databases you added: these are removed, with their logins/);
  expect(within(dialog).getByText("Staging")).toBeInTheDocument();
  expect(dialog.textContent).toMatch(/Environments that use one of them will need a database picked again/);
  expect(within(dialog).getByText("QA")).toBeInTheDocument();
  expect(dialog.textContent).toMatch(/their own login goes back to the built-in one/);
  expect(within(dialog).getByText("Dev - dev login")).toBeInTheDocument();
  // Built-in databases nobody changed are not listed, and they stay.
  for (const label of ["Dev - read only", "QA - read only", "Your own database"]) {
    expect(within(dialog).queryByText(label)).not.toBeInTheDocument();
  }
  expect(dialog.textContent).toMatch(/Built-in databases stay/);
  expect(dialog.textContent).not.toMatch(/databases themselves stay/);
  expect(dialog.textContent).toMatch(/every\s+environment/);
  expect(dialog.textContent).toMatch(/cannot be undone/);
  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "Forget login settings for 2 databases?" })).not.toBeInTheDocument(),
  );
  expect(forgot).toBe(0);
  expect(localStorage.getItem("tcm-v2-db-selected")).toBe("dev-login");
});

test("your own database is listed once it is set up, even after its login was removed", async () => {
  // Remove login keeps its server and database; Forget clears all of it.
  const own = { ...FORGET_DBS.find((d) => d.id === "own")!, server: "my-sql", database: "hr", customised: true, has_password: false };
  dbMocks((cmd) => {
    if (cmd === "db_databases") return FORGET_DBS.map((d) => (d.id === "own" ? own : d));
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  await screen.findByRole("button", { name: "Manage databases (5)" });
  fireEvent.click(await screen.findByRole("button", { name: "Forget login settings" }));
  const dialog = await screen.findByRole("dialog", { name: "Forget login settings for 3 databases?" });
  expect(within(dialog).getByText("Your own database")).toBeInTheDocument();
  expect(dialog.textContent).toMatch(/its server, database and login are cleared/);
});

test("on a fresh install, with only built-in databases, there is nothing to forget and the line is disabled", async () => {
  // The built-in logins are never touched by Forget, so they do not count.
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const btn = await screen.findByRole("button", { name: "Forget login settings" });
  await waitFor(() => expect(btn).toBeDisabled());
  expect(btn).toHaveAttribute("title", expect.stringMatching(/nothing to forget/));
});

test("a write switch left on in another environment makes Forget available again", async () => {
  localStorage.setItem("tcm-v2-db-writes:env-00000002", "1");
  dbMocks();
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const btn = await screen.findByRole("button", { name: "Forget login settings" });
  await waitFor(() => expect(btn).not.toBeDisabled());
});

test("the Environment card has the assistant's switching toggle, in Basic mode too", async () => {
  setAppSimpleModeForTest(true);
  dbMocks((cmd) => {
    if (cmd === "env_list") return { active: ENV_DEFAULT.id, environments: [ENV_DEFAULT] };
    if (cmd === "get_app_settings") return { assistant_env_switch: true };
    return undefined;
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  expect(await screen.findByRole("combobox", { name: "Environment" })).toBeInTheDocument();
  expect(
    within(envCard()).getByRole("switch", { name: "Let the assistant switch environments" }),
  ).toBeInTheDocument();
});

test("the old Run changes without asking notes go when the environment changes elsewhere", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  const note = "Claude Code could not be updated";
  dbMocks((cmd) => {
    if (cmd === "env_list") return { active: ENV_DEFAULT.id, environments: [ENV_DEFAULT, ENV_QA] };
    if (cmd === "env_set_active") {
      return {
        view: { active: ENV_QA.id, environments: [ENV_DEFAULT, ENV_QA] },
        allow: [{ tool: "Claude Code", applied: false, note }],
      };
    }
    return undefined;
  });
  renderBridge(new QueryClient({ defaultOptions: { queries: { retry: false } } }));

  fireEvent.click(await screen.findByRole("combobox", { name: "Environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "QA" }));
  // The person's own switch keeps the notes it brought.
  expect(await screen.findByText(note)).toBeInTheDocument();
  act(() => setActiveEnvId("env-elsewhere"));
  await waitFor(() => expect(screen.queryByText(note)).not.toBeInTheDocument());
});

test("an answer that lands after the environment changed shows none of its notes", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-login");
  const dev = { ...ENV_DEFAULT, db_id: "dev-login", db_auto_approve: false };
  const other = { ...ENV_QA, db_id: "dev-login", db_auto_approve: false };
  const note = "VS Code keeps this in its own window";
  let answer: (outcomes: unknown) => void = () => {};
  let asked = false;
  let active = dev.id;
  dbMocks((cmd) => {
    if (cmd === "env_list") return { active, environments: [dev, other] };
    if (cmd === "set_db_auto_approve") {
      asked = true;
      return new Promise((r) => (answer = r));
    }
    return undefined;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  renderBridge(qc);
  await screen.findByText("Signs in as sgdev01db01_devlogin");
  await waitFor(() => expect(screen.getByRole("switch", { name: "Create, update and delete" })).not.toBeDisabled());
  fireEvent.click(screen.getByRole("switch", { name: "Create, update and delete" }));
  const noAsk = () => screen.getByRole("switch", { name: "Run database changes without asking" });
  await waitFor(() => expect(noAsk()).not.toBeDisabled());
  fireEvent.click(noAsk());
  await waitFor(() => expect(asked).toBe(true));

  active = other.id;
  act(() => {
    qc.setQueryData(envKeys.list, { active: other.id, environments: [dev, other] });
    setActiveEnvId(other.id);
  });
  await act(async () => answer([{ tool: "VS Code", applied: false, note }]));
  // Let the list be read again, as the answer asks.
  await act(() => new Promise((r) => setTimeout(r, 100)));
  expect(screen.queryByText(note)).not.toBeInTheDocument();
});
