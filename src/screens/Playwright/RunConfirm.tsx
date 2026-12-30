// The new repo's question before a run that needs a yes: where it runs, how
// many tests, and what that does to the environment.

import { useId } from "react";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { IconCancel, IconRun } from "../../lib/actionIcons";
import { plural } from "../../lib/plural";

export default function RunConfirm({
  env,
  count,
  shared,
  debug,
  onRun,
  onCancel,
}: {
  env: string;
  count: number;
  /** Other people use the environment's data. */
  shared: boolean;
  debug: boolean;
  onRun: () => void;
  onCancel: () => void;
}) {
  const title = useId();
  return (
    <Modal onClose={onCancel} labelledBy={title} className="w-[30rem] max-w-full space-y-3 p-4">
      <h2 id={title} className="text-base font-semibold text-text">{`Run in ${env}?`}</h2>
      <p className="text-sm text-text">{`This runs ${plural(count, "test")} in ${env}.`}</p>
      <p className="text-sm text-text">
        It signs in to the environment's test accounts, which may end other people's sessions on them, and it can create and
        remove data there.
      </p>
      {shared && <p className="text-sm text-warning">{`Other people use ${env} too.`}</p>}
      {debug && <p className="text-sm text-text">Debug pauses at the start of every test.</p>}
      <div className="flex flex-wrap justify-end gap-2">
        <Button size="sm" variant="outline" onClick={onCancel}>
          <IconCancel aria-hidden />
          Cancel
        </Button>
        <Button size="sm" onClick={onRun}>
          <IconRun aria-hidden />
          {`Run in ${env}`}
        </Button>
      </div>
    </Modal>
  );
}
