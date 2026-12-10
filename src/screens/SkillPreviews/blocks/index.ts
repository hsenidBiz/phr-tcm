import type { ComponentType } from "react";
import type { BlockData } from "../../../bindings";
import CaseList from "./CaseList";
import ConfirmDialog from "./ConfirmDialog";
import DiagramArea from "./DiagramArea";
import DocumentViewer from "./DocumentViewer";
import FilePicker from "./FilePicker";
import MarkdownBlock from "./MarkdownBlock";
import QuestionList from "./QuestionList";
import ReviewPanel from "./ReviewPanel";
import StageTable from "./StageTable";

export const PREVIEW_BLOCKS = [
  "document_viewer", "file_picker", "diagram_area", "case_list",
  "question_list", "stage_table", "review_panel", "confirm_dialog", "markdown",
] as const;
export type PreviewBlock = (typeof PREVIEW_BLOCKS)[number];

type DataOf<B extends BlockData["block"]> = Extract<BlockData, { block: B }>;

/** One component per block kind; each takes only its own variant's fields and a label for its accessible name. */
export const BLOCK_COMPONENTS: { [B in BlockData["block"]]: ComponentType<{ data: DataOf<B>; label: string }> } = {
  document_viewer: DocumentViewer,
  file_picker: FilePicker,
  diagram_area: DiagramArea,
  case_list: CaseList,
  question_list: QuestionList,
  stage_table: StageTable,
  review_panel: ReviewPanel,
  confirm_dialog: ConfirmDialog,
  markdown: MarkdownBlock,
};
