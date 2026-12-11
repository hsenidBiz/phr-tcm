import { createContext, useContext } from "react";

/** The stamp of the cleared copy being viewed (a History view), or null for the live workspace. */
export const ClearedCopy = createContext<string | null>(null);

export function useClearedStamp(): string | null {
  return useContext(ClearedCopy);
}
