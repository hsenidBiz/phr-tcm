import { useEffect, useState } from "react";

/**
 * A diagram Rust drew from layout JSON an assistant wrote, so its text is
 * untrusted (ruling R1): it is shown only as an <img> from a blob: URL,
 * revoked on change and on unmount, and is never inline SVG or a data URL.
 * The URL is made and revoked in one effect so StrictMode's remount cannot
 * leave the image on a revoked address.
 */
export default function DiagramImage({ svg, label }: { svg: string; label: string }) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    const u = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
    setUrl(u);
    return () => URL.revokeObjectURL(u);
  }, [svg]);
  return (
    <figure className="overflow-auto rounded-md border border-border bg-surface-2 p-2">
      {url && <img src={url} alt={label} className="max-w-none" />}
    </figure>
  );
}
