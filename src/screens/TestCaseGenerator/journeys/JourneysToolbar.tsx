// The journeys chart's "Show steps for" filter and its key: one piece, so
// the inline view and full screen offer the same controls.
import type { JourneyGeometry } from "../../../bindings";
import { Select } from "../../../components/ui/select";
import JourneysKey from "./JourneysKey";

type Props = {
  geometry: JourneyGeometry;
  uacs: string[];
  uac: string | null;
  onUac: (u: string | null) => void;
};

export default function JourneysToolbar({ geometry, uacs, uac, onUac }: Props) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
      <Select aria-label="Show steps for" className="w-44" value={uac ?? ""} onChange={(e) => onUac(e.target.value === "" ? null : e.target.value)}>
        <option value="">Every UAC</option>
        {uacs.map((u) => <option key={u} value={u}>{u}</option>)}
      </Select>
      <JourneysKey geometry={geometry} />
    </div>
  );
}
