// Where a UAC jump started: the element pressed, a name for its place on the Analysis tab, and the
// scroll position to give back. Pure DOM reading; useUacBack holds the state.

export const UAC_ORIGIN_ATTR = "data-uac-origin";
const JOURNEYS = "the journeys chart";
const SCROLLS = new Set(["auto", "scroll", "overlay"]);

export type UacOrigin = {
  /** Where the person came from: "Edge cases", "Q3", "the journeys chart", or "Analysis" when unknown. */
  label: string;
  /** What to focus and flash on the way back; null when nothing of it can be found. */
  el: HTMLElement | null;
  scroller: HTMLElement;
  scrollTop: number;
};

/** The nearest ancestor that scrolls vertically, else the page's own scroller. */
export function scrollParent(el: Element | null): HTMLElement {
  for (let p = el?.parentElement ?? null; p; p = p.parentElement) {
    if (SCROLLS.has(getComputedStyle(p).overflowY)) return p;
  }
  return (document.scrollingElement ?? document.documentElement) as HTMLElement;
}

/** The inline journeys chart's own counterpart of something pressed in full screen: the same step's badge, else its card, else the chart. */
function inlineCounterpart(pressed: HTMLElement): HTMLElement | null {
  const inline = document.querySelector<HTMLElement>(`[${UAC_ORIGIN_ATTR}="${JOURNEYS}"]:not([data-uac-full])`);
  if (!inline) return null;
  const step = pressed.closest("[data-step]")?.getAttribute("data-step") ?? null;
  const card = step === null ? null : Array.from(inline.querySelectorAll<HTMLElement>("[data-step]")).find((c) => c.getAttribute("data-step") === step) ?? null;
  if (card) {
    const name = pressed.matches("button") ? pressed.getAttribute("aria-label") : null;
    const badge = name === null ? null : Array.from(card.querySelectorAll<HTMLElement>("button")).find((b) => b.getAttribute("aria-label") === name);
    return badge ?? card;
  }
  return inline.querySelector<HTMLElement>('[role="group"][tabindex="0"]:not([data-step])');
}

/** Read the origin of a jump from the element that was pressed (null when nothing was). */
export function captureOrigin(pressed: HTMLElement | null): UacOrigin {
  const target = (pressed?.closest<HTMLElement>("button, [data-step]") ?? pressed) as HTMLElement | null;
  const root = target?.closest<HTMLElement>(`[${UAC_ORIGIN_ATTR}]`) ?? null;
  const label = root?.getAttribute(UAC_ORIGIN_ATTR) ?? "Analysis";
  // Full screen closes on the press, so its elements are gone by the time Back is pressed.
  const el = root?.hasAttribute("data-uac-full") && target ? inlineCounterpart(target) : target;
  const scroller = scrollParent(el ?? target);
  return { label, el, scroller, scrollTop: scroller.scrollTop };
}
