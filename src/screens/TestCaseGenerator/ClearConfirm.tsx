// The question before a feature moves to History. It is the only copy of a local-only
// feature, so the sentence says so; a published one says what stays on the wiki.

import { useEffect, useId, useState } from "react";
import { commands, type ClearCheck, type SkillWorkspaceView } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { IconCancel, IconMoveToHistory } from "../../lib/actionIcons";
import { unwrapStr } from "../../lib/ipc";

export default function ClearConfirm({
  org,
  entry,
  onCleared,
  onCancel,
}: {
  org: string;
  entry: SkillWorkspaceView;
  onCleared: () => void;
  onCancel: () => void;
}) {
  const titleId = useId();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [check, setCheck] = useState<ClearCheck | null>(null);

  useEffect(() => {
    let live = true;
    unwrapStr(commands.skillWorkspaceClearCheck(org, entry.feature))
      .then((c) => live && setCheck(c))
      .catch((e) => live && setError(e instanceof Error ? e.message : String(e)));
    return () => {
      live = false;
    };
  }, [org, entry.feature]);

  const queued = check?.queued ?? 0;
  const unreadable = check?.queued_unreadable ?? false;
  const discarding = queued > 0 || unreadable;
  const queueSentence = unreadable
    ? "A queue file of this feature could not be read."
    : `${queued} ${queued === 1 ? "test case from this feature was" : "test cases from this feature were"} sent to the queue but never uploaded.`;

  const clear = async () => {
    if (busy || !check || check.asking) return;
    setBusy(true);
    setError(null);
    try {
      await unwrapStr(commands.skillWorkspaceClear(org, entry.feature, discarding));
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setBusy(false);
      return;
    }
    onCleared();
  };

  return (
    <Modal onClose={busy ? () => undefined : onCancel} labelledBy={titleId} className="flex w-full max-w-lg flex-col gap-3 p-5">
      <h2 id={titleId} className="text-base font-semibold text-text">
        Clear this feature?
      </h2>
      <p className="text-sm text-text">{`"${entry.title}" moves to History. Its files stay readable there, read-only.`}</p>
      <p className="text-sm text-muted">
        {entry.local_only
          ? "This feature was never published: the copy in History is the only one."
          : "Its wiki pages and uploaded test cases stay where they are. Setting it up again brings the published analysis and design back."}
      </p>
      {check?.asking && <p className="text-sm text-warning">{check.asking}</p>}
      {discarding && (
        <>
          <p className="text-sm text-warning">{queueSentence}</p>
          <p className="text-sm text-warning">Move to History takes their queue files with it, and they will not be uploaded. To keep them, upload them first.</p>
        </>
      )}
      {error && (
        <p role="alert" className="text-sm text-danger">
          {error}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <Button variant="outline" disabled={busy} onClick={onCancel}>
          <IconCancel aria-hidden />
          Cancel
        </Button>
        <Button disabled={busy || !check || !!check.asking} onClick={() => void clear()}>
          <IconMoveToHistory aria-hidden />
          {discarding && !check?.asking ? "Discard and move to History" : "Move to History"}
        </Button>
      </div>
    </Modal>
  );
}
