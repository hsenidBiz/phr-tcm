// Prepare: writes the hand-over file of each case into the new repo, then has
// the states read again, whether it worked or not.

import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { commands, type PrepareResult } from "../../bindings";
import { useFieldRefs } from "../../hooks/useFieldRefs";
import { unwrapStr } from "../../lib/ipc";
import { NEW_CASES_KEY, NEW_SYNC_KEY } from "./newSyncRules";

export function usePrepare(clone: string, org: string, project: string) {
  const qc = useQueryClient();
  const { prefs, fields } = useFieldRefs(org, project);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [result, setResult] = useState<PrepareResult | null>(null);

  /** True when the files were written. The cards of an earlier Prepare stay
   * until a later one writes. */
  const prepare = async (caseIds: number[]) => {
    setBusy(true);
    setError("");
    try {
      setResult(
        await unwrapStr(
          commands.pwNewPrepare(clone, org, project, caseIds, prefs.moduleRef ?? null, prefs.preconditionsRef ?? null),
        ),
      );
      return true;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      // A refusal may be for a case that changed since it was read here.
      void qc.invalidateQueries({ queryKey: [NEW_CASES_KEY] });
      return false;
    } finally {
      setBusy(false);
      void qc.invalidateQueries({ queryKey: [NEW_SYNC_KEY] });
    }
  };

  /** Another folder: what was said and written is not about it. */
  const reset = () => {
    setError("");
    setResult(null);
  };

  /** `waiting`: the field preferences the files are written with are not in yet. */
  return { prepare, reset, busy, waiting: fields.isLoading, error, result };
}
