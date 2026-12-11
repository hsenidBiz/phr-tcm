// "Waiting on an answer": the open questions of one feature's analysis, with a
// box for each answer. Saving previews the page first, asks with the changed
// lines shown, and writes exactly what was previewed. What the person typed
// is kept in state here, so a re-read of the page never clears it.

import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { commands, type AnswerRole, type AnswerTarget, type AnswersRequest } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Select } from "../../components/ui/select";
import { IconConfirm, IconRefresh } from "../../lib/actionIcons";
import { setAnswerRole, useAnswerRole } from "../../lib/answerRole";
import { unwrapStr } from "../../lib/ipc";
import { toast } from "../../lib/toast";
import AnswersConfirm from "./AnswersConfirm";
import AnswerStoreLine from "./AnswerStoreLine";
import CommandLine from "./CommandLine";
import { commandLine } from "./model";
import QuestionCard, { type AnswerDraft } from "./QuestionCard";
import { answerTargetKey, generatorKeys, useQuestions } from "./queries";
import { readQuestions, visibleCards, type StateFilter, type WhoFilter } from "./questions";

const EMPTY: AnswerDraft = { answer: "", doc: "" };
const CHANGED = "The page changed on the wiki since it was opened. It has been read again, and your answers are kept.";
const CHANGED_LOCAL = "The answers file changed since it was opened. It has been read again, and your answers are kept.";
const SHOWN_MOVED = "The answers changed since they were shown. Look at the changes again, then save.";
const NO_NAME =
  "Your Azure DevOps account has no display name to sign the answers with, so answers cannot be saved.";

type Pending = { request: AnswersRequest; shown: string; page_path: string; old_text: string; new_text: string };

const messageOf = (e: unknown) => (e instanceof Error ? e.message : String(e));

export default function AnswersPanel({
  org,
  target,
  focus = null,
  onUac,
  drafts: heldDrafts,
  setDrafts: setHeldDrafts,
}: {
  org: string;
  target: AnswerTarget;
  /** A question badge pressed on the journeys: show that card and put the cursor in its answer. */
  focus?: { q: number; n: number } | null;
  /** A UAC reference in a question table: open its source in Documents. Only where that tab exists. */
  onUac?: (label: string) => void;
  /** What the person typed, kept by a parent that outlives this panel (a tab switch unmounts it). Local when absent. */
  drafts?: Record<number, AnswerDraft>;
  setDrafts?: Dispatch<SetStateAction<Record<number, AnswerDraft>>>;
}) {
  const client = useQueryClient();
  const q = useQuestions(org, target);
  const role = useAnswerRole();
  const [who, setWho] = useState<WhoFilter>("all");
  const [state, setState] = useState<StateFilter>("open");
  const [ownDrafts, setOwnDrafts] = useState<Record<number, AnswerDraft>>({});
  const drafts = heldDrafts && setHeldDrafts ? heldDrafts : ownDrafts;
  const setDrafts = heldDrafts && setHeldDrafts ? setHeldDrafts : setOwnDrafts;
  const [busy, setBusy] = useState(false);
  const [changed, setChanged] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);

  const read = q.data?.state === "page" ? q.data : null;
  const items = useMemo(() => (read ? readQuestions(read.text) : []), [read]);
  const draftOf = (n: number) => drafts[n] ?? EMPTY;
  const answers = items
    .filter((i) => draftOf(i.q).answer.trim() !== "")
    .map((i) => ({
      q: i.q,
      answer: draftOf(i.q).answer.trim(),
      document_updated: draftOf(i.q).doc.trim() || null,
    }));
  const noAnswer = items.filter((i) => draftOf(i.q).doc.trim() !== "" && draftOf(i.q).answer.trim() === "");
  const docWithoutAnswer = noAnswer.length > 0;
  const shown = visibleCards(items, who, state);
  const hiddenNoAnswer = noAnswer.filter((i) => !shown.some((c) => c.q === i.q));
  const canSave = !!read && !!read.answering_as && !!role && answers.length > 0 && !docWithoutAnswer && !busy;

  // Once per press: show the card (switching the filters to where it is), then focus it.
  const [sought, setSought] = useState<{ q: number; n: number; found: boolean } | null>(null);
  const seen = useRef(0);
  const focused = useRef(0);
  const root = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!focus || !read || focus.n === seen.current) return;
    seen.current = focus.n;
    const item = items.find((i) => i.q === focus.q);
    if (item) {
      setWho("all");
      setState(item.answered ? "answered" : "open");
    }
    setSought({ q: focus.q, n: focus.n, found: !!item });
  }, [focus, read, items]);
  useEffect(() => {
    if (!sought || !sought.found || sought.n === focused.current) return;
    const card = root.current?.querySelector<HTMLElement>(`[data-question="${sought.q}"]`);
    if (!card) return;
    focused.current = sought.n;
    card.scrollIntoView({ block: "center" });
    card.querySelector<HTMLTextAreaElement>("textarea")?.focus({ preventScroll: true });
  }, [sought, shown]);

  const reread = () => q.refetch();
  const key = generatorKeys.questions(org, answerTargetKey(target));

  const onSave = async () => {
    if (!read || !role) return;
    const request: AnswersRequest = { version: read.version, answers, role: role as AnswerRole };
    setBusy(true);
    setChanged(false);
    setProblem(null);
    try {
      const p = await unwrapStr(commands.skillAnswersPreview(org, target, request));
      if (p.state === "ready") {
        setSaveError(null);
        setPending({ request, shown: p.shown, page_path: p.page_path, old_text: p.old_text, new_text: p.new_text });
      } else {
        setChanged(true);
        void reread();
      }
    } catch (e) {
      setProblem(messageOf(e));
    } finally {
      setBusy(false);
    }
  };

  const onYes = async () => {
    if (!pending) return;
    setBusy(true);
    setSaveError(null);
    try {
      const r = await unwrapStr(commands.skillAnswersSave(org, target, pending.request, pending.shown));
      if (r.state === "saved") {
        const sent = new Set(pending.request.answers.map((a) => a.q));
        setDrafts((d) => Object.fromEntries(Object.entries(d).filter(([n]) => !sent.has(Number(n)))));
        toast.success(read?.store === "wiki" ? "Answers saved to the wiki." : "Answers saved in the workspace.");
        setPending(null);
        void client.invalidateQueries({ queryKey: key });
      } else {
        setPending(null);
        setChanged(true);
        void reread();
      }
    } catch (e) {
      const text = messageOf(e);
      if (text === SHOWN_MOVED) {
        setPending(null);
        setProblem(text);
      } else {
        setSaveError(text);
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <section ref={root} aria-label="Waiting on an answer" className="flex flex-col gap-3">
      <h3 className="text-sm font-semibold text-text">Waiting on an answer</h3>
      {q.isPending && <p className="text-sm text-muted">Reading the questions.</p>}
      {q.isError && (
        <div className="flex flex-col items-start gap-2">
          <p className="text-sm text-danger">{q.error.message}</p>
          <Button size="sm" variant="outline" onClick={() => void q.refetch()}>
            <IconRefresh aria-hidden />
            Try again
          </Button>
        </div>
      )}
      {q.data?.state === "no_questions_yet" && (
        <p className="text-sm text-muted">The analysis has not written its questions yet.</p>
      )}
      {read && (
        <>
          <AnswerStoreLine store={read.store} />
          {read.store === "wiki" && read.newer_on_wiki && target.kind === "workspace" && (
            <div className="flex flex-col gap-1">
              <p className="text-sm text-muted">Answers were added on the wiki. Run setup to bring them down.</p>
              <CommandLine line={commandLine("setup", { feature: target.feature }) ?? ""} label="setup" />
            </div>
          )}
          {changed && <p className="text-sm text-warning">{read.store === "wiki" ? CHANGED : CHANGED_LOCAL}</p>}
          {sought && !sought.found && (
            <p className="text-sm text-muted">{`Q${sought.q} is not on the questions page, or it is closed.`}</p>
          )}
          {items.length === 0 ? (
            <p className="text-sm text-muted">No questions are waiting on an answer.</p>
          ) : (
            <>
              <div className="flex flex-wrap gap-2">
                <Select aria-label="For" className="w-48" value={who} onChange={(e) => setWho(e.target.value as WhoFilter)}>
                  <option value="all">All</option>
                  <option value="ba">BA</option>
                  <option value="se">Solution Engineer</option>
                </Select>
                <Select
                  aria-label="Show"
                  className="w-40"
                  value={state}
                  onChange={(e) => setState(e.target.value as StateFilter)}
                >
                  <option value="open">Open</option>
                  <option value="answered">Answered</option>
                </Select>
              </div>
              {shown.length === 0 ? (
                <p className="text-sm text-muted">
                  {state === "open" && who === "all" && !items.some((i) => !i.answered)
                    ? "No questions are waiting on an answer."
                    : "No questions match these filters."}
                </p>
              ) : (
                <div className="flex flex-col gap-2">
                  {shown.map((item) => (
                    <QuestionCard
                      key={item.q}
                      item={item}
                      draft={draftOf(item.q)}
                      disabled={busy}
                      onUac={onUac}
                      onDraft={(d) => setDrafts((all) => ({ ...all, [item.q]: d }))}
                    />
                  ))}
                </div>
              )}
              <div className="flex flex-wrap items-center gap-3">
                {read.answering_as ? (
                  <span className="text-sm text-muted">{`Answering as ${read.answering_as}`}</span>
                ) : (
                  <span className="text-sm text-warning">{NO_NAME}</span>
                )}
                <Select
                  aria-label="Role"
                  className="w-52"
                  value={role ?? ""}
                  onChange={(e) => setAnswerRole(e.target.value === "" ? null : (e.target.value as AnswerRole))}
                >
                  <option value="">Choose your role</option>
                  <option value="ba">BA</option>
                  <option value="solution_engineer">Solution Engineer</option>
                </Select>
                <Button disabled={!canSave} onClick={() => void onSave()}>
                  <IconConfirm aria-hidden />
                  Save answers
                </Button>
                {hiddenNoAnswer.length > 0 && (
                  <span className="text-sm text-warning">
                    {`${hiddenNoAnswer.map((i) => `Q${i.q}`).join(", ")} ${hiddenNoAnswer.length === 1 ? "has" : "have"} Document updated but no answer.`}
                  </span>
                )}
              </div>
              {problem && <p className="text-sm text-danger">{problem}</p>}
            </>
          )}
        </>
      )}
      {pending && (
        <AnswersConfirm
          preview={pending}
          questions={pending.request.answers.map((a) => a.q)}
          store={read?.store ?? "wiki"}
          busy={busy}
          error={saveError}
          onYes={() => void onYes()}
          onNo={() => setPending(null)}
        />
      )}
    </section>
  );
}
