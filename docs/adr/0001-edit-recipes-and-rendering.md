# 1. Edit recipes are color matrices rendered by the platform's image engine

- Status: accepted
- Date: 2026-12-31

## Context

RASTRO turns picked photos into Instagram carousels: a 4:5 crop and a few color adjustments
per photo, exported as 1080 × 1350 JPEGs. Two things have to agree. One is the live preview
in the app's WebView. The other is the exported file, rendered from the original (usually a
HEIC in Display P3, with an EXIF orientation). Originals must never change. Exports must not
leak location or camera metadata.

## Decision

- **Recipes are data in the catalog.** Each carousel item stores a JSON recipe: an optional
  crop, in fractions of the upright image, plus exposure, contrast, saturation and warmth in
  `-1..=1`. Unknown or broken recipes read as "no edits". Originals are never written.
- **Every adjustment is affine on sRGB-encoded values**, so a recipe compiles into one 3×4
  color matrix (`rastro_core::edit::Recipe::color_matrix`). The core owns that math.
- **The platform engine renders.** On macOS, `rastro-mac-helper render` uses Core Image. It
  decodes the original upright with color management, crops it, applies the matrix between
  `CILinearToSRGBToneCurve` and `CISRGBToneCurveToLinear`, scales it with Lanczos to the exact
  size, and writes a JPEG through ImageIO with no metadata.
- **The preview uses the same numbers.** The UI applies the matrix with an SVG
  `feColorMatrix` and `color-interpolation-filters="sRGB"`. `apps/desktop/src/edit.ts` mirrors
  the core's formula, and both test suites assert the same vector.

## Consequences

- No new Rust dependencies. HEIC, wide color and orientation come from the OS.
- The preview matches the export, apart from colors outside sRGB, which only the export sees.
- Adjustments are limited to what an affine matrix can express. Tone curves, highlights and
  shadows, or local edits will need a different pipeline and a new ADR.
- Other platforms need their own engine behind the same render plan
  (`rastro_core::edit::RenderPlan`).

## Alternatives considered

- **Render in Rust** with the `image` crate: portable, but it can't decode HEIC, adds
  dependencies, and color management would have to be rebuilt by hand.
- **CSS filters for the preview**: they don't match Core Image's math, so the export would
  look different from the preview.
