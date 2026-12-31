import { useCallback, useEffect, useRef, useState } from "react";

import { type CarouselItem, deleteCarousel, errorMessage, fileUrl, loadCarousel, saveCarousel } from "./api";
import {
  type Crop,
  type Look,
  MAX_CAROUSEL_ITEMS,
  PRESETS,
  hasColorChanges,
  lookOf,
  panCrop,
  sameLook,
  svgMatrix,
  zoomCrop,
  zoomOf,
} from "./edit";
import { ExportDialog } from "./ExportDialog";
import { formatDuration, formatLocalTime, plural } from "./format";

interface Props {
  id: number;
  onChanged: () => void;
  onDeleted: () => void;
}

const SAVE_DELAY_MS = 400;

/** One carousel: the filmstrip, the crop and color studio, and export. */
export function CarouselView({ id, onChanged, onDeleted }: Props) {
  const [name, setName] = useState("");
  const [items, setItems] = useState<CarouselItem[] | null>(null);
  const [selected, setSelected] = useState(0);
  const [aspects, setAspects] = useState<Record<number, number>>({});
  const [error, setError] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [deleteArmed, setDeleteArmed] = useState(false);
  const dragFrom = useRef<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    loadCarousel(id).then(
      (carousel) => {
        if (cancelled) return;
        setName(carousel.name);
        setItems(carousel.items);
      },
      (failure: unknown) => !cancelled && setError(errorMessage(failure)),
    );
    return () => {
      cancelled = true;
    };
  }, [id]);

  // Edits save shortly after they stop, and right away before an export or when leaving.
  const pending = useRef<{ name: string; items: CarouselItem[] } | null>(null);
  const timer = useRef<number | null>(null);
  const flush = useCallback(async () => {
    if (timer.current !== null) {
      window.clearTimeout(timer.current);
      timer.current = null;
    }
    const next = pending.current;
    pending.current = null;
    if (!next) return;
    try {
      await saveCarousel(id, next.name.trim() || "Carousel", next.items);
      onChanged();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  }, [id, onChanged]);

  useEffect(
    () => () => {
      void flush();
    },
    [flush],
  );

  const commit = (nextName: string, nextItems: CarouselItem[]) => {
    setName(nextName);
    setItems(nextItems);
    pending.current = { name: nextName, items: nextItems };
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void flush(), SAVE_DELAY_MS);
  };

  const onAspect = useCallback((assetId: number, aspect: number) => {
    if (!Number.isFinite(aspect) || aspect <= 0) return;
    setAspects((current) => (current[assetId] === aspect ? current : { ...current, [assetId]: aspect }));
  }, []);

  if (error && !items) return <div className="empty error-text">{error}</div>;
  if (!items) return <div className="empty muted">Loading carousel…</div>;

  const index = Math.min(selected, Math.max(0, items.length - 1));
  const current = items[index];
  const aspect = current ? (aspects[current.assetId] ?? current.width / Math.max(1, current.height)) : 1;
  const isVideo = current?.kind === "video";

  const updateCurrent = (change: Partial<CarouselItem["recipe"]>) => {
    if (!current) return;
    const next = items.map((item, i) => (i === index ? { ...item, recipe: { ...item.recipe, ...change } } : item));
    commit(name, next);
  };

  const setLook = (look: Look) => updateCurrent(look);
  const setCrop = (crop: Crop | null) => updateCurrent({ crop });

  const applyLookToAll = () => {
    if (!current) return;
    const look = lookOf(current.recipe);
    commit(
      name,
      items.map((item) => ({ ...item, recipe: { ...item.recipe, ...look } })),
    );
  };

  const move = (from: number, to: number) => {
    if (to < 0 || to >= items.length || from === to) return;
    const next = [...items];
    const [moved] = next.splice(from, 1);
    if (!moved) return;
    next.splice(to, 0, moved);
    commit(name, next);
    setSelected(to);
  };

  const remove = (at: number) => {
    const next = items.filter((_, i) => i !== at);
    commit(name, next);
    setSelected(Math.max(0, Math.min(at, next.length - 1)));
  };

  const destroy = async () => {
    if (!deleteArmed) {
      setDeleteArmed(true);
      return;
    }
    pending.current = null;
    try {
      await deleteCarousel(id);
      onDeleted();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  const look = current ? lookOf(current.recipe) : null;

  return (
    <div className="carousel-view">
      <LookFilters items={items} />

      <header className="carousel-header" data-tauri-drag-region>
        <input
          className="title-input"
          value={name}
          aria-label="Carousel name"
          onChange={(e) => commit(e.target.value, items)}
        />
        <span className="muted">{plural(items.length, "item")}</span>
        {items.length > MAX_CAROUSEL_ITEMS && (
          <span className="warning small">Instagram takes up to {MAX_CAROUSEL_ITEMS} per post</span>
        )}
        <div className="header-actions">
          <button type="button" className={deleteArmed ? "danger" : "secondary"} onClick={destroy} onBlur={() => setDeleteArmed(false)}>
            {deleteArmed ? "Click again to delete" : "Delete"}
          </button>
          <button type="button" className="primary" disabled={items.length === 0} onClick={() => setExporting(true)}>
            Export
          </button>
        </div>
      </header>

      {error && (
        <div className="banner" role="alert">
          <span>{error}</span>
          <button type="button" className="link" onClick={() => setError(null)}>
            Dismiss
          </button>
        </div>
      )}

      {items.length === 0 ? (
        <div className="empty muted">This carousel is empty. Pick photos in a trip and make a new one.</div>
      ) : (
        current &&
        look && (
          <div className="studio">
            <div className="stage">
              <CropFrame item={current} aspect={aspect} editable={!isVideo} onAspect={onAspect} onCrop={setCrop} />
              {!isVideo ? (
                <div className="crop-tools">
                  <label className="slider">
                    <span>Zoom</span>
                    <input
                      type="range"
                      min={1}
                      max={3}
                      step={0.01}
                      value={zoomOf(current.recipe.crop, aspect)}
                      onChange={(e) => setCrop(zoomCrop(current.recipe.crop, aspect, Number(e.target.value)))}
                    />
                  </label>
                  <button type="button" className="link small" disabled={!current.recipe.crop} onClick={() => setCrop(null)}>
                    Reset crop
                  </button>
                  <span className="muted small">Drag the photo to reframe it.</span>
                </div>
              ) : (
                <p className="muted small">Videos are exported as they are; Instagram crops them when you post.</p>
              )}
            </div>

            <aside className="adjust">
              <p className="muted small">
                {index + 1} of {items.length} · {formatLocalTime(current.time)}
                {current.duration ? ` · ${formatDuration(current.duration)}` : ""}
              </p>
              <h4>Look</h4>
              <div className="presets">
                {PRESETS.map((preset) => (
                  <button
                    key={preset.name}
                    type="button"
                    className={sameLook(look, preset.look) ? "chip active" : "chip"}
                    disabled={isVideo}
                    onClick={() => setLook(preset.look)}
                  >
                    {preset.name}
                  </button>
                ))}
              </div>
              {(
                [
                  ["exposure", "Exposure"],
                  ["contrast", "Contrast"],
                  ["saturation", "Saturation"],
                  ["warmth", "Warmth"],
                ] as const
              ).map(([key, label]) => (
                <label key={key} className="slider" onDoubleClick={() => setLook({ ...look, [key]: 0 })}>
                  <span>
                    {label} <span className="muted">{look[key] > 0 ? "+" : ""}{Math.round(look[key] * 100)}</span>
                  </span>
                  <input
                    type="range"
                    min={-1}
                    max={1}
                    step={0.01}
                    value={look[key]}
                    disabled={isVideo}
                    onChange={(e) => setLook({ ...look, [key]: Number(e.target.value) })}
                  />
                </label>
              ))}
              <p className="muted tiny">Double-click a slider to reset it.</p>
              <button type="button" className="secondary" disabled={isVideo} onClick={applyLookToAll}>
                Use this look on every photo
              </button>
              <div className="item-actions">
                <button type="button" className="secondary" disabled={index === 0} onClick={() => move(index, index - 1)}>
                  ← Move
                </button>
                <button
                  type="button"
                  className="secondary"
                  disabled={index === items.length - 1}
                  onClick={() => move(index, index + 1)}
                >
                  Move →
                </button>
                <button type="button" className="secondary" onClick={() => remove(index)}>
                  Remove
                </button>
              </div>
            </aside>
          </div>
        )
      )}

      <div className="filmstrip" role="listbox" aria-label="Carousel order">
        {items.map((item, i) => (
          <button
            key={item.assetId}
            type="button"
            role="option"
            aria-selected={i === index}
            className={i === index ? "frame-tile selected" : "frame-tile"}
            draggable
            onClick={() => setSelected(i)}
            onDragStart={() => {
              dragFrom.current = i;
            }}
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault();
              if (dragFrom.current !== null) move(dragFrom.current, i);
              dragFrom.current = null;
            }}
          >
            <CropPreview item={item} onAspect={onAspect} />
            <span className="order">{i + 1}</span>
            {item.kind === "video" && <span className="badge">▶</span>}
          </button>
        ))}
      </div>

      {exporting && (
        <ExportDialog
          id={id}
          name={name}
          count={items.length}
          beforeExport={flush}
          onClose={() => setExporting(false)}
        />
      )}
    </div>
  );
}

/** One SVG filter per edited item, referenced by the previews as `url(#look-<asset id>)`. */
function LookFilters({ items }: { items: CarouselItem[] }) {
  return (
    <svg className="filters" aria-hidden="true" focusable="false">
      <defs>
        {items
          .filter((item) => hasColorChanges(item.recipe))
          .map((item) => (
            <filter key={item.assetId} id={`look-${item.assetId}`} colorInterpolationFilters="sRGB">
              <feColorMatrix type="matrix" values={svgMatrix(item.recipe)} />
            </filter>
          ))}
      </defs>
    </svg>
  );
}

interface PreviewProps {
  item: CarouselItem;
  onAspect: (assetId: number, aspect: number) => void;
}

/** The photo as it will be exported: cropped to 4:5 with its look applied. */
function CropPreview({ item, onAspect }: PreviewProps) {
  if (!item.thumbnail) return <span className="no-preview">No preview</span>;
  const crop = item.recipe.crop;
  const filter = hasColorChanges(item.recipe) ? `url(#look-${item.assetId})` : undefined;
  const style = crop
    ? {
        position: "absolute" as const,
        width: `${100 / crop.width}%`,
        height: `${100 / crop.height}%`,
        left: `${(-crop.x / crop.width) * 100}%`,
        top: `${(-crop.y / crop.height) * 100}%`,
        filter,
      }
    : { width: "100%", height: "100%", objectFit: "cover" as const, filter };
  return (
    <img
      src={fileUrl(item.thumbnail)}
      alt=""
      draggable={false}
      style={style}
      onLoad={(e) => onAspect(item.assetId, e.currentTarget.naturalWidth / e.currentTarget.naturalHeight)}
    />
  );
}

interface FrameProps {
  item: CarouselItem;
  aspect: number;
  editable: boolean;
  onAspect: (assetId: number, aspect: number) => void;
  onCrop: (crop: Crop) => void;
}

/** The big 4:5 frame. Dragging pans the crop. */
function CropFrame({ item, aspect, editable, onAspect, onCrop }: FrameProps) {
  const drag = useRef<{ x: number; y: number; crop: Crop | null; width: number; height: number } | null>(null);

  return (
    <div
      className={editable ? "crop-frame editable" : "crop-frame"}
      onPointerDown={(e) => {
        if (!editable) return;
        const rect = e.currentTarget.getBoundingClientRect();
        drag.current = { x: e.clientX, y: e.clientY, crop: item.recipe.crop, width: rect.width, height: rect.height };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        const start = drag.current;
        if (!start) return;
        const base = start.crop ?? panCrop(null, aspect, 0, 0);
        // Moving the photo right shows more of its left side.
        const dx = (-(e.clientX - start.x) / start.width) * base.width;
        const dy = (-(e.clientY - start.y) / start.height) * base.height;
        onCrop(panCrop(base, aspect, dx, dy));
      }}
      onPointerUp={() => {
        drag.current = null;
      }}
      onPointerCancel={() => {
        drag.current = null;
      }}
    >
      <CropPreview item={item} onAspect={onAspect} />
      <div className="thirds" aria-hidden="true" />
    </div>
  );
}
