import { useMemo, useState } from "react";
import type { BlockData } from "../../../bindings";
import { PanZoomControls, PanZoomViewport, usePanZoom } from "../../../components/PanZoom";
import { useSvgImageUrl } from "../../../hooks/useSvgImageUrl";
import { svgSize } from "../../TestCaseGenerator/model";

/** The drawing is shown as an image from a blob: URL, never as inline SVG. */
export default function DiagramArea({ data, label }: { data: Extract<BlockData, { block: "diagram_area" }>; label: string }) {
  const url = useSvgImageUrl(data.svg);
  // The drawing's own size (its width/height, else its viewBox), as the generator's DiagramImage reads it;
  // only a drawing with neither falls back to the loaded image's natural size.
  const declared = useMemo(() => svgSize(data.svg), [data.svg]);
  const [natural, setNatural] = useState({ w: 800, h: 600 });
  const size = declared ?? natural;
  const pz = usePanZoom(size, { minScale: 0.05 });
  return (
    <div className="space-y-1.5">
      <div className="flex items-center justify-end gap-1">
        <PanZoomControls pz={pz} />
      </div>
      <PanZoomViewport pz={pz} label={`${label} view`}>
        {url && (
          <img
            src={url}
            alt={label}
            width={declared?.w}
            height={declared?.h}
            draggable={false}
            className="max-w-none"
            onLoad={(e) => {
              const { naturalWidth: w, naturalHeight: h } = e.currentTarget;
              if (!declared && w > 0 && h > 0) setNatural({ w, h });
            }}
          />
        )}
      </PanZoomViewport>
    </div>
  );
}
