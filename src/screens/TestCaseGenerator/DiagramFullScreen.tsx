import { useId, type ReactNode } from "react";
import { PanZoomControls, PanZoomViewport, usePanZoom } from "../../components/PanZoom";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { IconExitFullScreen } from "../../lib/actionIcons";

/**
 * A diagram opened over the whole window. It shows the SAME blob: URL the
 * inline view does (made and revoked once, in DiagramImage), as an <img>
 * only. With a known size it pans and zooms, opening fitted; without one it
 * scrolls at natural size. Modal supplies the portal, Escape, the focus trap
 * and the return of focus to the button that opened it.
 */
export default function DiagramFullScreen({
  url,
  label,
  size,
  toolbar,
  onClose,
}: {
  url: string;
  label: string;
  size: { w: number; h: number } | null;
  /** Shown at the left of the controls row. */
  toolbar?: ReactNode;
  onClose: () => void;
}) {
  const titleId = useId();
  return (
    <Modal onClose={onClose} labelledBy={titleId} className="flex h-full w-full flex-col gap-2 p-3">
      <div className="flex items-center justify-between gap-2">
        <h2 id={titleId} className="min-w-0 truncate text-base font-semibold text-text">
          {label}
        </h2>
        <Button size="sm" variant="ghost" onClick={onClose}>
          <IconExitFullScreen aria-hidden />
          Exit full screen
        </Button>
      </div>
      {size ? <FullScreenZoom url={url} label={label} w={size.w} h={size.h} toolbar={toolbar} /> : (
        <>
          {toolbar && <div className="flex items-center">{toolbar}</div>}
          <figure className="min-h-0 flex-1 overflow-auto rounded-md border border-border bg-surface-2 p-2">
            <img src={url} alt={label} className="max-w-none" />
          </figure>
        </>
      )}
    </Modal>
  );
}

function FullScreenZoom({ url, label, w, h, toolbar }: { url: string; label: string; w: number; h: number; toolbar?: ReactNode }) {
  const pz = usePanZoom({ w, h }, { minScale: 0.05 });
  return (
    <>
      <div className={`flex items-center gap-2 ${toolbar ? "justify-between" : "justify-end"}`}>
        {toolbar}
        <PanZoomControls pz={pz} />
      </div>
      <PanZoomViewport pz={pz} fill label={`${label} full screen view`}>
        <img src={url} alt={label} width={w} height={h} className="max-w-none" draggable={false} />
      </PanZoomViewport>
    </>
  );
}
