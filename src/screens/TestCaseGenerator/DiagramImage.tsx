import { useEffect, useMemo } from "react";

/**
 * A diagram Rust drew from layout JSON an assistant wrote, so its text is
 * untrusted (ruling R1): it is shown only as an <img> from a blob: URL,
 * revoked on change and on unmount, and is never inline SVG or a data URL.
 */
export default function DiagramImage({ svg, label }: { svg: string; label: string }) {
  const url = useMemo(() => URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" })), [svg]);
  useEffect(() => () => URL.revokeObjectURL(url), [url]);
  return (
    <figure className="overflow-auto rounded-md border border-border bg-surface-2 p-2">
      <img src={url} alt={label} className="max-w-none" />
    </figure>
  );
}
