//! Trip discovery: where home is, and which runs of days were spent away from it.
//!
//! 1. **Home** is the ~25 km cell with the most distinct days of geotagged photos.
//! 2. A day is **away** when its photos were taken more than [`Params::away_km`] from home,
//!    **home** when they were all near it, and **unknown** when none of them has a location.
//! 3. A **trip** is a run of away days. Gaps of up to [`Params::max_gap_days`] without
//!    photos or without locations don't break it; a home day does.
//! 4. A trip's photos are everything dated inside it except photos taken at home, grouped
//!    into **stops** by city. Photos without a location take the city of the nearest photo
//!    in time that has one.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;

use crate::catalog::Catalog;
use crate::error::Result;
use crate::geo::{Gazetteer, Place, continent_name, distance_km};
use crate::model::GeoPoint;

/// Settings key holding the detected home as `lat,lon`.
pub const HOME_SETTING: &str = "home.detected";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    /// Assets named in this run.
    pub named: usize,
    /// Geotagged assets with no named place within range (at sea, in the wild).
    pub unnamed: usize,
    pub home_found: bool,
    pub trips: usize,
}

/// Names new geotagged assets, finds home and rebuilds every trip in the catalog.
pub fn run(catalog: &mut Catalog, gazetteer: &Gazetteer, params: Params) -> Result<Summary> {
    let mut summary = Summary::default();
    let mut places = Vec::new();
    for (asset_id, point) in catalog.assets_missing_places()? {
        match gazetteer.reverse(point) {
            Some(place) => places.push((asset_id, place)),
            None => summary.unnamed += 1,
        }
    }
    summary.named = places.len();
    catalog.save_places(&places)?;

    let assets = catalog.dated_assets()?;
    let trips = match find_home(&assets) {
        Some(home) => {
            summary.home_found = true;
            catalog.set_setting(HOME_SETTING, &format!("{:.4},{:.4}", home.lat, home.lon))?;
            detect_trips(&assets, home, params)
        }
        None => Vec::new(),
    };
    summary.trips = trips.len();
    catalog.replace_trips(&trips)?;
    Ok(summary)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    /// Distance from home beyond which a photo counts as away.
    pub away_km: f64,
    /// Days without away photos that can sit inside a trip without ending it.
    pub max_gap_days: i64,
    /// Trips with fewer photos are dropped as noise.
    pub min_assets: usize,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            away_km: 50.0,
            max_gap_days: 2,
            min_assets: 3,
        }
    }
}

/// What discovery needs to know about an asset.
#[derive(Debug, Clone, PartialEq)]
pub struct DatedAsset {
    pub id: i64,
    pub date: NaiveDate,
    /// Capture instant (Unix seconds), for ordering within a day.
    pub utc: i64,
    pub location: Option<GeoPoint>,
    pub place: Option<Place>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    pub city: String,
    pub country_code: String,
    pub country: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub asset_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trip {
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// ISO country codes, most photographed first.
    pub countries: Vec<String>,
    /// GeoNames continent codes, most photographed first.
    pub continents: Vec<String>,
    /// In capture order.
    pub asset_ids: Vec<i64>,
    pub stops: Vec<Stop>,
}

/// Finds home: the center of the ~25 km cell with the most distinct days of photos.
pub fn find_home(assets: &[DatedAsset]) -> Option<GeoPoint> {
    let key = |point: GeoPoint| {
        (
            (point.lat * 4.0).floor() as i64,
            (point.lon * 4.0).floor() as i64,
        )
    };
    #[derive(Default)]
    struct Cell {
        dates: std::collections::HashSet<NaiveDate>,
        lat_sum: f64,
        lon_sum: f64,
        count: usize,
    }
    let mut cells: HashMap<(i64, i64), Cell> = HashMap::new();
    for asset in assets {
        if let Some(point) = asset.location {
            let cell = cells.entry(key(point)).or_default();
            cell.dates.insert(asset.date);
            cell.lat_sum += point.lat;
            cell.lon_sum += point.lon;
            cell.count += 1;
        }
    }
    let (_, home) = cells
        .into_iter()
        .max_by_key(|(key, cell)| (cell.dates.len(), cell.count, std::cmp::Reverse(*key)))?;
    let (lat, lon, count) = (home.lat_sum, home.lon_sum, home.count);
    GeoPoint::new(lat / count as f64, lon / count as f64, None)
}

#[derive(Default)]
struct Day {
    away: usize,
    home: usize,
}

pub fn detect_trips(assets: &[DatedAsset], home: GeoPoint, params: Params) -> Vec<Trip> {
    let is_away = |point: GeoPoint| distance_km(home, point) > params.away_km;

    let mut days: BTreeMap<NaiveDate, Day> = BTreeMap::new();
    for asset in assets {
        let day = days.entry(asset.date).or_default();
        match asset.location {
            Some(point) if is_away(point) => day.away += 1,
            Some(_) => day.home += 1,
            None => {}
        }
    }

    // A single stray far-away fix on a day spent at home doesn't start a trip, but a day
    // that's partly away right before or after one (departure, return) belongs to it.
    let away_day = |day: &Day| day.away >= 2 || (day.away == 1 && day.home == 0);
    let gap_ok = |from: NaiveDate, to: NaiveDate| (to - from).num_days() <= params.max_gap_days + 1;

    struct Open {
        start: NaiveDate,
        last_away: NaiveDate,
        end: NaiveDate,
    }
    let mut ranges: Vec<(NaiveDate, NaiveDate)> = Vec::new();
    let mut current: Option<Open> = None;
    for (&date, day) in &days {
        if away_day(day) {
            match current.as_mut() {
                Some(open) if gap_ok(open.last_away, date) => {
                    open.last_away = date;
                    open.end = date;
                }
                _ => {
                    ranges.extend(current.take().map(|open| (open.start, open.end)));
                    current = Some(Open {
                        start: date,
                        last_away: date,
                        end: date,
                    });
                }
            }
        } else if day.home > 0 {
            ranges.extend(current.take().map(|open| (open.start, open.end)));
        } else if let Some(open) = current.as_mut() {
            // Only photos without a location: still on the trip if it's within the gap.
            if gap_ok(open.last_away, date) {
                open.end = date;
            }
        }
    }
    ranges.extend(current.map(|open| (open.start, open.end)));

    let partly_away = |date: Option<NaiveDate>| {
        date.and_then(|date| days.get(&date).map(|day| (date, day.away > 0)))
            .filter(|(_, away)| *away)
            .map(|(date, _)| date)
    };
    let ranges: Vec<(NaiveDate, NaiveDate)> = ranges
        .into_iter()
        .map(|(start, end)| {
            let start = partly_away(start.pred_opt()).unwrap_or(start);
            let end = partly_away(end.succ_opt()).unwrap_or(end);
            (start, end)
        })
        .collect();

    let mut sorted: Vec<&DatedAsset> = assets.iter().collect();
    sorted.sort_by_key(|asset| (asset.date, asset.utc, asset.id));

    ranges
        .into_iter()
        .filter_map(|(start, end)| {
            let members: Vec<&DatedAsset> = sorted
                .iter()
                .copied()
                .filter(|asset| asset.date >= start && asset.date <= end)
                .filter(|asset| asset.location.is_none_or(is_away))
                .collect();
            (members.len() >= params.min_assets).then(|| build_trip(start, end, &members))
        })
        .collect()
}

fn build_trip(start: NaiveDate, end: NaiveDate, members: &[&DatedAsset]) -> Trip {
    // Every asset takes the place of the nearest geotagged neighbor in capture order.
    let mut places: Vec<Option<&Place>> =
        members.iter().map(|asset| asset.place.as_ref()).collect();
    let mut last = None;
    for place in places.iter_mut() {
        match place {
            Some(known) => last = Some(*known),
            None => *place = last,
        }
    }
    let mut next = None;
    for place in places.iter_mut().rev() {
        match place {
            Some(known) => next = Some(*known),
            None => *place = next,
        }
    }

    let mut stops: Vec<Stop> = Vec::new();
    let mut country_counts: HashMap<(String, String), usize> = HashMap::new();
    let mut continent_counts: HashMap<String, usize> = HashMap::new();
    for (asset, place) in members.iter().zip(&places) {
        let Some(place) = place else { continue };
        *country_counts
            .entry((place.country_code.clone(), place.country.clone()))
            .or_default() += 1;
        if !place.continent.is_empty() {
            *continent_counts.entry(place.continent.clone()).or_default() += 1;
        }
        match stops
            .iter_mut()
            .find(|stop| stop.city == place.city && stop.country_code == place.country_code)
        {
            Some(stop) => {
                stop.asset_ids.push(asset.id);
                stop.start = stop.start.min(asset.date);
                stop.end = stop.end.max(asset.date);
            }
            None => stops.push(Stop {
                city: place.city.clone(),
                country_code: place.country_code.clone(),
                country: place.country.clone(),
                start: asset.date,
                end: asset.date,
                asset_ids: vec![asset.id],
            }),
        }
    }

    // A continent names the trip when it holds most of the photos, so a layover elsewhere
    // doesn't turn a European trip into a list of countries.
    let placed: usize = continent_counts.values().sum();
    let dominant_continent = continent_counts
        .iter()
        .max_by_key(|(code, count)| (**count, std::cmp::Reverse((*code).clone())))
        .filter(|(_, count)| **count * 5 >= placed * 4)
        .map(|(code, _)| code.clone());
    let countries: Vec<(String, String)> = by_count_desc(country_counts);
    let continents: Vec<String> = by_count_desc(continent_counts);

    let mut ranked_stops: Vec<&Stop> = stops.iter().collect();
    ranked_stops.sort_by_key(|stop| std::cmp::Reverse(stop.asset_ids.len()));
    let name = trip_name(&countries, dominant_continent.as_deref(), &ranked_stops);

    Trip {
        name,
        start,
        end,
        countries: countries.into_iter().map(|(code, _)| code).collect(),
        continents,
        asset_ids: members.iter().map(|asset| asset.id).collect(),
        stops,
    }
}

/// Keys sorted by count, highest first, ties broken by key.
fn by_count_desc<K: Ord>(counts: HashMap<K, usize>) -> Vec<K> {
    let mut list: Vec<(K, usize)> = counts.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    list.into_iter().map(|(key, _)| key).collect()
}

/// "Bariloche", "Buenos Aires & Bariloche", "Argentina", "France & Italy", "Europe".
fn trip_name(
    countries: &[(String, String)],
    dominant_continent: Option<&str>,
    stops: &[&Stop],
) -> String {
    let join = |names: Vec<&str>| match names.as_slice() {
        [] => "Trip".to_string(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} & {last}", rest.join(", ")),
    };
    match countries {
        [] => "Trip".to_string(),
        [_] if stops.len() <= 2 => join(stops.iter().map(|stop| stop.city.as_str()).collect()),
        [(_, country)] => country.clone(),
        _ if countries.len() <= 3 => {
            join(countries.iter().map(|(_, name)| name.as_str()).collect())
        }
        _ => match dominant_continent {
            Some(code) => continent_name(code).to_string(),
            None => join(
                countries
                    .iter()
                    .take(3)
                    .map(|(_, name)| name.as_str())
                    .collect(),
            ),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::tests::gazetteer;

    fn asset(id: i64, date: &str, at: Option<(f64, f64)>) -> DatedAsset {
        let date = NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap();
        let location = at.and_then(|(lat, lon)| GeoPoint::new(lat, lon, None));
        DatedAsset {
            id,
            date,
            utc: date.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp() + id,
            location,
            place: location.and_then(|point| gazetteer().reverse(point)),
        }
    }

    const SAO_PAULO: (f64, f64) = (-23.55, -46.63);
    const PARIS: (f64, f64) = (48.85, 2.35);
    const ROME: (f64, f64) = (41.89, 12.50);
    const BUENOS_AIRES: (f64, f64) = (-34.61, -58.38);
    const BARILOCHE: (f64, f64) = (-41.14, -71.31);

    fn library() -> Vec<DatedAsset> {
        let mut assets = Vec::new();
        let mut id = 0;
        let mut add = |date: &str, at: Option<(f64, f64)>| {
            id += 1;
            assets.push(asset(id, date, at));
        };
        for day in 1..=20 {
            add(&format!("2025-06-{day:02}"), Some(SAO_PAULO));
        }
        // Europe: Paris, a day without photos, Rome, then an un-geotagged video.
        add("2025-07-01", Some(SAO_PAULO)); // Leaving home in the morning.
        add("2025-07-01", Some(PARIS));
        add("2025-07-02", Some(PARIS));
        add("2025-07-02", None);
        add("2025-07-05", Some(ROME));
        add("2025-07-05", Some(ROME));
        add("2025-07-06", None);
        add("2025-07-08", Some(SAO_PAULO));
        // A stray far-away fix on a home day.
        add("2025-08-01", Some(SAO_PAULO));
        add("2025-08-01", Some(PARIS));
        // Argentina.
        add("2026-01-03", Some(BUENOS_AIRES));
        add("2026-01-04", Some(BUENOS_AIRES));
        add("2026-01-06", Some(BARILOCHE));
        add("2026-01-07", Some(BARILOCHE));
        add("2026-01-08", Some(SAO_PAULO));
        assets
    }

    #[test]
    fn finds_home_where_most_days_are() {
        let home = find_home(&library()).unwrap();
        assert!(distance_km(home, GeoPoint::new(SAO_PAULO.0, SAO_PAULO.1, None).unwrap()) < 5.0);
    }

    #[test]
    fn detects_trips_stops_and_names() {
        let assets = library();
        let home = find_home(&assets).unwrap();
        let trips = detect_trips(&assets, home, Params::default());
        assert_eq!(trips.len(), 2, "{trips:#?}");

        let europe = &trips[0];
        assert_eq!(europe.name, "France & Italy");
        assert_eq!(
            (europe.start.to_string(), europe.end.to_string()),
            ("2025-07-01".into(), "2025-07-06".into())
        );
        assert_eq!(europe.continents, vec!["EU"]);
        // Home photo on departure day excluded; both un-geotagged items included.
        assert_eq!(europe.asset_ids.len(), 6);
        let stops: Vec<(&str, usize)> = europe
            .stops
            .iter()
            .map(|stop| (stop.city.as_str(), stop.asset_ids.len()))
            .collect();
        assert_eq!(stops, vec![("Paris", 3), ("Rome", 3)]);

        let argentina = &trips[1];
        assert_eq!(argentina.name, "Buenos Aires & San Carlos de Bariloche");
        assert_eq!(argentina.countries, vec!["AR"]);
    }

    #[test]
    fn run_persists_places_home_and_trips() {
        use crate::capture;
        use crate::model::{Camera, MediaKind, SourceItem, SourceKind};

        let mut catalog = Catalog::open_in_memory().unwrap();
        let source = catalog
            .upsert_source(SourceKind::Iphone, "d", "Phone")
            .unwrap();
        let items: Vec<SourceItem> = library()
            .into_iter()
            .map(|asset| SourceItem {
                source_item_id: format!("item-{}", asset.id),
                file_name: format!("IMG_{:04}.HEIC", asset.id),
                source_path: format!("DCIM/IMG_{:04}.HEIC", asset.id),
                kind: MediaKind::Photo,
                size: 1,
                width: 4,
                height: 3,
                duration_seconds: None,
                capture: capture::resolve(
                    Some(&asset.date.format("%Y:%m:%d 12:00:00").to_string()),
                    Some("+00:00"),
                    None,
                ),
                location: asset.location,
                camera: Camera::default(),
                group_hint: None,
                thumbnail: None,
            })
            .collect();
        catalog.import(source, &items).unwrap();

        let summary = run(&mut catalog, &gazetteer(), Params::default()).unwrap();
        assert_eq!(summary.trips, 2);
        assert!(summary.home_found && summary.named > 0);
        assert!(catalog.setting(HOME_SETTING).unwrap().is_some());

        let trips = catalog.trips().unwrap();
        assert_eq!(trips[0].name, "France & Italy");
        assert_eq!(trips[0].asset_count, 6);
        assert_eq!(trips[1].countries, vec!["AR"]);
        assert_eq!(trips[1].stops.len(), 2);
        let europe = catalog.trip_assets(trips[0].id).unwrap();
        assert_eq!(europe.len(), 6);
        assert!(europe.iter().all(|asset| asset.stop.is_some()));

        // Running again names nothing new and rebuilds the same trips.
        let again = run(&mut catalog, &gazetteer(), Params::default()).unwrap();
        assert_eq!((again.named, again.trips), (0, 2));
        assert_eq!(catalog.trips().unwrap().len(), 2);
    }

    #[test]
    fn names_by_country_or_continent_when_there_are_many_places() {
        let stop = |city: &str| Stop {
            city: city.into(),
            country_code: "AR".into(),
            country: "Argentina".into(),
            start: NaiveDate::MIN,
            end: NaiveDate::MIN,
            asset_ids: vec![1],
        };
        let (a, b, c) = (stop("A"), stop("B"), stop("C"));
        let argentina = vec![("AR".to_string(), "Argentina".to_string())];
        assert_eq!(
            trip_name(&argentina, Some("SA"), &[&a, &b, &c]),
            "Argentina"
        );
        let europe: Vec<(String, String)> = ["FR", "IT", "ES", "PT"]
            .iter()
            .map(|code| (code.to_string(), code.to_string()))
            .collect();
        assert_eq!(trip_name(&europe, Some("EU"), &[&a]), "Europe");
        assert_eq!(trip_name(&europe, None, &[&a]), "FR, IT & ES");
    }
}
