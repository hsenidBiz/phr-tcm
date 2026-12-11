// The journeys chart's "Show steps for" filter and its legend: one piece, so
// the inline view and full screen offer the same controls.
import type { JourneyGeometry } from "../../../bindings";
import { Select } from "../../../components/ui/select";
import { JOURNEY_KINDS } from "./journeyKinds";

type Props = {
  geometry: JourneyGeometry;
  uacs: string[];
  uac: string | null;
  onUac: (u: string | null) => void;
};

export default function JourneysToolbar({ geometry, uacs, uac, onUac }: Props) {
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
      <Select aria-label="Show steps for" className="w-44" value={uac ?? ""} onChange={(e) => onUac(e.target.value === "" ? null : e.target.value)}>
        <option value="">Every UAC</option>
        {uacs.map((u) => <option key={u} value={u}>{u}</option>)}
      </Select>
      <Legend geometry={geometry} />
    </div>
  );
}

function Legend({ geometry }: { geometry: JourneyGeometry }) {
  const present = new Set(geometry.nodes.map((n) => n.kind));
  const kinds = (Object.keys(JOURNEY_KINDS) as (keyof typeof JOURNEY_KINDS)[]).filter((k) => present.has(k));
  return (
    <ul aria-label="Legend" className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted">
      {kinds.map((k) => {
        const Glyph = JOURNEY_KINDS[k].Icon;
        return (
          <li key={k} className="flex items-center gap-1.5">
            <Glyph aria-hidden className="size-3.5" />
            {JOURNEY_KINDS[k].word}
          </li>
        );
      })}
    </ul>
  );
}
