// The keys every menu in the app moves by: the arrows, Home and End, and
// typing a letter to jump to the next item whose label starts with it.

type MenuKey = {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  preventDefault: () => void;
};

/** Moves the focus among the menu's enabled items. Keys it does not know
 * are left alone, so each menu keeps its own Escape and Tab. */
export function menuKeyDown(e: MenuKey, menu: HTMLElement | null): void {
  const items = [...(menu?.querySelectorAll<HTMLButtonElement>("[role=menuitem]:not(:disabled)") ?? [])];
  const n = items.length;
  if (!n) return;
  // -1 when the menu itself has the focus.
  const at = items.indexOf(document.activeElement as HTMLButtonElement);
  let next: HTMLButtonElement | undefined;
  if (e.key === "ArrowDown") next = items[(at + 1) % n];
  else if (e.key === "ArrowUp") next = items[at < 0 ? n - 1 : (at - 1 + n) % n];
  else if (e.key === "Home") next = items[0];
  else if (e.key === "End") next = items[n - 1];
  else if (e.key.length === 1 && e.key !== " " && !e.ctrlKey && !e.metaKey && !e.altKey) {
    const letter = e.key.toLocaleLowerCase();
    // From the item after the focused one, round to it again, so the same
    // letter walks every item that starts with it.
    next = items
      .map((_, i) => items[(at + 1 + i) % n])
      // An item with a description is named by its aria-label.
      .find((el) => (el.getAttribute("aria-label") ?? el.textContent ?? "").toLocaleLowerCase().startsWith(letter));
  }
  if (!next) return;
  e.preventDefault();
  next.focus();
}
