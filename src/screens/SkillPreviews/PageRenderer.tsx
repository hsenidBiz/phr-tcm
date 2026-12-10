import type { BlockData, SkillPageView } from "../../bindings";
import MarkdownView from "../../components/MarkdownView";
import { timeAgo } from "../../lib/timeAgo";
import { BLOCK_COMPONENTS } from "./blocks";
import SectionFrame, { sectionTitle } from "./SectionFrame";

/** Draws one block; the switch is exhaustive, so a new block kind fails to compile until it is handled. */
function Block({ data, label }: { data: BlockData; label: string }) {
  switch (data.block) {
    case "document_viewer": { const C = BLOCK_COMPONENTS.document_viewer; return <C data={data} label={label} />; }
    case "file_picker": { const C = BLOCK_COMPONENTS.file_picker; return <C data={data} label={label} />; }
    case "diagram_area": { const C = BLOCK_COMPONENTS.diagram_area; return <C data={data} label={label} />; }
    case "case_list": { const C = BLOCK_COMPONENTS.case_list; return <C data={data} label={label} />; }
    case "question_list": { const C = BLOCK_COMPONENTS.question_list; return <C data={data} label={label} />; }
    case "stage_table": { const C = BLOCK_COMPONENTS.stage_table; return <C data={data} label={label} />; }
    case "review_panel": { const C = BLOCK_COMPONENTS.review_panel; return <C data={data} label={label} />; }
    case "confirm_dialog": { const C = BLOCK_COMPONENTS.confirm_dialog; return <C data={data} label={label} />; }
    case "markdown": { const C = BLOCK_COMPONENTS.markdown; return <C data={data} label={label} />; }
  }
}

/** A skill's preview page: its heading, then every section with its origin labelled. */
export default function PageRenderer({ page }: { page: SkillPageView }) {
  return (
    <article className="flex flex-col gap-4">
      <header className="flex flex-col gap-1">
        <h2 className="text-lg font-semibold text-text">{page.title}</h2>
        <div className="flex flex-wrap items-center gap-2 text-xs text-muted">
          <span>{page.skill}</span>
          <span
            className={`inline-block rounded-full px-2 py-0.5 text-xs font-medium leading-none ${
              page.installed ? "bg-success/15 text-success" : "bg-surface-2 text-muted"
            }`}
          >
            <span className="label-trim">{page.installed ? "Installed" : "Not installed"}</span>
          </span>
          <span>Defined {timeAgo(page.defined_at)}</span>
        </div>
        {page.summary && <MarkdownView text={page.summary} />}
      </header>
      {page.sections.map((section, i) => (
        <SectionFrame key={`${i}:${section.block}`} section={section} index={i}>
          {section.data ? (
            <Block data={section.data} label={sectionTitle(section)} />
          ) : (
            <p className="text-sm text-muted">{section.problem}</p>
          )}
        </SectionFrame>
      ))}
    </article>
  );
}
