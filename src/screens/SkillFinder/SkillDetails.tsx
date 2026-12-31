import { openUrl } from "@tauri-apps/plugin-opener";
import { useId } from "react";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { IconCancel, IconCopy, IconOpenInBrowser, IconRemove } from "../../lib/actionIcons";
import { copyText } from "../../lib/clipboard";
import { toast } from "../../lib/toast";
import AddButton from "./AddButton";
import type { Source, SkillRow } from "./browse";
import type { TerminalNote } from "./outcomes";
import SkillIcon from "./SkillIcon";

const SOURCE: Record<Source, string> = { foundry: "phr-foundry", pick: "Also worth a look", anthropic: "Anthropic's list" };

function Fact({ term, value }: { term: string; value: string }) {
  return (
    <>
      <dt className="text-muted">{term}</dt>
      <dd className="min-w-0 break-words text-text">{value}</dd>
    </>
  );
}

/** Everything about one row, and the only place it can be removed from. */
export default function SkillDetails({
  row,
  note,
  locked,
  onAdd,
  onRemove,
  onClose,
}: {
  row: SkillRow;
  /** Set when adding this one needs a terminal. */
  note?: TerminalNote;
  locked: boolean;
  onAdd: () => void;
  onRemove: () => void;
  onClose: () => void;
}) {
  const titleId = useId();
  const copy = async (command: string) => {
    try {
      await copyText(command);
      toast.success("Copied. Paste it into a terminal.");
    } catch {
      toast.error("Could not copy to clipboard.");
    }
  };
  return (
    <Modal onClose={onClose} labelledBy={titleId} className="flex max-h-full w-full max-w-lg flex-col gap-4 p-5">
      <div className="flex min-w-0 items-center gap-2">
        <SkillIcon row={row.key} />
        <h2 id={titleId} className="min-w-0 break-words text-sm font-semibold text-text">
          {row.name}
        </h2>
      </div>
      <div className="flex min-h-0 flex-col gap-3 overflow-y-auto">
        {row.description && <p className="whitespace-pre-line break-words text-xs text-muted">{row.description}</p>}
        <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs">
          <Fact term="Source" value={SOURCE[row.source]} />
          <Fact term="Repository" value={row.repo} />
          {row.publisher && <Fact term="Publisher" value={row.publisher} />}
          {row.category && <Fact term="Category" value={row.category} />}
        </dl>
        {row.skills.length > 0 && (
          <ul className="flex flex-col gap-2">
            {row.skills.map((s) => (
              <li key={s.name} className="break-words text-xs">
                <span className="font-medium text-text">{s.name}</span>
                <p className="text-muted">{s.description ?? s.summary}</p>
              </li>
            ))}
          </ul>
        )}
        {row.installed && !row.enabled && <p className="text-xs text-muted">Turned off in Claude Code</p>}
        {note && !row.installed && (
          <div className="flex flex-col gap-1">
            <p className="break-words text-xs text-text">{note.message}</p>
            {note.command && (
              <div className="flex items-center gap-2">
                <code className="min-w-0 flex-1 overflow-x-auto rounded bg-surface-2 px-2 py-1 text-xs text-text">{note.command}</code>
                <Button size="sm" variant="outline" aria-label={`Copy the command for ${row.name}`} onClick={() => copy(note.command!)}>
                  <IconCopy aria-hidden />
                  Copy
                </Button>
              </div>
            )}
          </div>
        )}
      </div>
      <div className="flex flex-wrap items-center justify-end gap-2">
        {row.homepage && (
          <Button
            size="sm"
            variant="ghost"
            className="mr-auto"
            onClick={() => openUrl(row.homepage!).catch(() => toast.error("Could not open the browser."))}
          >
            <IconOpenInBrowser aria-hidden />
            Open website
          </Button>
        )}
        <Button size="sm" variant="ghost" onClick={onClose}>
          <IconCancel aria-hidden />
          Close
        </Button>
        {row.installed ? (
          <Button size="sm" variant="danger" aria-label={`Remove ${row.name}`} disabled={locked} onClick={onRemove}>
            <IconRemove aria-hidden />
            Remove
          </Button>
        ) : (
          <AddButton name={row.name} installed={false} available={row.available} disabled={locked} onAdd={onAdd} />
        )}
      </div>
    </Modal>
  );
}
