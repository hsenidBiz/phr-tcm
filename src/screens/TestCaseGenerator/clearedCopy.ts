import { createContext, useContext } from "react";

/** The stamp of the cleared copy being viewed (a History view), or null for the live workspace. */
export const ClearedCopy = createContext<string | null>(null);

/** A cleared copy's stamp (`YYYYMMDDTHHMMSSZ`, UTC) as a Date: `new Date` cannot read the basic format. */
export function stampDate(stamp: string): Date {
  const m = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z$/.exec(stamp);
  if (!m) return new Date(NaN);
  const [y, mo, d, h, mi, s] = m.slice(1).map(Number);
  return new Date(Date.UTC(y, mo - 1, d, h, mi, s));
}

export function useClearedStamp(): string | null {
  return useContext(ClearedCopy);
}
