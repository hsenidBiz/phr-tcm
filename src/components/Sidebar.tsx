import { ChevronsLeft, ChevronsRight } from "lucide-react";
import { Fragment, useSyncExternalStore, type ComponentType } from "react";
import {
  GlyphAi,
  GlyphApiTemplates,
  GlyphAutoRun,
  GlyphBoard,
  GlyphCreate,
  GlyphCrystalReports,
  GlyphImport,
  GlyphManage,
  GlyphManual,
  GlyphPlaywright,
  GlyphPrs,
  GlyphRun,
  GlyphSuites,
  GlyphSkillFinder,
  GlyphSkillPreviews,
  GlyphTestCaseGenerator,
  GlyphUpdate,
  GlyphView,
  type GlyphProps,
} from "./navGlyphs";
import { Tooltip } from "./ui/tooltip";
import {
  COLLAPSE_KEY,
  publishSidebarChange,
  sidebarCollapsedSnapshot,
  subscribeSidebar,
} from "../lib/sidebarState";
import { modulesSnapshot, sectionShown, useModules, type Module } from "../lib/modules";
import { appSimpleModeSnapshot, useAppSimpleMode } from "../lib/appSimpleMode";
import { cn } from "../lib/cn";
import { clearNewNav, isNewNav, useNewNav } from "../lib/newNav";
import { reducedMotion } from "../lib/exitGhost";
import { isCaptureMode } from "../dev/capture";
import "./NewNavSparkle.css";

/** Where each sparkle of a newly enabled row sits, as a share of the row's
 * width, and on which edge. They stay in the row's top and bottom padding,
 * clear of the icon and the label at every rail width. */
const SPARKLES: { left: string; edge: "top" | "bottom"; delay: string; size: number }[] = [
  { left: "14%", edge: "top", delay: "0s", size: 5 },
  { left: "58%", edge: "top", delay: "0.9s", size: 4 },
  { left: "86%", edge: "top", delay: "1.7s", size: 5 },
  { left: "34%", edge: "bottom", delay: "1.3s", size: 4 },
  { left: "74%", edge: "bottom", delay: "0.4s", size: 5 },
];

/** The v1 tabs, one screen each. Settings and the Work Manager switch live
 * in the context bar. Collapsible to an icon rail. In Work Manager mode the
 * same rail shows WORK_ITEMS instead (PRs first, then the board). */
export type Section =
  | "manual"
  | "import"
  | "edit"
  | "view"
  | "run"
  | "autorun"
  | "suites"
  | "manage"
  | "ai"
  | "test-case-generator"
  | "apitemplates"
  | "playwright"
  | "crystal-reports"
  | "skill-previews"
  | "skill-finder"
  | "settings";
export type WorkSection = "prs" | "board" | "create";

type Item<T extends string> = {
  id: T;
  label: string;
  /** A lucide icon, or one of navGlyphs' own when its hover animation moves
   * a part of the picture rather than the whole of it. */
  icon: ComponentType<GlyphProps>;
  /** The icon's own colour, so the rail is scannable by hue when it is
   * collapsed to icons alone. The selected row's tinted background stays
   * the theme accent - only the glyph is coloured. */
  tone: string;
  /** A short status pill after the label ("In Dev") - for features that
   * ship early. Keep it to a word or two: the label span caps at max-w-40. */
  note?: string;
  /** Rows sharing a group sit together under its heading (GROUP_LABEL). */
  group?: "cases" | "advanced";
};

/** The heading each group of rows carries in the open rail. Collapsed to
 * icons it is a thin rule instead. */
const GROUP_LABEL: Record<NonNullable<Item<string>["group"]>, string> = {
  cases: "Test Case Management",
  advanced: "Tools",
};

export const CASE_ITEMS: Item<Section>[] = [
  { id: "manual", label: "Manual Entry", icon: GlyphManual, tone: "nav-ico nav-ico-manual", group: "cases" },
  { id: "import", label: "Import Test Cases", icon: GlyphImport, tone: "nav-ico nav-ico-import", group: "cases" },
  // A circular arrow, not a second pencil: Manual Entry already owns the
  // pencil, and two pencils in one rail are indistinguishable at 16px.
  { id: "edit", label: "Update Test Cases", icon: GlyphUpdate, tone: "nav-ico nav-ico-edit", group: "cases" },
  { id: "view", label: "View Test Cases", icon: GlyphView, tone: "nav-ico nav-ico-view", group: "cases" },
  { id: "run", label: "Run Tests", icon: GlyphRun, tone: "nav-ico nav-ico-run", group: "cases" },
  { id: "suites", label: "Search Suites", icon: GlyphSuites, tone: "nav-ico nav-ico-suites", group: "cases" },
  // An ordered list, because ordering is the first thing this screen does.
  { id: "manage", label: "Suite Management", icon: GlyphManage, tone: "nav-ico nav-ico-manage", group: "cases" },
  { id: "ai", label: "AI Bridge", icon: GlyphAi, tone: "nav-ico nav-ico-ai", group: "cases" },
  // Experimental (lib/experimental). Outside the Ctrl+N order, so switching it on renumbers nothing.
  { id: "test-case-generator", label: "Test Case Generator", icon: GlyphTestCaseGenerator, tone: "nav-ico nav-ico-test-case-generator", group: "cases" },
  // The advanced tools, together at the bottom under their own heading, so
  // the everyday screens above keep the low Ctrl+numbers.
  // A radar sweep, not a second play button: Run Tests owns the play
  // glyph, and the rail has to stay scannable at 16px.
  { id: "autorun", label: "Auto Test", icon: GlyphAutoRun, tone: "nav-ico nav-ico-autorun", group: "advanced" },
  // Beside Auto Test, whose scripts it exports, but left out of the Ctrl+N
  // order (NO_SHORTCUT). The theatre masks are Playwright's own picture.
  { id: "playwright", label: "Playwright", icon: GlyphPlaywright, tone: "nav-ico nav-ico-playwright", group: "advanced" },
  // Braces, for the JSON a template is. Past the ninth row, so it has no
  // Ctrl+number (see sectionShortcut).
  { id: "apitemplates", label: "API Templates", icon: GlyphApiTemplates, tone: "nav-ico nav-ico-apitemplates", group: "advanced" },
  // Outside the Ctrl+N order (NO_SHORTCUT). A report page with its bars:
  // the preview is the screen.
  { id: "crystal-reports", label: "Crystal Reports", icon: GlyphCrystalReports, tone: "nav-ico nav-ico-crystal-reports", group: "advanced" },
  { id: "skill-previews", label: "Skill previews", icon: GlyphSkillPreviews, tone: "nav-ico nav-ico-skill-previews", group: "advanced" },
  { id: "skill-finder", label: "Skill Finder", icon: GlyphSkillFinder, tone: "nav-ico nav-ico-skill-finder", group: "advanced" },
];

/** Rows shown in the rail but left out of the Ctrl+N order, so the tabs
 * after them keep their numbers. */
const NO_SHORTCUT: ReadonlySet<Section> = new Set<Section>(["playwright", "crystal-reports", "test-case-generator", "skill-previews", "skill-finder"]);

/** The rows the rail shows: CASE_ITEMS, with Auto Test, API Templates, Playwright and Crystal
 * Reports only while their module is on (lib/modules, `sectionModule`). A function,
 * not a constant: the answer can change while the app runs. Ctrl+1..N and the palette's "mod+N" hints are both
 * read off this list, so a number can never open one screen and be
 * labelled as another. */
export function visibleCaseItems(
  on: ReadonlySet<Module> = modulesSnapshot(),
  simple: boolean = appSimpleModeSnapshot(),
): Item<Section>[] {
  const shown = CASE_ITEMS.filter((i) => sectionShown(i.id, on, simple));
  if (!simple) return shown;
  // Basic mode: its own short list in its own order, no group headings (see `heading`).
  return BASIC_ORDER.flatMap((id) => shown.filter((i) => i.id === id));
}

/** The rows Basic mode offers, in the order it shows them. Auto Test sits
 * below AI Bridge, as it does with Basic mode off, and Crystal Reports (shown as before, while
 * its module is on) comes last. A module that is off still drops its row. */
const BASIC_ORDER: readonly Section[] = ["run", "view", "ai", "autorun", "crystal-reports"];

/** Section ids in Ctrl+N order: 1-based index = the shortcut digit. Rows in
 * NO_SHORTCUT are skipped, so they have no number and move no one else's. */
export function shortcutOrder(
  on: ReadonlySet<Module> = modulesSnapshot(),
  simple: boolean = appSimpleModeSnapshot(),
): Section[] {
  return visibleCaseItems(on, simple)
    .map((i) => i.id)
    .filter((id) => !NO_SHORTCUT.has(id));
}

/** The shortcut string for a section ("mod+3"), or undefined for sections
 * that have no number (Settings, a hidden tab, or a row past the ninth -
 * App's handler answers Ctrl+1..9 only, so a tenth row gets no hint for a
 * key that would do nothing). */
export function sectionShortcut(
  section: Section,
  on: ReadonlySet<Module> = modulesSnapshot(),
  simple: boolean = appSimpleModeSnapshot(),
): string | undefined {
  const n = shortcutOrder(on, simple).indexOf(section);
  return n === -1 || n >= 9 ? undefined : `mod+${n + 1}`;
}

export const WORK_ITEMS: Item<WorkSection>[] = [
  // The rail is where this glyph earns its place - it tells the section
  // apart from the others. Inside the panel every row is a pull request,
  // so the same icon there said nothing and has gone.
  { id: "prs", label: "Pull Requests", icon: GlyphPrs, tone: "nav-ico nav-ico-prs" },
  { id: "board", label: "Board", icon: GlyphBoard, tone: "nav-ico nav-ico-board" },
  { id: "create", label: "New Work Item", icon: GlyphCreate, tone: "nav-ico nav-ico-create" },
];

export default function Sidebar<T extends string = Section>({
  section,
  onSelect,
  items,
  badges,
  locked = false,
  liveItem = null,
}: {
  section: T;
  onSelect: (s: T) => void;
  /** Defaults to the test-case tabs; Work Manager passes WORK_ITEMS. */
  items?: Item<T>[];
  /** Unseen-count bubbles per item (e.g. new assignments on the Board).
   * Zero or absent renders nothing - the rail stays quiet by default. */
  badges?: Partial<Record<T, number>>;
  /** The guided tour is running: every row is dead except `liveItem`, the
   * one the current stop is waiting to be clicked. The collapse toggle is
   * dead too - it writes the user's own stored setting, and the tour
   * promised to leave that exactly as it found it. */
  locked?: boolean;
  liveItem?: T | null;
}) {
  // Subscribed, so switching a module on or off adds or
  // removes its rail rows at once.
  const on = useModules();
  // Basic mode closes the rail up around the screens it hides.
  const simple = useAppSimpleMode().on;
  // Rows a person has just revealed from the Modules page (lib/newNav).
  // Never in a documentation screenshot.
  const marks = useNewNav();
  const showMarks = !isCaptureMode();
  const sparkle = showMarks && !reducedMotion();
  const list = items ?? (visibleCaseItems(on, simple) as unknown as Item<T>[]);
  // Reads back through the shared store rather than its own state, so a
  // tour override (or any other future writer) can move it - the toggle
  // below still writes storage and publishes exactly as before.
  const collapsed = useSyncExternalStore(subscribeSidebar, sidebarCollapsedSnapshot);
  const toggle = () => {
    const next = !collapsed;
    try {
      localStorage.setItem(COLLAPSE_KEY, next ? "collapsed" : "open");
    } catch {
      // storage unavailable -> session-only
    }
    // The sticky bottom-left buttons (and this component itself) key
    // their state off this - a storage write does not notify the same
    // window, so tell them.
    publishSidebarChange();
  };

  /** Labels stay mounted and never wrap: collapsing fades them out FIRST,
   * then the width animates (reversed when expanding), so text is clipped
   * behind an invisible curtain instead of squishing as the rail narrows. */
  const labelCls = cn(
    "overflow-hidden whitespace-nowrap transition-[opacity,max-width,margin-left] duration-200",
    collapsed ? "ml-0 max-w-0 opacity-0" : "ml-2.5 max-w-40 opacity-100",
  );
  const labelDelay = { transitionDelay: collapsed ? "0ms" : "120ms" };

  return (
    <nav
      className={cn(
        "flex h-full shrink-0 flex-col gap-1 border-r border-border bg-surface p-2 transition-[width] duration-200",
        collapsed ? "w-14" : "w-52",
      )}
      style={{ transitionDelay: collapsed ? "120ms" : "0ms" }}
    >
      {list.map(({ id, label, icon: Icon, tone, note, group }, index) => {
        // The first row of a group carries the group's heading above it.
        // Basic mode shows one flat list, so no headings at all.
        const heading = group && !simple && list[index - 1]?.group !== group ? GROUP_LABEL[group] : null;
        const badge = badges?.[id] ?? 0;
        const dead = locked && id !== liveItem;
        // A row with a badge already says it is new; the bare "new" is for rows without one.
        const fresh = showMarks && isNewNav(id, marks);
        const bareNew = fresh && badge === 0;
        const tip = note ? `${label} (In Development)` : label;
        const name = badge > 0 ? `${label} (${badge} new)` : label;
        return (
        <Fragment key={id}>
        {heading && (
          // Open, a small heading; collapsed to icons, a thin rule in its
          // place, so the group still reads as one. Said once to a screen
          // reader, not per row.
          <div role="presentation" className={cn("px-3", index > 0 && "mt-2")} data-nav-group={group}>
            <div
              aria-hidden={collapsed}
              className={cn(
                "overflow-hidden whitespace-nowrap text-[10px] font-semibold text-faint transition-[opacity,max-height] duration-200",
                collapsed ? "max-h-0 opacity-0" : "max-h-6 pb-1 opacity-100",
              )}
              style={labelDelay}
            >
              {heading}
            </div>
            <div
              aria-hidden
              className={cn(
                "border-t border-border transition-opacity duration-200",
                // No rule above the very first row: there is nothing to part.
                collapsed && index > 0 ? "mb-1 opacity-100" : "h-0 opacity-0",
              )}
            />
          </div>
        )}
        {/* Only when collapsed: with the rail open the label is right there.
            The note joins the tooltip so the status survives the icon rail. */}
        <Tooltip label={[tip, badge > 0 ? `${badge} new` : null, bareNew ? "new" : null].filter(Boolean).join(" · ")} side="right" disabled={!collapsed}>
        <button
          data-tour={`nav-${id}`}
          disabled={dead}
          // Belt and braces: `disabled` already stops a click and a
          // keyboard activation, and this stops anything that reaches the
          // handler another way.
          onClick={() => {
            if (dead) return;
            clearNewNav(id);
            onSelect(id);
          }}
          aria-current={section === id ? "page" : undefined}
          aria-label={bareNew ? `${name} (new)` : name}
          data-new={fresh ? "" : undefined}
          className={cn(
            // px-3 keeps the icon at the exact same x whether the rail is
            // wide or collapsed (8px nav pad + 12px = centered in w-14), so
            // icons stay perfectly still while the width animates.
            // relative anchors the badge bubble on the icon.
            "group relative flex items-center overflow-hidden rounded-md px-3 py-2 text-left text-sm transition-colors disabled:pointer-events-none",
            section === id
              ? "bg-accent-soft font-medium text-accent"
              : "text-muted hover:bg-surface-2 hover:text-text",
            fresh && "nav-new",
          )}
        >
          {fresh &&
            sparkle &&
            SPARKLES.map((p, i) => (
              <span
                key={i}
                aria-hidden
                data-sparkle
                className="nav-sparkle"
                style={{
                  left: p.left,
                  [p.edge]: "1px",
                  width: p.size,
                  height: p.size,
                  animationDelay: `${p.delay}, ${p.delay}`,
                }}
              />
            ))}
          <Icon
            size={16}
            className={cn(
              "shrink-0 transition-colors",
              // Selected rows keep the accent so the highlight reads as
              // one block; unselected rows carry the icon's own colour,
              // dimmed until hover so the rail stays calm.
              section === id ? "nav-ico-on text-accent" : tone,
            )}
          />
          {badge > 0 && (
            // A small dot pinned to the icon's corner, not a count: a number
            // bubble was cut off by the collapsed rail. The count stays in
            // the accessible name and the collapsed tooltip.
            <span
              aria-hidden
              data-badge-dot
              className={cn(
                "absolute left-[25px] top-[7px] size-2 rounded-full bg-danger ring-2",
                // The halo takes the row's own background so it does not show as a patch.
                section === id ? "ring-accent-soft" : "ring-surface group-hover:ring-surface-2",
              )}
            />
          )}
          <span className={cn(labelCls, note && "flex items-baseline")} style={labelDelay}>
            {label}
            {note && (
              // Inside the collapsing span, so the pill folds away with
              // the label instead of needing its own animation plumbing.
              <span className="ml-2 rounded-full bg-warning/15 px-1.5 py-0.5 text-[10px] font-medium leading-[1.2] text-warning">
                <span className="label-trim">{note}</span>
              </span>
            )}
          </span>
        </button>
        </Tooltip>
        </Fragment>
        );
      })}
      <div className="mt-auto space-y-1">
        <div
          className={cn(
            "overflow-hidden whitespace-nowrap px-3 text-[10px] text-faint transition-[opacity,max-height,padding] duration-200",
            collapsed ? "max-h-0 py-0 opacity-0" : "max-h-6 py-1 opacity-100",
          )}
          style={labelDelay}
        >
          Ctrl+K for commands
        </div>
        <button
          aria-label={collapsed ? "Expand sidebar" : "Close sidebar"}
          title={collapsed ? "Expand sidebar" : "Close sidebar"}
          className="flex w-full items-center overflow-hidden rounded-md px-3 py-2 text-sm text-faint hover:bg-surface-2 hover:text-text disabled:pointer-events-none"
          disabled={locked}
          onClick={() => !locked && toggle()}
        >
          {collapsed ? <ChevronsRight size={15} className="shrink-0" /> : <ChevronsLeft size={15} className="shrink-0" />}
          <span className={labelCls} style={labelDelay}>
            Close
          </span>
        </button>
      </div>
    </nav>
  );
}
