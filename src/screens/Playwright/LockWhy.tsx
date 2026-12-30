// Why a header control is locked. It is always there for the control's
// description; the line itself is drawn only for what lasts, so a short
// command does not move the header.

import { Hint } from "./parts";

export default function LockWhy({ id, visible, children }: { id: string; visible: boolean; children: string }) {
  if (!visible)
    return (
      <span id={id} className="sr-only">
        {children}
      </span>
    );
  return (
    <Hint>
      <span id={id}>{children}</span>
    </Hint>
  );
}
