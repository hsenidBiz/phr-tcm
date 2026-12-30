// What the Playwright tab shows for the new repo. The Runner, for now: its
// Overview and Coverage views go beside it, as the current repo's sections do
// in ./index. Accounts and Sync are the current repo's only.

import Runner from "./Runner";

export default function NewRepo({
  clone,
  env,
  locked,
  onBusy,
  onNewRun,
  onLasting,
}: {
  clone: string;
  /** Empty until one is chosen. */
  env: string;
  /** The repo or environment is being changed. */
  locked: boolean;
  onBusy: (busy: boolean) => void;
  onNewRun: (going: boolean) => void;
  onLasting: (going: boolean) => void;
}) {
  return (
    <div className="min-h-0 min-w-0 flex-1 overflow-y-auto pb-6">
      {/* One Runner per folder and environment: nothing carries over. */}
      <Runner key={JSON.stringify([clone, env])} kind="New" clone={clone} env={env} locked={locked} onBusy={onBusy} onNewRun={onNewRun} onLasting={onLasting} />
    </div>
  );
}
