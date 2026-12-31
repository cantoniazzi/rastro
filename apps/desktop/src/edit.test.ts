import { describe, expect, it } from "vitest";

import { NEUTRAL_LOOK, colorMatrix, fullCrop, panCrop, svgMatrix, zoomCrop, zoomOf } from "./edit";

const close = (a: number[], b: number[]) => a.length === b.length && a.every((value, i) => Math.abs(value - b[i]!) < 1e-4);

describe("colorMatrix", () => {
  it("is the identity for the neutral look", () => {
    expect(close(colorMatrix(NEUTRAL_LOOK), [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0])).toBe(true);
  });

  // The same numbers are asserted in crates/rastro-core/src/edit.rs.
  it("matches the core's shared vector", () => {
    const matrix = colorMatrix({ exposure: 0.3, contrast: 0.2, saturation: 0.25, warmth: 0.5 });
    const expected = [
      1.504927, -0.216177, -0.02095, -0.05, -0.066831, 1.295128, -0.02095, -0.05, -0.066831, -0.216177, 1.429903, -0.05,
    ];
    expect(close(matrix, expected)).toBe(true);
  });

  it("builds a 4x5 SVG matrix that keeps alpha", () => {
    const values = svgMatrix(NEUTRAL_LOOK).split(/\s+/).map(Number);
    expect(values).toHaveLength(20);
    expect(values.slice(15)).toEqual([0, 0, 0, 1, 0]);
  });
});

describe("crop", () => {
  it("takes the largest centered 4:5 crop", () => {
    const landscape = fullCrop(4 / 3);
    expect(landscape.height).toBe(1);
    expect(landscape.width).toBeCloseTo(0.6);
    expect(landscape.x).toBeCloseTo(0.2);

    const portrait = fullCrop(3 / 4);
    expect(portrait.width).toBe(1);
    expect(portrait.height).toBeCloseTo(0.9375);
    expect(portrait.y).toBeCloseTo(0.03125);
  });

  it("zooms around the center and stays inside the image", () => {
    const zoomed = zoomCrop(null, 4 / 3, 2);
    expect(zoomed.width).toBeCloseTo(0.3);
    expect(zoomed.x + zoomed.width / 2).toBeCloseTo(0.5);
    expect(zoomOf(zoomed, 4 / 3)).toBeCloseTo(2);

    const panned = panCrop(zoomed, 4 / 3, 1, -1);
    expect(panned.x + panned.width).toBeCloseTo(1);
    expect(panned.y).toBe(0);
  });
});
