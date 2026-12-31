// The area, case, account and component placements being edited: seeded from
// the preview (with a suggestion for each area not placed yet, unsaved until
// confirmed), compared with what is saved, and written back as one map.

import { useCallback, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { commands, type AreaPlacement, type ExportMap, type Placement, type Preview } from "../../bindings";
import { useHoldsUnsavedWork } from "../../hooks/useHoldsUnsavedWork";
import { unwrapStr } from "../../lib/ipc";
import { trimSlashes } from "../../lib/trimRuns";
import { isGroup } from "./folderGroups";
import { STRUCTURE_KEY } from "./parts";

const byName = (a: string, b: string) => a.localeCompare(b);

/** Blank, or holding only blanks. */
function isBlank(v: unknown): boolean {
  if (v === "" || v === null || v === undefined) return true;
  return typeof v === "object" && Object.values(v).every(isBlank);
}

/** The rows as text without their blank entries, so a row filled in and then
 * cleared compares as never touched. */
function filledOnly(rows: unknown): string {
  return JSON.stringify(rows, (_key, v: unknown) => (isBlank(v) ? undefined : v));
}

export function usePlacements({
  org,
  project,
  caseIds,
  modules,
  clone,
}: {
  org: string;
  project: string;
  caseIds: number[];
  /** Each case's Module: the area of a script that names none is picked by it. */
  modules: [number, string][];
  clone: string;
}) {
  const [preview, setPreview] = useState<Preview | null>(null);
  /**
   * The area rows and account picks being edited; seeded from the saved map,
   * with a suggestion for each area not placed yet (unsaved until confirmed).
   */
  const [areas, setAreas] = useState<Record<string, AreaPlacement> | null>(null);
  const [users, setUsers] = useState<Record<string, string> | null>(null);
  /** TCM component name to the repo common component it stands for, as being edited. */
  const [comps, setComps] = useState<Record<string, string> | null>(null);
  /** Cases given their own folder: case id to the path as typed. */
  const [own, setOwn] = useState<Record<number, string>>({});
  /** The rows as they were last seeded from a preview. What they suggest is
   * not the person's work; only what differs from this is. */
  const [seeded, setSeeded] = useState("");
  useHoldsUnsavedWork(seeded !== "" && filledOnly([areas, users, comps, own]) !== filledOnly(JSON.parse(seeded)));

  // The clone's own folders, offered as you type. The Overview's query, so
  // an open Playwright tab has them already and nothing is cached twice.
  const structure = useQuery({
    queryKey: [STRUCTURE_KEY, clone],
    queryFn: () => unwrapStr(commands.pwRepoStructure(clone)),
    enabled: clone !== "",
    staleTime: Infinity,
  });
  const featurePaths = (structure.data?.features ?? []).map((f) => f.path.join("/"));

  /** Reads the preview again. `reseed` puts the rows back to what is saved. */
  const refresh = useCallback(async (reseed = true) => {
    const p = await unwrapStr(commands.pwExportPreview(org, project, caseIds, modules));
    setPreview(p);
    if (reseed) {
      const rows = [
        { ...(p.suggested ?? {}), ...(p.map.areas ?? {}) },
        { ...(p.map.accounts?.[p.environment] ?? {}) },
        { ...(p.map.components ?? {}) },
        Object.fromEntries(Object.entries(p.map.cases ?? {}).map(([id, pl]) => [Number(id), pl?.path ?? ""])),
      ] as const;
      setAreas(rows[0]);
      setUsers(rows[1]);
      setComps(rows[2]);
      setOwn(rows[3]);
      setSeeded(JSON.stringify(rows));
    }
  }, [org, project, caseIds, modules]);

  // What the rows hold, as it would be saved, against what is saved. A row
  // blanked over a saved mapping is invalid: it blocks the save instead of
  // dropping the mapping. The text is trimmed, and so is a trailing slash;
  // it is never lowercased for the person (the save refuses what is not valid).
  const savedAreas = preview?.map.areas ?? {};
  const savedUsers = preview?.map.accounts?.[preview.environment] ?? {};
  const invalid = new Set<string>();
  const draftAreas: Record<string, AreaPlacement> = {};
  for (const [name, p] of Object.entries(areas ?? {})) {
    if (isGroup(p)) {
      // A group is never blank: it needs its parent and a ticked folder.
      const parent = trimSlashes(p.parent);
      if (parent && p.members.length > 0) draftAreas[name] = { parent, members: [...p.members].sort(byName) };
      else invalid.add(name);
      continue;
    }
    const typed = trimSlashes(p.path);
    if (typed) draftAreas[name] = { path: typed };
    else if (p.path.trim() || name in savedAreas) invalid.add(name);
  }
  const draftUsers = Object.fromEntries(Object.entries(users ?? {}).filter(([, v]) => v));
  // Components the same way. The whole saved map is kept, so a mapping for a
  // component these cases do not use is not lost by saving.
  const savedComps = Object.fromEntries(Object.entries(preview?.map.components ?? {}).filter(([, v]) => v));
  const draftComps = Object.fromEntries(Object.entries(comps ?? {}).filter(([, v]) => v));
  // Own folders the same way: one blanked is invalid until it is given a
  // path or handed back to its area.
  const savedCases = preview?.map.cases ?? {};
  const invalidOwn = new Set<number>();
  const draftCases: Record<number, Placement> = {};
  for (const [id, raw] of Object.entries(own)) {
    const typed = trimSlashes(raw);
    if (typed) draftCases[Number(id)] = { path: typed };
    else invalidOwn.add(Number(id));
  }
  const pathsOf = (m: Record<string, Placement | undefined>) =>
    JSON.stringify(Object.entries(m).map(([k, v]) => [k, v?.path ?? ""]).sort());
  // A group's members compare sorted: their order is not a change.
  const areasKey = (m: Record<string, AreaPlacement | undefined>) =>
    JSON.stringify(
      Object.entries(m)
        .map(([k, v]) => [k, v && isGroup(v) ? { parent: v.parent, members: [...v.members].sort(byName) } : v])
        .sort(([a], [b]) => String(a).localeCompare(String(b))),
    );
  const unsaved =
    invalid.size > 0 ||
    invalidOwn.size > 0 ||
    pathsOf(draftCases) !== pathsOf(savedCases) ||
    areasKey(draftAreas) !== areasKey(savedAreas) ||
    JSON.stringify(Object.entries(draftUsers).sort()) !== JSON.stringify(Object.entries(savedUsers).sort()) ||
    JSON.stringify(Object.entries(draftComps).sort()) !== JSON.stringify(Object.entries(savedComps).sort());

  /** Writes the rows as they are, and answers what it wrote; nothing while one
   * of them is invalid. */
  const writeMap = async (): Promise<ExportMap | null> => {
    if (!preview || invalid.size > 0 || invalidOwn.size > 0) return null;
    const map: ExportMap = {
      areas: draftAreas,
      cases: draftCases,
      accounts: { ...(preview.map.accounts ?? {}), [preview.environment]: draftUsers },
      components: draftComps,
    };
    await unwrapStr(commands.pwExportSaveMap(org, project, map));
    return map;
  };

  /** Takes `map`, just written, as what is saved: for when the preview cannot
   * be read again to say so. */
  const markSaved = (map: ExportMap) => {
    setPreview((p) => p && { ...p, map });
    setSeeded(JSON.stringify([areas, users, comps, own]));
  };

  return {
    preview,
    areas,
    setAreas,
    users,
    setUsers,
    comps,
    setComps,
    own,
    setOwn,
    structure,
    featurePaths,
    refresh,
    writeMap,
    markSaved,
    invalid,
    invalidOwn,
    draftComps,
    unsaved,
  };
}

export type Placements = ReturnType<typeof usePlacements>;
