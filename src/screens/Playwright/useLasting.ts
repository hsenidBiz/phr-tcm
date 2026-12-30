import { useEffect, useState } from "react";

/** True once `on` has stayed true for `ms`; false as soon as it is not. */
export function useLasting(on: boolean, ms: number): boolean {
  const [long, setLong] = useState(false);
  useEffect(() => {
    if (!on) return;
    const t = setTimeout(() => setLong(true), ms);
    return () => {
      clearTimeout(t);
      setLong(false);
    };
  }, [on, ms]);
  return on && long;
}
