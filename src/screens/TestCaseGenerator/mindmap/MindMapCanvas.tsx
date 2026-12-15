// The native mind map: connector layer, UAC chips, node boxes and case rows
// inside a pan and zoom viewport. Owns the hover state; the boxes and rows are
// absolutely positioned DOM, memoised so a hover redraws only what lit up or
// faded.
import { Fragment, useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import type { MapTree } from "../../../bindings";
import { PanZoomControls, PanZoomViewport, usePanZoom } from "../../../components/PanZoom";
import MindMapCaseRow from "./MindMapCaseRow";
import MindMapChip from "./MindMapChip";
import MindMapLines from "./MindMapLines";
import MindMapNodeCard from "./MindMapNodeCard";
import { layoutMap, litBy } from "./mindMapModel";
import { casesLine, uacText } from "./mindMapText";
import { boxHeight } from "./mindMapTones";

type Props = {
  tree: MapTree;
  label: string;
  folded: ReadonlySet<string>;
  onToggle: (id: string) => void;
  /** Placed left of the zoom controls, in the canvas's own header row. */
  header?: ReactNode;
  /** Full screen: fill the space the parent gives. */
  fill?: boolean;
};

/** The id of the node a node or case id sits under, then its ancestors, nearest first. */
function ancestors(id: string): string[] {
  const parts = id.split("/")[0].split(".");
  const out: string[] = [];
  for (let i = parts.length; i > 0; i--) out.push(parts.slice(0, i).join("."));
  return out;
}

export default function MindMapCanvas({ tree, label, folded, onToggle, header, fill }: Props) {
  const layout = useMemo(() => layoutMap(tree, folded), [tree, folded]);
  const pz = usePanZoom({ w: layout.width, h: layout.height }, { minScale: 0.05 });
  const [hover, setHover] = useState<string | null>(null);
  const [focus, setFocus] = useState<string | null>(null);
  // A click pins a branch lit until it is clicked again, the background is clicked or Esc.
  const [pinned, setPinned] = useState<string | null>(null);
  // A pin holds whatever the mouse does; otherwise the mouse wins while it is over
  // something, and the focused item lights its path.
  const lit = useMemo(
    () => litBy(layout, pinned) ?? litBy(layout, hover) ?? litBy(layout, focus),
    [layout, pinned, hover, focus],
  );
  // A fold that removes the hovered or pinned row takes the hover or pin with it.
  useEffect(() => {
    const shown = (id: string) => layout.nodes.some((n) => n.id === id) || layout.cases.some((c) => c.id === id);
    if (hover !== null && !shown(hover)) setHover(null);
    if (pinned !== null && !shown(pinned)) setPinned(null);
  }, [hover, pinned, layout]);

  const rootRef = useRef<HTMLDivElement>(null);
  const focusRef = useRef<string | null>(null);
  const latest = useRef({ onToggle, reveal: pz.reveal, layout });
  latest.current = { onToggle, reveal: pz.reveal, layout };
  const handleActive = useCallback((id: string, on: boolean) => setHover((h) => (on ? id : h === id ? null : h)), []);
  const handleToggle = useCallback((id: string) => latest.current.onToggle(id), []);
  const handlePin = useCallback((id: string) => setPinned((p) => (p === id ? null : id)), []);
  const handleFocusId = useCallback((id: string, on: boolean, visible = false) => {
    // Only keyboard focus lights a branch: a click that focuses a button must not leave the map faded.
    setFocus((f) => (on ? (visible ? id : null) : f === id ? null : f));
    if (on) focusRef.current = id;
    else if (focusRef.current === id) focusRef.current = null;
  }, []);
  const handleReveal = useCallback((id: string) => {
    const { layout: l, reveal } = latest.current;
    const n = l.nodes.find((x) => x.id === id);
    if (n) return reveal({ x: n.x, y: n.cy - boxHeight(n.depth) / 2, w: n.w, h: boxHeight(n.depth) });
    const c = l.cases.find((x) => x.id === id);
    if (c) reveal({ x: c.x, y: c.cy - 11, w: tree.columns.leaf_w, h: 22 });
  }, [tree.columns.leaf_w]);

  // The focused row or box went away in a fold: focus moves to the nearest box that stayed.
  useEffect(() => {
    const id = focusRef.current;
    if (id === null) return;
    if (layout.nodes.some((n) => n.id === id) || layout.cases.some((c) => c.id === id)) return;
    focusRef.current = null;
    setFocus(null);
    const keep = ancestors(id).find((a) => layout.nodes.some((n) => n.id === a));
    if (keep === undefined) return;
    const box = rootRef.current?.querySelector<HTMLElement>(`[data-node="${keep}"]`);
    (box?.querySelector<HTMLElement>("button") ?? box)?.focus();
  }, [layout]);

  const casesOf = useMemo(() => {
    const m = new Map<string, typeof layout.cases>();
    for (const c of layout.cases) {
      const list = m.get(c.nodeId);
      if (list) list.push(c);
      else m.set(c.nodeId, [c]);
    }
    return m;
  }, [layout]);
  const lineById = useMemo(() => new Map(layout.lines.map((l) => [l.id, l])), [layout]);
  const trunkOf = useMemo(() => {
    const m = new Map<string, number>();
    for (const l of layout.lines) if (l.id.endsWith(":trunk")) m.set(l.to, l.points[1][0]);
    return m;
  }, [layout]);

  return (
    <div
      ref={rootRef}
      className={fill ? "flex min-h-0 flex-1 flex-col gap-2" : "flex flex-col gap-2"}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">{header}</div>
        <PanZoomControls pz={pz} />
      </div>
      {/* `contents` keeps the viewport's layout; a click on no box, or Esc, lets a pin go. */}
      <div
        className="contents"
        onClick={(e) => {
          if (!(e.target as Element).closest("[data-node],[data-case]")) setPinned(null);
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") setPinned(null);
        }}
      >
        <PanZoomViewport pz={pz} label={label} fill={fill} lockScroll>
          <MindMapLines lines={layout.lines} lit={lit} width={layout.width} height={layout.height} />
          {layout.nodes.map((n) => {
            const line = n.uac.length > 0 ? lineById.get(`line:${n.id}`) : undefined;
            if (!line) return null;
            const a = line.points[line.points.length - 2];
            const b = line.points[line.points.length - 1];
            const faded = lit !== null && !lit.has(n.id);
            return (
              <MindMapChip
                key={`chip:${n.id}`}
                text={uacText(n.uac)}
                className="-translate-x-1/2 -translate-y-1/2"
                style={{ left: (a[0] + b[0]) / 2, top: b[1], opacity: faded ? 0.25 : undefined }}
              />
            );
          })}
          {/* Tree order in the DOM, so Tab walks a scenario's cases right after its box. */}
          {layout.nodes.map((n) => (
            <Fragment key={n.id}>
              <MindMapNodeCard
                node={n}
                sub={n.depth === 0 ? casesLine(tree.total) : undefined}
                lit={lit?.has(n.id) ?? false}
                faded={lit !== null && !lit.has(n.id)}
                pinned={pinned === n.id}
                onActive={handleActive}
                onPin={handlePin}
                onToggle={handleToggle}
                onReveal={handleReveal}
                onFocusId={handleFocusId}
              />
              {(casesOf.get(n.id) ?? []).map((c) => (
                <MindMapCaseRow
                  key={c.id}
                  placed={c}
                  width={tree.columns.leaf_w}
                  trunkX={trunkOf.get(c.id) ?? c.x}
                  lit={lit?.has(c.id) ?? false}
                  faded={lit !== null && !lit.has(c.id)}
                  pinned={pinned === c.id}
                  onActive={handleActive}
                  onPin={handlePin}
                  onReveal={handleReveal}
                  onFocusId={handleFocusId}
                />
              ))}
            </Fragment>
          ))}
        </PanZoomViewport>
      </div>
    </div>
  );
}
