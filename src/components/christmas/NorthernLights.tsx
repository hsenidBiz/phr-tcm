/** A soft band of green-to-teal light drifting across the top of the content
 * column, BEHIND the page (z-index -1 in the column, which isolates it), so
 * it never sits over text. It hangs from the bottom edge of the PBI bar (a
 * zero-height, z-index-less anchor right after it), because the opaque bar
 * would hide the strongest part of a band anchored at the column's top. The Christmas theme is always dark, so it always
 * shows. Under reduced motion the bands are still and fainter (index.css). */
export default function NorthernLights() {
  return (
    <div className="christmas-aurora-anchor" aria-hidden="true">
      <div className="christmas-aurora">
        <span className="christmas-aurora-band" />
        <span className="christmas-aurora-band christmas-aurora-band-2" />
      </div>
    </div>
  );
}
