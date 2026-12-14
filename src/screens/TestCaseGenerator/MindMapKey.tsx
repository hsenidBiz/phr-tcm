import { useSvgImageUrl } from "../../hooks/useSvgImageUrl";
import type { MapKeyItem } from "../../bindings";

/**
 * The mind map's key, as items for the view's top bar. Each swatch is a small
 * picture with its own white ground, shown only as an <img> from a blob: URL
 * (ruling R1), so it reads on a dark bar too.
 */
export default function MindMapKey({ items }: { items: MapKeyItem[] }) {
  if (items.length === 0) return null;
  const unique = new Set(items.map((it) => it.label)).size === items.length;
  return (
    <ul aria-label="Key" className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted">
      {items.map((it, i) => (
        <KeyItem key={unique ? it.label : `${i}-${it.label}`} item={it} />
      ))}
    </ul>
  );
}

function KeyItem({ item }: { item: MapKeyItem }) {
  const url = useSvgImageUrl(item.swatch);
  return (
    <li className="flex items-center gap-1.5">
      {url && <img src={url} alt="" className="h-4 w-auto shrink-0 rounded-sm" draggable={false} />}
      <span>{item.label}</span>
    </li>
  );
}
