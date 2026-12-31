import { describe, expect, it } from "vitest";

import type { TripSummary } from "./api";
import {
  countryName,
  formatDuration,
  formatLocalTime,
  formatRange,
  matchesPlace,
  matchesYear,
  placeFilters,
  tripYears,
} from "./format";

function trip(overrides: Partial<TripSummary>): TripSummary {
  return {
    id: 1,
    name: "Trip",
    start: "2026-07-10",
    end: "2026-07-21",
    days: 12,
    countries: [],
    continents: [],
    photos: 10,
    cities: [],
    cover: null,
    ...overrides,
  };
}

describe("formatRange", () => {
  it("collapses shared months and years", () => {
    expect(formatRange("2026-07-10", "2026-07-21")).toBe("Jul 10 – 21, 2026");
    expect(formatRange("2026-07-10", "2026-07-10")).toBe("Jul 10, 2026");
  });

  it("keeps both years when a trip crosses New Year", () => {
    expect(formatRange("2025-10-20", "2026-01-21")).toBe("Oct 20, 2025 – Jan 21, 2026");
  });
});

describe("formatLocalTime", () => {
  it("prints the wall-clock time where the photo was taken", () => {
    expect(formatLocalTime("2025-01-01T00:48:07")).toBe("Jan 1, 12:48 AM");
  });

  it("handles missing or broken times", () => {
    expect(formatLocalTime(null)).toBe("Unknown time");
    expect(formatLocalTime("not a time")).toBe("Unknown time");
  });
});

describe("formatDuration", () => {
  it("formats minutes and hours", () => {
    expect(formatDuration(42.4)).toBe("0:42");
    expect(formatDuration(725)).toBe("12:05");
    expect(formatDuration(3729)).toBe("1:02:09");
  });
});

describe("countryName", () => {
  it("names countries from ISO codes", () => {
    expect(countryName("AR")).toBe("Argentina");
    expect(countryName("not a code")).toBe("not a code");
  });
});

describe("filters", () => {
  const europe = trip({ id: 1, continents: ["EU"], countries: ["IT", "DE"], photos: 300 });
  const argentina = trip({ id: 2, continents: ["SA"], countries: ["AR", "UY"], photos: 150 });
  const bariloche = trip({ id: 3, continents: ["SA"], countries: ["AR"], photos: 50 });

  it("lists continents before countries, biggest first", () => {
    const options = placeFilters([europe, argentina, bariloche]);
    expect(options.map((option) => [option.label, option.photos])).toEqual([
      ["Europe", 300],
      ["South America", 200],
      ["Germany", 300],
      ["Italy", 300],
      ["Argentina", 200],
      ["Uruguay", 150],
    ]);
  });

  it("matches trips by place and year", () => {
    expect(matchesPlace(argentina, { kind: "country", code: "AR" })).toBe(true);
    expect(matchesPlace(europe, { kind: "country", code: "AR" })).toBe(false);
    expect(matchesPlace(europe, { kind: "continent", code: "EU" })).toBe(true);
    expect(matchesPlace(europe, null)).toBe(true);

    const newYear = trip({ start: "2025-12-20", end: "2026-01-05" });
    expect(tripYears(newYear)).toEqual([2025, 2026]);
    expect(matchesYear(newYear, 2025)).toBe(true);
    expect(matchesYear(newYear, 2024)).toBe(false);
    expect(matchesYear(newYear, null)).toBe(true);
  });
});
