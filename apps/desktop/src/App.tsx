import { useCallback, useEffect, useMemo, useState } from "react";

import {
  type CarouselCard,
  type Overview,
  createCarousel,
  discover,
  errorMessage,
  fileUrl,
  loadCarousels,
  loadOverview,
} from "./api";
import { CarouselView } from "./CarouselView";
import {
  type PlaceFilter,
  filterKey,
  formatCount,
  matchesPlace,
  matchesYear,
  placeFilters,
  plural,
  tripYears,
} from "./format";
import { ImportDialog } from "./ImportDialog";
import { TripGrid } from "./TripGrid";
import { TripView } from "./TripView";
import { usePicks } from "./usePicks";

/** Trips smaller than this are usually a day out, not something to post about. */
const SHORT_TRIP_PHOTOS = 10;

type View = { kind: "trips" } | { kind: "trip"; id: number } | { kind: "carousel"; id: number };

export function App() {
  const [overview, setOverview] = useState<Overview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [view, setView] = useState<View>({ kind: "trips" });
  const [carousels, setCarousels] = useState<CarouselCard[]>([]);
  const [place, setPlace] = useState<PlaceFilter | null>(null);
  const [year, setYear] = useState<number | null>(null);
  const [showShort, setShowShort] = useState(false);
  const [importing, setImporting] = useState(false);
  const [busy, setBusy] = useState(false);
  const picks = usePicks(overview?.library ?? null);

  const refresh = useCallback(() => {
    loadOverview().then(setOverview, (failure: unknown) => setError(errorMessage(failure)));
  }, []);

  const refreshCarousels = useCallback(() => {
    loadCarousels().then(setCarousels, (failure: unknown) => setError(errorMessage(failure)));
  }, []);

  useEffect(refresh, [refresh]);
  useEffect(refreshCarousels, [refreshCarousels]);

  const makeCarousel = useCallback(
    async (name: string, assetIds: number[]) => {
      try {
        const id = await createCarousel(name, assetIds);
        refreshCarousels();
        setView({ kind: "carousel", id });
      } catch (failure) {
        setError(errorMessage(failure));
      }
    },
    [refreshCarousels],
  );

  const rediscover = async () => {
    setBusy(true);
    try {
      await discover();
      setView({ kind: "trips" });
      refresh();
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setBusy(false);
    }
  };

  const trips = useMemo(() => overview?.trips ?? [], [overview]);
  const years = useMemo(() => [...new Set(trips.flatMap(tripYears))].sort(), [trips]);
  const places = useMemo(() => placeFilters(trips.filter((trip) => trip.photos >= SHORT_TRIP_PHOTOS)), [trips]);
  const filtered = trips
    .filter((trip) => matchesPlace(trip, place) && matchesYear(trip, year))
    .filter((trip) => showShort || trip.photos >= SHORT_TRIP_PHOTOS)
    .reverse();
  const hiddenShort = trips.filter((trip) => matchesPlace(trip, place) && matchesYear(trip, year) && trip.photos < SHORT_TRIP_PHOTOS).length;
  const showTrips = useCallback(() => setView({ kind: "trips" }), []);
  const carouselDeleted = useCallback(() => {
    refreshCarousels();
    setView({ kind: "trips" });
  }, [refreshCarousels]);

  return (
    <div className="app">
      <aside className="sidebar" data-tauri-drag-region>
        <div className="brand" data-tauri-drag-region>
          RASTRO
        </div>

        <button type="button" className="primary wide" onClick={() => setImporting(true)}>
          Import from iPhone
        </button>

        {overview && overview.assets > 0 && (
          <dl className="stats">
            <div>
              <dt>Photos</dt>
              <dd>{formatCount(overview.photos)}</dd>
            </div>
            <div>
              <dt>Videos</dt>
              <dd>{formatCount(overview.videos)}</dd>
            </div>
            <div>
              <dt>Trips</dt>
              <dd>{formatCount(trips.length)}</dd>
            </div>
            <div>
              <dt>Picks</dt>
              <dd>{formatCount(picks.count)}</dd>
            </div>
          </dl>
        )}

        {years.length > 1 && (
          <div className="filter-group">
            <h4>Year</h4>
            <div className="chips">
              <Chip active={year === null && view.kind === "trips"} onClick={() => { setYear(null); setView({ kind: "trips" }); }}>
                All
              </Chip>
              {years.map((value) => (
                <Chip
                  key={value}
                  active={year === value}
                  onClick={() => {
                    setYear(year === value ? null : value);
                    setView({ kind: "trips" });
                  }}
                >
                  {value}
                </Chip>
              ))}
            </div>
          </div>
        )}

        {places.length > 0 && (
          <div className="filter-group">
            <h4>Places</h4>
            <div className="chips">
              <Chip active={place === null && view.kind === "trips"} onClick={() => { setPlace(null); setView({ kind: "trips" }); }}>
                Everywhere
              </Chip>
              {places.map((option) => (
                <Chip
                  key={option.key}
                  active={place !== null && filterKey(place) === option.key}
                  onClick={() => {
                    setPlace(place && filterKey(place) === option.key ? null : option.filter);
                    setView({ kind: "trips" });
                  }}
                >
                  {option.label}
                </Chip>
              ))}
            </div>
          </div>
        )}

        <div className="filter-group">
          <h4>Carousels</h4>
          {carousels.length === 0 ? (
            <p className="muted small">Pick photos in a trip, then make a carousel from them.</p>
          ) : (
            <ul className="carousel-list">
              {carousels.map((carousel) => (
                <li key={carousel.id}>
                  <button
                    type="button"
                    className={view.kind === "carousel" && view.id === carousel.id ? "carousel-link active" : "carousel-link"}
                    onClick={() => setView({ kind: "carousel", id: carousel.id })}
                  >
                    {carousel.cover ? <img src={fileUrl(carousel.cover)} alt="" /> : <span className="cover-dot" />}
                    <span className="carousel-name">{carousel.name}</span>
                    <span className="muted small">{carousel.items}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>

        <div className="sidebar-footer">
          <button type="button" className="link small" disabled={busy} onClick={rediscover}>
            {busy ? "Finding trips…" : "Find trips again"}
          </button>
          {overview && <p className="muted tiny" title={overview.library}>Library: {overview.library}</p>}
        </div>
      </aside>

      <main className="content">
        {error && (
          <div className="banner" role="alert">
            <span>{error}</span>
            <button type="button" className="link" onClick={() => setError(null)}>
              Dismiss
            </button>
          </div>
        )}

        {view.kind === "carousel" ? (
          <CarouselView key={view.id} id={view.id} onChanged={refreshCarousels} onDeleted={carouselDeleted} />
        ) : view.kind === "trip" ? (
          <TripView key={view.id} id={view.id} picks={picks} onBack={showTrips} onMakeCarousel={makeCarousel} />
        ) : (
          <>
            <header className="page-header" data-tauri-drag-region>
              <h1 data-tauri-drag-region>Trips</h1>
              {overview && trips.length > 0 && (
                <p className="muted" data-tauri-drag-region>
                  {plural(filtered.length, "trip")}
                  {hiddenShort > 0 && !showShort && (
                    <>
                      {" · "}
                      <button type="button" className="link" onClick={() => setShowShort(true)}>
                        show {plural(hiddenShort, "short trip")}
                      </button>
                    </>
                  )}
                  {showShort && (
                    <>
                      {" · "}
                      <button type="button" className="link" onClick={() => setShowShort(false)}>
                        hide short trips
                      </button>
                    </>
                  )}
                </p>
              )}
            </header>

            {!overview && !error && <div className="empty muted">Opening your library…</div>}

            {overview && overview.assets === 0 && (
              <div className="empty">
                <h2>Your library is empty</h2>
                <p className="muted">Connect your iPhone, unlock it and import. Trips show up here when it's done.</p>
                <button type="button" className="primary" onClick={() => setImporting(true)}>
                  Import from iPhone
                </button>
              </div>
            )}

            {overview && overview.assets > 0 && trips.length === 0 && (
              <div className="empty">
                <h2>No trips yet</h2>
                <p className="muted">
                  {plural(overview.withLocation, "item")} have a location. Find trips to group them by place and date.
                </p>
                <button type="button" className="primary" disabled={busy} onClick={rediscover}>
                  Find trips
                </button>
              </div>
            )}

            {filtered.length > 0 && <TripGrid trips={filtered} onOpen={(id) => setView({ kind: "trip", id })} />}

            {overview && trips.length > 0 && filtered.length === 0 && (
              <div className="empty muted">No trips match these filters.</div>
            )}
          </>
        )}
      </main>

      {importing && (
        <ImportDialog
          onClose={() => setImporting(false)}
          onImported={() => {
            setView({ kind: "trips" });
            refresh();
          }}
        />
      )}
    </div>
  );
}

interface ChipProps {
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}

function Chip({ active, onClick, children }: ChipProps) {
  return (
    <button type="button" className={active ? "chip active" : "chip"} aria-pressed={active} onClick={onClick}>
      {children}
    </button>
  );
}
