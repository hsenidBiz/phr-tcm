import type { ReactNode } from "react";
import type { SectionOrigin, SectionView } from "../../bindings";

/** The origin badge's words. */
export function originLabel(origin: SectionOrigin): string {
  switch (origin.kind) {
    case "stand_in":
      return "Stand-in data";
    case "tool_result":
      return `From ${origin.tool}, as the assistant received it`;
    case "workspace_file":
      return `From the workspace: ${origin.feature}, ${origin.path}`;
  }
}

/** One section of a preview page: title, where its data came from, then the block. */
export default function SectionFrame({ section, index, children }: { section: SectionView; index: number; children?: ReactNode }) {
  const standIn = section.origin.kind === "stand_in";
  const headingId = `skill-section-${index}`;
  return (
    <section aria-labelledby={headingId} className="rounded-lg border border-border bg-surface p-4">
      <div className="mb-3 flex flex-wrap items-center gap-2">
        <h3 id={headingId} className="text-sm font-semibold text-text">{sectionTitle(section)}</h3>
        <span
          className={`inline-block rounded-full px-2 py-0.5 text-xs font-medium leading-none ${
            standIn ? "bg-warning/15 text-warning" : "bg-surface-2 text-muted"
          }`}
        >
          <span className="label-trim">{originLabel(section.origin)}</span>
        </span>
      </div>
      {children}
    </section>
  );
}

const BLOCK_NAMES: Record<SectionView["block"], string> = {
  document_viewer: "Document",
  file_picker: "Files",
  diagram_area: "Diagram",
  case_list: "Test cases",
  question_list: "Questions",
  stage_table: "Stages",
  review_panel: "Review",
  confirm_dialog: "Confirm",
  markdown: "Notes",
};

/** The section's own title, or the block's human name. */
export function sectionTitle(section: SectionView): string {
  return section.title?.trim() ? section.title : BLOCK_NAMES[section.block];
}
