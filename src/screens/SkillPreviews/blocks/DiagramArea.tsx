import { useState } from "react";
import type { BlockData } from "../../../bindings";
import { PanZoomControls, PanZoomViewport, usePanZoom } from "../../../components/PanZoom";
import { useSvgImageUrl } from "../../../hooks/useSvgImageUrl";

/** The drawing is shown as an image from a blob: URL, never as inline SVG. */
export default function DiagramArea({ data, label }: { data: Extract<BlockData, { block: "diagram_area" }>; label: string }) {
  const url = useSvgImageUrl(data.svg);
  const [size, setSize] = useState({ w: 800, h: 600 });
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
            draggable={false}
            className="max-w-none"
            onLoad={(e) => {
              const { naturalWidth: w, naturalHeight: h } = e.currentTarget;
              if (w > 0 && h > 0) setSize({ w, h });
            }}
          />
        )}
      </PanZoomViewport>
    </div>
  );
}
