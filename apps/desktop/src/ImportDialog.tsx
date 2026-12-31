import { useState } from "react";

import { type ImportEvent, type ImportResult, errorMessage, importIphone } from "./api";
import { formatCount, plural } from "./format";

type Phase =
  | { kind: "idle" }
  | { kind: "running"; message: string; done: number; total: number }
  | { kind: "done"; result: ImportResult }
  | { kind: "failed"; message: string };

interface Props {
  onClose: () => void;
  onImported: () => void;
}

export function ImportDialog({ onClose, onImported }: Props) {
  const [from, setFrom] = useState("2025-01-01");
  const [phase, setPhase] = useState<Phase>({ kind: "idle" });
  const running = phase.kind === "running";

  const update = (event: ImportEvent) => {
    setPhase((current) => {
      const base = current.kind === "running" ? current : { kind: "running" as const, message: "", done: 0, total: 0 };
      switch (event.type) {
        case "status":
          return { ...base, message: event.message };
        case "device":
          return { ...base, message: `Connected to ${event.name}. Reading the photo list…` };
        case "catalog":
          return {
            ...base,
            message: `Found ${formatCount(event.selected)} of ${formatCount(event.total)} items. Reading details…`,
            total: event.selected,
          };
        case "progress":
          return { ...base, message: "Reading dates, places and previews…", done: event.done, total: event.total };
        case "saving":
          return { ...base, message: "Saving to your library…" };
        case "discovering":
          return { ...base, message: "Finding trips…" };
      }
    });
  };

  const start = async () => {
    setPhase({ kind: "running", message: "Looking for your iPhone…", done: 0, total: 0 });
    try {
      const result = await importIphone(from || null, update);
      setPhase({ kind: "done", result });
      onImported();
    } catch (error) {
      setPhase({ kind: "failed", message: errorMessage(error) });
    }
  };

  const percent = running && phase.total > 0 ? Math.min(100, (phase.done / phase.total) * 100) : null;

  return (
    <div className="backdrop" role="presentation" onClick={running ? undefined : onClose}>
      <div className="dialog" role="dialog" aria-modal="true" aria-labelledby="import-title" onClick={(e) => e.stopPropagation()}>
        <h2 id="import-title">Import from iPhone</h2>

        {phase.kind === "idle" && (
          <>
            <p className="muted">
              Connect your iPhone with a cable, unlock it and tap <em>Trust</em> if it asks. RASTRO
              reads previews and details only. Nothing on the phone is changed or deleted.
            </p>
            <label className="field">
              <span>Photos taken since</span>
              <input type="date" value={from} onChange={(e) => setFrom(e.target.value)} />
            </label>
            <div className="actions">
              <button type="button" className="secondary" onClick={onClose}>
                Cancel
              </button>
              <button type="button" className="primary" onClick={start}>
                Start import
              </button>
            </div>
          </>
        )}

        {phase.kind === "running" && (
          <>
            <p aria-live="polite">{phase.message}</p>
            <div className="progress" aria-hidden={percent === null}>
              <div
                className={percent === null ? "bar indeterminate" : "bar"}
                style={percent === null ? undefined : { width: `${percent}%` }}
              />
            </div>
            {phase.total > 0 && (
              <p className="muted small">
                {formatCount(phase.done)} of {formatCount(phase.total)}
              </p>
            )}
            <p className="muted small">Keep the phone unlocked and connected until this finishes.</p>
          </>
        )}

        {phase.kind === "done" && (
          <>
            <p>
              Imported {plural(phase.result.files, "file")} ({plural(phase.result.newAssets, "new item")}) and
              found {plural(phase.result.trips, "trip")}.
            </p>
            <div className="actions">
              <button type="button" className="primary" onClick={onClose}>
                Done
              </button>
            </div>
          </>
        )}

        {phase.kind === "failed" && (
          <>
            <p className="error-text">{phase.message}</p>
            <div className="actions">
              <button type="button" className="secondary" onClick={onClose}>
                Close
              </button>
              <button type="button" className="primary" onClick={start}>
                Try again
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
