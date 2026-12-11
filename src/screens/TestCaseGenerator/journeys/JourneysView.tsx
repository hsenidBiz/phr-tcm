// The journeys diagram on the Analysis tab: drawn natively from the layout
// Rust returns, or, when the layout fails its checks, the picture as before
// with the reason and the checks' own sentences.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button } from "../../../components/ui/button";
import { IconFullScreen } from "../../../lib/actionIcons";
import Chart from "../Chart";
import { useJourneys, useQuestions } from "../queries";
import JourneyCanvas from "./JourneyCanvas";
import { openQuestionNumbers, uacOptions, type Badge } from "./journeyModel";
import JourneysFullScreen from "./JourneysFullScreen";
import JourneysToolbar from "./JourneysToolbar";

type Props = { org: string; feature: string; svgPath: string | null; label: string; onBadge: (b: Badge) => void };

export default function JourneysView({ org, feature, svgPath, label, onBadge }: Props) {
  const journeys = useJourneys(org, feature, true);
  // The key is shared with the answers panel: do not re-read its page under it.
  const questions = useQuestions(org, { kind: "workspace", feature }, { refetchOnMount: false });
  const [foldedAll, setFolded] = useState<ReadonlySet<number>>(new Set());
  const [uac, setUac] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [full, setFull] = useState(false);
  const opener = useRef<HTMLButtonElement>(null);

  const geometry = journeys.data?.geometry ?? null;
  const lanes = geometry?.lanes.length ?? 0;
  const folded = useMemo(() => new Set([...foldedAll].filter((i) => i < lanes)), [foldedAll, lanes]);
  const toggle = useCallback(
    (i: number) => setFolded((f) => {
      const next = new Set(f);
      if (!next.delete(i)) next.add(i);
      return next;
    }),
    [],
  );
  const openQuestions = useMemo(() => openQuestionNumbers(questions.data), [questions.data]);
  const uacs = useMemo(() => (geometry ? uacOptions(geometry.nodes) : []), [geometry]);
  // A read that goes bad ends full screen for good: a later valid layout must not reopen it.
  const usable = geometry !== null && !journeys.isError;
  useEffect(() => { if (!usable) setFull(false); }, [usable]);
  const picture = svgPath ? <Chart org={org} feature={feature} path={svgPath} label={label} /> : null;

  if (journeys.isError) {
    return (
      <div className="space-y-2">
        <p className="text-sm text-danger">{journeys.error.message}</p>
        {picture}
      </div>
    );
  }
  if (!journeys.data) return null;
  if (!geometry) {
    return (
      <div className="space-y-2">
        {journeys.data.reason && <p className="text-sm text-muted">{journeys.data.reason}</p>}
        {journeys.data.problems.length > 0 && (
          <ul aria-label="Journeys layout checks" className="list-disc space-y-0.5 pl-5 text-sm text-muted">
            {journeys.data.problems.map((p, i) => <li key={`${i}-${p}`}>{p}</li>)}
          </ul>
        )}
        {picture}
      </div>
    );
  }

  const header = (
    <div className="flex flex-wrap items-center gap-2">
      <JourneysToolbar geometry={geometry} uacs={uacs} uac={uac} onUac={setUac} />
      <Button ref={opener} size="sm" variant="ghost" onClick={() => setFull(true)}>
        <IconFullScreen aria-hidden />
        Full screen
      </Button>
    </div>
  );

  return (
    <div className="space-y-2">
      {geometry.subtitle && <p className="text-sm text-muted">{geometry.subtitle}</p>}
      <JourneyCanvas
        geometry={geometry}
        label={label}
        folded={folded}
        onToggleLane={toggle}
        uac={uac}
        openQuestions={openQuestions}
        onBadge={onBadge}
        selected={selected}
        onSelect={setSelected}
        header={header}
      />
      {full && usable && (
        <JourneysFullScreen
          geometry={geometry}
          label={label}
          folded={folded}
          onToggleLane={toggle}
          uac={uac}
          uacs={uacs}
          onUac={setUac}
          openQuestions={openQuestions}
          onBadge={onBadge}
          selected={selected}
          onSelect={setSelected}
          onClose={() => { setFull(false); opener.current?.focus(); }}
        />
      )}
    </div>
  );
}
