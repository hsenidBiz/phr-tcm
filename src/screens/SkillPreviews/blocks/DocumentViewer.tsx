import type { BlockData } from "../../../bindings";
import MarkdownView from "../../../components/MarkdownView";
import { stripLocalImages, wikiMarkdown } from "../../TestCaseGenerator/model";

export default function DocumentViewer({ data, label }: { data: Extract<BlockData, { block: "document_viewer" }>; label: string }) {
  return (
    <div role="group" aria-label={label} className="max-h-96 overflow-auto rounded-md border border-border bg-surface p-3">
      <MarkdownView text={wikiMarkdown(stripLocalImages(data.text))} />
    </div>
  );
}
