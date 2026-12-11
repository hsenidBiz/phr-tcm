// The question before answers are saved (to the wiki, or in the local workspace): the page, and every line that
// changes. The text is wiki text, so it is drawn as text, never as markup.

import { useId } from "react";
import type { AnswerStore } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { IconCancel, IconConfirm } from "../../lib/actionIcons";
import WikiPageDiff from "./WikiPageDiff";

export default function AnswersConfirm({
  preview,
  questions,
  store,
  busy,
  error,
  onYes,
  onNo,
}: {
  questions: number[];
  store: AnswerStore;
  preview: { page_path: string; old_text: string; new_text: string };
  busy: boolean;
  error: string | null;
  onYes: () => void;
  onNo: () => void;
}) {
  const titleId = useId();
  const wiki = store === "wiki";
  return (
    <Modal
      onClose={busy ? () => undefined : onNo}
      labelledBy={titleId}
      className="flex max-h-[85vh] w-full max-w-3xl flex-col gap-3 p-5"
    >
      <h2 id={titleId} className="text-base font-semibold text-text">
        {wiki ? "Save these answers to the wiki?" : "Save these answers in the workspace?"}
      </h2>
      <p className="text-sm text-muted">
        Page <span className="break-all font-mono text-xs text-text">{preview.page_path}</span>
      </p>
      <p className="text-sm text-muted">{`Answering ${questions.map((n) => `Q${n}`).join(", ")}`}</p>
      <div className="min-h-0 flex-1 overflow-auto">
        <WikiPageDiff
          page={{
            file: "",
            path: preview.page_path,
            action: "update",
            newText: preview.new_text,
            oldText: preview.old_text,
            omitted: null,
            answersRemoved: [],
          }}
        />
      </div>
      {error && (
        <p role="alert" className="text-sm text-danger">
          {error}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <Button variant="outline" disabled={busy} onClick={onNo}>
          <IconCancel aria-hidden />
          No
        </Button>
        <Button disabled={busy} onClick={onYes}>
          <IconConfirm aria-hidden />
          {wiki ? "Yes, save to the wiki" : "Yes, save in the workspace"}
        </Button>
      </div>
    </Modal>
  );
}
