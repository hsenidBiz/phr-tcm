import { uacParts } from "./uacParts";

/** A table cell where each UAC reference opens its source in Documents; plain text when nothing can open it. */
export default function UacLinks({ text, onUac }: { text: string; onUac?: (label: string) => void }) {
  if (!onUac) return <>{text}</>;
  return (
    <>
      {uacParts(text).map((p, i) =>
        p.label === null ? (
          <span key={i}>{p.text}</span>
        ) : (
          <button
            key={i}
            type="button"
            aria-label={`Show ${p.label} in Documents`}
            onClick={() => onUac(p.label as string)}
            className="text-accent hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
          >
            {p.text}
          </button>
        ),
      )}
    </>
  );
}
