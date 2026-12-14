// How many questions wait on an answer in one feature's analysis: the chosen role's,
// or all of them with no role. Open ones only, whatever the Open / Answered picker shows.
// It reads through the same query as the answers panel, so the two always agree.

import { useMemo } from "react";
import { useAnswerRole } from "../../lib/answerRole";
import { useQuestions } from "./queries";
import { openCount, readQuestions } from "./questions";

export function useOpenQuestionCount(org: string, feature: string | null, enabled: boolean): number {
  const role = useAnswerRole();
  const q = useQuestions(org, { kind: "workspace", feature: feature ?? "" }, { enabled: enabled && !!feature });
  const text = q.data?.state === "page" ? q.data.text : null;
  return useMemo(() => (text === null ? 0 : openCount(readQuestions(text), role)), [text, role]);
}
