//! What the UI shows, built from catalog records. Pure functions, so they're easy to test.
//!
//! Field names are camelCase on the wire; `src/api.ts` mirrors these types.

use std::path::Path;

use rastro_core::edit::Recipe;
use rastro_core::{Carousel, CarouselSummary, TripAsset, TripRecord};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Library folder, shown so people know where their files are; see [`display_path`].
    pub library: String,
    pub assets: u64,
    pub photos: u64,
    pub videos: u64,
    pub with_location: u64,
    pub trips: Vec<TripSummary>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TripSummary {
    pub id: i64,
    pub name: String,
    pub start: String,
    pub end: String,
    pub days: i64,
    pub countries: Vec<String>,
    pub continents: Vec<String>,
    pub photos: u64,
    pub cities: Vec<CityCount>,
    pub cover: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CityCount {
    pub city: String,
    pub country: String,
    pub photos: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TripDetail {
    pub trip: TripSummary,
    pub stops: Vec<StopDetail>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopDetail {
    pub city: String,
    /// ISO 3166 alpha-2 code; empty for the "Elsewhere" group.
    pub country: String,
    pub start: String,
    pub end: String,
    pub assets: Vec<AssetView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetView {
    pub id: i64,
    pub kind: String,
    pub time: Option<String>,
    pub width: u32,
    pub height: u32,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
}

/// A path for people to read: inside the home folder it starts with `~`, which also keeps the
/// account name out of screenshots.
pub fn display_path(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.to_string_lossy()),
        None => path.to_string_lossy().into_owned(),
    }
}

/// Label for trip photos that couldn't be tied to a city.
pub const ELSEWHERE: &str = "Elsewhere";

fn absolute(root: &Path, relative: Option<&str>) -> Option<String> {
    relative.map(|path| root.join(path).to_string_lossy().into_owned())
}

/// Picks a cover: a photo from the middle of the trip's biggest stop.
fn cover(root: &Path, trip: &TripRecord, assets: &[TripAsset]) -> Option<String> {
    let biggest = trip.stops.first().map(|stop| stop.position);
    let photos = || {
        assets
            .iter()
            .filter(|asset| asset.kind != "video" && asset.thumbnail.is_some())
    };
    let in_biggest: Vec<&TripAsset> = photos()
        .filter(|asset| biggest.is_some() && asset.stop == biggest)
        .collect();
    let candidates = if in_biggest.is_empty() {
        photos().collect()
    } else {
        in_biggest
    };
    let pick = candidates.get(candidates.len() / 2)?;
    absolute(root, pick.thumbnail.as_deref())
}

/// `trip.stops` comes biggest first; `assets` in trip order.
pub fn summarize(root: &Path, trip: &TripRecord, assets: &[TripAsset]) -> TripSummary {
    TripSummary {
        id: trip.id,
        name: trip.name.clone(),
        start: trip.start.to_string(),
        end: trip.end.to_string(),
        days: (trip.end - trip.start).num_days() + 1,
        countries: trip.countries.clone(),
        continents: trip.continents.clone(),
        photos: trip.asset_count,
        cities: trip
            .stops
            .iter()
            .map(|stop| CityCount {
                city: stop.city.clone(),
                country: stop.country_code.clone(),
                photos: stop.asset_count,
            })
            .collect(),
        cover: cover(root, trip, assets),
    }
}

/// Groups a trip's assets by stop, stops in the order they were first visited, then anything
/// without a stop under [`ELSEWHERE`].
pub fn detail(root: &Path, trip: &TripRecord, assets: &[TripAsset]) -> TripDetail {
    let mut order: Vec<&rastro_core::StopRecord> = trip.stops.iter().collect();
    order.sort_by(|a, b| a.start.cmp(&b.start).then(a.position.cmp(&b.position)));

    let mut stops: Vec<StopDetail> = order
        .iter()
        .map(|stop| StopDetail {
            city: stop.city.clone(),
            country: stop.country_code.clone(),
            start: stop.start.to_string(),
            end: stop.end.to_string(),
            assets: Vec::new(),
        })
        .collect();
    let mut elsewhere = Vec::new();

    for asset in assets {
        let view = AssetView {
            id: asset.asset_id,
            kind: asset.kind.clone(),
            time: asset.local_time.clone(),
            width: asset.width,
            height: asset.height,
            duration: asset.duration,
            thumbnail: absolute(root, asset.thumbnail.as_deref()),
        };
        let slot = asset
            .stop
            .and_then(|position| order.iter().position(|stop| stop.position == position));
        match slot.and_then(|index| stops.get_mut(index)) {
            Some(stop) => stop.assets.push(view),
            None => elsewhere.push(view),
        }
    }

    stops.retain(|stop| !stop.assets.is_empty());
    if !elsewhere.is_empty() {
        stops.push(StopDetail {
            city: ELSEWHERE.into(),
            country: String::new(),
            start: trip.start.to_string(),
            end: trip.end.to_string(),
            assets: elsewhere,
        });
    }

    TripDetail {
        trip: summarize(root, trip, assets),
        stops,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarouselCard {
    pub id: i64,
    pub name: String,
    pub items: u64,
    pub cover: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarouselDetail {
    pub id: i64,
    pub name: String,
    pub items: Vec<CarouselItemView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarouselItemView {
    pub asset_id: i64,
    pub kind: String,
    pub time: Option<String>,
    pub width: u32,
    pub height: u32,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub recipe: Recipe,
}

pub fn carousel_card(root: &Path, carousel: &CarouselSummary) -> CarouselCard {
    CarouselCard {
        id: carousel.id,
        name: carousel.name.clone(),
        items: carousel.items,
        cover: absolute(root, carousel.cover.as_deref()),
    }
}

pub fn carousel_detail(root: &Path, carousel: &Carousel) -> CarouselDetail {
    CarouselDetail {
        id: carousel.id,
        name: carousel.name.clone(),
        items: carousel
            .items
            .iter()
            .map(|item| CarouselItemView {
                asset_id: item.asset_id,
                kind: item.kind.clone(),
                time: item.local_time.clone(),
                width: item.width,
                height: item.height,
                duration: item.duration,
                thumbnail: absolute(root, item.thumbnail.as_deref()),
                recipe: item.recipe,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use rastro_core::StopRecord;

    use super::*;

    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, day).unwrap()
    }

    fn stop(position: i64, city: &str, start: u32, end: u32, count: u64) -> StopRecord {
        StopRecord {
            position,
            city: city.into(),
            country_code: "AR".into(),
            country: "Argentina".into(),
            start: date(start),
            end: date(end),
            asset_count: count,
        }
    }

    fn asset(id: i64, stop: Option<i64>, kind: &str) -> TripAsset {
        TripAsset {
            asset_id: id,
            stop,
            kind: kind.into(),
            local_time: Some(format!("2026-07-1{id}T12:00:00")),
            width: 4032,
            height: 3024,
            duration: (kind == "video").then_some(12.0),
            thumbnail: Some(format!("thumbnails/{id}.jpg")),
        }
    }

    fn trip() -> TripRecord {
        TripRecord {
            id: 7,
            name: "Argentina".into(),
            start: date(10),
            end: date(21),
            countries: vec!["AR".into()],
            continents: vec!["SA".into()],
            asset_count: 6,
            // Biggest first, the way the catalog returns them.
            stops: vec![
                stop(1, "Bariloche", 14, 21, 3),
                stop(0, "Buenos Aires", 10, 13, 2),
            ],
        }
    }

    fn assets() -> Vec<TripAsset> {
        vec![
            asset(1, Some(0), "photo"),
            asset(2, Some(0), "video"),
            asset(3, Some(1), "photo"),
            asset(4, Some(1), "video"),
            asset(5, Some(1), "live"),
            asset(6, None, "photo"),
        ]
    }

    #[test]
    fn groups_assets_by_stop_in_visit_order() {
        let root = Path::new("/library");
        let detail = detail(root, &trip(), &assets());
        let groups: Vec<(&str, Vec<i64>)> = detail
            .stops
            .iter()
            .map(|stop| {
                let ids = stop.assets.iter().map(|asset| asset.id).collect();
                (stop.city.as_str(), ids)
            })
            .collect();
        assert_eq!(
            groups,
            vec![
                ("Buenos Aires", vec![1, 2]),
                ("Bariloche", vec![3, 4, 5]),
                (ELSEWHERE, vec![6]),
            ]
        );
        let first = &detail.stops[0].assets[0];
        assert_eq!(
            first.thumbnail.as_deref(),
            Some("/library/thumbnails/1.jpg")
        );
    }

    #[test]
    fn summary_counts_days_and_picks_a_photo_cover_from_the_biggest_stop() {
        let summary = summarize(Path::new("/library"), &trip(), &assets());
        assert_eq!(summary.days, 12);
        assert_eq!(summary.cities[0].city, "Bariloche");
        // Bariloche's photos are 3 and 5 (4 is a video); the middle one is 5.
        assert_eq!(summary.cover.as_deref(), Some("/library/thumbnails/5.jpg"));
    }

    #[test]
    fn cover_falls_back_to_any_photo() {
        let mut record = trip();
        record.stops.clear();
        let only = vec![asset(2, None, "video"), asset(6, None, "photo")];
        let summary = summarize(Path::new("/library"), &record, &only);
        assert_eq!(summary.cover.as_deref(), Some("/library/thumbnails/6.jpg"));
    }

    #[test]
    fn serializes_camel_case_for_the_ui() {
        let overview = Overview {
            library: "/l".into(),
            assets: 6,
            photos: 4,
            videos: 2,
            with_location: 5,
            trips: vec![summarize(Path::new("/l"), &trip(), &assets())],
        };
        let json = serde_json::to_value(overview).unwrap();
        assert_eq!(json["withLocation"], 5);
        assert_eq!(json["trips"][0]["cities"][0]["country"], "AR");
    }

    #[test]
    fn display_paths_hide_the_home_folder() {
        let home = Path::new("/Users/someone");
        let show = |path: &str| display_path(Path::new(path), Some(home));
        assert_eq!(show("/Users/someone/Pictures/RASTRO"), "~/Pictures/RASTRO");
        assert_eq!(show("/Users/someone"), "~");
        assert_eq!(show("/Volumes/Photos/RASTRO"), "/Volumes/Photos/RASTRO");
        assert_eq!(display_path(Path::new("/x"), None), "/x");
    }

    #[test]
    fn carousel_items_carry_their_recipe() {
        let carousel = Carousel {
            id: 3,
            name: "Argentina".into(),
            items: vec![rastro_core::CarouselItem {
                asset_id: 9,
                recipe: Recipe {
                    warmth: 0.5,
                    ..Recipe::default()
                },
                kind: "photo".into(),
                local_time: None,
                width: 4032,
                height: 3024,
                duration: None,
                thumbnail: Some("thumbnails/9.jpg".into()),
            }],
        };
        let json = serde_json::to_value(carousel_detail(Path::new("/l"), &carousel)).unwrap();
        assert_eq!(json["items"][0]["assetId"], 9);
        assert_eq!(json["items"][0]["thumbnail"], "/l/thumbnails/9.jpg");
        assert_eq!(json["items"][0]["recipe"]["warmth"], 0.5);
        assert!(json["items"][0]["recipe"]["crop"].is_null());
    }
}
