import { useCallback, useRef, useState } from "react";
import { Button } from "../../components/ui/button";
import { IconFullScreen } from "../../lib/actionIcons";
import DiagramImage from "./DiagramImage";
import MindMapKey from "./MindMapKey";
import MindMapCanvas from "./mindmap/MindMapCanvas";
import MindMapFullScreen from "./mindmap/MindMapFullScreen";
import MindMapToolbar from "./mindmap/MindMapToolbar";
import { depthOneIds } from "./mindmap/mindMapModel";
import { useMindmapView } from "./queries";

const LABEL = "Mind map of the test cases";

export type Folds = { folded: ReadonlySet<string>; setFolded: (next: ReadonlySet<string>) => void };

/**
 * The Design tab's mind map: drawn natively from the checked tree (hover paths,
 * folding branches, pan and zoom, full screen, its own key). While that loads,
 * or when it cannot be drawn, the keyless picture from Rust, or the published
 * test-cases.svg (key inside), is shown as before.
 */
export default function MindMapView({ org, feature, fileSvg, folds }: { org: string; feature: string; fileSvg: string | undefined; folds?: Folds }) {
  const view = useMindmapView(org, feature);
  const [own, setOwn] = useState<ReadonlySet<string>>(new Set());
  const folded = folds?.folded ?? own;
  const setFolded = folds?.setFolded ?? setOwn;
  const [full, setFull] = useState(false);
  const opener = useRef<HTMLButtonElement>(null);
  const tree = view.data?.map ?? null;

  const toggle = useCallback(
    (id: string) => {
      const next = new Set(folded);
      if (!next.delete(id)) next.add(id);
      setFolded(next);
    },
    [folded, setFolded],
  );
  const expandAll = () => setFolded(new Set());
  const collapseAll = () => tree && setFolded(new Set(depthOneIds(tree)));

  const svg = view.data?.svg;
  const key = view.data?.key ?? [];
  if (tree !== null) {
    const header = (
      <div className="flex flex-wrap items-center gap-2">
        <MindMapToolbar onExpandAll={expandAll} onCollapseAll={collapseAll} />
        <Button ref={opener} size="sm" variant="ghost" onClick={() => setFull(true)}>
          <IconFullScreen aria-hidden />
          Full screen
        </Button>
      </div>
    );
    return (
      <>
        <MindMapCanvas tree={tree} label={LABEL} folded={folded} onToggle={toggle} header={header} />
        {full && (
          <MindMapFullScreen
            tree={tree}
            label={LABEL}
            folded={folded}
            onToggle={toggle}
            onExpandAll={expandAll}
            onCollapseAll={collapseAll}
            onClose={() => { setFull(false); opener.current?.focus(); }}
          />
        )}
      </>
    );
  }
  if (typeof svg === "string") {
    return <DiagramImage svg={svg} label={LABEL} toolbar={key.length > 0 ? <MindMapKey items={key} /> : undefined} />;
  }
  return fileSvg === undefined ? null : <DiagramImage svg={fileSvg} label={LABEL} />;
}
