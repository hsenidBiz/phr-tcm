import { useEffect, useMemo, useState } from "react";
import { PanZoomControls, PanZoomViewport, usePanZoom } from "../../components/PanZoom";
import { svgSize } from "./model";

/**
 * A diagram Rust drew from layout JSON an assistant wrote, so its text is
 * untrusted (ruling R1): it is shown only as an <img> from a blob: URL,
 * revoked on change and on unmount, and is never inline SVG or a data URL.
 * The URL is made and revoked in one effect so StrictMode's remount cannot
 * leave the image on a revoked address.
 *
 * When the drawing's size can be read from its opening tag it pans and zooms
 * (PanZoom), opening fitted to the box; otherwise it is a plain scrolling figure.
 */
export default function DiagramImage({ svg, label }: { svg: string; label: string }) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    const u = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
    setUrl(u);
    return () => URL.revokeObjectURL(u);
  }, [svg]);
  const size = useMemo(() => svgSize(svg), [svg]);
  if (size && url) return <ZoomableDiagram url={url} label={label} w={size.w} h={size.h} />;
  return (
    <figure className="overflow-auto rounded-md border border-border bg-surface-2 p-2">
      {url && <img src={url} alt={label} className="max-w-none" />}
    </figure>
  );
}

function ZoomableDiagram({ url, label, w, h }: { url: string; label: string; w: number; h: number }) {
  const pz = usePanZoom({ w, h }, { minScale: 0.05 });
  return (
    <div className="space-y-1.5">
      <div className="flex justify-end">
        <PanZoomControls pz={pz} />
      </div>
      <PanZoomViewport pz={pz} label={`${label} view`}>
        <img src={url} alt={label} width={w} height={h} className="max-w-none" draggable={false} />
      </PanZoomViewport>
    </div>
  );
}
