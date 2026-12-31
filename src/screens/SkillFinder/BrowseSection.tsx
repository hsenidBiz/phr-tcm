import { useState } from "react";
import { Button } from "../../components/ui/button";
import { SearchInput } from "../../components/ui/search-input";
import { Select } from "../../components/ui/select";
import { cn } from "../../lib/cn";
import { browse, categories, PAGE, showsCategories, type Filter, type SkillRow, type View } from "./browse";
import SkillCard from "./SkillCard";

const FILTERS: { value: Filter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "foundry", label: "phr-foundry" },
  { value: "picks", label: "Also worth a look" },
  { value: "anthropic", label: "Anthropic's list" },
  { value: "added", label: "Added" },
];

const START: View = { search: "", filter: "all", category: "" };

/** Everything TCM can add, searched, filtered and shown a page at a time. */
export default function BrowseSection({
  rows,
  notes,
  locked,
  onOpen,
  onAdd,
}: {
  rows: SkillRow[];
  /** What couldn't be read, if anything. */
  notes: string[];
  locked: boolean;
  onOpen: (row: SkillRow) => void;
  onAdd: (row: SkillRow) => void;
}) {
  const [view, setView] = useState(START);
  const [limit, setLimit] = useState(PAGE);
  const found = browse(rows, view);
  const shown = found.slice(0, limit);
  const options = categories(rows);
  const nothingAdded = view.filter === "added" && !view.search.trim();

  // A new search or filter starts again at the first page.
  const change = (next: Partial<View>) => {
    const merged = { ...view, ...next };
    setView(showsCategories(merged.filter) ? merged : { ...merged, category: "" });
    setLimit(PAGE);
  };

  return (
    <section aria-label="Browse skills" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 className="text-sm font-semibold text-text">Browse skills</h2>
        <span role="status" className="text-xs text-muted">{`${found.length} of ${rows.length}`}</span>
      </div>
      {notes.map((note) => (
        <p key={note} className="text-xs text-muted">
          {note}
        </p>
      ))}
      <SearchInput aria-label="Search skills" placeholder="Search skills" value={view.search} onChange={(search) => change({ search })} />
      <div className="flex flex-wrap items-center gap-2">
        <div role="group" aria-label="Filter skills" className="flex flex-wrap gap-2">
          {FILTERS.map((f) => (
            <button
              key={f.value}
              type="button"
              aria-pressed={view.filter === f.value}
              onClick={() => change({ filter: f.value })}
              className={cn(
                "rounded-md border px-3 py-1.5 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                view.filter === f.value
                  ? "border-accent bg-accent-soft text-accent"
                  : "border-border text-muted hover:border-accent hover:text-text",
              )}
            >
              {f.label}
            </button>
          ))}
        </div>
        {showsCategories(view.filter) && options.length > 0 && (
          <Select aria-label="Category" className="ml-auto w-56" value={view.category} onChange={(e) => change({ category: e.target.value })}>
            <option value="">All categories</option>
            {options.map((c) => (
              <option key={c} value={c}>
                {c}
              </option>
            ))}
          </Select>
        )}
      </div>
      {found.length === 0 && nothingAdded ? (
        <p className="text-sm text-muted">Nothing added yet.</p>
      ) : found.length === 0 ? (
        <div className="flex flex-col items-start gap-2">
          <p className="text-sm text-muted">No skills match.</p>
          <Button size="sm" variant="outline" onClick={() => change(START)}>
            Clear search and filters
          </Button>
        </div>
      ) : (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(min(260px,100%),1fr))] gap-3">
          {shown.map((r) => (
            <SkillCard key={r.key} row={r} locked={locked} onOpen={() => onOpen(r)} onAdd={() => onAdd(r)} />
          ))}
        </ul>
      )}
      {found.length > shown.length && (
        <div className="flex justify-center">
          <Button size="sm" variant="outline" onClick={() => setLimit(limit + PAGE)}>
            {`Show more (${found.length - shown.length} left)`}
          </Button>
        </div>
      )}
    </section>
  );
}
