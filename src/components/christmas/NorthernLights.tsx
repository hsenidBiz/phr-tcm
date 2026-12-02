/** Northern lights: four overlapping curtains of soft vertical rays (bright
 * green at their wavy lower edge, teal above, a magenta crown) over one faint
 * haze, drifting across the top of the content column BEHIND the page (z-index
 * -1 in the column, which isolates it), so it never sits over text. It hangs
 * from the bottom edge of the PBI bar (a zero-height, z-index-less anchor right
 * after it), because the opaque bar would hide the strongest part of a band
 * anchored at the column's top. The Christmas theme is always dark, so it
 * always shows. The curtains are laid out in a field 120% of the column wide
 * (10% past each side) that the column-wide box clips. All the drawing is CSS (index.css); under reduced motion the
 * curtains are still and fainter. */

// Back to front: the faintest, tallest curtain first.
const CURTAINS = [4, 1, 2, 3] as const;

export default function NorthernLights() {
  return (
    <div className="christmas-aurora-anchor" aria-hidden="true">
      <div className="christmas-aurora">
        <div className="christmas-aurora-field">
          <span className="christmas-aurora-haze" />
          {CURTAINS.map((n) => (
            <span key={n} className={`christmas-curtain christmas-curtain-${n}`} />
          ))}
        </div>
      </div>
    </div>
  );
}
