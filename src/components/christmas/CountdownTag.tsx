import { useEffect, useState } from "react";

/** A small hanging tag by the snowman counting the days to Christmas. Shown
 * in December only (the theme worn through the unlock any other month shows
 * no tag). The date is the person's local one; it is re-read once a minute
 * and when the window regains focus, so it rolls over at local midnight. */

/** The tag's words for a local date, or null outside December. */
export function countdownText(date: Date): string | null {
  if (date.getMonth() !== 11) return null;
  const day = date.getDate();
  if (day === 25) return "Merry Christmas";
  if (day > 25) return "Happy holidays";
  const left = 25 - day;
  return left === 1 ? "1 day to go" : `${left} days to go`;
}

const CHECK_MS = 60_000;
const realNow = () => new Date();

export default function CountdownTag({ now = realNow }: { now?: () => Date }) {
  const [text, setText] = useState(() => countdownText(now()));

  useEffect(() => {
    const sync = () => setText(countdownText(now()));
    sync();
    const timer = setInterval(sync, CHECK_MS);
    window.addEventListener("focus", sync);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", sync);
    };
  }, [now]);

  if (!text) return null;
  return (
    <div className="christmas-tag" aria-hidden="true">
      <span className="christmas-tag-string" />
      <span className="christmas-tag-label">{text}</span>
    </div>
  );
}
