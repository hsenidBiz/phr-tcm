import type { FinderListing, Profile, SkillLine } from "../../bindings";

export type Source = "foundry" | "pick" | "anthropic";

/** One thing TCM can add, whichever place it comes from. */
export interface SkillRow {
  /** `plugin@marketplace`: a name alone is not unique across marketplaces. */
  key: string;
  plugin: string;
  marketplace: string;
  repo: string;
  marketplaceKnown: boolean;
  source: Source;
  name: string;
  description: string;
  publisher: string | null;
  category: string | null;
  homepage: string | null;
  skills: SkillLine[];
  recommended: boolean;
  installed: boolean;
  enabled: boolean;
  /** False only for a kit phr-foundry doesn't offer yet. */
  available: boolean;
}

export type Filter = "all" | "foundry" | "picks" | "anthropic" | "added";

export interface View {
  search: string;
  filter: Filter;
  /** "" means every category. */
  category: string;
}

export const PAGE = 24;
const OTHER = "Other";

const key = (plugin: string, marketplace: string) => `${plugin}@${marketplace}`;
const sentenceCase = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** Every row: the phr-foundry kits, then the picks, then Anthropic's by title. */
export function rowsOf(l: FinderListing, role: Profile | null): SkillRow[] {
  const kits = l.kits.map((k): SkillRow => ({
    key: key(k.kit, k.marketplace),
    plugin: k.kit,
    marketplace: k.marketplace,
    repo: k.repo,
    marketplaceKnown: k.marketplace_known,
    source: "foundry",
    name: k.kit,
    description: k.description ?? "",
    publisher: null,
    category: null,
    homepage: null,
    skills: k.skills,
    recommended: role !== null && k.recommended_for.includes(role),
    installed: k.installed,
    enabled: k.enabled,
    available: k.on_foundry,
  }));
  const picks = l.picks.map((p): SkillRow => ({
    key: key(p.plugin, p.marketplace),
    plugin: p.plugin,
    marketplace: p.marketplace,
    repo: p.repo,
    marketplaceKnown: p.marketplace_known,
    source: "pick",
    name: p.plugin,
    description: p.blurb,
    publisher: null,
    category: null,
    homepage: null,
    skills: [],
    recommended: false,
    installed: p.installed,
    enabled: p.enabled,
    available: true,
  }));
  const anthropic = l.official
    .map((o): SkillRow => ({
      key: key(o.plugin, o.marketplace),
      plugin: o.plugin,
      marketplace: o.marketplace,
      repo: o.repo,
      marketplaceKnown: o.marketplace_known,
      source: "anthropic",
      name: o.title,
      description: o.description,
      publisher: o.author,
      category: o.category ? sentenceCase(o.category) : OTHER,
      homepage: o.homepage,
      skills: [],
      recommended: false,
      installed: o.installed,
      enabled: o.enabled,
      available: true,
    }))
    .sort((a, b) => a.name.localeCompare(b.name));
  return [...kits, ...picks, ...anthropic];
}

/** The categories Anthropic's rows use, alphabetical, with "Other" last. */
export function categories(rows: SkillRow[]): string[] {
  const found = [...new Set(rows.flatMap((r) => (r.category ? [r.category] : [])))];
  const named = found.filter((c) => c !== OTHER).sort((a, b) => a.localeCompare(b));
  return found.includes(OTHER) ? [...named, OTHER] : named;
}

export const showsCategories = (filter: Filter) => filter === "all" || filter === "anthropic";

function passes(r: SkillRow, filter: Filter): boolean {
  switch (filter) {
    case "all":
      return true;
    case "foundry":
      return r.source === "foundry";
    case "picks":
      return r.source === "pick";
    case "anthropic":
      return r.source === "anthropic";
    case "added":
      return r.installed;
  }
}

/** The rows a filter, category and search leave, name matches first. */
export function browse(rows: SkillRow[], view: View): SkillRow[] {
  const category = showsCategories(view.filter) ? view.category : "";
  const kept = rows.filter((r) => passes(r, view.filter) && (!category || r.category === category));
  const q = view.search.trim().toLowerCase();
  if (!q) return kept;
  const has = (text: string | null) => (text ?? "").toLowerCase().includes(q);
  const byName = kept.filter((r) => has(r.plugin) || has(r.name));
  const elsewhere = kept.filter(
    (r) =>
      !byName.includes(r) &&
      (has(r.description) || has(r.publisher) || r.skills.some((s) => has(s.name) || has(s.summary) || has(s.description))),
  );
  return [...byName, ...elsewhere];
}
