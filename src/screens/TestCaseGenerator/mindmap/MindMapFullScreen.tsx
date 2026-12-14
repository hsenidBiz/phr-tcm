// The native mind map opened over the whole window. The folds are the inline
// view's own, passed in.
import { useId } from "react";
import type { MapTree } from "../../../bindings";
import { Button } from "../../../components/ui/button";
import { Modal } from "../../../components/ui/modal";
import { IconExitFullScreen } from "../../../lib/actionIcons";
import MindMapCanvas from "./MindMapCanvas";
import MindMapToolbar from "./MindMapToolbar";

type Props = {
  tree: MapTree;
  label: string;
  folded: ReadonlySet<string>;
  onToggle: (id: string) => void;
  onExpandAll: () => void;
  onCollapseAll: () => void;
  onClose: () => void;
};

export default function MindMapFullScreen({ tree, label, folded, onToggle, onExpandAll, onCollapseAll, onClose }: Props) {
  const titleId = useId();
  return (
    <Modal onClose={onClose} labelledBy={titleId} className="flex h-full w-full flex-col gap-2 p-3">
      <div className="flex items-center justify-between gap-2">
        <h2 id={titleId} className="min-w-0 truncate text-base font-semibold text-text">
          {label}
        </h2>
        <MindMapToolbar onExpandAll={onExpandAll} onCollapseAll={onCollapseAll} />
        <Button size="sm" variant="ghost" onClick={onClose}>
          <IconExitFullScreen aria-hidden />
          Exit full screen
        </Button>
      </div>
      <MindMapCanvas fill tree={tree} label={`${label} full screen`} folded={folded} onToggle={onToggle} />
    </Modal>
  );
}
