// The feature page picker searches the wiki through its own command, scoped
// to one project, and gets WikiHit rows back.
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, test } from "vitest";
import { commands } from "../../../src/bindings";

afterEach(() => clearMocks());

test("searchWikiPages asks Rust for one project's pages", async () => {
  const calls: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    return [{ file_name: "Leave.md", path: "/HR/Leave", wiki_name: "HR.wiki", wiki_id: "w1", project: "HR", highlights: "" }];
  });
  const r = await commands.searchWikiPages("acme", "HR", "leave");
  expect(calls).toEqual([{ cmd: "search_wiki_pages", args: { organization: "acme", project: "HR", query: "leave" } }]);
  expect(r).toEqual({ status: "ok", data: [expect.objectContaining({ path: "/HR/Leave", wiki_name: "HR.wiki" })] });
});
