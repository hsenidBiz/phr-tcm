// The journeys canvas: lanes, one connector layer and the step cards, inside a
// pan and zoom viewport. Owns the hover state; the cards are absolutely
// positioned DOM, memoised so a hover redraws only what lit up or went out.
import { useCallback, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import type { JourneyGeometry } from "../../../bindings";
import { PanZoomControls, PanZoomViewport, usePanZoom } from "../../../components/PanZoom";
import JourneyCard from "./JourneyCard";
import JourneyEdges from "./JourneyEdges";
import JourneyLanes from "./JourneyLanes";
import { carriesUac, foldBands, hiddenNodes, linkedTo, shiftY, type Badge } from "./journeyModel";

type Props = {
  geometry: JourneyGeometry;
  label: string;
  folded: ReadonlySet<number>;
  onToggleLane: (index: number) => void;
  uac: string | null;
  openQuestions: ReadonlySet<number>;
  onBadge: (b: Badge) => void;
  /** Placed left of the zoom controls, in the canvas's own header row. */
  header?: ReactNode;
  /** Full screen: fill the space the parent gives. */
  fill?: boolean;
};

const EMPTY: ReadonlySet<never> = new Set();
const num = (n: number | null) => (n !== null && Number.isFinite(n) ? n : 0);

export default function JourneyCanvas({ geometry, label, folded, onToggleLane, uac, openQuestions, onBadge, header, fill }: Props) {
  const bands = useMemo(() => foldBands(geometry, folded), [geometry, folded]);
  const hidden = useMemo(() => hiddenNodes(geometry, folded), [geometry, folded]);
  const width = num(geometry.width);
  const height = shiftY(num(geometry.height), bands);
  const pz = usePanZoom({ w: width, h: height }, { minScale: 0.05 });

  const [hover, setHover] = useState<string | null>(null);
  const linked = useMemo(() => (hover === null ? null : linkedTo(geometry, hover)), [geometry, hover]);
  const dimmed = useMemo(() => {
    if (uac === null) return EMPTY as ReadonlySet<string>;
    return new Set(geometry.nodes.filter((n) => !carriesUac(n, uac)).map((n) => n.id));
  }, [geometry, uac]);

  const tops = useMemo(() => {
    const m = new Map<string, number>();
    for (const n of geometry.nodes) m.set(n.id, shiftY(num(n.y), bands));
    return m;
  }, [geometry, bands]);

  // Stable handlers: the cards are memoised, and these are what they hold.
  const latest = useRef({ onBadge, reveal: pz.reveal, geometry, tops, bands });
  latest.current = { onBadge, reveal: pz.reveal, geometry, tops, bands };
  const handleBadge = useCallback((b: Badge) => latest.current.onBadge(b), []);
  const handleActive = useCallback((id: string, on: boolean) => setHover((h) => (on ? id : h === id ? null : h)), []);
  const handleReveal = useCallback((id: string) => {
    const { geometry: g, tops: t, reveal } = latest.current;
    const n = g.nodes.find((x) => x.id === id);
    if (!n) return;
    reveal({ x: num(n.x), y: t.get(id) ?? num(n.y), w: num(n.w), h: num(n.h) });
  }, []);

  const handleRevealLane = useCallback((index: number) => {
    const { geometry: g, bands: b, reveal } = latest.current;
    const lane = g.lanes[index];
    if (!lane) return;
    const top = shiftY(num(lane.y), b);
    reveal({ x: num(lane.x), y: top, w: num(lane.w), h: Math.max(shiftY(num(lane.y) + num(lane.h), b) - top, 0) });
  }, []);

  return (
    <div className={fill ? "flex min-h-0 flex-1 flex-col gap-2" : "flex flex-col gap-2"}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">{header}</div>
        <PanZoomControls pz={pz} />
      </div>
      <PanZoomViewport pz={pz} label={label} fill={fill} lockScroll>
        <JourneyLanes geometry={geometry} bands={bands} folded={folded} onToggleLane={onToggleLane} onReveal={handleRevealLane} />
        <JourneyEdges
          geometry={geometry}
          bands={bands}
          hidden={hidden}
          dimmed={dimmed}
          litEdges={linked?.edges ?? (EMPTY as ReadonlySet<number>)}
          width={width}
          height={height}
        />
        {geometry.nodes.map((n) => {
          if (hidden.has(n.id) || n.x === null || n.y === null || !Number.isFinite(n.x) || !Number.isFinite(n.y)) return null;
          return (
            <JourneyCard
              key={n.id}
              node={n}
              top={tops.get(n.id) ?? 0}
              lit={linked?.steps.has(n.id) ?? false}
              dim={dimmed.has(n.id)}
              openQuestions={openQuestions}
              onBadge={handleBadge}
              onActive={handleActive}
              onReveal={handleReveal}
            />
          );
        })}
      </PanZoomViewport>
    </div>
  );
}
