// Photos the user picked for posting, per library. Asset ids are stable across imports and
// rediscovery, so picks survive both, but they only mean something in their own library.
// They live in the webview's storage, which every library shares, hence the key per library.

import { useCallback, useEffect, useMemo, useState } from "react";

const STORAGE_KEY = "rastro.picks.v2";
/** Before picks were kept per library, they all belonged to the default one. */
const LEGACY_KEY = "rastro.picks.v1";
const DEFAULT_LIBRARY = "~/Pictures/RASTRO";

type PicksByLibrary = Record<string, number[]>;

const ids = (value: unknown): number[] =>
  Array.isArray(value) ? value.filter((id): id is number => Number.isInteger(id)) : [];

export function parsePicks(stored: string | null, legacy: string | null): PicksByLibrary {
  try {
    if (stored) {
      const parsed: unknown = JSON.parse(stored);
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        return Object.fromEntries(Object.entries(parsed).map(([library, value]) => [library, ids(value)]));
      }
    }
    if (legacy) return { [DEFAULT_LIBRARY]: ids(JSON.parse(legacy)) };
  } catch {
    // Unreadable storage starts over rather than breaking the app.
  }
  return {};
}

function read(): PicksByLibrary {
  try {
    return parsePicks(localStorage.getItem(STORAGE_KEY), localStorage.getItem(LEGACY_KEY));
  } catch {
    return {};
  }
}

export interface Picks {
  has: (id: number) => boolean;
  toggle: (id: number) => void;
  set: (ids: number[], picked: boolean) => void;
  count: number;
  ids: ReadonlySet<number>;
}

/** `library` is the overview's library path; until it's known there are no picks. */
export function usePicks(library: string | null): Picks {
  const [all, setAll] = useState<PicksByLibrary>(read);

  useEffect(() => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(all));
  }, [all]);

  const current = useMemo(() => new Set(library ? (all[library] ?? []) : []), [all, library]);

  const update = useCallback(
    (change: (picked: Set<number>) => void) => {
      if (!library) return;
      setAll((previous) => {
        const next = new Set(previous[library] ?? []);
        change(next);
        return { ...previous, [library]: [...next] };
      });
    },
    [library],
  );

  const toggle = useCallback(
    (id: number) =>
      update((picked) => {
        if (!picked.delete(id)) picked.add(id);
      }),
    [update],
  );

  const set = useCallback(
    (changed: number[], picked: boolean) =>
      update((selection) => {
        for (const id of changed) {
          if (picked) selection.add(id);
          else selection.delete(id);
        }
      }),
    [update],
  );

  const has = useCallback((id: number) => current.has(id), [current]);

  return { has, toggle, set, count: current.size, ids: current };
}
