// An environment's Seeder card: where the PMS seeder answers, the key it
// needs, a test of the connection and the Leftovers panel. Rendered only
// while the Seeder module is on - the Environments dialog decides - so a
// machine that is not offered it never sees any of this.
//
// The key goes in and never comes out, like the default password: the field
// is cleared the moment Set is pressed, and the card only learns whether one
// is saved.

import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { commands, type EnvView, type SeederStatus } from "../../bindings";
import { IconClear, IconConfirm } from "../../lib/actionIcons";
import { envKeys } from "../../lib/environments";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import SeederLeftovers from "./SeederLeftovers";

/** Said when no browser of the person's is signed in to the environment.
 * Rust's own sentence, compared by the card to switch the button off. */
export const SIGN_IN_FIRST = "Sign in to this environment in Auto Test first.";

/** Said while the address field differs from the saved one. */
export const SAVE_FIRST = "Save the environment first.";

/** What the address field shows while empty: the address the app derives
 * from the environment's website address, or a plain sentence without one. */
export function derivedAddress(startUrl: string): string {
  try {
    const url = new URL(startUrl.trim());
    if (url.protocol === "https:" || url.protocol === "http:") return `https://${url.host}/hr/pmsv10/seeder`;
  } catch {
    // no usable address
  }
  return "The site's own PMS path, from the website address";
}

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export default function SeederCard({
  env,
  address,
  onAddress,
}: {
  env: EnvView;
  /** The address as the open form holds it; saved with the form. */
  address: string;
  onAddress: (value: string) => void;
}) {
  const qc = useQueryClient();
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const [status, setStatus] = useState<SeederStatus | null>(null);
  /** The commands read the saved address: a typed one is not tested. */
  const unsaved = address.trim() !== (env.seeder?.pms_address ?? "").trim();
  const [needsSignIn, setNeedsSignIn] = useState(false);

  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setProblem("");
    try {
      await work();
    } catch (e) {
      setProblem(message(e));
    } finally {
      setBusy(false);
    }
  };

  const setSeederKey = () =>
    run(async () => {
      // Out of state before the call, so neither a refusal nor a rejected
      // call leaves it in the field: a key is retyped, never kept.
      const typed = key;
      setKey("");
      const res = await commands.envSetSeederKey(env.id, typed);
      if (res.status === "error") throw new Error(res.error);
      await qc.invalidateQueries({ queryKey: envKeys.list });
    });

  const removeSeederKey = () =>
    run(async () => {
      const res = await commands.envClearSeederKey(env.id);
      if (res.status === "error") throw new Error(res.error);
      await qc.invalidateQueries({ queryKey: envKeys.list });
    });

  const test = () =>
    run(async () => {
      setStatus(null);
      setNeedsSignIn(false);
      const res = await commands.seederTestConnection(env.id);
      if (res.status === "error") {
        if (res.error === SIGN_IN_FIRST) setNeedsSignIn(true);
        else throw new Error(res.error);
        return;
      }
      setNeedsSignIn(false);
      setStatus(res.data);
    });

  return (
    <fieldset className="space-y-2 rounded-md border border-border p-2">
      <legend className="px-1 text-xs font-medium text-muted">Seeder</legend>
      <label className="block space-y-1">
        <span className="text-xs font-medium text-muted">PMS seeder address</span>
        <Input
          aria-label="PMS seeder address"
          className="w-full font-mono text-xs"
          placeholder={derivedAddress(env.start_url)}
          value={address}
          onChange={(e) => onAddress(e.target.value)}
        />
      </label>

      <div className="space-y-1">
        <span className="text-xs font-medium text-muted">PMS seeder key</span>
        <div className="flex flex-wrap items-center gap-2">
          <Input
            type="password"
            autoComplete="off"
            aria-label="PMS seeder key"
            className="min-w-0 flex-1"
            placeholder={env.seeder_has_key ? "A key is saved" : "The key the seeder asks for"}
            value={key}
            onChange={(e) => setKey(e.target.value)}
          />
          <Button size="sm" variant="outline" disabled={busy || key === ""} onClick={setSeederKey}>
            <IconConfirm aria-hidden />
            {env.seeder_has_key ? "Replace" : "Set"}
          </Button>
          {env.seeder_has_key && (
            <Button size="sm" variant="ghost" disabled={busy} onClick={removeSeederKey}>
              <IconClear aria-hidden />
              Remove
            </Button>
          )}
        </div>
        <p className="text-xs text-faint">{env.seeder_has_key ? "A key is saved." : "No key saved."}</p>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="outline" disabled={busy || unsaved} onClick={test}>
          Test connection
        </Button>
        {unsaved && <span className="text-xs text-muted">{SAVE_FIRST}</span>}
        {!unsaved && needsSignIn && <span className="text-xs text-muted">{SIGN_IN_FIRST}</span>}
        {status && (
          <span role="status" className={status.up ? "text-xs text-success" : "text-xs text-danger"}>
            {status.up ? `Up. Name prefix ${status.prefix.trim()}, version ${status.version}.` : status.message}
          </span>
        )}
      </div>
      {problem && (
        <p role="alert" className="text-xs text-danger">
          {problem}
        </p>
      )}

      <SeederLeftovers envId={env.id} disabled={unsaved} />
    </fieldset>
  );
}
