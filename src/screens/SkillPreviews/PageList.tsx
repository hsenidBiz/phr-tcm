import type { SkillPageSummary } from "../../bindings";
import { cn } from "../../lib/cn";

/** The preview pages, one button each: title, skill, section count and any problem. */
export default function PageList({
  pages,
  selected,
  onSelect,
}: {
  pages: SkillPageSummary[];
  selected: string | null;
  onSelect: (id: string) => void;
}) {
  return (
    <ul className="flex flex-col gap-1" aria-label="Preview pages">
      {pages.map((p) => (
        <li key={p.id}>
          <button
            type="button"
            aria-current={p.id === selected}
            onClick={() => onSelect(p.id)}
            className={cn(
              "flex w-full flex-col gap-0.5 rounded-md border px-2 py-1.5 text-left text-xs",
              p.id === selected ? "border-accent bg-surface-2" : "border-border hover:bg-surface-2",
            )}
          >
            <span className="font-medium text-text">{p.title || p.id}</span>
            <span className="text-muted">
              {p.skill} · {p.sections} {p.sections === 1 ? "section" : "sections"}
            </span>
            {p.problem && <span className="text-warning">{p.problem}</span>}
          </button>
        </li>
      ))}
    </ul>
  );
}
