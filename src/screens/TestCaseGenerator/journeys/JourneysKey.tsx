// The journeys chart's key, shown at the right of its top bar. It lists only
// what the chart on screen actually uses: the kinds present, and the chips
// (UAC, open question, in the product today) only when some step carries one.
import type { JourneyGeometry, JourneyKind } from "../../../bindings";
import { cn } from "../../../lib/cn";
import { JOURNEY_KINDS } from "./journeyKinds";
import { badgesOf } from "./journeyModel";

function Swatch({ kind }: { kind: JourneyKind }) {
  const style = JOURNEY_KINDS[kind];
  const Glyph = style.Icon;
  if (style.shape === "diamond") {
    return (
      <svg aria-hidden viewBox="0 0 16 16" className={cn("size-4 shrink-0", style.fill, style.edge)}>
        <polygon points="8,1 15,8 8,15 1,8" stroke="currentColor" strokeWidth={1.25} strokeLinejoin="round" />
      </svg>
    );
  }
  return (
    <span
      aria-hidden
      className={cn(
        "inline-flex h-3.5 w-5 shrink-0 items-center justify-center border",
        style.shape === "pill" ? "rounded-full" : "rounded-sm",
        style.tone,
      )}
    >
      {Glyph && <Glyph aria-hidden className={cn("size-2.5", style.ink)} />}
    </span>
  );
}

const chip = "rounded-full px-1.5 text-[10px] font-semibold leading-4";

export default function JourneysKey({ geometry }: { geometry: JourneyGeometry }) {
  const present = new Set(geometry.nodes.map((n) => n.kind));
  const kinds = (Object.keys(JOURNEY_KINDS) as JourneyKind[]).filter((k) => present.has(k));
  const badges = geometry.nodes.flatMap(badgesOf);
  const hasUac = badges.some((b) => b.kind === "uac");
  const hasQuestion = badges.some((b) => b.kind === "question");
  const hasExisting = geometry.nodes.some((n) => n.existing !== null);
  return (
    <ul aria-label="Key" className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted">
      {kinds.map((k) => (
        <li key={k} className="flex items-center gap-1.5">
          <Swatch kind={k} />
          {JOURNEY_KINDS[k].word}
        </li>
      ))}
      {hasUac && (
        <li className="flex items-center gap-1.5">
          <span aria-hidden className={cn(chip, "bg-accent text-on-accent")}><span className="label-trim">UAC</span></span>
          UAC that states the step
        </li>
      )}
      {hasQuestion && (
        <li className="flex items-center gap-1.5">
          <span aria-hidden className={cn(chip, "bg-warning text-on-status")}><span className="label-trim">Q</span></span>
          Question about this step
        </li>
      )}
      {hasExisting && (
        <li className="flex items-center gap-1.5">
          <span aria-hidden className={cn(chip, "bg-muted text-on-status")}><span className="label-trim">Existing</span></span>
          In the product today
        </li>
      )}
    </ul>
  );
}
