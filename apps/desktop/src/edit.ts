// Edit recipes on the UI side: the live preview and the crop tool.
//
// colorMatrix mirrors Recipe::color_matrix in crates/rastro-core/src/edit.rs. The export
// applies that matrix to sRGB-encoded values with Core Image, and the preview applies the
// same numbers with an SVG feColorMatrix in the sRGB space, so what you see is what you get.
// Both sides test the same vector; change them together.

/** Part of the upright image to keep, as fractions of its size from the top-left corner. */
export interface Crop {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Sliders run from -1 to 1; 0 leaves the photo as it is. */
export interface Look {
  exposure: number;
  contrast: number;
  saturation: number;
  warmth: number;
}

export interface Recipe extends Look {
  /** null keeps the largest centered 4:5 crop. */
  crop: Crop | null;
}

/** Instagram's portrait post: 1080 × 1350. */
export const POST_ASPECT = 4 / 5;
/** Instagram's limit for one carousel. */
export const MAX_CAROUSEL_ITEMS = 20;

export const NEUTRAL_LOOK: Look = { exposure: 0, contrast: 0, saturation: 0, warmth: 0 };

export const PRESETS: { name: string; look: Look }[] = [
  { name: "Original", look: NEUTRAL_LOOK },
  { name: "Vivid", look: { exposure: 0.1, contrast: 0.3, saturation: 0.3, warmth: 0.05 } },
  { name: "Warm", look: { exposure: 0.05, contrast: 0.1, saturation: 0.1, warmth: 0.6 } },
  { name: "Cool", look: { exposure: 0, contrast: 0.15, saturation: -0.05, warmth: -0.5 } },
  { name: "Matte", look: { exposure: 0.15, contrast: -0.35, saturation: -0.2, warmth: 0.15 } },
  { name: "Mono", look: { exposure: 0.05, contrast: 0.25, saturation: -1, warmth: 0 } },
];

const LUMA = [0.2126, 0.7152, 0.0722] as const;
const GAMMA = 2.2;
const CONTRAST_RANGE = 0.5;
const WARMTH_RANGE = 0.08;

const clampUnit = (value: number) => (Number.isFinite(value) ? Math.min(1, Math.max(-1, value)) : 0);

export function lookOf(recipe: Recipe): Look {
  return {
    exposure: recipe.exposure,
    contrast: recipe.contrast,
    saturation: recipe.saturation,
    warmth: recipe.warmth,
  };
}

export function sameLook(a: Look, b: Look): boolean {
  return (
    Math.abs(a.exposure - b.exposure) < 1e-6 &&
    Math.abs(a.contrast - b.contrast) < 1e-6 &&
    Math.abs(a.saturation - b.saturation) < 1e-6 &&
    Math.abs(a.warmth - b.warmth) < 1e-6
  );
}

export const hasColorChanges = (look: Look) => !sameLook(look, NEUTRAL_LOOK);

/** Red, green and blue rows: three coefficients, then an offset, on sRGB values in 0..1. */
export function colorMatrix(look: Look): number[] {
  const exposure = clampUnit(look.exposure);
  const warmth = clampUnit(look.warmth);
  const gain = 2 ** (exposure / GAMMA);
  const channelGain = [gain * (1 + WARMTH_RANGE * warmth), gain, gain * (1 - WARMTH_RANGE * warmth)];
  const s = 1 + clampUnit(look.saturation);
  const c = 1 + CONTRAST_RANGE * clampUnit(look.contrast);
  const offset = 0.5 * (1 - c);
  const matrix: number[] = [];
  for (let row = 0; row < 3; row += 1) {
    for (let column = 0; column < 3; column += 1) {
      const identity = row === column ? 1 : 0;
      const saturation = (1 - s) * LUMA[column]! + s * identity;
      matrix.push(c * saturation * channelGain[column]!);
    }
    matrix.push(offset);
  }
  return matrix;
}

/** The 4×5 `values` of an SVG feColorMatrix for this look. */
export function svgMatrix(look: Look): string {
  const m = colorMatrix(look);
  const rows = [0, 1, 2].map((row) => [m[row * 4], m[row * 4 + 1], m[row * 4 + 2], 0, m[row * 4 + 3]]);
  rows.push([0, 0, 0, 1, 0]);
  return rows.map((row) => row.map((value) => Number(value!.toFixed(6))).join(" ")).join("  ");
}

/** The largest centered 4:5 crop of an image with this width / height ratio. */
export function fullCrop(aspect: number): Crop {
  if (aspect > POST_ASPECT) {
    const width = POST_ASPECT / aspect;
    return { x: (1 - width) / 2, y: 0, width, height: 1 };
  }
  const height = aspect / POST_ASPECT;
  return { x: 0, y: (1 - height) / 2, width: 1, height };
}

export function clampCrop(crop: Crop): Crop {
  const width = Math.min(1, Math.max(0.05, crop.width));
  const height = Math.min(1, Math.max(0.05, crop.height));
  return {
    x: Math.min(1 - width, Math.max(0, crop.x)),
    y: Math.min(1 - height, Math.max(0, crop.y)),
    width,
    height,
  };
}

/** How far a crop is zoomed in, 1 being the full crop. */
export function zoomOf(crop: Crop | null, aspect: number): number {
  return crop ? fullCrop(aspect).width / crop.width : 1;
}

/** Zooms around the crop's center. */
export function zoomCrop(crop: Crop | null, aspect: number, zoom: number): Crop {
  const full = fullCrop(aspect);
  const current = crop ?? full;
  const factor = Math.max(1, zoom);
  const width = full.width / factor;
  const height = full.height / factor;
  const cx = current.x + current.width / 2;
  const cy = current.y + current.height / 2;
  return clampCrop({ x: cx - width / 2, y: cy - height / 2, width, height });
}

/** Moves the crop by a fraction of the image's width and height. */
export function panCrop(crop: Crop | null, aspect: number, dx: number, dy: number): Crop {
  const current = crop ?? fullCrop(aspect);
  return clampCrop({ ...current, x: current.x + dx, y: current.y + dy });
}
