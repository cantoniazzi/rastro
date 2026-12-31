import { useEffect, useMemo, useState } from "react";

import { type AssetView, type StopDetail, type TripDetail, errorMessage, fileUrl, loadTrip } from "./api";
import { countryName, formatDuration, formatLocalTime, formatRange, formatShortRange, plural } from "./format";
import type { Picks } from "./usePicks";

interface Props {
  id: number;
  picks: Picks;
  onBack: () => void;
  onMakeCarousel: (name: string, assetIds: number[]) => void;
}

/** Shows one trip, its photos grouped by city in the order they were visited. */
export function TripView({ id, picks, onBack, onMakeCarousel }: Props) {
  const [detail, setDetail] = useState<TripDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pickedOnly, setPickedOnly] = useState(false);
  const [preview, setPreview] = useState<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    loadTrip(id).then(
      (loaded) => !cancelled && setDetail(loaded),
      (failure: unknown) => !cancelled && setError(errorMessage(failure)),
    );
    return () => {
      cancelled = true;
    };
  }, [id]);

  const stops = useMemo(() => {
    if (!detail) return [];
    if (!pickedOnly) return detail.stops;
    return detail.stops
      .map((stop) => ({ ...stop, assets: stop.assets.filter((asset) => picks.has(asset.id)) }))
      .filter((stop) => stop.assets.length > 0);
  }, [detail, pickedOnly, picks]);

  // One flat list so the preview can step across cities.
  const visible = useMemo(() => stops.flatMap((stop) => stop.assets), [stops]);
  const offsets = useMemo(() => {
    const starts: number[] = [];
    let next = 0;
    for (const stop of stops) {
      starts.push(next);
      next += stop.assets.length;
    }
    return starts;
  }, [stops]);
  // Picks in capture order, which is the natural order for a carousel.
  const pickedAssets = useMemo(() => {
    if (!detail) return [];
    const picked = detail.stops.flatMap((stop) => stop.assets).filter((asset) => picks.has(asset.id));
    return picked.sort((a, b) => (a.time ?? "\uffff").localeCompare(b.time ?? "\uffff"));
  }, [detail, picks]);
  const pickedHere = pickedAssets.length;

  useEffect(() => {
    if (preview !== null) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onBack();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [preview, onBack]);

  if (error) {
    return (
      <div className="empty">
        <p className="error-text">{error}</p>
        <button type="button" className="secondary" onClick={onBack}>
          Back to trips
        </button>
      </div>
    );
  }

  if (!detail) return <div className="empty muted">Loading trip…</div>;

  const { trip } = detail;

  return (
    <div className="trip-view">
      <div className="trip-sticky">
        <header className="trip-header" data-tauri-drag-region>
          <button type="button" className="link" onClick={onBack}>
            ‹ Trips
          </button>
          <div className="trip-title" data-tauri-drag-region>
            <h1>{trip.name}</h1>
            <p className="muted">
              {formatRange(trip.start, trip.end)} · {plural(trip.photos, "photo")} · {plural(trip.cities.length, "city", "cities")}
            </p>
          </div>
          <div className="trip-tools">
            <span className="pill">{plural(pickedHere, "pick")}</span>
            {pickedHere > 0 && (
              <button
                type="button"
                className="primary"
                onClick={() => onMakeCarousel(trip.name, pickedAssets.map((asset) => asset.id))}
              >
                Make carousel
              </button>
            )}
            <label className="toggle">
              <input type="checkbox" checked={pickedOnly} onChange={(e) => setPickedOnly(e.target.checked)} />
              Picked only
            </label>
          </div>
        </header>

        <nav className="stop-bar" aria-label="Cities">
          {stops.map((stop, index) => (
            <button
              key={`${stop.city}-${stop.start}-${index}`}
              type="button"
              className="chip"
              onClick={() => document.getElementById(`stop-${index}`)?.scrollIntoView({ behavior: "smooth", block: "start" })}
            >
              {stop.city} <span className="count">{stop.assets.length}</span>
            </button>
          ))}
        </nav>
      </div>

      {stops.length === 0 && <div className="empty muted">No picks in this trip yet. Click the circle on a photo to pick it.</div>}

      {stops.map((stop, index) => (
        <StopSection
          key={`${stop.city}-${stop.start}-${index}`}
          anchor={`stop-${index}`}
          stop={stop}
          picks={picks}
          onPreview={(position) => setPreview((offsets[index] ?? 0) + position)}
        />
      ))}

      {preview !== null && visible[preview] && (
        <Preview
          assets={visible}
          index={preview}
          picks={picks}
          onMove={setPreview}
          onClose={() => setPreview(null)}
        />
      )}
    </div>
  );
}

interface StopProps {
  anchor: string;
  stop: StopDetail;
  picks: Picks;
  onPreview: (position: number) => void;
}

function StopSection({ anchor, stop, picks, onPreview }: StopProps) {
  const ids = stop.assets.map((asset) => asset.id);
  const picked = ids.filter((id) => picks.has(id)).length;
  return (
    <section className="stop" id={anchor}>
      <div className="stop-heading">
        <h2>
          {stop.city}
          {stop.country && <span className="muted"> · {countryName(stop.country)}</span>}
        </h2>
        <span className="muted small">
          {formatShortRange(stop.start, stop.end)} · {plural(stop.assets.length, "item")}
          {picked > 0 && ` · ${plural(picked, "pick")}`}
        </span>
        {picked > 0 && (
          <button type="button" className="link small" onClick={() => picks.set(ids, false)}>
            Clear picks
          </button>
        )}
      </div>
      <div className="photo-grid">
        {stop.assets.map((asset, position) => (
          <Tile
            key={asset.id}
            asset={asset}
            picked={picks.has(asset.id)}
            onToggle={() => picks.toggle(asset.id)}
            onOpen={() => onPreview(position)}
          />
        ))}
      </div>
    </section>
  );
}

interface TileProps {
  asset: AssetView;
  picked: boolean;
  onToggle: () => void;
  onOpen: () => void;
}

function Tile({ asset, picked, onToggle, onOpen }: TileProps) {
  return (
    <div className={picked ? "tile picked" : "tile"}>
      <button
        type="button"
        className="tile-image"
        title={formatLocalTime(asset.time)}
        onClick={(event) => (event.metaKey ? onToggle() : onOpen())}
      >
        {asset.thumbnail ? (
          <img src={fileUrl(asset.thumbnail)} alt="" loading="lazy" decoding="async" />
        ) : (
          <span className="no-preview">No preview</span>
        )}
        {asset.kind === "video" && <span className="badge">▶ {asset.duration ? formatDuration(asset.duration) : ""}</span>}
        {asset.kind === "live" && <span className="badge">LIVE</span>}
      </button>
      <button type="button" className="check" aria-pressed={picked} aria-label={picked ? "Unpick" : "Pick"} onClick={onToggle}>
        ✓
      </button>
    </div>
  );
}

interface PreviewProps {
  assets: AssetView[];
  index: number;
  picks: Picks;
  onMove: (index: number) => void;
  onClose: () => void;
}

function Preview({ assets, index, picks, onMove, onClose }: PreviewProps) {
  const asset = assets[index];

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
      else if (event.key === "ArrowRight") onMove(Math.min(assets.length - 1, index + 1));
      else if (event.key === "ArrowLeft") onMove(Math.max(0, index - 1));
      else if (event.key === " " || event.key.toLowerCase() === "p") {
        event.preventDefault();
        if (asset) picks.toggle(asset.id);
      } else return;
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [asset, assets.length, index, onClose, onMove, picks]);

  if (!asset) return null;
  const picked = picks.has(asset.id);

  return (
    <div className="preview" role="dialog" aria-modal="true" aria-label="Preview" onClick={onClose}>
      <div className="preview-body" onClick={(e) => e.stopPropagation()}>
        {asset.thumbnail ? <img src={fileUrl(asset.thumbnail)} alt="" /> : <div className="no-preview">No preview</div>}
        <div className="preview-bar">
          <span className="muted">
            {formatLocalTime(asset.time)} · {index + 1} of {assets.length}
            {asset.kind === "video" && asset.duration ? ` · video ${formatDuration(asset.duration)}` : ""}
          </span>
          <span className="muted small">← → to move · Space to pick · Esc to close</span>
          <button type="button" className={picked ? "primary" : "secondary"} onClick={() => picks.toggle(asset.id)}>
            {picked ? "Picked ✓" : "Pick"}
          </button>
        </div>
      </div>
    </div>
  );
}
