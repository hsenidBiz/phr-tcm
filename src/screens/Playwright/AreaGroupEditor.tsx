// An export area placed as a group of folders: pick the parent folder, then
// tick the feature folders under it that cases of this area may go to. A
// ticked folder the clone no longer has stays ticked and says so, so it is not
// lost by looking. Tick matching ticks every folder whose name starts with the
// typed text (never unticks); the text itself is not saved.

import { useState } from "react";
import type { FolderGroup } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Checkbox } from "../../components/ui/checkbox";
import Combobox from "../../components/ui/combobox";
import { Input } from "../../components/ui/input";
import { IconConfirm } from "../../lib/actionIcons";
import { foldersUnder, missingMembers, parentsOf } from "./folderGroups";
import { Hint } from "./parts";

const byName = (a: string, b: string) => a.localeCompare(b);

export default function AreaGroupEditor({
  area,
  group,
  featurePaths,
  disabled,
  onChange,
}: {
  area: string;
  group: FolderGroup;
  featurePaths: string[];
  disabled: boolean;
  onChange: (g: FolderGroup) => void;
}) {
  const [prefix, setPrefix] = useState("");
  const parents = parentsOf(featurePaths);
  const parentOptions = group.parent && !parents.includes(group.parent) ? [group.parent, ...parents] : parents;
  const folders = foldersUnder(group.parent, featurePaths);
  const missing = missingMembers(group, featurePaths);
  const isMember = (name: string) => group.members.some((m) => m.toLowerCase() === name.toLowerCase());

  const set = (name: string, on: boolean) => {
    const rest = group.members.filter((m) => m.toLowerCase() !== name.toLowerCase());
    onChange({ ...group, members: (on ? [...rest, name] : rest).sort(byName) });
  };

  const typed = prefix.trim();
  const tickMatching = () => {
    const lower = typed.toLowerCase();
    const add = folders.filter((f) => f.toLowerCase().startsWith(lower) && !isMember(f));
    if (add.length === 0) return;
    onChange({ ...group, members: [...group.members, ...add].sort(byName) });
  };

  return (
    <div className="space-y-1.5">
      <Combobox
        ariaLabel={`Parent folder for ${area}`}
        placeholder="sl/admin/performance"
        options={parentOptions}
        triggerClassName="py-1.5 font-mono text-xs"
        clearable={false}
        disabled={disabled}
        value={group.parent}
        onChange={(parent) => {
          if (parent !== group.parent) onChange({ parent, members: [] });
        }}
      />
      {group.parent.trim() !== "" && folders.length === 0 && <Hint>This folder has no feature folders in the clone.</Hint>}
      <div className="flex items-center gap-2">
        <Input
          type="text"
          aria-label={`Tick folders in ${area} starting with`}
          placeholder="DW-"
          value={prefix}
          disabled={disabled}
          onChange={(e) => setPrefix(e.target.value)}
          className="min-w-0 flex-1 py-1 font-mono text-xs"
        />
        <Button size="sm" variant="outline" disabled={disabled || typed === ""} onClick={tickMatching}>
          <IconConfirm aria-hidden />
          Tick matching
        </Button>
      </div>
      <div className="max-h-48 space-y-1 overflow-y-auto">
        {folders.map((name) => (
          <label key={name} className="flex items-center gap-2 text-xs text-text">
            <Checkbox ariaLabel={`${name} in ${area}`} checked={isMember(name)} disabled={disabled} onCheckedChange={(on) => set(name, on)} />
            <span className="min-w-0 truncate font-mono">{name}</span>
          </label>
        ))}
        {missing.map((name) => (
          <label key={name} className="flex items-center gap-2 text-xs text-text">
            <Checkbox ariaLabel={`${name} in ${area}`} checked disabled={disabled} onCheckedChange={(on) => set(name, on)} />
            <span className="min-w-0 truncate font-mono">{name}</span>
            <span className="text-warning">not in the clone</span>
          </label>
        ))}
      </div>
    </div>
  );
}
