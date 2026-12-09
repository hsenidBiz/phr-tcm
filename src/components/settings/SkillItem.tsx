import { IconDownload, IconRefresh, IconRemove } from "../../lib/actionIcons";
import type { SkillRow } from "../../bindings";
import { Button } from "../ui/button";

/** One skill in the Skills card: where it came from, whether TCM is ready for it,
 *  and the one or two buttons that fit its state. */
export default function SkillItem({
  row,
  busy,
  onInstall,
  onUpdate,
  onRemove,
}: {
  row: SkillRow;
  busy: boolean;
  onInstall(): void;
  onUpdate(): void;
  onRemove(): void;
}) {
  const origin =
    row.source === "LocalFolder" ? "Local folder" : row.commit ? `${row.kit} · ${row.commit.slice(0, 7)}` : row.kit;
  return (
    <li className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-2">
      <div className="min-w-[12rem] flex-1">
        <p className="text-sm text-text">{row.name}</p>
        <p className="text-xs text-muted">{origin}</p>
        {row.description && <p className="text-xs text-muted">{row.description}</p>}
        {row.tcm?.state === "ready" && (
          <>
            <p className="text-xs text-success">Ready for TCM</p>
            <p className="text-xs text-muted">Uses: {row.tools.join(", ")}</p>
            {row.ui_blocks.length > 0 && <p className="text-xs text-muted">Shows: {row.ui_blocks.join(", ")}</p>}
          </>
        )}
        {row.tcm?.state === "not_ready" && (
          <p className="text-xs text-warning">Not ready for TCM: {row.tcm.reason}</p>
        )}
        {row.tcm?.state === "no_tools" && <p className="text-xs text-muted">No TCM tools</p>}
        {row.missing && <p className="text-xs text-danger">Folder missing</p>}
      </div>
      <div className="flex gap-2">
        {!row.installed && (
          <Button size="sm" variant="outline" disabled={busy} aria-label={`Install ${row.name}`} onClick={onInstall}>
            <IconDownload aria-hidden />
            Install
          </Button>
        )}
        {row.update_available && (
          <Button size="sm" variant="outline" disabled={busy} aria-label={`Update ${row.name}`} onClick={onUpdate}>
            <IconRefresh aria-hidden />
            Update
          </Button>
        )}
        {row.installed && (
          <Button size="sm" variant="ghost" disabled={busy} aria-label={`Remove ${row.name}`} onClick={onRemove}>
            <IconRemove aria-hidden />
            Remove
          </Button>
        )}
      </div>
    </li>
  );
}
