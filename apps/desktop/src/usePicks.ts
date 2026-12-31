// Photos the user picked for posting. Asset ids are stable across imports and rediscovery, so
// picks survive both. They live in the webview's storage for now; carousels move them into the
// catalog.

import { useCallback, useEffect, useState } from "react";

const STORAGE_KEY = "rastro.picks.v1";

function read(): Set<number> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    const ids: unknown = raw ? JSON.parse(raw) : [];
    return new Set(Array.isArray(ids) ? ids.filter((id): id is number => Number.isInteger(id)) : []);
  } catch {
    return new Set();
  }
}

export interface Picks {
  has: (id: number) => boolean;
  toggle: (id: number) => void;
  set: (ids: number[], picked: boolean) => void;
  count: number;
  ids: ReadonlySet<number>;
}

export function usePicks(): Picks {
  const [ids, setIds] = useState<Set<number>>(read);

  useEffect(() => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify([...ids]));
  }, [ids]);

  const toggle = useCallback((id: number) => {
    setIds((current) => {
      const next = new Set(current);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  }, []);

  const set = useCallback((changed: number[], picked: boolean) => {
    setIds((current) => {
      const next = new Set(current);
      for (const id of changed) {
        if (picked) next.add(id);
        else next.delete(id);
      }
      return next;
    });
  }, []);

  const has = useCallback((id: number) => ids.has(id), [ids]);

  return { has, toggle, set, count: ids.size, ids };
}
