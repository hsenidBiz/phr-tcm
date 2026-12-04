// The Database Access card's local choices: which database the app's own
// database tools use, and whether they may write.
//
// None of it is secret. Each database's login lives in Windows Credential
// Manager, owned by Rust; the webview names a database by its id and never
// holds a password or a connection string. The one exception is a string an
// older version saved here, which `migrateLegacyDbConnection` moves into
// Rust once and then deletes.

import { commands } from "../bindings";
import { BRIDGE_SWITCH_KEYS, envKeyFor, envScopedKey, subscribeActiveEnv } from "./activeEnv";
import { logUi } from "./uiLog";

/** What older versions kept: the settings for registering a separate
 * database server, and before that a whole connection string. Nothing
 * writes it any more - it is read once, to move a connection string into
 * Rust, and then removed. */
const LEGACY_KEY = "tcm-v2-db-mcp";

/** The id of the database the tools use - absent when none is chosen. */
const SELECTED_KEY = "tcm-v2-db-selected";

/** The create/update/delete switch, the active environment's own (each
 * environment keeps its own - activeEnv.ts). "1" only when it is on, and
 * absent otherwise - so a fresh profile, a cleared one and a new
 * environment all read off, which is the only default a switch like this
 * may have. */
const writesKey = (): string => envScopedKey(BRIDGE_SWITCH_KEYS.dbWrites);

const listeners = new Set<() => void>();

function notify(): void {
  for (const l of listeners) l();
}

/** Subscription so App can re-push the bridge context the moment the
 * database or the write switch changes, instead of the change waiting for
 * the next org/project change. The same pattern the disabled tool set
 * uses. A switch of environment changes whose write switch it is. */
export function subscribeDbSettings(cb: () => void): () => void {
  listeners.add(cb);
  const offEnv = subscribeActiveEnv(cb);
  return () => {
    listeners.delete(cb);
    offEnv();
  };
}

function readBlob(): Record<string, unknown> | null {
  try {
    const raw = localStorage.getItem(LEGACY_KEY);
    if (!raw) return null;
    const parsed: unknown = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? (parsed as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}

/** A connection string an older version stored, not yet moved into Rust. */
function legacyConnectionString(blob: Record<string, unknown> | null): string {
  const cs = blob?.connection_string;
  return typeof cs === "string" ? cs.trim() : "";
}

/** The local half of "Forget login settings": the choice of database, and whatever an
 * older version left under the legacy key. The saved logins are Rust's,
 * wiped by `forgetDbCredentials`. */
export function forgetDbConfig(): void {
  try {
    localStorage.removeItem(LEGACY_KEY);
    localStorage.removeItem(SELECTED_KEY);
  } catch {
    // nothing to do
  }
  notify();
}

/** After one of the person's own databases is removed: a choice that named
 * it names nothing now, so it goes - no database chosen - rather than
 * pointing the tools at an id this build no longer knows. */
export function forgetRemovedDb(id: string): void {
  if (loadSelectedDb() === id) saveSelectedDb("");
}

/** After one database's saved login is removed: the write switch goes off in
 * EVERY environment that uses that database (`envs`: id and database id),
 * active or not, so a login saved later starts read-only wherever it is
 * used. The chosen database is the active environment's, so that one is
 * covered even when the environment list is not to hand. Other databases'
 * switches are left alone, and the choice itself stays (the database does). */
export function forgetWritesForDatabase(id: string, envs: { id: string; db_id: string }[]): void {
  try {
    for (const e of envs) {
      if (e.db_id === id) localStorage.removeItem(envKeyFor(BRIDGE_SWITCH_KEYS.dbWrites, e.id));
    }
  } catch {
    // storage unavailable -> nothing was stored to remove either
  }
  if (loadSelectedDb() === id) saveDbWrites(false);
  else notify();
}

/** Whether the create/update/delete switch is on in any environment. */
export function dbWritesAnywhere(): boolean {
  const base = BRIDGE_SWITCH_KEYS.dbWrites;
  try {
    return Object.keys(localStorage).some(
      (k) => (k === base || k.startsWith(`${base}:`)) && localStorage.getItem(k) === "1",
    );
  } catch {
    return false;
  }
}

export function loadSelectedDb(): string {
  try {
    return localStorage.getItem(SELECTED_KEY) ?? "";
  } catch {
    return "";
  }
}

export function saveSelectedDb(id: string): void {
  try {
    if (id) localStorage.setItem(SELECTED_KEY, id);
    else localStorage.removeItem(SELECTED_KEY);
  } catch {
    // storage unavailable -> the choice lasts for this session only
  }
  notify();
}

/** The database the tools use, or "" when none is chosen. A primitive, so
 * `useSyncExternalStore` is happy to re-read it. */
export function selectedDbSnapshot(): string {
  return loadSelectedDb();
}

/** Whether the assistant may create, update and delete on the chosen
 * database. Off unless it was explicitly switched on. */
export function loadDbWrites(): boolean {
  try {
    return localStorage.getItem(writesKey()) === "1";
  } catch {
    return false;
  }
}

export function saveDbWrites(on: boolean): void {
  try {
    if (on) localStorage.setItem(writesKey(), "1");
    else localStorage.removeItem(writesKey());
  } catch {
    // storage unavailable -> the choice lasts for this session only
  }
  notify();
}

export function dbWritesSnapshot(): boolean {
  return loadDbWrites();
}

/** The write switch off in EVERY environment - what "Forget login settings" leaves:
 * the logins it wipes are every database's, and a switch left on anywhere
 * would hand a login saved later a decision nobody made about it. */
export function forgetDbWritesEverywhere(): void {
  const base = BRIDGE_SWITCH_KEYS.dbWrites;
  try {
    for (const key of Object.keys(localStorage)) {
      if (key === base || key.startsWith(`${base}:`)) localStorage.removeItem(key);
    }
  } catch {
    // storage unavailable -> nothing was stored to remove either
  }
  notify();
}

let migrating: Promise<void> | null = null;

/** Moves a connection string an older version kept in the webview into
 * Rust, once. Rust answers the database it is - a shipped one, or "own" -
 * and that becomes the selection.
 *
 * Only a SUCCESSFUL import removes the string: Rust's import overwrites the
 * saved "own" login, so a leftover that could run again would one day
 * replace a login saved after it. A failed one leaves everything as it was
 * for the next start to retry. Concurrent callers share one run. */
export function migrateLegacyDbConnection(): Promise<void> {
  migrating ??= runMigration().finally(() => {
    migrating = null;
  });
  return migrating;
}

/** Whether the current selection is a database this build knows, and so
 * a choice the person made. Unsure (the list could not be read) counts as
 * yes: keeping a pick is recoverable, overwriting one is not. */
async function keepsCurrentSelection(): Promise<boolean> {
  const current = loadSelectedDb();
  if (!current) return false;
  try {
    const known = await commands.dbDatabases();
    return known.some((d) => d.id === current);
  } catch {
    return true;
  }
}

/** The legacy key goes once nothing in it is still waiting to move. */
function dropLegacyBlob(): void {
  try {
    localStorage.removeItem(LEGACY_KEY);
  } catch {
    // storage unavailable -> nothing was stored to remove either
  }
}

async function runMigration(): Promise<void> {
  const cs = legacyConnectionString(readBlob());
  if (!cs) {
    // Only an old version's server settings, if anything: nothing reads
    // them now, so they do not stay behind.
    dropLegacyBlob();
    return;
  }
  let id: string;
  try {
    const res = await commands.importLegacyDbConnection(cs);
    if (res.status === "error") {
      // Rust's sentences name keys and stores, never the string's values.
      logUi(`database login: could not move the saved connection: ${res.error}`);
      return;
    }
    id = res.data;
  } catch {
    logUi("database login: could not move the saved connection");
    return;
  }
  // A retry lands on a later start, and the person may have picked a
  // database while the string waited - their pick wins. Only an empty
  // selection, or one naming a database this build does not know, takes
  // the imported one.
  if (!(await keepsCurrentSelection())) saveSelectedDb(id);
  // The string has moved, and nothing else under the key is read any more.
  dropLegacyBlob();
  notify();
}
