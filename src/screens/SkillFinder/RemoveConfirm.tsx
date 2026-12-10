import { useId } from "react";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { IconCancel, IconRemove } from "../../lib/actionIcons";

export default function RemoveConfirm({ plugin, busy, onConfirm, onClose }: { plugin: string; busy: boolean; onConfirm: () => void; onClose: () => void }) {
  const titleId = useId();
  return (
    <Modal onClose={onClose} labelledBy={titleId} className="flex w-full max-w-md flex-col gap-4 p-5">
      <div>
        <h2 id={titleId} className="text-sm font-semibold text-text">{`Remove ${plugin} from Claude Code?`}</h2>
        <p className="mt-1 text-xs text-muted">It's removed for your user. You can add it again here.</p>
      </div>
      <div className="flex justify-end gap-2">
        <Button variant="ghost" size="sm" disabled={busy} onClick={onClose}>
          <IconCancel aria-hidden />
          Cancel
        </Button>
        <Button size="sm" variant="danger" disabled={busy} onClick={onConfirm}>
          <IconRemove aria-hidden />
          {busy ? "Removing" : "Remove"}
        </Button>
      </div>
    </Modal>
  );
}
