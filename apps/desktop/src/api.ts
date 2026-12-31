// Typed wrappers around the Tauri commands in src-tauri/src/lib.rs. Keep both sides in sync.

import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";

import type { Recipe } from "./edit";

export interface CityCount {
  city: string;
  country: string;
  photos: number;
}

export interface TripSummary {
  id: number;
  name: string;
  /** `YYYY-MM-DD`, local to where the photos were taken. */
  start: string;
  end: string;
  days: number;
  /** ISO 3166 alpha-2 codes, most photographed first. */
  countries: string[];
  /** GeoNames continent codes (EU, SA, ...), most photographed first. */
  continents: string[];
  photos: number;
  cities: CityCount[];
  cover: string | null;
}

export interface Overview {
  library: string;
  assets: number;
  photos: number;
  videos: number;
  withLocation: number;
  trips: TripSummary[];
}

export interface AssetView {
  id: number;
  kind: "photo" | "video" | "live";
  /** Local wall-clock time, `YYYY-MM-DDTHH:MM:SS`, when known. */
  time: string | null;
  width: number;
  height: number;
  /** Seconds, for videos. */
  duration: number | null;
  thumbnail: string | null;
}

export interface StopDetail {
  city: string;
  country: string;
  start: string;
  end: string;
  assets: AssetView[];
}

export interface TripDetail {
  trip: TripSummary;
  stops: StopDetail[];
}

export interface DiscoverResult {
  named: number;
  trips: number;
}

export interface ImportResult {
  files: number;
  newAssets: number;
  trips: number;
}

export type ImportEvent =
  | { type: "status"; stage: string; message: string }
  | { type: "device"; name: string }
  | { type: "catalog"; selected: number; total: number }
  | { type: "progress"; done: number; total: number }
  | { type: "saving" }
  | { type: "discovering" };

export interface CarouselCard {
  id: number;
  name: string;
  items: number;
  cover: string | null;
}

export interface CarouselItem {
  assetId: number;
  kind: "photo" | "video" | "live";
  time: string | null;
  width: number;
  height: number;
  duration: number | null;
  thumbnail: string | null;
  recipe: Recipe;
}

export interface CarouselDetail {
  id: number;
  name: string;
  items: CarouselItem[];
}

export type ExportEvent =
  | { type: "status"; message: string }
  | { type: "downloading"; done: number; total: number }
  | { type: "rendering"; done: number; total: number };

export interface ExportResult {
  folder: string;
  files: number;
  problems: string[];
}

export const loadOverview = () => invoke<Overview>("overview");

export const loadTrip = (id: number) => invoke<TripDetail>("trip", { id });

export const discover = () => invoke<DiscoverResult>("discover");

export function importIphone(from: string | null, onEvent: (event: ImportEvent) => void) {
  const channel = new Channel<ImportEvent>(onEvent);
  return invoke<ImportResult>("import_iphone", { from, onEvent: channel });
}

export const loadCarousels = () => invoke<CarouselCard[]>("carousels");

export const createCarousel = (name: string, assetIds: number[]) =>
  invoke<number>("create_carousel", { name, assetIds });

export const loadCarousel = (id: number) => invoke<CarouselDetail>("carousel", { id });

export const saveCarousel = (id: number, name: string, items: CarouselItem[]) =>
  invoke<void>("save_carousel", {
    id,
    name,
    items: items.map((item) => ({ assetId: item.assetId, recipe: item.recipe })),
  });

export const deleteCarousel = (id: number) => invoke<void>("delete_carousel", { id });

export function exportCarousel(id: number, onEvent: (event: ExportEvent) => void) {
  const channel = new Channel<ExportEvent>(onEvent);
  return invoke<ExportResult>("export_carousel", { id, onEvent: channel });
}

export const revealExport = (path: string) => invoke<void>("reveal_export", { path });

/** Turns a library file path into a URL the webview may load. */
export const fileUrl = (path: string) => convertFileSrc(path);

/** Commands reject with the message string the Rust side returned. */
export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "Something went wrong.";
}
