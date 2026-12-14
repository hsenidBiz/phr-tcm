// The mind map's top bar controls: fold everything or open everything, and the
// key. One piece, so the inline view and full screen offer the same controls.
import { Button } from "../../../components/ui/button";
import { IconCollapseAll, IconExpandAll } from "../../../lib/actionIcons";
import MindMapNativeKey from "./MindMapNativeKey";

type Props = { onExpandAll: () => void; onCollapseAll: () => void };

export default function MindMapToolbar({ onExpandAll, onCollapseAll }: Props) {
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
      <div className="flex items-center gap-1">
        <Button size="sm" variant="ghost" onClick={onExpandAll}>
          <IconExpandAll aria-hidden />
          Expand all
        </Button>
        <Button size="sm" variant="ghost" onClick={onCollapseAll}>
          <IconCollapseAll aria-hidden />
          Collapse all
        </Button>
      </div>
      <MindMapNativeKey />
    </div>
  );
}
