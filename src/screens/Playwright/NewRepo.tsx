// What the Playwright tab shows for the new repo: Overview, the Runner,
// Coverage and Sync, as the current repo's sections are in ./index. Accounts
// are the current repo's only.

import { useCallback, useRef, useState } from "react";
import Coverage from "./Coverage";
import ExportEnvironment from "./ExportEnvironment";
import NewSync from "./NewSync";
import NewOverview from "./NewOverview";
import { SubTabs, type TabSpec } from "./parts";
import Runner from "./Runner";

export type NewTab = "overview" | "runner" | "coverage" | "sync";

const TABS: TabSpec<NewTab>[] = [
  { id: "overview", label: "Overview" },
  { id: "runner", label: "Runner" },
  { id: "coverage", label: "Coverage" },
  { id: "sync", label: "Sync" },
];

/** The section last chosen, kept for the session. */
let lastTab: NewTab = "overview";

/** For the tests: the section the next screen opens on. */
export function openNewTabForTests(tab: NewTab) {
  lastTab = tab;
}

export default function NewRepo({
  clone,
  env,
  org,
  project,
  locked,
  onBusy,
  onPreparing,
  onNewRun,
  onLasting,
}: {
  clone: string;
  /** Empty until one is chosen. */
  env: string;
  org: string;
  project: string;
  /** The repo or environment is being changed. */
  locked: boolean;
  onBusy: (busy: boolean) => void;
  /** Sync is writing into the folder. */
  onPreparing?: (preparing: boolean) => void;
  onNewRun: (going: boolean) => void;
  onLasting: (going: boolean) => void;
}) {
  const [tab, setTabState] = useState<NewTab>(lastTab);
  const setTab = (t: NewTab) => {
    lastTab = t;
    setTabState(t);
  };
  // The Runner and Sync each say when they are busy; either one is enough.
  const going = useRef({ runner: false, sync: false });
  const report = useCallback(
    (who: "runner" | "sync", busy: boolean) => {
      going.current[who] = busy;
      onBusy(going.current.runner || going.current.sync);
    },
    [onBusy],
  );
  const onRunner = useCallback((busy: boolean) => report("runner", busy), [report]);
  const onSync = useCallback(
    (busy: boolean) => {
      report("sync", busy);
      onPreparing?.(busy);
    },
    [report, onPreparing],
  );
  return (
    <SubTabs
      label="Playwright sections"
      tabs={TABS}
      shown={tab}
      onShow={setTab}
      panels={{
        overview: <NewOverview key={clone} clone={clone} env={env} shown={tab === "overview"} />,
        // One Runner per folder and environment: nothing carries over.
        runner: <Runner key={JSON.stringify([clone, env])} kind="New" clone={clone} env={env} locked={locked} onBusy={onRunner} onNewRun={onNewRun} onLasting={onLasting} />,
        coverage: <Coverage key={clone} clone={clone} env={env} shown={tab === "coverage"} org={org} project={project} />,
        sync: (
          <div className="space-y-3">
            <ExportEnvironment newRepo />
            <NewSync key={JSON.stringify([clone, org, project])} clone={clone} org={org} project={project} onBusy={onSync} />
          </div>
        ),
      }}
    />
  );
}
