import { useId } from "react";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { IconCancel, IconRemove } from "../../lib/actionIcons";

/** Asks before a preview page goes. It is a local page, not the skill or its files, so the wording is not "permanent". */
export default function RemovePreviewConfirm({ title, busy, onConfirm, onClose }: { title: string; busy: boolean; onConfirm: () => void; onClose: () => void }) {
  const titleId = useId();
  return (
    <Modal onClose={onClose} labelledBy={titleId} className="flex w-full max-w-md flex-col gap-4 p-5">
      <div>
        <h2 id={titleId} className="text-sm font-semibold text-text">
          {title}
        </h2>
        <p className="mt-1 text-xs text-muted">Remove this preview page? The skill and its workspace files stay.</p>
      </div>
      <div className="flex justify-end gap-2">
        <Button variant="ghost" size="sm" onClick={onClose}>
          <IconCancel aria-hidden />
          Cancel
        </Button>
        <Button size="sm" variant="danger" disabled={busy} onClick={onConfirm}>
          <IconRemove aria-hidden />
          Remove
        </Button>
      </div>
    </Modal>
  );
}
