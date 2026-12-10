let pending: string | null = null;

/** Ask Settings to scroll to the section with this id when it next shows. */
export function requestSettingsFocus(id: string): void {
  pending = id;
}

/** True once for a pending request with this id, then it is cleared. */
export function takeSettingsFocus(id: string): boolean {
  if (pending !== id) return false;
  pending = null;
  return true;
}
