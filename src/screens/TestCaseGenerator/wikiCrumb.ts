/**
 * A page or folder name as the wiki shows it: the repository writes a space in a
 * name as `-` and a real hyphen as `%2D` (any case), and may escape other characters
 * too. Display only; the path itself is never changed. A broken escape is left as it is.
 */
export function wikiName(segment: string): string {
  const name = segment
    .replace(/\.md$/i, "")
    .replace(/-/g, " ")
    .replace(/%2D/gi, "-");
  try {
    return decodeURIComponent(name);
  } catch {
    return name;
  }
}

/**
 * A wiki page's parent folders as a location line, e.g. "HRMWiki › PD › … › Docs › Feature 1 Name":
 * up to four parents in full, else the first one and the last two around an ellipsis.
 */
export function wikiCrumb(path: string, wikiName_: string): string {
  const parents = path.split("/").filter(Boolean).slice(0, -1).map(wikiName);
  if (parents.length === 0) return wikiName_;
  if (parents.length <= 4) return [wikiName_, ...parents].join(" › ");
  return [wikiName_, parents[0], "…", ...parents.slice(-2)].join(" › ");
}

/** A template page keeps a placeholder like {ID} in its path; it is not a real feature. */
export function isTemplatePage(path: string): boolean {
  return /\{[^}/]*\}/.test(path);
}
