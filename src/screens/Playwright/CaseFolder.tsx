// Under a case's row: where the case goes, and the control that gives it (or
// takes back) a folder of its own, or picks one of its area's group of folders.

import type { FolderGroup, PreviewCase } from "../../bindings";
import { Button } from "../../components/ui/button";
import Combobox from "../../components/ui/combobox";
import { Select } from "../../components/ui/select";
import { IconConfirm, IconEdit, IconUndo } from "../../lib/actionIcons";
import type { CaseFolders } from "./caseFolders";
import { presentMembers } from "./folderGroups";
import type { Placements } from "./usePlacements";

export default function CaseFolder({
  c,
  placements,
  folders,
  busy,
  indent,
}: {
  c: PreviewCase;
  placements: Placements;
  folders: CaseFolders;
  busy: boolean;
  /** The margin that lines it up with the row's title. */
  indent: string;
}) {
  const { own, setOwn, structure, featurePaths, invalidOwn } = placements;
  const { isNewFolder, groupOf, keptFolderOf, groupSuggestionFor, suggestionFor } = folders;
  const takeSuggestion = (id: number, path: string) => setOwn((cur) => ({ ...cur, [id]: path }));

  const groupFolderLine = (group: FolderGroup) => {
    const id = c.case_id;
    const paths = presentMembers(group, featurePaths).map((m) => `${group.parent}/${m}`);
    const own_ = id in own ? own[id] : "";
    const lower = (v: string) => v.toLowerCase();
    // A pinned folder that differs from a member only in letter case is that member.
    const matched = paths.find((p) => lower(p) === lower(own_));
    const picked = matched ?? own_;
    const absent = own_ !== "" && !matched && structure.data !== undefined && group.members.some((m) => lower(`${group.parent}/${m}`) === lower(own_));
    const outside = own_ !== "" && !matched && !absent && !group.members.some((m) => lower(`${group.parent}/${m}`) === lower(own_));
    const kept = picked === "" ? keptFolderOf(c) : null;
    const suggested = picked === "" ? groupSuggestionFor(c, group) : null;
    return (
      <div className={`${indent} space-y-1`}>
        <div className="flex items-center gap-2">
          <Select
            className="min-w-0 flex-1"
            aria-label={`Folder for #${id}`}
            triggerClassName="py-1.5 font-mono text-xs"
            value={picked}
            disabled={busy}
            onChange={(e) => {
              const v = e.target.value;
              setOwn((cur) => {
                const next = { ...cur };
                if (v === "") delete next[id];
                else next[id] = v;
                return next;
              });
            }}
          >
            <option value="">Choose a folder</option>
            {paths.map((p) => (
              <option key={p} value={p}>
                {p}
              </option>
            ))}
            {(outside || absent) && <option value={picked}>{picked}</option>}
          </Select>
          {suggested && (
            <>
              <span className="min-w-0 shrink truncate font-mono text-xs text-accent" title={suggested}>
                {`Suggested: ${suggested.split("/").pop()}`}
              </span>
              <Button
                size="sm"
                variant="ghost"
                aria-label={`Use the suggested folder for #${id}`}
                title="Send this case to the suggested folder"
                disabled={busy}
                onClick={() => takeSuggestion(id, suggested)}
              >
                <IconConfirm aria-hidden />
                Use
              </Button>
            </>
          )}
        </div>
        {picked === "" && kept === null && <p className="text-xs text-warning">Needs a folder</p>}
        {kept !== null && (
          <p className="text-xs text-faint">{kept ? `Keeps ${kept} when you save` : "Keeps its folder when you save"}</p>
        )}
        {absent && <p className="text-xs text-warning">Not in the clone</p>}
        {outside && <p className="text-xs text-warning">Outside the area's group of folders</p>}
      </div>
    );
  };

  /** Where the case goes, and the control that gives it (or takes back) its own folder. */
  const folderLine = () => {
    if (c.excluded) return null;
    const id = c.case_id;
    const group = groupOf(c);
    if (group) return groupFolderLine(group);
    if (!(id in own)) {
      const suggested = suggestionFor(c);
      return (
        <div className={`${indent} flex items-center gap-2`}>
          <span className="min-w-0 flex-1 truncate font-mono text-xs text-faint" title={c.seg ?? undefined}>
            {c.seg ?? "No folder yet"}
          </span>
          {suggested && (
            <>
              <span className="min-w-0 shrink truncate font-mono text-xs text-accent" title={suggested}>
                {`Suggested: ${suggested.split("/").pop()}`}
              </span>
              <Button
                size="sm"
                variant="ghost"
                aria-label={`Use the suggested folder for #${id}`}
                title="Send this case to the suggested folder instead of its area's"
                disabled={busy}
                onClick={() => takeSuggestion(id, suggested)}
              >
                <IconConfirm aria-hidden />
                Use
              </Button>
            </>
          )}
          <Button
            size="sm"
            variant="ghost"
            aria-label={`Give #${id} its own folder`}
            title="Send this case to a different folder from the rest of its area"
            disabled={busy}
            onClick={() => setOwn((cur) => ({ ...cur, [id]: c.seg ?? "" }))}
          >
            <IconEdit aria-hidden />
            Own folder
          </Button>
        </div>
      );
    }
    return (
      <div className={`${indent} space-y-1`}>
        <div className="flex items-center gap-2">
          <Combobox
            className="min-w-0 flex-1"
            ariaLabel={`Folder for #${id}`}
            placeholder="sl/admin/performance/feature"
            allowCustom
            seedQuery
            options={featurePaths}
            triggerClassName="py-1.5 font-mono text-xs"
            disabled={busy}
            value={own[id]}
            onChange={(v) => setOwn((cur) => ({ ...cur, [id]: v }))}
          />
          <Button
            size="sm"
            variant="ghost"
            aria-label={`Use the area's folder for #${id}`}
            title="Send this case where the rest of its area goes"
            disabled={busy}
            onClick={() =>
              setOwn((cur) => {
                const next = { ...cur };
                delete next[id];
                return next;
              })
            }
          >
            <IconUndo aria-hidden />
            Area's folder
          </Button>
        </div>
        {invalidOwn.has(id) && <p className="text-xs text-danger">needs a folder path</p>}
        {isNewFolder(own[id]) && <p className="text-xs text-warning">A new folder will be created.</p>}
      </div>
    );
  };

  return folderLine();
}
