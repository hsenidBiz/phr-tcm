// The journeys canvas opened over the whole window. The fold, filter and
// question state are the inline view's own, passed in; a badge pressed here
// closes the screen first so the panel it points at is the one in view.
import { useId } from "react";
import type { JourneyGeometry } from "../../../bindings";
import { Button } from "../../../components/ui/button";
import { Modal } from "../../../components/ui/modal";
import { IconExitFullScreen } from "../../../lib/actionIcons";
import JourneyCanvas from "./JourneyCanvas";
import type { Badge } from "./journeyModel";
import JourneysToolbar from "./JourneysToolbar";

type Props = {
  geometry: JourneyGeometry;
  label: string;
  folded: ReadonlySet<number>;
  onToggleLane: (i: number) => void;
  uac: string | null;
  uacs: string[];
  onUac: (u: string | null) => void;
  openQuestions: ReadonlySet<number>;
  onBadge: (b: Badge) => void;
  selected: string | null;
  onSelect: (id: string | null) => void;
  onClose: () => void;
};

export default function JourneysFullScreen({ geometry, label, folded, onToggleLane, uac, uacs, onUac, openQuestions, onBadge, selected, onSelect, onClose }: Props) {
  const titleId = useId();
  return (
    <Modal onClose={onClose} labelledBy={titleId} className="flex h-full w-full flex-col gap-2 p-3">
      <div className="flex items-center justify-between gap-2">
        <h2 id={titleId} className="min-w-0 truncate text-base font-semibold text-text">
          {label}
        </h2>
        <JourneysToolbar geometry={geometry} uacs={uacs} uac={uac} onUac={onUac} />
        <Button size="sm" variant="ghost" onClick={onClose}>
          <IconExitFullScreen aria-hidden />
          Exit full screen
        </Button>
      </div>
      <JourneyCanvas
        fill
        geometry={geometry}
        label={`${label} full screen`}
        folded={folded}
        onToggleLane={onToggleLane}
        uac={uac}
        openQuestions={openQuestions}
        selected={selected}
        onSelect={onSelect}
        onBadge={(b) => {
          onClose();
          onBadge(b);
        }}
      />
    </Modal>
  );
}
