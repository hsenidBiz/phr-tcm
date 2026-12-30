// The asks this window made of the new repo, kept by who made them (a screen,
// its folder and environment), so a screen shows only the output of its own
// and stops only its own. Kept for the window, not the screen: one that comes
// back while its ask is still unanswered can still stop it.

import { commands } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";

/** How many ids are kept: a line can arrive just after its answer. */
const KEPT = 20;
/** A stop can reach Rust before the ask it is for: how often, and how many
 * times, it is sent again while the answer is still awaited. */
const AGAIN_MS = 100;
const TRIES = 20;

type Owner = { ids: string[]; pending: Set<string> };
const owners = new Map<string, Owner>();

const of = (key: string) => {
  let owner = owners.get(key);
  if (!owner) owners.set(key, (owner = { ids: [], pending: new Set() }));
  return owner;
};

/** For the tests: a mock that never answers would stay pending into the next. */
export const forgetAsksForTests = () => owners.clear();

/** Makes an ask of `key`'s and runs `command` with its id. */
export async function asked<T>(key: string, command: (ask: string) => Promise<T>): Promise<T> {
  const owner = of(key);
  const ask = crypto.randomUUID();
  owner.ids = [...owner.ids, ask].slice(-KEPT);
  owner.pending.add(ask);
  try {
    return await command(ask);
  } finally {
    owner.pending.delete(ask);
  }
}

export const isOwn = (key: string, ask: string | null) => ask !== null && (owners.get(key)?.ids.includes(ask) ?? false);

export const isLatest = (key: string, ask: string) => {
  const ids = owners.get(key)?.ids;
  return !!ids && ids[ids.length - 1] === ask;
};

/** Stops every ask of `key`'s still awaited, wherever it is. */
export async function stopOwn(key: string): Promise<void> {
  const pending = of(key).pending;
  await Promise.all(
    [...pending].map(async (ask) => {
      for (let tries = 0; tries < TRIES && pending.has(ask); tries++) {
        if (await unwrapStr(commands.pwStopAsk(ask))) return;
        await new Promise((r) => setTimeout(r, AGAIN_MS));
      }
    }),
  );
}
