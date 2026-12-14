import { useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { Button } from "../../components/ui/button";
import { IconBack } from "../../lib/actionIcons";
import { sidebarCollapsedSnapshot, stickyLeftPx, subscribeSidebar } from "../../lib/sidebarState";

/** After a UAC jump: back to the place the link was pressed. A pill pinned
 *  bottom left like the other screens' view controls, so it never scrolls out
 *  of sight. Portalled so it pins to the window, and it unmounts with the
 *  screen or the tab that renders it. */
export default function UacBackButton({ label, onBack }: { label: string; onBack: () => void }) {
  const sidebarCollapsed = useSyncExternalStore(subscribeSidebar, sidebarCollapsedSnapshot);
  return createPortal(
    <div
      className="fixed bottom-6 z-40 rounded-full border border-accent bg-bg shadow-2xl transition-[left] duration-200"
      style={{ left: stickyLeftPx(sidebarCollapsed) }}
    >
      <Button size="sm" variant="ghost" className="rounded-full text-text hover:bg-surface-2 hover:text-text" onClick={onBack}>
        <IconBack aria-hidden />
        {`Back to ${label}`}
      </Button>
    </div>,
    document.body,
  );
}
