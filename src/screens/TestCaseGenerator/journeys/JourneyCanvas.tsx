// The journeys canvas: lanes, one connector layer, the step cards and the
// route's pulse over them, inside a pan and zoom viewport. Owns the hover state; the cards are absolutely
// positioned DOM, memoised so a hover redraws only what lit up or went out.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { KeyboardEvent, MouseEvent, ReactNode } from "react";
import type { JourneyGeometry } from "../../../bindings";
import { PanZoomControls, PanZoomViewport, usePanZoom } from "../../../components/PanZoom";
import JourneyCard from "./JourneyCard";
import JourneyEdges from "./JourneyEdges";
import JourneyLanes from "./JourneyLanes";
import JourneyPulses from "./JourneyPulses";
import { carriesUac, foldBands, hiddenNodes, linkedTo, routeTo, shiftY, type Badge } from "./journeyModel";

type Props = {
  geometry: JourneyGeometry;
  label: string;
  folded: ReadonlySet<number>;
  onToggleLane: (index: number) => void;
  uac: string | null;
  openQuestions: ReadonlySet<number>;
  onBadge: (b: Badge) => void;
  /** The step whose route is lit; held by the view so both canvases share it. */
  selected: string | null;
  onSelect: (id: string | null) => void;
  /** Placed left of the zoom controls, in the canvas's own header row. */
  header?: ReactNode;
  /** Full screen: fill the space the parent gives. */
  fill?: boolean;
};

const EMPTY: ReadonlySet<never> = new Set();
const NO_PULSE: ReadonlyMap<number, number> = new Map();
const num = (n: number | null) => (n !== null && Number.isFinite(n) ? n : 0);

export default function JourneyCanvas({ geometry, label, folded, onToggleLane, uac, openQuestions, onBadge, selected, onSelect, header, fill }: Props) {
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

  const route = useMemo(() => (selected === null ? null : routeTo(geometry, selected)), [geometry, selected]);
  // A fold or the UAC filter that hides the selected step takes the selection with it.
  const gone = selected !== null && (hidden.has(selected) || dimmed.has(selected) || !geometry.nodes.some((n) => n.id === selected));
  useEffect(() => {
    if (gone) onSelect(null);
  }, [gone, onSelect]);

  const tops = useMemo(() => {
    const m = new Map<string, number>();
    for (const n of geometry.nodes) m.set(n.id, shiftY(num(n.y), bands));
    return m;
  }, [geometry, bands]);

  // Stable handlers: the cards are memoised, and these are what they hold.
  const latest = useRef({ onBadge, onSelect, selected, reveal: pz.reveal, geometry, tops, bands });
  latest.current = { onBadge, onSelect, selected, reveal: pz.reveal, geometry, tops, bands };
  const handleBadge = useCallback((b: Badge) => latest.current.onBadge(b), []);
  const handleSelect = useCallback((id: string) => latest.current.onSelect(latest.current.selected === id ? null : id), []);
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

  // The viewport is shared with API Templates, so these live on a wrapper. A click that
  // ends a pan is already swallowed by the viewport, so a pan never reaches this.
  const clearOnEmpty = (e: MouseEvent<HTMLDivElement>) => {
    if (selected !== null && !(e.target as Element).closest("[data-step], button")) onSelect(null);
  };
  // Escape clears the selection and stops there: full screen stays open. With none, it goes on to close it.
  const clearOnEscape = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Escape" || selected === null) return;
    e.stopPropagation();
    onSelect(null);
  };

  return (
    <div
      data-uac-origin="the journeys chart"
      data-uac-full={fill ? "" : undefined}
      className={fill ? "flex min-h-0 flex-1 flex-col gap-2" : "flex flex-col gap-2"}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">{header}</div>
        <PanZoomControls pz={pz} />
      </div>
      <div role="presentation" className={fill ? "flex min-h-0 flex-1 flex-col" : undefined} onClick={clearOnEmpty} onKeyDown={clearOnEscape}>
        <PanZoomViewport pz={pz} label={label} fill={fill} lockScroll>
          <JourneyLanes geometry={geometry} bands={bands} folded={folded} onToggleLane={onToggleLane} onReveal={handleRevealLane} />
          <JourneyEdges
            geometry={geometry}
            bands={bands}
            hidden={hidden}
            dimmed={dimmed}
            litEdges={route?.edges ?? linked?.edges ?? (EMPTY as ReadonlySet<number>)}
            faded={route !== null}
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
                lit={(route ?? linked)?.steps.has(n.id) ?? false}
                dim={dimmed.has(n.id)}
                faded={route !== null && !route.steps.has(n.id)}
                openQuestions={openQuestions}
                onBadge={handleBadge}
                onActive={handleActive}
                onSelect={handleSelect}
                onReveal={handleReveal}
              />
            );
          })}
          {/* After the cards, so the run round a shape is not half hidden under its edge. */}
          <JourneyPulses geometry={geometry} bands={bands} hidden={hidden} pulseEdges={route?.depth ?? NO_PULSE} width={width} height={height} />
        </PanZoomViewport>
      </div>
    </div>
  );
}
