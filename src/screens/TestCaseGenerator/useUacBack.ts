import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { captureOrigin, type UacOrigin } from "./uacOrigin";

const FLASH_MS = 1500;
const FLASH = ["ring-2", "ring-accent"];

/** Alt+Left must not fire inside something being typed in. */
const typing = (t: EventTarget | null) =>
  t instanceof HTMLElement && (t.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(t.tagName));

/**
 * The one step of memory behind a Back button after a UAC jump: where the person pressed, how far the
 * screen had scrolled, and the way back (focus on that element, flashed for a moment).
 * `shown` is whether the Back button is on screen: Alt+Left does nothing otherwise.
 * It ends when `clear` is called (a tab picked), the scope changes, or the workspace is hidden.
 */
export function useUacBack({ scope, hidden, shown, showAnalysis }: { scope: string; hidden: boolean; shown: boolean; showAnalysis: () => void }) {
  const [origin, setOrigin] = useState<UacOrigin | null>(null);
  const [restore, setRestore] = useState<UacOrigin | null>(null);
  const [scopeSeen, setScopeSeen] = useState(scope);
  const pressed = useRef<HTMLElement | null>(null);
  const flash = useRef<{ el: HTMLElement; timer: ReturnType<typeof setTimeout> } | null>(null);

  // A different feature or org ends it, and so does hiding the workspace: adjust while rendering.
  if (scopeSeen !== scope) {
    setScopeSeen(scope);
    setOrigin(null);
  }
  if (hidden && origin !== null) setOrigin(null);

  /** Remember what was pressed last: the capture runs before the press's own handler. */
  const capture = useCallback((e: { target: EventTarget }) => {
    pressed.current = e.target instanceof Element ? (e.target as HTMLElement) : null;
  }, []);
  const jump = useCallback(() => {
    setOrigin(captureOrigin(pressed.current));
    pressed.current = null;
  }, []);
  const latest = useRef({ origin, showAnalysis });
  latest.current = { origin, showAnalysis };
  // A tab picked by hand ends the window; the kept Analysis is let go (a new key), so picking it starts it fresh, as it always did.
  const [kept, setKept] = useState(0);
  const clear = useCallback(() => {
    if (!latest.current.origin) return;
    setOrigin(null);
    setKept((k) => k + 1);
  }, []);
  const goBack = useCallback(() => {
    const { origin: o, showAnalysis: show } = latest.current;
    if (!o) return;
    setRestore(o);
    setOrigin(null);
    show();
  }, []);

  useEffect(() => {
    if (origin === null || !shown) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "ArrowLeft" || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || typing(e.target)) return;
      e.preventDefault();
      goBack();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [origin, shown, goBack]);

  // Back has rendered Analysis: put the scroll back first, then focus without scrolling, then flash.
  useLayoutEffect(() => {
    if (!restore) return;
    restore.scroller.scrollTop = restore.scrollTop;
    const el = restore.el;
    if (el?.isConnected) {
      el.focus({ preventScroll: true });
      if (flash.current) {
        clearTimeout(flash.current.timer);
        flash.current.el.classList.remove(...FLASH);
      }
      el.classList.add(...FLASH);
      flash.current = { el, timer: setTimeout(() => { el.classList.remove(...FLASH); flash.current = null; }, FLASH_MS) };
    }
    setRestore(null);
  }, [restore]);
  useEffect(() => () => { if (flash.current) clearTimeout(flash.current.timer); }, []);

  return { origin, kept, capture, jump, clear, goBack };
}
