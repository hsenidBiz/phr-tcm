import { useEffect, useState } from "react";
import { useBriefState, useHit, useReducedMotion } from "../decorShared";

/** A small hanging tag by the snowman counting the days to Christmas. It is
 * hidden until the snowman is pressed (the page under it: the snowman takes
 * no click itself, so the shared decor listener tells us), fades in, stays
 * about 5 seconds and fades out; a press while it shows restarts the 5
 * seconds. Under reduced motion it appears and goes without fading. The words
 * come from the person's local date at the moment of the press, so they roll
 * over at local midnight by themselves; outside December a press shows
 * nothing. */

/** The tag's words for a local date, or null outside December. */
export function countdownText(date: Date): string | null {
  if (date.getMonth() !== 11) return null;
  const day = date.getDate();
  if (day === 25) return "Merry Christmas";
  if (day > 25) return "Happy holidays";
  const left = 25 - day;
  return left === 1 ? "1 day to go till Christmas" : `${left} days to go till Christmas`;
}

export const SHOW_MS = 5000;
export const FADE_MS = 300;
const realNow = () => new Date();

export default function CountdownTag({
  now = realNow,
  target,
}: {
  now?: () => Date;
  /** The snowman: a press on the page over it shows the tag. */
  target: React.RefObject<Element | null>;
}) {
  const reduced = useReducedMotion();
  const [shown, show] = useBriefState(SHOW_MS);
  const [text, setText] = useState<string | null>(null);
  // Mounted from the press until the fade-out is over.
  const [mounted, setMounted] = useState(false);

  useHit(target, () => {
    const words = countdownText(now());
    if (!words) return;
    setText(words);
    setMounted(true);
    show();
  });

  useEffect(() => {
    if (shown || !mounted) return;
    if (reduced) {
      setMounted(false);
      return;
    }
    const timer = setTimeout(() => setMounted(false), FADE_MS);
    return () => clearTimeout(timer);
  }, [shown, mounted, reduced]);

  if (!mounted || !text) return null;
  return (
    <div className={`christmas-tag ${shown ? "is-in" : "is-out"}`} aria-hidden="true">
      <span className="christmas-tag-string" />
      <span className="christmas-tag-label">{text}</span>
    </div>
  );
}
