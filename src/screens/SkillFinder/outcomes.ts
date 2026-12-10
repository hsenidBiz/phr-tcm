import type { InstallOutcome } from "../../bindings";

export interface OutcomeSummary {
  success: string | null;
  errors: string[];
  terminal: { plugin: string; message: string; command: string }[];
}

function joinNames(names: string[]): string {
  if (names.length <= 1) return names.join("");
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** Sorts the outcomes of an Add or Add recommended into one success line, error lines, and terminal commands. */
export function summarize(outcomes: InstallOutcome[]): OutcomeSummary {
  const added = outcomes.filter((o) => o.ok).map((o) => o.plugin);
  const failed = outcomes.filter((o) => !o.ok);
  return {
    success: added.length ? `Added ${joinNames(added)}.` : null,
    errors: failed.filter((o) => !o.terminal_command).map((o) => o.message),
    terminal: failed.flatMap((o) => (o.terminal_command ? [{ plugin: o.plugin, message: o.message, command: o.terminal_command }] : [])),
  };
}
