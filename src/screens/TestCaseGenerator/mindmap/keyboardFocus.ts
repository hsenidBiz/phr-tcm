/** True when focus came from the keyboard (a mouse press never counts). */
export function keyboardFocus(el: EventTarget): boolean {
  try {
    return (el as Element).matches(":focus-visible");
  } catch {
    return false;
  }
}
