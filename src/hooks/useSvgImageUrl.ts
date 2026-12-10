import { useEffect, useState } from "react";

/**
 * A blob: URL for an SVG whose text is untrusted (Phase 3 ruling R1): it is
 * shown only as an <img> from this URL, never as inline SVG or a data URL.
 * The URL is made and revoked in one effect (on change and on unmount), so
 * StrictMode's remount cannot leave an image on a revoked address.
 */
export function useSvgImageUrl(svg: string): string | null {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    const u = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
    setUrl(u);
    return () => URL.revokeObjectURL(u);
  }, [svg]);
  return url;
}
