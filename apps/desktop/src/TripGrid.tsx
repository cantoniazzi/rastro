import { type TripSummary, fileUrl } from "./api";
import { countryName, formatRange, plural } from "./format";

interface Props {
  trips: TripSummary[];
  onOpen: (id: number) => void;
}

export function TripGrid({ trips, onOpen }: Props) {
  return (
    <div className="trip-grid">
      {trips.map((trip) => (
        <button key={trip.id} type="button" className="trip-card" onClick={() => onOpen(trip.id)}>
          <div className="cover">
            {trip.cover ? <img src={fileUrl(trip.cover)} alt="" loading="lazy" decoding="async" /> : <div className="cover-empty" />}
          </div>
          <div className="trip-card-body">
            <h3>{trip.name}</h3>
            <p className="muted">{formatRange(trip.start, trip.end)}</p>
            <p className="muted small">
              {plural(trip.photos, "photo")} · {plural(trip.days, "day")}
              {trip.countries.length > 1 && ` · ${trip.countries.map(countryName).join(", ")}`}
            </p>
            <p className="cities small">{topCities(trip)}</p>
          </div>
        </button>
      ))}
    </div>
  );
}

function topCities(trip: TripSummary): string {
  const shown = trip.cities.slice(0, 5).map((city) => city.city);
  const rest = trip.cities.length - shown.length;
  return rest > 0 ? `${shown.join(" · ")} +${rest}` : shown.join(" · ");
}
