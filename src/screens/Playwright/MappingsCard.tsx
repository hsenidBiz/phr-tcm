// The mappings: where each area's specs live in the clone, which repo user
// each of TCM's accounts signs in as, and which common component each Auto Test
// component stands for. Edits are drafts until the screen around them saves.

import type { ReactNode } from "react";
import type { AreaPlacement } from "../../bindings";
import Combobox from "../../components/ui/combobox";
import { Select } from "../../components/ui/select";
import { trimSlashes } from "../../lib/trimRuns";
import AreaGroupEditor from "./AreaGroupEditor";
import type { CaseFolders } from "./caseFolders";
import { foldersUnder, isGroup } from "./folderGroups";
import NewFolder from "./NewFolder";
import { Card, Hint } from "./parts";
import type { Placements } from "./usePlacements";

export default function MappingsCard({
  clone,
  placements,
  folders,
  busy,
  actions,
}: {
  clone: string;
  placements: Placements;
  folders: CaseFolders;
  busy: boolean;
  actions?: ReactNode;
}) {
  const { preview, areas, setAreas, users, setUsers, comps, setComps, structure, featurePaths, invalid, draftComps } =
    placements;
  const { isNewFolder } = folders;
  if (!preview || !areas || !users) return null;
  const usedComponents = preview.components ?? [];
  const commonComponents = preview.common_components ?? [];

  const place = (name: string): AreaPlacement => areas?.[name] ?? { path: "" };
  const setPlace = (name: string, p: AreaPlacement) => setAreas((cur) => ({ ...(cur ?? {}), [name]: p }));
  /** One folder to a group (its parent, with the folder ticked) and back (the first ticked folder). */
  const changeKind = (name: string, kind: string) => {
    const cur = place(name);
    if (kind === "group" && !isGroup(cur)) {
      const parts = trimSlashes(cur.path).split("/");
      const last = parts.pop() ?? "";
      const parent = parts.join("/");
      const listed = foldersUnder(parent, featurePaths).find((f) => f.toLowerCase() === last.toLowerCase());
      setPlace(name, { parent, members: listed ? [listed] : [] });
    } else if (kind === "folder" && isGroup(cur)) {
      setPlace(name, { path: cur.members[0] && cur.parent ? `${cur.parent}/${cur.members[0]}` : "" });
    }
  };

  return (
    <Card title="Mappings" actions={actions} bodyClassName="space-y-4 p-3" className="overflow-visible">
        <section className="space-y-2">
          <h4 className="text-xs font-medium text-text">Areas</h4>
          <Hint>Where each area's specs go in the clone: one feature folder under suites/, such as sl/admin/performance/rating-methods, or a group of folders under one parent when each case belongs in one of them.</Hint>
          {preview.clone_ok && (
            <NewFolder clone={clone} paths={featurePaths} disabled={busy} onCreated={() => void structure.refetch()} />
          )}
          {preview.areas.length === 0 && <Hint>No areas yet.</Hint>}
          {preview.areas.map((name) => {
            const p = place(name);
            return (
              <div key={name} className="space-y-1">
                <div className="flex items-baseline justify-between gap-2">
                  <span className="text-sm text-text">{name}</span>
                  {invalid.has(name) && (
                    <span className="text-xs text-danger">
                      {isGroup(p) ? "needs a parent folder and at least one ticked folder" : "needs a folder path"}
                    </span>
                  )}
                </div>
                <Select
                  aria-label={`Placement for ${name}`}
                  triggerClassName="py-1.5 text-xs"
                  value={isGroup(p) ? "group" : "folder"}
                  disabled={busy}
                  onChange={(e) => changeKind(name, e.target.value)}
                >
                  <option value="folder">One folder</option>
                  <option value="group">Group of folders</option>
                </Select>
                {isGroup(p) ? (
                  <AreaGroupEditor area={name} group={p} featurePaths={featurePaths} disabled={busy} onChange={(g) => setPlace(name, g)} />
                ) : (
                  <>
                    <Combobox
                      ariaLabel={`Folder for ${name}`}
                      placeholder="sl/admin/performance/feature"
                      allowCustom
                      seedQuery
                      options={featurePaths}
                      triggerClassName="py-1.5 font-mono text-xs"
                      disabled={busy}
                      value={p.path}
                      onChange={(v) => setPlace(name, { path: v })}
                    />
                    {isNewFolder(p.path) && <p className="text-xs text-warning">A new folder will be created.</p>}
                  </>
                )}
              </div>
            );
          })}
        </section>

        <section className="space-y-2 border-t border-border pt-3">
          <h4 className="text-xs font-medium text-text">Accounts</h4>
          <Hint>The repo user each of your accounts signs in as.</Hint>
          {preview.accounts.length === 0 && <Hint>No accounts yet.</Hint>}
          {preview.accounts.map((key) => {
            // A saved pick the clone no longer has: shown, and said, not left blank.
            const stale = Boolean(users[key]) && !preview.user_keys.includes(users[key]);
            return (
              <div key={key} className="space-y-1">
                <div className="grid grid-cols-[minmax(0,8rem)_minmax(0,1fr)] items-center gap-2">
                  <span className="truncate text-sm text-text" title={key}>
                    {key}
                  </span>
                  <Select
                    aria-label={`User for ${key}`}
                    triggerClassName="py-1.5 text-xs"
                    disabled={busy}
                    value={users[key] ?? ""}
                    onChange={(e) => setUsers((cur) => ({ ...(cur ?? {}), [key]: e.target.value }))}
                  >
                    <option value="">Not mapped</option>
                    {stale && <option value={users[key]}>{users[key]}</option>}
                    {preview.user_keys.map((k) => (
                      <option key={k} value={k}>
                        {k}
                      </option>
                    ))}
                  </Select>
                </div>
                {stale && <p className="text-xs text-warning">{`${users[key]} is not in this clone's users.json`}</p>}
              </div>
            );
          })}
        </section>

        {usedComponents.length > 0 && (
          <section className="space-y-2 border-t border-border pt-3">
            <h4 className="text-xs font-medium text-text">Components</h4>
            <Hint>The clone's common component each of your Auto Test components stands for. A mapped one is written as a Uses line in the case's section.</Hint>
            {commonComponents.length === 0 && Object.keys(draftComps).length === 0 && (
              <Hint>This clone has no common components yet.</Hint>
            )}
            {usedComponents
              .filter((name) => commonComponents.length > 0 || draftComps[name])
              .map((name) => {
                const picked = comps?.[name] ?? "";
                // A saved pick the clone no longer has: shown, and said, not left blank.
                const stale = picked !== "" && !commonComponents.includes(picked);
                return (
                  <div key={name} className="space-y-1">
                    <div className="grid grid-cols-[minmax(0,8rem)_minmax(0,1fr)] items-center gap-2">
                      <span className="truncate text-sm text-text" title={name}>
                        {name}
                      </span>
                      <Combobox
                        ariaLabel={`Common component for ${name}`}
                        triggerClassName="py-1.5 text-xs"
                        disabled={busy}
                        value={picked}
                        items={[
                          { value: "", label: "Not mapped" },
                          ...(stale ? [{ value: picked, label: picked }] : []),
                          ...commonComponents.map((c) => ({ value: c, label: c })),
                        ]}
                        onChange={(v) => setComps((cur) => ({ ...(cur ?? {}), [name]: v }))}
                      />
                    </div>
                    {stale && <p className="text-xs text-warning">{`${picked} is not under suites/common-components in this clone`}</p>}
                  </div>
                );
              })}
          </section>
        )}
    </Card>
  );
}
