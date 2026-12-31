import { useState } from "react";

import { type ExportEvent, type ExportResult, errorMessage, exportCarousel, revealExport } from "./api";
import { formatCount, plural } from "./format";

type Phase =
  | { kind: "idle" }
  | { kind: "running"; message: string; done: number; total: number }
  | { kind: "done"; result: ExportResult }
  | { kind: "failed"; message: string };

interface Props {
  id: number;
  name: string;
  count: number;
  /** Saves pending edits so the export sees them. */
  beforeExport: () => Promise<void>;
  onClose: () => void;
}

export function ExportDialog({ id, name, count, beforeExport, onClose }: Props) {
  const [phase, setPhase] = useState<Phase>({ kind: "idle" });
  const [revealError, setRevealError] = useState<string | null>(null);
  const running = phase.kind === "running";

  const update = (event: ExportEvent) => {
    setPhase((current) => {
      const base = current.kind === "running" ? current : { kind: "running" as const, message: "", done: 0, total: 0 };
      switch (event.type) {
        case "status":
          return { ...base, message: event.message };
        case "downloading":
          return { ...base, message: "Copying originals from your iPhone…", done: event.done, total: event.total };
        case "rendering":
          return { ...base, message: "Rendering posts…", done: event.done, total: event.total };
      }
    });
  };

  const start = async () => {
    setPhase({ kind: "running", message: "Getting ready…", done: 0, total: 0 });
    try {
      await beforeExport();
      const result = await exportCarousel(id, update);
      setPhase({ kind: "done", result });
    } catch (error) {
      setPhase({ kind: "failed", message: errorMessage(error) });
    }
  };

  const reveal = (folder: string) => {
    setRevealError(null);
    revealExport(folder).catch((error: unknown) => setRevealError(errorMessage(error)));
  };

  const percent = running && phase.total > 0 ? Math.min(100, (phase.done / phase.total) * 100) : null;

  return (
    <div className="backdrop" role="presentation" onClick={running ? undefined : onClose}>
      <div className="dialog" role="dialog" aria-modal="true" aria-labelledby="export-title" onClick={(e) => e.stopPropagation()}>
        <h2 id="export-title">Export “{name}”</h2>

        {phase.kind === "idle" && (
          <>
            <p className="muted">
              Saves {plural(count, "item")} as 1080 × 1350 JPEGs, numbered in carousel order, with no location or
              camera data inside. Videos are copied as they are.
            </p>
            <p className="muted">
              Originals that aren't on this Mac yet are copied from your iPhone first, so keep it connected and
              unlocked. Nothing on the phone changes.
            </p>
            <div className="actions">
              <button type="button" className="secondary" onClick={onClose}>
                Cancel
              </button>
              <button type="button" className="primary" onClick={start}>
                Export
              </button>
            </div>
          </>
        )}

        {phase.kind === "running" && (
          <>
            <p aria-live="polite">{phase.message}</p>
            <div className="progress">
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
          </>
        )}

        {phase.kind === "done" && (
          <>
            <p>Saved {plural(phase.result.files, "file")}.</p>
            {phase.result.problems.length > 0 && (
              <ul className="problems">
                {phase.result.problems.map((problem, index) => (
                  <li key={index}>{problem}</li>
                ))}
              </ul>
            )}
            <p className="muted small">
              To post: in Finder, select the files and choose Share › AirDrop to send them to your iPhone, then pick them
              in order in Instagram.
            </p>
            {revealError && <p className="error-text small">{revealError}</p>}
            <div className="actions">
              <button type="button" className="secondary" onClick={onClose}>
                Done
              </button>
              <button type="button" className="primary" onClick={() => reveal(phase.result.folder)}>
                Show in Finder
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
