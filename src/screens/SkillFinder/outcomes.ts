import type { InstallOutcome } from "../../bindings";

export interface TerminalNote {
  message: string;
  /** None with only Claude Desktop: there may be no `claude` to type. */
  command: string | null;
}

export interface OutcomeSummary {
  success: string | null;
  errors: string[];
  terminal: (TerminalNote & { key: string })[];
}

function joinNames(names: string[]): string {
  if (names.length <= 1) return names.join("");
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** Sorts the outcomes of an Add or Add all recommended into one success line, error lines, and the ones that need a terminal. */
export function summarize(outcomes: InstallOutcome[]): OutcomeSummary {
  const added = outcomes.filter((o) => o.ok).map((o) => o.plugin);
  const failed = outcomes.filter((o) => !o.ok);
  return {
    success: added.length ? `Added ${joinNames(added)}.` : null,
    errors: failed.filter((o) => !o.needs_terminal).map((o) => o.message),
    terminal: failed
      .filter((o) => o.needs_terminal)
      .map((o) => ({ key: `${o.plugin}@${o.marketplace}`, message: o.message, command: o.terminal_command })),
  };
}
