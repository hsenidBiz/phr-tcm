// What the Playwright tab shows for the new repo: Overview, the Runner,
// Coverage and Sync, as the current repo's sections are in ./index. Accounts
// are the current repo's only.

import { useState } from "react";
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
  onNewRun: (going: boolean) => void;
  onLasting: (going: boolean) => void;
}) {
  const [tab, setTabState] = useState<NewTab>(lastTab);
  const setTab = (t: NewTab) => {
    lastTab = t;
    setTabState(t);
  };
  return (
    <SubTabs
      label="Playwright sections"
      tabs={TABS}
      shown={tab}
      onShow={setTab}
      panels={{
        overview: <NewOverview key={clone} clone={clone} env={env} shown={tab === "overview"} />,
        // One Runner per folder and environment: nothing carries over.
        runner: <Runner key={JSON.stringify([clone, env])} kind="New" clone={clone} env={env} locked={locked} onBusy={onBusy} onNewRun={onNewRun} onLasting={onLasting} />,
        coverage: <Coverage key={clone} clone={clone} env={env} shown={tab === "coverage"} org={org} project={project} />,
        sync: (
          <div className="space-y-3">
            <ExportEnvironment newRepo />
            <NewSync key={clone} clone={clone} org={org} project={project} />
          </div>
        ),
      }}
    />
  );
}
