/** A soft band of green-to-teal light drifting across the top of the content
 * column, BEHIND the page (z-index -1 in the column, which isolates it), so
 * it never sits over text. The Christmas theme is always dark, so it always
 * shows. Under reduced motion the bands are still and fainter (index.css). */
export default function NorthernLights() {
  return (
    <div className="christmas-aurora" aria-hidden="true">
      <span className="christmas-aurora-band" />
      <span className="christmas-aurora-band christmas-aurora-band-2" />
    </div>
  );
}
