// A group of folders: an export area whose cases each belong in one of several
// feature folders under one parent (`FolderGroup`). The helpers read the
// clone's feature paths (`a/b/c`, as the Overview lists them) for the editor.

import type { AreaPlacement, FolderGroup } from "../../bindings";

export const isGroup = (p: AreaPlacement | undefined): p is FolderGroup => !!p && "members" in p;

const parentOfPath = (p: string) => p.split("/").slice(0, -1).join("/");
const sameName = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** The unique parent folders of the clone's features, sorted. */
export function parentsOf(featurePaths: string[]): string[] {
  const parents = new Set<string>();
  for (const p of featurePaths) {
    const parent = parentOfPath(p);
    if (parent) parents.add(parent);
  }
  return [...parents].sort((a, b) => a.localeCompare(b));
}

/** The last-folder names of the features directly under `parent`, sorted. */
export function foldersUnder(parent: string, featurePaths: string[]): string[] {
  const names = new Set<string>();
  for (const p of featurePaths) {
    if (parentOfPath(p) === parent) names.add(p.split("/").pop() ?? "");
  }
  names.delete("");
  return [...names].sort((a, b) => a.localeCompare(b));
}

/** Members the clone has no folder for under the group's parent (case-insensitive). */
export function missingMembers(group: FolderGroup, featurePaths: string[]): string[] {
  const have = foldersUnder(group.parent, featurePaths);
  return group.members.filter((m) => !have.some((h) => sameName(h, m)));
}

/** Members the clone does have a folder for under the group's parent (case-insensitive). */
export function presentMembers(group: FolderGroup, featurePaths: string[]): string[] {
  const have = foldersUnder(group.parent, featurePaths);
  return group.members.filter((m) => have.some((h) => sameName(h, m)));
}
