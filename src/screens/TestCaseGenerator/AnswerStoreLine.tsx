// One line above the questions saying where an answer is saved. A published
// workspace saves to the wiki as it always has, so it says nothing.

import type { AnswerStore } from "../../bindings";

const LINES: Record<AnswerStore, string | null> = {
  wiki: null,
  workspace:
    "Answers are saved in this feature's workspace on this computer. They go to the wiki when the analysis is published.",
  workspace_local_only: "Answers are saved in this feature's workspace on this computer.",
};

export default function AnswerStoreLine({ store }: { store: AnswerStore }) {
  const line = LINES[store];
  return line ? <p className="text-sm text-muted">{line}</p> : null;
}
