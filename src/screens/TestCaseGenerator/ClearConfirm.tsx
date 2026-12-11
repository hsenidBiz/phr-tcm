// The question before a feature moves to History. It is the only copy of a local-only
// feature, so the sentence says so; a published one says what stays on the wiki.

import { useId, useState } from "react";
import { commands, type SkillWorkspaceView } from "../../bindings";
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

  const clear = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await unwrapStr(commands.skillWorkspaceClear(org, entry.feature));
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
        <Button disabled={busy} onClick={() => void clear()}>
          <IconMoveToHistory aria-hidden />
          Move to History
        </Button>
      </div>
    </Modal>
  );
}
