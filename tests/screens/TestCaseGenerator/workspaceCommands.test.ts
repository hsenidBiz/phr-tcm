// The screen's four workspace commands: their wire names and arguments.

import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, test } from "vitest";
import { commands } from "../../../src/bindings";

afterEach(() => clearMocks());

test("the workspace commands carry the organization and the feature", async () => {
  const calls: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    return cmd === "skill_workspaces" ? [] : null;
  });
  await commands.skillWorkspaces("acme");
  await commands.skillWorkspaceStatus("acme", "leave", null);
  await commands.skillWorkspaceFile("acme", "leave", "test-analysis/test-analysis.md", null);
  await commands.skillUpload("acme", "HR", "leave", { id: 42, title: "Leave", project: "HR" }, null);
  expect(calls).toEqual([
    { cmd: "skill_workspaces", args: { organization: "acme" } },
    { cmd: "skill_workspace_status", args: { organization: "acme", feature: "leave", cleared: null } },
    { cmd: "skill_workspace_file", args: { organization: "acme", feature: "leave", path: "test-analysis/test-analysis.md", cleared: null } },
    { cmd: "skill_upload", args: { organization: "acme", project: "HR", feature: "leave", pbi: { id: 42, title: "Leave", project: "HR" }, module: null } },
  ]);
});
