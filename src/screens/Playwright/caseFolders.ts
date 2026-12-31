// Where each case goes, from the placements as they are being edited: its
// area's folder, a folder of its own, one of its area's group of folders, and
// the clone's folder its title points at.

import type { AreaPlacement, FolderGroup, PreviewCase } from "../../bindings";
import { trimSlashes } from "../../lib/trimRuns";
import { isGroup, presentMembers } from "./folderGroups";
import { suggestFolder, suggestMember } from "./folderSuggest";
import type { Placements } from "./usePlacements";

export function caseFolders({ preview, areas, own, featurePaths }: Placements) {
  // A typed path that is not one of the clone's features: the write creates it.
  // Only said once the clone's folders are read, and never blocks anything.
  const isNewFolder = (raw: string) => {
    const typed = trimSlashes(raw);
    return featurePaths.length > 0 && typed !== "" && !featurePaths.includes(typed);
  };

  const tidy = (path: string) => trimSlashes(path);
  /**
   * The folder the case's area holds now: the area's field as edited, not as
   * saved, found by the area name the script's route spells (the key as
   * written first, then ignoring case and outer spaces, as the export does).
   * Null when that field is empty or the area is a group of folders.
   */
  const placementIn = (map: Record<string, AreaPlacement> | undefined, c: PreviewCase): AreaPlacement | undefined => {
    if (!c.area || !map) return undefined;
    const area = c.area;
    const key = Object.prototype.hasOwnProperty.call(map, area) ? area : Object.keys(map).find((k) => k.trim().toLowerCase() === area.trim().toLowerCase());
    return key === undefined ? undefined : map[key];
  };
  const areaPlacementOf = (c: PreviewCase): AreaPlacement | undefined => placementIn(areas ?? undefined, c);
  const areaFolderOf = (c: PreviewCase): string | null => {
    if (!c.seg) return null;
    const p = areaPlacementOf(c);
    if (!p || isGroup(p)) return null;
    return tidy(p.path) || null;
  };
  /** The case's area as edited, when that area is a group of folders. */
  const groupOf = (c: PreviewCase): FolderGroup | null => {
    const p = areaPlacementOf(c);
    return p && isGroup(p) ? p : null;
  };
  /**
   * The folder a case already in the repo keeps when the save turns its area
   * from one folder into a group (the save pins it there), or null. Judged by
   * the saved placement: once saved, the case has its own folder. Only a case
   * the clone files under that very folder is pinned, so any other is judged
   * like a new one.
   */
  const keptFolderOf = (c: PreviewCase): string | null => {
    if (c.excluded || !c.in_repo || c.case_id in own) return null;
    const saved = placementIn(preview?.map.areas ?? undefined, c);
    if (!saved || isGroup(saved) || !groupOf(c)) return null;
    const folder = tidy(saved.path);
    return c.repo_folders.some((f) => f.toLowerCase() === folder.toLowerCase()) ? folder : null;
  };
  /** A grouped case's suggested folder (a full path), when it has no folder of its own yet. */
  const groupSuggestionFor = (c: PreviewCase, group: FolderGroup): string | null => {
    if (c.excluded || !c.has_script || c.case_id in own || keptFolderOf(c) !== null) return null;
    const member = suggestMember(c.section_clicks ?? [], c.title, group.members, presentMembers(group, featurePaths));
    return member ? `${group.parent}/${member.member}` : null;
  };
  /** The clone's folder a case's title points at, when it has a folder and no folder of its own. */
  const suggestionFor = (c: PreviewCase): string | null => {
    const group = groupOf(c);
    if (group) return groupSuggestionFor(c, group);
    const area = c.excluded || !c.has_script || c.case_id in own ? null : areaFolderOf(c);
    return area ? suggestFolder(c.title, area, featurePaths) : null;
  };

  return { isNewFolder, groupOf, keptFolderOf, groupSuggestionFor, suggestionFor };
}

export type CaseFolders = ReturnType<typeof caseFolders>;
