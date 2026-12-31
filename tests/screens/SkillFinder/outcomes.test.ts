import { expect, test } from "vitest";
import type { InstallOutcome } from "../../../src/bindings";
import { summarize } from "../../../src/screens/SkillFinder/outcomes";
import { ok } from "./fixtures";

const failed = (plugin: string, message: string, over: Partial<InstallOutcome> = {}): InstallOutcome => ({ ...ok(plugin, "m"), ok: false, message, ...over });

test("summarize_splits_success_errors_and_terminal", () => {
  expect(summarize([ok("a")]).success).toBe("Added a.");
  expect(summarize([ok("a"), ok("b")]).success).toBe("Added a and b.");
  const r = summarize([
    ok("a"),
    ok("b"),
    ok("c"),
    failed("d", "d failed."),
    failed("e", "e needs a terminal:", { needs_terminal: true, terminal_command: "claude plugin install e@m --scope user" }),
    failed("f", "f needs Claude Code.", { needs_terminal: true }),
  ]);
  expect(r.success).toBe("Added a, b and c.");
  expect(r.errors).toEqual(["d failed."]);
  expect(r.terminal).toEqual([
    { key: "e@m", message: "e needs a terminal:", command: "claude plugin install e@m --scope user" },
    { key: "f@m", message: "f needs Claude Code.", command: null },
  ]);
  expect(summarize([failed("d", "x")]).success).toBeNull();
});
