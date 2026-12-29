// Adapted from affectUI (https://github.com/flohoeller/affectui), MIT, Copyright (c) 2026 Florian Höller (adfects).
//
// One Filters button for a toolbar, opening collapsible groups of checkboxes,
// and the chips that say what is picked. Up and down move through groups and
// options, Home and End jump, left and right fold a group, Enter or Space
// picks, Escape closes. Nothing picked in a group means all of it.

import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type Ref,
  type RefObject,
} from "react";
import { IconCancel, IconConfirm, IconFilter, IconHideDetails, IconShowDetails } from "../../lib/actionIcons";
import { cn } from "../../lib/cn";

export type FilterGroup = { id: string; label: string; options: string[] };
/** What is picked, by group id. */
export type FilterValue = Record<string, string[]>;

/** Groups past this many options get a search box, as MultiSelect does. */
const SEARCH_FROM = 8;

const toggled = (list: string[], option: string) =>
  list.includes(option) ? list.filter((o) => o !== option) : [...list, option];

function Panel({
  groups,
  value,
  onChange,
}: {
  groups: FilterGroup[];
  value: FilterValue;
  onChange: (value: FilterValue) => void;
}) {
  const uid = useId();
  const root = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState<string[]>(() => groups.slice(0, 1).map((g) => g.id));
  const [queries, setQueries] = useState<Record<string, string>>({});
  const [focused, setFocused] = useState<string | null>(null);

  const shownOptions = (g: FilterGroup) => {
    const q = (queries[g.id] ?? "").trim().toLowerCase();
    return q ? g.options.filter((o) => o.toLowerCase().includes(q)) : g.options;
  };

  // Everything the arrow keys reach, top to bottom.
  const rows = groups.flatMap((g) => [
    { key: `g:${g.id}`, group: g.id, option: null as string | null },
    ...(open.includes(g.id)
      ? shownOptions(g).map((o) => ({ key: `o:${g.id}:${o}`, group: g.id, option: o as string | null }))
      : []),
  ]);
  const stop = rows.some((r) => r.key === focused) ? focused : rows[0]?.key;

  const moveTo = (key: string) => {
    setFocused(key);
    [...(root.current?.querySelectorAll<HTMLElement>("[data-key]") ?? [])]
      .find((el) => el.dataset.key === key)
      ?.focus();
  };

  // The panel takes the focus as it opens, so the arrows work at once.
  useLayoutEffect(() => {
    root.current?.querySelector<HTMLElement>("[data-key]")?.focus();
  }, []);

  const setGroup = (id: string, to: boolean) =>
    setOpen((was) => (to ? [...new Set([...was, id])] : was.filter((x) => x !== id)));
  const pick = (group: string, option: string) =>
    onChange({ ...value, [group]: toggled(value[group] ?? [], option) });

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const target = e.target as HTMLElement;
    // In a search box, only the arrow down leaves it; the rest is typing.
    if (target.tagName === "INPUT") {
      if (e.key !== "ArrowDown") return;
      const first = rows.find((r) => r.group === target.dataset.group && r.option !== null);
      e.preventDefault();
      if (first) moveTo(first.key);
      return;
    }
    const i = rows.findIndex((r) => r.key === target.dataset.key);
    if (i < 0) return;
    const row = rows[i];
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      moveTo(rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))].key);
    } else if (e.key === "Home" || e.key === "End") {
      moveTo(rows[e.key === "Home" ? 0 : rows.length - 1].key);
    } else if (e.key === "ArrowRight") {
      setGroup(row.group, true);
    } else if (e.key === "ArrowLeft") {
      setGroup(row.group, false);
      moveTo(`g:${row.group}`);
    } else {
      // Enter and Space are a button's own click.
      return;
    }
    e.preventDefault();
  };

  return (
    <div
      ref={root}
      role="group"
      aria-label="Filter choices"
      onKeyDown={onKeyDown}
      className="t-dropdown absolute left-0 top-full z-40 mt-1 max-h-96 w-64 overflow-y-auto rounded-md border border-border bg-surface p-1 shadow-xl"
    >
      {groups.map((g) => {
        const isOpen = open.includes(g.id);
        const picked = value[g.id] ?? [];
        const Chevron = isOpen ? IconHideDetails : IconShowDetails;
        const headKey = `g:${g.id}`;
        const options = shownOptions(g);
        return (
          <div key={g.id}>
            <button
              type="button"
              data-key={headKey}
              tabIndex={stop === headKey ? 0 : -1}
              aria-expanded={isOpen}
              aria-controls={`${uid}-${g.id}`}
              onFocus={() => setFocused(headKey)}
              onClick={() => setGroup(g.id, !isOpen)}
              className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-sm font-medium text-text hover:bg-surface-2 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent"
            >
              <Chevron aria-hidden="true" className="h-3.5 w-3.5 shrink-0 text-muted" />
              <span className="min-w-0 flex-1 truncate">{g.label}</span>
              {picked.length > 0 && <span className="text-xs text-accent">{picked.length} picked</span>}
            </button>
            {isOpen && (
              <div id={`${uid}-${g.id}`} role="group" aria-label={g.label} className="pl-3">
                {g.options.length > SEARCH_FROM && (
                  <input
                    data-group={g.id}
                    aria-label={`Search ${g.label.toLowerCase()}`}
                    placeholder="Search…"
                    className="mb-1 w-full rounded bg-surface-2 px-2 py-1 text-sm text-text outline-none placeholder:text-faint"
                    value={queries[g.id] ?? ""}
                    onChange={(e) => setQueries((q) => ({ ...q, [g.id]: e.target.value }))}
                  />
                )}
                {options.length === 0 && (
                  <p className="px-2 py-1.5 text-sm text-muted">
                    {g.options.length === 0 ? "No options" : "No matches"}
                  </p>
                )}
                {options.map((o) => {
                  const key = `o:${g.id}:${o}`;
                  const on = picked.includes(o);
                  return (
                    <button
                      key={o}
                      type="button"
                      role="checkbox"
                      aria-checked={on}
                      data-key={key}
                      tabIndex={stop === key ? 0 : -1}
                      onFocus={() => setFocused(key)}
                      onClick={() => pick(g.id, o)}
                      className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-sm text-text hover:bg-surface-2 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent"
                    >
                      <span
                        aria-hidden="true"
                        className={cn(
                          "flex h-4 w-4 shrink-0 items-center justify-center rounded border",
                          on ? "border-accent bg-accent-soft text-accent" : "border-border-strong",
                        )}
                      >
                        {on && <IconConfirm aria-hidden="true" className="h-3 w-3" />}
                      </span>
                      <span className="min-w-0 flex-1 truncate">{o}</span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}

export function FilterMenu({
  groups,
  value,
  onChange,
  buttonRef,
}: {
  groups: FilterGroup[];
  value: FilterValue;
  onChange: (value: FilterValue) => void;
  /** The Filters button, for the chips to hand the focus back to. */
  buttonRef?: RefObject<HTMLButtonElement | null>;
}) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const own = useRef<HTMLButtonElement>(null);
  const button = buttonRef ?? own;
  const count = groups.reduce((n, g) => n + (value[g.id]?.length ?? 0), 0);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key !== "Escape") return;
      setOpen(false);
      button.current?.focus();
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open, button]);

  return (
    <div ref={box} className="relative">
      <button
        ref={button as Ref<HTMLButtonElement>}
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className={cn(
          "flex h-10 items-center gap-2 rounded-md border border-border bg-surface px-3 text-sm text-text transition-colors hover:border-border-strong focus:border-accent focus:outline-none motion-reduce:transition-none",
          open && "border-accent",
        )}
      >
        <IconFilter aria-hidden="true" className="h-3.5 w-3.5 text-muted" />
        <span className="label-trim">Filters</span>
        {count > 0 && (
          <span className="rounded-full bg-accent-soft px-1.5 py-0.5 text-[11px] font-medium text-accent">
            <span className="label-trim">{count}</span>
          </span>
        )}
      </button>
      {open && <Panel groups={groups} value={value} onChange={onChange} />}
    </div>
  );
}

/** One chip for each thing picked, then Clear all. A pick that is no longer
 * among the options still has its chip, so it can be taken off. */
export function FilterChips({
  groups,
  value,
  onChange,
  returnFocus,
}: {
  groups: FilterGroup[];
  value: FilterValue;
  onChange: (value: FilterValue) => void;
  /** Takes the focus when the chip after a removed one does not exist. */
  returnFocus?: RefObject<HTMLButtonElement | null>;
}) {
  const chips = groups.flatMap((g) => (value[g.id] ?? []).map((option) => ({ group: g, option })));
  const removers = useRef<(HTMLButtonElement | null)[]>([]);
  const next = useRef<number | null>(null);

  useLayoutEffect(() => {
    const at = next.current;
    if (at === null) return;
    next.current = null;
    const chip = at < chips.length ? removers.current[at] : null;
    (chip ?? returnFocus?.current)?.focus();
  });

  if (chips.length === 0) return null;
  return (
    <ul aria-label="Active filters" className="flex flex-wrap items-center gap-2 px-2">
      {chips.map(({ group, option }, i) => {
        const name = `${group.label}: ${option}`;
        return (
          <li
            key={`${group.id}:${option}`}
            className="flex items-center gap-1 rounded-full border border-border bg-surface py-0.5 pl-2.5 pr-1 text-xs text-text"
          >
            {name}
            <button
              ref={(el) => {
                removers.current[i] = el;
              }}
              type="button"
              aria-label={`Remove ${name}`}
              className="rounded-full p-0.5 text-muted hover:text-danger"
              onClick={() => {
                next.current = i;
                onChange({ ...value, [group.id]: toggled(value[group.id] ?? [], option) });
              }}
            >
              <IconCancel aria-hidden="true" className="h-3 w-3" />
            </button>
          </li>
        );
      })}
      <li>
        <button
          type="button"
          className="rounded px-1.5 py-0.5 text-xs text-accent hover:underline"
          onClick={() => {
            next.current = chips.length;
            onChange({ ...value, ...Object.fromEntries(groups.map((g) => [g.id, []])) });
          }}
        >
          Clear all
        </button>
      </li>
    </ul>
  );
}
