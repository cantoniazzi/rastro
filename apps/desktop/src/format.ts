// Pure helpers for labels, dates and trip filters. No React here, so they are easy to test.

import type { TripSummary } from "./api";

const LOCALE = "en";

const regionNames = new Intl.DisplayNames([LOCALE], { type: "region" });

const CONTINENTS: Record<string, string> = {
  AF: "Africa",
  AN: "Antarctica",
  AS: "Asia",
  EU: "Europe",
  NA: "North America",
  OC: "Oceania",
  SA: "South America",
};

export function countryName(code: string): string {
  try {
    return regionNames.of(code) ?? code;
  } catch {
    return code;
  }
}

export const continentName = (code: string) => CONTINENTS[code] ?? code;

const numberFormat = new Intl.NumberFormat(LOCALE);

export const formatCount = (value: number) => numberFormat.format(value);

export function plural(count: number, one: string, many = `${one}s`) {
  return `${formatCount(count)} ${count === 1 ? one : many}`;
}

/** ICU puts thin and narrow spaces in dates; engines differ, so use plain ones everywhere. */
const plainSpaces = (text: string) => text.replace(/[\u2009\u202f\u00a0]/g, " ");

/** Dates from the core are calendar days with no zone, so read and print them as UTC. */
function day(date: string): Date {
  return new Date(`${date}T00:00:00Z`);
}

const dayMonth = new Intl.DateTimeFormat(LOCALE, { month: "short", day: "numeric", timeZone: "UTC" });
const dayMonthYear = new Intl.DateTimeFormat(LOCALE, {
  month: "short",
  day: "numeric",
  year: "numeric",
  timeZone: "UTC",
});

/** "Jul 10 – 21, 2026", "Oct 20, 2025 – Jan 21, 2026", or "Jul 10, 2026" for one day. */
export function formatRange(start: string, end: string): string {
  return plainSpaces(dayMonthYear.formatRange(day(start), day(end)));
}

/** Like {@link formatRange} but leaves out the year, for stops inside a trip. */
export function formatShortRange(start: string, end: string): string {
  return plainSpaces(dayMonth.formatRange(day(start), day(end)));
}

const clock = new Intl.DateTimeFormat(LOCALE, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
  timeZone: "UTC",
});

/** Formats a local wall-clock time from the catalog without shifting it to this Mac's zone. */
export function formatLocalTime(time: string | null): string {
  if (!time) return "Unknown time";
  const parsed = new Date(`${time}Z`);
  return Number.isNaN(parsed.getTime()) ? "Unknown time" : plainSpaces(clock.format(parsed));
}

/** "0:42", "12:05", "1:02:09". */
export function formatDuration(seconds: number): string {
  const total = Math.max(0, Math.round(seconds));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const secs = String(total % 60).padStart(2, "0");
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, "0")}:${secs}` : `${minutes}:${secs}`;
}

export function tripYears(trip: TripSummary): number[] {
  const first = Number(trip.start.slice(0, 4));
  const last = Number(trip.end.slice(0, 4));
  const years = [];
  for (let year = first; year <= last; year += 1) years.push(year);
  return years;
}

export type PlaceFilter = { kind: "continent" | "country"; code: string };

export interface FilterOption {
  key: string;
  label: string;
  filter: PlaceFilter;
  photos: number;
}

export const filterKey = (filter: PlaceFilter) => `${filter.kind}:${filter.code}`;

/**
 * Builds quick filters from the trips themselves: every continent, then every country, each
 * with the number of photos it would show, biggest first.
 */
export function placeFilters(trips: TripSummary[]): FilterOption[] {
  const totals = new Map<string, FilterOption>();
  const add = (filter: PlaceFilter, label: string, photos: number) => {
    const key = filterKey(filter);
    const option = totals.get(key) ?? { key, label, filter, photos: 0 };
    option.photos += photos;
    totals.set(key, option);
  };
  for (const trip of trips) {
    for (const code of trip.continents) add({ kind: "continent", code }, continentName(code), trip.photos);
    for (const code of trip.countries) add({ kind: "country", code }, countryName(code), trip.photos);
  }
  const options = [...totals.values()];
  const rank = (option: FilterOption) => (option.filter.kind === "continent" ? 0 : 1);
  return options.sort((a, b) => rank(a) - rank(b) || b.photos - a.photos || a.label.localeCompare(b.label));
}

export function matchesPlace(trip: TripSummary, filter: PlaceFilter | null): boolean {
  if (!filter) return true;
  const codes = filter.kind === "continent" ? trip.continents : trip.countries;
  return codes.includes(filter.code);
}

export function matchesYear(trip: TripSummary, year: number | null): boolean {
  return year === null || tripYears(trip).includes(year);
}
