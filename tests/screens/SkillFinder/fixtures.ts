import type { FinderListing, InstallOutcome, KitRow, OfficialRow, PickRow } from "../../../src/bindings";

export const kit = (name: string, recommended_for: KitRow["recommended_for"], over: Partial<KitRow> = {}): KitRow => ({
  kit: name,
  marketplace: "phr-foundry",
  repo: "hsenidBiz/phr-foundry",
  description: `${name} description`,
  skills: [],
  on_foundry: true,
  installed: false,
  enabled: true,
  marketplace_known: true,
  recommended_for,
  ...over,
});

export const pick = (plugin: string, marketplace: string, over: Partial<PickRow> = {}): PickRow => ({
  plugin,
  marketplace,
  repo: `${marketplace}/repo`,
  blurb: `${plugin} blurb`,
  installed: false,
  enabled: true,
  marketplace_known: true,
  ...over,
});

export const official = (plugin: string, over: Partial<OfficialRow> = {}): OfficialRow => ({
  plugin,
  title: plugin,
  description: `${plugin} description`,
  author: "Acme",
  category: null,
  homepage: null,
  marketplace: "claude-plugins-official",
  repo: "anthropics/claude-plugins-official",
  installed: false,
  enabled: true,
  marketplace_known: true,
  ...over,
});

export function listing(over: Partial<FinderListing> = {}, installedKits: string[] = []): FinderListing {
  return {
    profiles: [
      { profile: "Developer", label: "Developer", kits: ["org-standards", "dev-kit", "dba-kit"], pending: [] },
      { profile: "BusinessAnalyst", label: "Business Analyst", kits: ["org-standards", "ba-kit"], pending: [] },
      { profile: "Dba", label: "DBA", kits: ["org-standards", "dba-kit"], pending: [] },
      { profile: "Qa", label: "QA", kits: ["org-standards"], pending: ["Test case generation kit"] },
    ],
    kits: [
      kit("org-standards", ["Developer", "BusinessAnalyst", "Dba", "Qa"]),
      kit("dev-kit", ["Developer"]),
      kit("ba-kit", ["BusinessAnalyst"]),
      kit("dba-kit", ["Developer", "Dba"]),
    ].map((k) => ({ ...k, installed: installedKits.includes(k.kit) })),
    pending: [{ label: "Test case generation kit", recommended_for: ["Qa"] }],
    picks: [pick("superpowers", "claude-plugins-official"), pick("ui-ux-pro-max", "ui-ux-pro-max-skill"), pick("unslop", "heydamir")],
    official: [],
    official_note: null,
    claude: { kind: "Ready", version: "2.1.341", desktop: false },
    writes_refused: null,
    text_note: null,
    ...over,
  };
}

export const ok = (plugin: string, marketplace = "phr-foundry"): InstallOutcome => ({
  plugin,
  marketplace,
  ok: true,
  message: `${plugin} added.`,
  terminal_command: null,
  needs_terminal: false,
});
