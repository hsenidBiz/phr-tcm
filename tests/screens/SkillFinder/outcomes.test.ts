import { expect, test } from "vitest";
import type { InstallOutcome } from "../../../src/bindings";
import { summarize } from "../../../src/screens/SkillFinder/outcomes";

const ok = (plugin: string): InstallOutcome => ({ plugin, marketplace: "m", ok: true, message: "Added.", terminal_command: null });

test("summarize_splits_success_errors_and_terminal", () => {
  expect(summarize([ok("a")]).success).toBe("Added a.");
  expect(summarize([ok("a"), ok("b")]).success).toBe("Added a and b.");
  const r = summarize([
    ok("a"),
    ok("b"),
    ok("c"),
    { plugin: "d", marketplace: "m", ok: false, message: "d failed.", terminal_command: null },
    { plugin: "e", marketplace: "m", ok: false, message: "e runs its own install command, so add it from a terminal:", terminal_command: "claude plugin install e@m --scope user" },
  ]);
  expect(r.success).toBe("Added a, b and c.");
  expect(r.errors).toEqual(["d failed."]);
  expect(r.terminal).toEqual([{ plugin: "e", message: "e runs its own install command, so add it from a terminal:", command: "claude plugin install e@m --scope user" }]);
  expect(summarize([{ plugin: "d", marketplace: "m", ok: false, message: "x", terminal_command: null }]).success).toBeNull();
});
