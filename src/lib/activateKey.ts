import type { KeyboardEvent } from "react";

/**
 * The keyboard half of a click handler on an element that is not a native
 * control (a span or div given `role="button"`): Enter and Space run the same
 * action. Only when the key lands on the element itself, so a key pressed in
 * something inside it keeps its own meaning, and it goes no further, so a
 * parent row's key handling does not also fire.
 */
export function onActivateKey(action: () => void) {
  return (e: KeyboardEvent<HTMLElement>) => {
    if (e.target !== e.currentTarget) return;
    if (e.key !== "Enter" && e.key !== " ") return;
    e.preventDefault();
    e.stopPropagation();
    action();
  };
}
