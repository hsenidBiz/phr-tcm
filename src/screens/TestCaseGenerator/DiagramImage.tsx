import { Fragment, useMemo, useRef, useState, type ReactNode } from "react";
import { PanZoomControls, PanZoomViewport, usePanZoom } from "../../components/PanZoom";
import { Button } from "../../components/ui/button";
import { useSvgImageUrl } from "../../hooks/useSvgImageUrl";
import { IconFullScreen } from "../../lib/actionIcons";
import DiagramFullScreen from "./DiagramFullScreen";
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
export default function DiagramImage({ svg, label, toolbar }: { svg: string; label: string; toolbar?: ReactNode }) {
  const url = useSvgImageUrl(svg);
  const size = useMemo(() => svgSize(svg), [svg]);
  const [full, setFull] = useState(false);
  const opener = useRef<HTMLButtonElement>(null);
  const fullButton = (
    <Button ref={opener} size="sm" variant="ghost" onClick={() => setFull(true)}>
      <IconFullScreen aria-hidden />
      Full screen
    </Button>
  );
  const fullView = full && url && (
    <DiagramFullScreen url={url} label={label} size={size} toolbar={toolbar} onClose={() => { setFull(false); opener.current?.focus(); }} />
  );
  // The full-screen view sits at the same place (and key) in both layouts, so a
  // regenerated drawing whose size becomes readable or unreadable does not remount it.
  const full_ = fullView && <Fragment key="full-screen">{fullView}</Fragment>;
  if (size && url) {
    return (
      <>
        <ZoomableDiagram url={url} label={label} w={size.w} h={size.h} extra={fullButton} toolbar={toolbar} />
        {full_}
      </>
    );
  }
  return (
    <>
      <div>
        {url && <div className={`flex items-center gap-2 pb-1.5 ${toolbar ? "justify-between" : "justify-end"}`}>{toolbar}{fullButton}</div>}
        <figure className="overflow-auto rounded-md border border-border bg-surface-2 p-2">
          {url && <img src={url} alt={label} className="max-w-none" />}
        </figure>
      </div>
      {full_}
    </>
  );
}

function ZoomableDiagram({ url, label, w, h, extra, toolbar }: { url: string; label: string; w: number; h: number; extra: ReactNode; toolbar?: ReactNode }) {
  const pz = usePanZoom({ w, h }, { minScale: 0.05 });
  return (
    <div className="space-y-1.5">
      <div className={`flex items-center gap-2 ${toolbar ? "justify-between" : "justify-end"}`}>
        {toolbar}
        <div className="flex items-center gap-1">
          {extra}
          <PanZoomControls pz={pz} />
        </div>
      </div>
      <PanZoomViewport pz={pz} label={`${label} view`}>
        <img src={url} alt={label} width={w} height={h} className="max-w-none" draggable={false} />
      </PanZoomViewport>
    </div>
  );
}
