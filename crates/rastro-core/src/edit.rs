//! Edit recipes: how one photo becomes one post.
//!
//! A recipe is a crop plus a few color adjustments. It never touches the original. The
//! adjustments are all affine per-pixel operations on sRGB-encoded values, so they compose into
//! a single 3×4 color matrix. The export applies that matrix through the platform's image
//! engine, and the app previews it with an SVG `feColorMatrix`, so the preview matches the
//! file. `apps/desktop/src/edit.ts` mirrors [`Recipe::color_matrix`]; keep the two in step
//! (both have tests with the same numbers).

use serde::{Deserialize, Serialize};

/// Instagram's portrait post, the format that fills the most of the feed.
pub const POST_WIDTH: u32 = 1080;
pub const POST_HEIGHT: u32 = 1350;
/// JPEG quality for exports. Instagram recompresses anyway; this keeps detail for that pass.
pub const POST_QUALITY: u8 = 92;
/// Instagram's limit on photos and videos in one carousel.
pub const MAX_CAROUSEL_ITEMS: usize = 20;

/// Part of the upright image to keep, as fractions of its width and height from the top-left
/// corner.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Crop {
    /// Clamps the crop inside the image. Returns `None` when nothing sensible is left.
    pub fn normalized(self) -> Option<Self> {
        let values = [self.x, self.y, self.width, self.height];
        if values.iter().any(|value| !value.is_finite()) {
            return None;
        }
        let width = self.width.clamp(0.0, 1.0);
        let height = self.height.clamp(0.0, 1.0);
        if width < 0.01 || height < 0.01 {
            return None;
        }
        Some(Self {
            x: self.x.clamp(0.0, 1.0 - width),
            y: self.y.clamp(0.0, 1.0 - height),
            width,
            height,
        })
    }
}

/// Slider values are in `-1.0..=1.0`, with 0 meaning "unchanged".
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    /// `None` keeps the largest centered crop of the post's shape.
    pub crop: Option<Crop>,
    /// In stops of light: -1 halves it, +1 doubles it.
    pub exposure: f64,
    pub contrast: f64,
    /// -1 is black and white, +1 doubles the color.
    pub saturation: f64,
    /// Negative is cooler (bluer), positive warmer (more orange).
    pub warmth: f64,
}

/// Rec. 709 luma weights, the same ones CSS and SVG use for saturation.
const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];
/// sRGB is close to a 2.2 power curve, so scaling encoded values by `2^(ev / 2.2)` scales light
/// by about `2^ev`.
const GAMMA: f64 = 2.2;
const CONTRAST_RANGE: f64 = 0.5;
const WARMTH_RANGE: f64 = 0.08;

impl Recipe {
    /// Slider values clamped to their range, with non-numbers reset to 0.
    pub fn clamped(self) -> Self {
        let clamp = |value: f64| {
            if value.is_finite() {
                value.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        };
        Self {
            crop: self.crop.and_then(Crop::normalized),
            exposure: clamp(self.exposure),
            contrast: clamp(self.contrast),
            saturation: clamp(self.saturation),
            warmth: clamp(self.warmth),
        }
    }

    pub fn has_color_changes(&self) -> bool {
        [self.exposure, self.contrast, self.saturation, self.warmth]
            .iter()
            .any(|value| value.abs() > 1e-6)
    }

    /// Rows for red, green and blue: three coefficients, then an offset. Applied to
    /// sRGB-encoded values in `0.0..=1.0`.
    ///
    /// The order is exposure, warmth, saturation, then contrast around mid-gray.
    pub fn color_matrix(&self) -> [f64; 12] {
        let recipe = self.clamped();
        let gain = 2f64.powf(recipe.exposure / GAMMA);
        let channel_gain = [
            gain * (1.0 + WARMTH_RANGE * recipe.warmth),
            gain,
            gain * (1.0 - WARMTH_RANGE * recipe.warmth),
        ];
        let s = 1.0 + recipe.saturation;
        let c = 1.0 + CONTRAST_RANGE * recipe.contrast;
        let offset = 0.5 * (1.0 - c);

        let mut matrix = [0.0; 12];
        for row in 0..3 {
            for column in 0..3 {
                let identity = if row == column { 1.0 } else { 0.0 };
                let saturation = (1.0 - s) * LUMA[column] + s * identity;
                matrix[row * 4 + column] = c * saturation * channel_gain[column];
            }
            matrix[row * 4 + 3] = offset;
        }
        matrix
    }

    /// What the image engine needs to render this recipe as a post.
    pub fn plan(&self) -> RenderPlan {
        let recipe = self.clamped();
        RenderPlan {
            width: POST_WIDTH,
            height: POST_HEIGHT,
            crop: recipe
                .crop
                .map(|crop| [crop.x, crop.y, crop.width, crop.height]),
            matrix: recipe.has_color_changes().then(|| recipe.color_matrix()),
            quality: POST_QUALITY,
        }
    }
}

/// A render job for a platform image engine: decode the original upright, crop, apply the
/// matrix to sRGB-encoded values, scale to exactly `width`×`height`, and write a JPEG without
/// metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderPlan {
    pub width: u32,
    pub height: u32,
    /// `[x, y, width, height]` as fractions of the upright image. `None` means the largest
    /// centered crop with the output's aspect ratio.
    pub crop: Option<[f64; 4]>,
    pub matrix: Option<[f64; 12]>,
    pub quality: u8,
}

/// File name for the item at `index` (0-based) of an export: `01.jpg`, `02.mov`, ...
pub fn export_file_name(index: usize, extension: &str) -> String {
    format!("{:02}.{}", index + 1, extension.to_ascii_lowercase())
}

/// A folder name for an export, safe on every file system.
pub fn export_folder_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        "Carousel".into()
    } else {
        trimmed.chars().take(80).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    const IDENTITY: [f64; 12] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];

    #[test]
    fn neutral_recipe_is_the_identity() {
        let recipe = Recipe::default();
        assert!(close(&recipe.color_matrix(), &IDENTITY));
        assert!(!recipe.has_color_changes());
        assert_eq!(recipe.plan().matrix, None);
    }

    #[test]
    fn black_and_white_rows_are_luma() {
        let recipe = Recipe {
            saturation: -1.0,
            ..Recipe::default()
        };
        let m = recipe.color_matrix();
        for row in 0..3 {
            assert!(close(
                &m[row * 4..row * 4 + 4],
                &[0.2126, 0.7152, 0.0722, 0.0]
            ));
        }
    }

    #[test]
    fn exposure_and_contrast() {
        let brighter = Recipe {
            exposure: 1.0,
            ..Recipe::default()
        };
        let gain = 2f64.powf(1.0 / 2.2);
        assert!((brighter.color_matrix()[0] - gain).abs() < 1e-9);

        let punchy = Recipe {
            contrast: 1.0,
            ..Recipe::default()
        };
        let m = punchy.color_matrix();
        // Mid-gray stays put: 1.5 * 0.5 - 0.25 = 0.5.
        assert!((m[0] * 0.5 + m[3] - 0.5).abs() < 1e-9);
        assert!((m[0] - 1.5).abs() < 1e-9 && (m[3] + 0.25).abs() < 1e-9);
    }

    /// The same numbers are asserted in apps/desktop/src/edit.test.ts.
    #[test]
    fn shared_vector_matches_the_ui() {
        let recipe = Recipe {
            crop: None,
            exposure: 0.3,
            contrast: 0.2,
            saturation: 0.25,
            warmth: 0.5,
        };
        let expected = [
            1.504927, -0.216177, -0.02095, -0.05, //
            -0.066831, 1.295128, -0.02095, -0.05, //
            -0.066831, -0.216177, 1.429903, -0.05,
        ];
        assert!(
            close(&recipe.color_matrix(), &expected),
            "{:?}",
            recipe.color_matrix()
        );
    }

    #[test]
    fn clamps_bad_values() {
        let recipe = Recipe {
            crop: Some(Crop {
                x: 0.9,
                y: -0.2,
                width: 0.5,
                height: 2.0,
            }),
            exposure: 9.0,
            contrast: f64::NAN,
            ..Recipe::default()
        }
        .clamped();
        assert_eq!(recipe.exposure, 1.0);
        assert_eq!(recipe.contrast, 0.0);
        assert_eq!(
            recipe.crop,
            Some(Crop {
                x: 0.5,
                y: 0.0,
                width: 0.5,
                height: 1.0
            })
        );
        let tiny = Crop {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.5,
        };
        assert_eq!(tiny.normalized(), None);
    }

    #[test]
    fn recipes_round_trip_and_tolerate_missing_fields() {
        let recipe: Recipe = serde_json::from_str(r#"{"exposure":0.5}"#).unwrap();
        assert_eq!(recipe.exposure, 0.5);
        assert_eq!(recipe.crop, None);
        let json = serde_json::to_string(&recipe).unwrap();
        assert_eq!(serde_json::from_str::<Recipe>(&json).unwrap(), recipe);
    }

    #[test]
    fn export_names() {
        assert_eq!(export_file_name(0, "JPG"), "01.jpg");
        assert_eq!(export_file_name(11, "mov"), "12.mov");
        assert_eq!(
            export_folder_name("Rome / Florence: day 1"),
            "Rome - Florence- day 1"
        );
        assert_eq!(export_folder_name("  ..  "), "Carousel");
    }
}
