/**
 * DEMO DATA for the Skill Finder (dev builds only; spread into the demo
 * patches in dev/demo.ts). Every kit and plugin here is invented. Adding and
 * removing change this list in memory only.
 */
import type { FinderListing, InstallOutcome, KitRow, OfficialRow, PickRow, Profile } from "../bindings";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });

const MARKET = "sample-market";
const EVERY: Profile[] = ["Developer", "BusinessAnalyst", "Dba", "Qa"];

const kit = (name: string, recommended_for: Profile[], description: string, skills: string[]): KitRow => ({
  kit: name,
  marketplace: "sample-kits",
  repo: "example/sample-kits",
  description,
  skills: skills.map((s) => ({ name: s, summary: `Helps with ${s.replace(/-/g, " ")}.`, description: `Helps with ${s.replace(/-/g, " ")}. A made-up skill.` })),
  on_foundry: true,
  installed: false,
  enabled: true,
  marketplace_known: false,
  recommended_for,
});

const pick = (plugin: string, blurb: string): PickRow => ({
  plugin,
  marketplace: MARKET,
  repo: "example/sample-market",
  blurb,
  installed: false,
  enabled: true,
  marketplace_known: true,
});

const official = (plugin: string, title: string, category: string | null, author: string, description: string): OfficialRow => ({
  plugin,
  title,
  description,
  author,
  category,
  homepage: "https://example.com/",
  marketplace: MARKET,
  repo: "example/sample-market",
  installed: false,
  enabled: true,
  marketplace_known: true,
});

const AREAS = ["database", "development", "productivity", "security"];

const listing: FinderListing = {
  profiles: [
    { profile: "Developer", label: "Developer", kits: ["team-basics", "builder-kit", "data-kit"], pending: [] },
    { profile: "BusinessAnalyst", label: "Business Analyst", kits: ["team-basics", "analyst-kit"], pending: [] },
    { profile: "Dba", label: "DBA", kits: ["team-basics", "data-kit"], pending: [] },
    { profile: "Qa", label: "QA", kits: ["team-basics"], pending: ["Testing kit"] },
  ],
  kits: [
    kit("team-basics", EVERY, "The house rules every role starts from.", ["naming", "reviews"]),
    kit("builder-kit", ["Developer"], "Debugging and building, step by step.", ["debugging", "release-notes", "api-design"]),
    kit("analyst-kit", ["BusinessAnalyst"], "Writing requirements people can follow.", ["requirements"]),
    kit("data-kit", ["Developer", "Dba"], "Queries, indexes and safe schema changes.", ["query-tuning", "schema-changes"]),
  ],
  pending: [{ label: "Testing kit", recommended_for: ["Qa"] }],
  picks: [
    pick("paper-lantern", "Plans a change before it is written."),
    pick("quiet-harbour", "Design guidance for screens and forms."),
  ],
  official: [
    official("acorn-notes", "Acorn Notes", "productivity", "Acorn Works", "Keeps the decisions of a session in one place."),
    official("brass-compass", "Brass Compass", "development", "Anthropic", "Finds where something is done in a large project."),
    official("cedar-query", "Cedar Query", null, "Cedar Labs", "Explains a slow query and suggests an index."),
    ...Array.from({ length: 30 }, (_, i) =>
      official(
        `sample-plugin-${i + 1}`,
        `Sample Plugin ${i + 1}`,
        AREAS[i % AREAS.length],
        "Example Co",
        "A made-up plugin with a description long enough to wrap over a few lines of its card, so the layout can be judged.",
      ),
    ),
  ],
  official_note: null,
  claude: { kind: "Ready", version: "2.1.358", desktop: true },
  writes_refused: null,
  text_note: null,
};

const rows = () => [
  ...listing.kits.map((k) => ({ row: k, plugin: k.kit })),
  ...listing.picks.map((p) => ({ row: p, plugin: p.plugin })),
  ...listing.official.map((o) => ({ row: o, plugin: o.plugin })),
];

function change(plugin: string, installed: boolean): InstallOutcome {
  const found = rows().find((r) => r.plugin === plugin);
  if (found) found.row.installed = installed;
  return {
    plugin,
    marketplace: found?.row.marketplace ?? MARKET,
    ok: true,
    message: `${installed ? "Added" : "Removed"} ${plugin}.`,
    terminal_command: null,
    needs_terminal: false,
  };
}

export const skillFinderPatches = {
  skillFinderList: () => ok(structuredClone(listing)),
  skillFinderInstall: (_marketplace: string, plugin: string) => ok(change(plugin, true)),
  skillFinderInstallProfile: (profile: Profile) =>
    ok(listing.kits.filter((k) => k.recommended_for.includes(profile) && !k.installed).map((k) => change(k.kit, true))),
  skillFinderUninstall: (_marketplace: string, plugin: string) => ok(change(plugin, false)),
};
