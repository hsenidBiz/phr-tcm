import type { BlockData } from "../../../bindings";
import MarkdownView from "../../../components/MarkdownView";
import { stripLocalImages, wikiMarkdown } from "../../TestCaseGenerator/model";

/** Wiki-style markdown, rendered the way the Documents panel renders it (no local pictures). */
export default function MarkdownBlock({ data, label }: { data: Extract<BlockData, { block: "markdown" }>; label: string }) {
  return (
    <div role="group" aria-label={label} className="rounded-md border border-border bg-surface p-3">
      <MarkdownView text={wikiMarkdown(stripLocalImages(data.text))} />
    </div>
  );
}
