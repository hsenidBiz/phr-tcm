/** A wiki page's parent folders as a short location line, e.g. "HRMWiki › … › Feature-1-Name". */
export function wikiCrumb(path: string, wikiName: string): string {
  const parents = path.split("/").filter(Boolean).slice(0, -1);
  if (parents.length === 0) return wikiName;
  if (parents.length <= 2) return [wikiName, ...parents].join(" › ");
  return `${wikiName} › … › ${parents[parents.length - 1]}`;
}

/** A template page keeps a placeholder like {ID} in its path; it is not a real feature. */
export function isTemplatePage(path: string): boolean {
  return /\{[^}/]*\}/.test(path);
}
