//! Offline reverse geocoding with GeoNames data.
//!
//! Loads `cities1000.txt` (every populated place with at least 1,000 people) and
//! `countryInfo.txt` from <https://download.geonames.org/export/dump/>, fetched by
//! `scripts/fetch-geonames.sh`. GeoNames data is licensed under CC BY 4.0.
//!
//! Lookups use a one-degree grid, which is plenty for a few thousand photos against ~170k
//! places. Among the places within [`SEARCH_RADIUS_KM`], the best one maximizes
//! `population / (1 + distance)²`, so a photo taken on the edge of a big city is named after
//! the city rather than the suburb next door, while a photo taken in a town of its own keeps
//! the town's name.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use crate::error::{Error, Result};
use crate::model::GeoPoint;

/// How far from a photo a place can be and still name it.
pub const SEARCH_RADIUS_KM: f64 = 25.0;
const EARTH_RADIUS_KM: f64 = 6371.0088;

/// Feature codes that don't make good names: sections of a city, and places that are
/// historical, abandoned or destroyed.
const SKIPPED_FEATURES: &[&str] = &["PPLX", "PPLH", "PPLQ", "PPLW", "PPLCH"];

/// Great-circle distance in kilometers.
pub fn distance_km(a: GeoPoint, b: GeoPoint) -> f64 {
    let (lat1, lat2) = (a.lat.to_radians(), b.lat.to_radians());
    let dlat = lat2 - lat1;
    let dlon = (b.lon - a.lon).to_radians();
    let h = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_KM * h.sqrt().min(1.0).asin()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Country {
    pub code: String,
    pub name: String,
    /// GeoNames continent code: `AF`, `AN`, `AS`, `EU`, `NA`, `OC` or `SA`.
    pub continent: String,
}

/// Human name for a GeoNames continent code.
pub fn continent_name(code: &str) -> &'static str {
    match code {
        "AF" => "Africa",
        "AN" => "Antarctica",
        "AS" => "Asia",
        "EU" => "Europe",
        "NA" => "North America",
        "OC" => "Oceania",
        "SA" => "South America",
        _ => "Unknown",
    }
}

/// The named place a point falls in.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub geoname_id: i64,
    pub city: String,
    pub country_code: String,
    pub country: String,
    pub continent: String,
    pub distance_km: f64,
}

struct City {
    geoname_id: i64,
    name: String,
    point: GeoPoint,
    country_code: String,
    population: u64,
}

pub struct Gazetteer {
    cities: Vec<City>,
    grid: HashMap<(i32, i32), Vec<usize>>,
    countries: HashMap<String, Country>,
}

fn cell(point: GeoPoint) -> (i32, i32) {
    (point.lat.floor() as i32, point.lon.floor() as i32)
}

impl Gazetteer {
    /// Loads `cities1000.txt` and `countryInfo.txt` from `dir`.
    pub fn load(dir: &Path) -> Result<Self> {
        let open = |name: &str| {
            let path = dir.join(name);
            File::open(&path)
                .map(BufReader::new)
                .map_err(|source| Error::Io { path, source })
        };
        Self::from_readers(open("cities1000.txt")?, open("countryInfo.txt")?).map_err(|source| {
            Error::Io {
                path: dir.to_path_buf(),
                source,
            }
        })
    }

    /// Builds a gazetteer from GeoNames-formatted text. Malformed lines are skipped.
    pub fn from_readers(cities: impl BufRead, countries: impl BufRead) -> std::io::Result<Self> {
        let mut country_map = HashMap::new();
        for line in countries.lines() {
            let line = line?;
            if line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if let (Some(code), Some(name), Some(continent)) =
                (fields.first(), fields.get(4), fields.get(8))
            {
                country_map.insert(
                    (*code).to_string(),
                    Country {
                        code: (*code).to_string(),
                        name: (*name).to_string(),
                        continent: (*continent).to_string(),
                    },
                );
            }
        }

        let mut list = Vec::new();
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for line in cities.lines() {
            let line = line?;
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() < 15 || fields[6] != "P" || SKIPPED_FEATURES.contains(&fields[7]) {
                continue;
            }
            let (Ok(id), Ok(lat), Ok(lon)) = (
                fields[0].parse::<i64>(),
                fields[4].parse::<f64>(),
                fields[5].parse::<f64>(),
            ) else {
                continue;
            };
            let Some(point) = GeoPoint::new(lat, lon, None) else {
                continue;
            };
            grid.entry(cell(point)).or_default().push(list.len());
            list.push(City {
                geoname_id: id,
                name: fields[1].to_string(),
                point,
                country_code: fields[8].to_string(),
                population: fields[14].parse().unwrap_or(0),
            });
        }
        Ok(Self {
            cities: list,
            grid,
            countries: country_map,
        })
    }

    pub fn len(&self) -> usize {
        self.cities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cities.is_empty()
    }

    pub fn country(&self, code: &str) -> Option<&Country> {
        self.countries.get(code)
    }

    /// Names the place a point is in, or `None` when nothing is within the search radius
    /// (at sea, in the wilderness).
    pub fn reverse(&self, point: GeoPoint) -> Option<Place> {
        let (lat_cell, lon_cell) = cell(point);
        // One degree of longitude shrinks towards the poles; widen the search to match.
        let lon_span = (1.0 / point.lat.to_radians().cos().max(0.2)).ceil() as i32;
        let mut best: Option<(f64, f64, &City)> = None;
        for dlat in -1..=1 {
            for dlon in -lon_span..=lon_span {
                let Some(indices) = self.grid.get(&(lat_cell + dlat, lon_cell + dlon)) else {
                    continue;
                };
                for &index in indices {
                    let city = &self.cities[index];
                    let distance = distance_km(point, city.point);
                    if distance > SEARCH_RADIUS_KM {
                        continue;
                    }
                    let score = (city.population.max(1) as f64) / (1.0 + distance).powi(2);
                    if best.is_none_or(|(best_score, _, _)| score > best_score) {
                        best = Some((score, distance, city));
                    }
                }
            }
        }
        let (_, distance, city) = best?;
        let country = self.countries.get(&city.country_code);
        Some(Place {
            geoname_id: city.geoname_id,
            city: city.name.clone(),
            country_code: city.country_code.clone(),
            country: country.map_or_else(|| city.country_code.clone(), |c| c.name.clone()),
            continent: country.map_or_else(String::new, |c| c.continent.clone()),
            distance_km: distance,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A tiny synthetic gazetteer: real coordinates, made-up populations.
    pub fn gazetteer() -> Gazetteer {
        let city = |id: i64,
                    name: &str,
                    lat: f64,
                    lon: f64,
                    code: &str,
                    feature: &str,
                    pop: u64| {
            format!(
                "{id}\t{name}\t{name}\t\t{lat}\t{lon}\tP\t{feature}\t{code}\t\t\t\t\t\t{pop}\t\t\tZone\t2024-01-01"
            )
        };
        let cities = [
            city(1, "Paris", 48.8534, 2.3488, "FR", "PPLC", 2_100_000),
            city(2, "Vincennes", 48.8474, 2.4392, "FR", "PPL", 49_000),
            city(
                3,
                "Paris 15 Vaugirard",
                48.8400,
                2.3000,
                "FR",
                "PPLX",
                230_000,
            ),
            city(4, "Rome", 41.8919, 12.5113, "IT", "PPLC", 2_800_000),
            city(
                5,
                "Buenos Aires",
                -34.6131,
                -58.3772,
                "AR",
                "PPLC",
                13_000_000,
            ),
            city(
                6,
                "San Carlos de Bariloche",
                -41.1456,
                -71.3082,
                "AR",
                "PPLA2",
                112_000,
            ),
            city(7, "Sao Paulo", -23.5475, -46.6361, "BR", "PPLA", 10_000_000),
            city(8, "Guarulhos", -23.4628, -46.5333, "BR", "PPLA2", 1_200_000),
        ]
        .join("\n");
        let countries = "#ISO\tISO3\tnum\tfips\tCountry\tCapital\tArea\tPop\tContinent\n\
            FR\tFRA\t250\tFR\tFrance\tParis\t0\t0\tEU\n\
            IT\tITA\t380\tIT\tItaly\tRome\t0\t0\tEU\n\
            AR\tARG\t032\tAR\tArgentina\tBuenos Aires\t0\t0\tSA\n\
            BR\tBRA\t076\tBR\tBrazil\tBrasilia\t0\t0\tSA\n";
        Gazetteer::from_readers(cities.as_bytes(), countries.as_bytes()).unwrap()
    }

    fn point(lat: f64, lon: f64) -> GeoPoint {
        GeoPoint::new(lat, lon, None).unwrap()
    }

    #[test]
    fn distance_matches_known_values() {
        let km = distance_km(point(48.8534, 2.3488), point(41.8919, 12.5113));
        assert!((km - 1106.0).abs() < 5.0, "{km}");
    }

    #[test]
    fn reverse_prefers_big_cities_nearby_and_skips_city_sections() {
        let gazetteer = gazetteer();
        assert_eq!(gazetteer.len(), 7);
        // On the edge of a big city: named after the city, not the suburb next door.
        let place = gazetteer.reverse(point(48.8480, 2.4350)).unwrap();
        assert_eq!(place.city, "Paris");
        // In a sizable place 17 km from a bigger one: keeps its own name.
        let place = gazetteer.reverse(point(-23.4640, -46.5340)).unwrap();
        assert_eq!(place.city, "Guarulhos");
        // Near a city section: named after the city, not the section.
        let place = gazetteer.reverse(point(48.8410, 2.3010)).unwrap();
        assert_eq!(
            (place.city.as_str(), place.country.as_str()),
            ("Paris", "France")
        );
        assert_eq!(place.continent, "EU");
        let place = gazetteer.reverse(point(-41.1300, -71.3000)).unwrap();
        assert_eq!(place.country_code, "AR");
        // Mid-Atlantic: nothing within range.
        assert!(gazetteer.reverse(point(-30.0, -30.0)).is_none());
    }
}
