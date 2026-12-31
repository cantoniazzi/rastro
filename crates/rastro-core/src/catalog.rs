//! The catalog: a SQLite database describing every asset in a library.

use std::path::Path;

use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, ToSql, Transaction, params};

use chrono::NaiveDate;

use crate::discovery::{DatedAsset, Trip};
use crate::error::{Error, Result};
use crate::geo::Place;
use crate::group::{Group, group_items};
use crate::model::{GeoPoint, MediaKind, SourceItem, SourceKind};

/// Forward-only schema migrations. Never edit one that has shipped; append a new one.
const MIGRATIONS: &[&str] = &[
    include_str!("migrations/0001_initial.sql"),
    include_str!("migrations/0002_discovery.sql"),
    include_str!("migrations/0003_carousels.sql"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceId(pub i64);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ImportSummary {
    pub assets_created: usize,
    pub assets_updated: usize,
    pub resources_created: usize,
    pub resources_updated: usize,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Stats {
    pub assets: u64,
    pub photos: u64,
    pub videos: u64,
    pub live_photos: u64,
    pub with_location: u64,
    pub with_exact_time: u64,
    /// `(YYYY-MM, assets)` in chronological order.
    pub per_month: Vec<(String, u64)>,
}

/// An asset as shown in a trip.
#[derive(Debug, Clone, PartialEq)]
pub struct TripAsset {
    pub asset_id: i64,
    /// `trip_stops.position` of the asset's stop, when known.
    pub stop: Option<i64>,
    pub kind: String,
    pub local_time: Option<String>,
    pub width: u32,
    pub height: u32,
    pub duration: Option<f64>,
    /// Thumbnail path relative to the library root.
    pub thumbnail: Option<String>,
}

/// A stored trip, as listed to the user.
#[derive(Debug, Clone, PartialEq)]
pub struct TripRecord {
    pub id: i64,
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub countries: Vec<String>,
    pub continents: Vec<String>,
    pub asset_count: u64,
    pub stops: Vec<StopRecord>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StopRecord {
    pub position: i64,
    pub city: String,
    pub country_code: String,
    pub country: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub asset_count: u64,
}

pub struct Catalog {
    pub(crate) conn: Connection,
}

impl Catalog {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        migrate(&mut conn)?;
        Ok(Self { conn })
    }

    /// Registers a source, or refreshes its name and last-seen time if it's known.
    pub fn upsert_source(
        &self,
        kind: SourceKind,
        external_id: &str,
        name: &str,
    ) -> Result<SourceId> {
        let now = Utc::now().to_rfc3339();
        let id = self.conn.query_row(
            "INSERT INTO sources (kind, external_id, name, created_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT (kind, external_id)
             DO UPDATE SET name = excluded.name, last_seen_at = excluded.last_seen_at
             RETURNING id",
            params![kind.as_str(), external_id, name, now],
            |row| row.get(0),
        )?;
        Ok(SourceId(id))
    }

    /// Imports a batch of items from one source in a single transaction. Importing the same
    /// items again updates them in place.
    pub fn import(&mut self, source: SourceId, items: &[SourceItem]) -> Result<ImportSummary> {
        let tx = self.conn.transaction()?;
        let now = Utc::now().to_rfc3339();
        let mut summary = ImportSummary::default();
        for group in group_items(items) {
            import_group(&tx, source, &group, &now, &mut summary)?;
        }
        tx.commit()?;
        Ok(summary)
    }

    pub fn stats(&self) -> Result<Stats> {
        let mut stats = self.conn.query_row(
            "SELECT count(*),
                    count(*) FILTER (WHERE kind = 'photo'),
                    count(*) FILTER (WHERE kind = 'video'),
                    count(*) FILTER (WHERE kind = 'live'),
                    count(*) FILTER (WHERE lat IS NOT NULL),
                    count(*) FILTER (WHERE time_source = 'exif_with_offset')
             FROM assets",
            [],
            |row| {
                Ok(Stats {
                    assets: count(row, 0)?,
                    photos: count(row, 1)?,
                    videos: count(row, 2)?,
                    live_photos: count(row, 3)?,
                    with_location: count(row, 4)?,
                    with_exact_time: count(row, 5)?,
                    per_month: Vec::new(),
                })
            },
        )?;
        let mut statement = self.conn.prepare(
            "SELECT substr(local_time, 1, 7) AS month, count(*) FROM assets
             WHERE local_time IS NOT NULL GROUP BY month ORDER BY month",
        )?;
        stats.per_month = statement
            .query_map([], |row| Ok((row.get(0)?, count(row, 1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(stats)
    }

    /// Geotagged assets that haven't been named yet.
    pub fn assets_missing_places(&self) -> Result<Vec<(i64, GeoPoint)>> {
        let mut statement = self.conn.prepare(
            "SELECT a.id, a.lat, a.lon FROM assets a
             LEFT JOIN asset_places p ON p.asset_id = a.id
             WHERE a.lat IS NOT NULL AND a.lon IS NOT NULL AND p.asset_id IS NULL",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, f64>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, lat, lon) = row?;
            if let Some(point) = GeoPoint::new(lat, lon, None) {
                out.push((id, point));
            }
        }
        Ok(out)
    }

    pub fn save_places(&mut self, places: &[(i64, Place)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut statement = tx.prepare(
                "INSERT OR REPLACE INTO asset_places
                    (asset_id, geoname_id, city, country_code, country, continent, distance_km)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for (asset_id, place) in places {
                statement.execute(params![
                    asset_id,
                    place.geoname_id,
                    place.city,
                    place.country_code,
                    place.country,
                    place.continent,
                    place.distance_km,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Every asset with a capture date, with its location and place when known.
    pub fn dated_assets(&self) -> Result<Vec<DatedAsset>> {
        let mut statement = self.conn.prepare(
            "SELECT a.id, substr(a.local_time, 1, 10), coalesce(a.utc_time, 0), a.lat, a.lon,
                    p.geoname_id, p.city, p.country_code, p.country, p.continent, p.distance_km
             FROM assets a LEFT JOIN asset_places p ON p.asset_id = a.id
             WHERE a.local_time IS NOT NULL",
        )?;
        let rows = statement.query_map([], |row| {
            let date: String = row.get(1)?;
            let lat: Option<f64> = row.get(3)?;
            let lon: Option<f64> = row.get(4)?;
            let place = match row.get::<_, Option<i64>>(5)? {
                Some(geoname_id) => Some(Place {
                    geoname_id,
                    city: row.get(6)?,
                    country_code: row.get(7)?,
                    country: row.get(8)?,
                    continent: row.get(9)?,
                    distance_km: row.get(10)?,
                }),
                None => None,
            };
            Ok((
                row.get::<_, i64>(0)?,
                date,
                row.get::<_, i64>(2)?,
                lat,
                lon,
                place,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, date, utc, lat, lon, place) = row?;
            let Ok(date) = NaiveDate::parse_from_str(&date, "%Y-%m-%d") else {
                continue;
            };
            let location = match (lat, lon) {
                (Some(lat), Some(lon)) => GeoPoint::new(lat, lon, None),
                _ => None,
            };
            out.push(DatedAsset {
                id,
                date,
                utc,
                location,
                place,
            });
        }
        Ok(out)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// Replaces all trips. Trips are derived data, rebuilt by every discovery run.
    pub fn replace_trips(&mut self, trips: &[Trip]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM trips", [])?;
        for trip in trips {
            let trip_id: i64 = tx.query_row(
                "INSERT INTO trips (name, start_date, end_date, countries, continents, asset_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING id",
                params![
                    trip.name,
                    trip.start.to_string(),
                    trip.end.to_string(),
                    trip.countries.join(","),
                    trip.continents.join(","),
                    trip.asset_ids.len() as i64,
                ],
                |row| row.get(0),
            )?;
            let mut stop_of = std::collections::HashMap::new();
            for (position, stop) in trip.stops.iter().enumerate() {
                tx.execute(
                    "INSERT INTO trip_stops (trip_id, position, city, country_code, country,
                        start_date, end_date, asset_count)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        trip_id,
                        position as i64,
                        stop.city,
                        stop.country_code,
                        stop.country,
                        stop.start.to_string(),
                        stop.end.to_string(),
                        stop.asset_ids.len() as i64,
                    ],
                )?;
                for asset_id in &stop.asset_ids {
                    stop_of.insert(*asset_id, position as i64);
                }
            }
            let mut statement = tx.prepare(
                "INSERT INTO trip_assets (trip_id, asset_id, position, stop) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (position, asset_id) in trip.asset_ids.iter().enumerate() {
                statement.execute(params![
                    trip_id,
                    asset_id,
                    position as i64,
                    stop_of.get(asset_id)
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// A trip's assets in capture order.
    pub fn trip_assets(&self, trip_id: i64) -> Result<Vec<TripAsset>> {
        let mut statement = self.conn.prepare(
            "SELECT a.id, t.stop, a.kind, a.local_time, a.width, a.height, a.duration, a.thumbnail
             FROM trip_assets t JOIN assets a ON a.id = t.asset_id
             WHERE t.trip_id = ?1 ORDER BY t.position",
        )?;
        let assets = statement
            .query_map([trip_id], |row| {
                Ok(TripAsset {
                    asset_id: row.get(0)?,
                    stop: row.get(1)?,
                    kind: row.get(2)?,
                    local_time: row.get(3)?,
                    width: row.get(4)?,
                    height: row.get(5)?,
                    duration: row.get(6)?,
                    thumbnail: row.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(assets)
    }

    /// Stored trips in chronological order, with their stops.
    pub fn trips(&self) -> Result<Vec<TripRecord>> {
        let date =
            |value: String| NaiveDate::parse_from_str(&value, "%Y-%m-%d").unwrap_or_default();
        let split = |value: String| -> Vec<String> {
            value
                .split(',')
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect()
        };
        let mut statement = self.conn.prepare(
            "SELECT id, name, start_date, end_date, countries, continents, asset_count
             FROM trips ORDER BY start_date, id",
        )?;
        let mut trips = statement
            .query_map([], |row| {
                Ok(TripRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    start: date(row.get(2)?),
                    end: date(row.get(3)?),
                    countries: split(row.get(4)?),
                    continents: split(row.get(5)?),
                    asset_count: count(row, 6)?,
                    stops: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut stops = self.conn.prepare(
            "SELECT position, city, country_code, country, start_date, end_date, asset_count
             FROM trip_stops WHERE trip_id = ?1 ORDER BY asset_count DESC, position",
        )?;
        for trip in &mut trips {
            trip.stops = stops
                .query_map([trip.id], |row| {
                    Ok(StopRecord {
                        position: row.get(0)?,
                        city: row.get(1)?,
                        country_code: row.get(2)?,
                        country: row.get(3)?,
                        start: date(row.get(4)?),
                        end: date(row.get(5)?),
                        asset_count: count(row, 6)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
        }
        Ok(trips)
    }
}

/// Reads a `count(*)` column. SQLite integers are signed; counts never are.
fn count(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<u64> {
    Ok(row.get::<_, i64>(index)?.unsigned_abs())
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let supported = MIGRATIONS.len() as i64;
    let current: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if current > supported {
        return Err(Error::SchemaTooNew {
            found: current,
            supported,
        });
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

fn import_group(
    tx: &Transaction<'_>,
    source: SourceId,
    group: &Group<'_>,
    now: &str,
    summary: &mut ImportSummary,
) -> Result<()> {
    // An asset already exists if any of these files, or this group, was imported before.
    let mut existing_asset = None;
    for item in &group.members {
        existing_asset = tx
            .query_row(
                "SELECT asset_id FROM resources WHERE source_id = ?1 AND source_item_id = ?2",
                params![source.0, item.source_item_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        if existing_asset.is_some() {
            break;
        }
    }
    if existing_asset.is_none() {
        existing_asset = tx
            .query_row(
                "SELECT asset_id FROM resources WHERE source_id = ?1 AND group_key = ?2 LIMIT 1",
                params![source.0, group.key],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
    }

    let kind = match (group.has_photo(), group.has_video()) {
        (true, true) => "live",
        (true, false) => "photo",
        _ => "video",
    };
    let primary = group.primary;
    let capture = primary
        .capture
        .as_ref()
        .or_else(|| group.members.iter().find_map(|item| item.capture.as_ref()));
    let location = primary
        .location
        .or_else(|| group.members.iter().find_map(|item| item.location));
    let duration = group
        .members
        .iter()
        .find(|item| item.kind == MediaKind::Video)
        .and_then(|item| item.duration_seconds);
    let local_time = capture.map(|c| c.local.format("%Y-%m-%dT%H:%M:%S").to_string());
    let utc_time = capture.map(|c| c.utc.timestamp());
    let offset = capture.and_then(|c| c.offset_minutes);
    let time_source = capture.map(|c| c.source.as_str());
    let (lat, lon, alt) = (
        location.map(|l| l.lat),
        location.map(|l| l.lon),
        location.and_then(|l| l.alt),
    );
    let fields: [&dyn ToSql; 16] = [
        &kind,
        &local_time,
        &utc_time,
        &offset,
        &time_source,
        &lat,
        &lon,
        &alt,
        &primary.width,
        &primary.height,
        &duration,
        &primary.camera.make,
        &primary.camera.model,
        &primary.camera.lens,
        &primary.thumbnail,
        &now,
    ];

    let asset_id = match existing_asset {
        Some(id) => {
            let mut update = fields.to_vec();
            update.push(&id);
            tx.execute(
                "UPDATE assets SET kind = ?1, local_time = ?2, utc_time = ?3, utc_offset_min = ?4,
                    time_source = ?5, lat = ?6, lon = ?7, alt = ?8, width = ?9, height = ?10,
                    duration = ?11, camera_make = ?12, camera_model = ?13, lens = ?14,
                    thumbnail = COALESCE(?15, thumbnail), updated_at = ?16
                 WHERE id = ?17",
                update.as_slice(),
            )?;
            summary.assets_updated += 1;
            id
        }
        None => {
            let id = tx.query_row(
                "INSERT INTO assets (kind, local_time, utc_time, utc_offset_min, time_source,
                    lat, lon, alt, width, height, duration, camera_make, camera_model, lens,
                    thumbnail, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16)
                 RETURNING id",
                fields.as_slice(),
                |row| row.get(0),
            )?;
            summary.assets_created += 1;
            id
        }
    };

    for item in &group.members {
        let role = if std::ptr::eq(*item, primary) {
            "primary"
        } else if item.kind == MediaKind::Video && primary.kind == MediaKind::Photo {
            "motion"
        } else {
            "alternate"
        };
        let created = tx.query_row(
            "INSERT INTO resources (asset_id, source_id, source_item_id, source_path, group_key,
                role, kind, file_name, size, first_seen_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
             ON CONFLICT (source_id, source_item_id) DO UPDATE SET
                asset_id = excluded.asset_id, source_path = excluded.source_path,
                group_key = excluded.group_key, role = excluded.role, kind = excluded.kind,
                file_name = excluded.file_name, size = excluded.size,
                last_seen_at = excluded.last_seen_at
             RETURNING first_seen_at = last_seen_at",
            params![
                asset_id,
                source.0,
                item.source_item_id,
                item.source_path,
                group.key,
                role,
                item.kind.as_str(),
                item.file_name,
                item.size as i64,
                now,
            ],
            |row| row.get::<_, bool>(0),
        )?;
        if created {
            summary.resources_created += 1;
        } else {
            summary.resources_updated += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use chrono::DateTime;

    use super::*;
    use crate::capture;
    use crate::group::tests::item;
    use crate::model::GeoPoint;

    pub(crate) fn catalog_with_source() -> (Catalog, SourceId) {
        let catalog = Catalog::open_in_memory().unwrap();
        let source = catalog
            .upsert_source(SourceKind::Iphone, "device-1", "Test iPhone")
            .unwrap();
        (catalog, source)
    }

    pub(crate) fn sample() -> Vec<SourceItem> {
        let mut still = item("DCIM/100APPLE/IMG_0001.HEIC", MediaKind::Photo, Some("A"));
        still.capture = capture::resolve(Some("2025:07:14 18:22:31"), Some("+02:00"), None);
        still.location = GeoPoint::new(48.8584, 2.2945, Some(35.0));
        still.thumbnail = Some("thumbnails/a.jpg".into());
        let motion = item("DCIM/100APPLE/IMG_0001.MOV", MediaKind::Video, None);
        let mut video = item("DCIM/100APPLE/IMG_0002.MOV", MediaKind::Video, None);
        video.capture = capture::resolve(
            None,
            None,
            Some(DateTime::parse_from_rfc3339("2026-01-03T10:00:00-03:00").unwrap()),
        );
        vec![still, motion, video]
    }

    #[test]
    fn import_groups_live_photos_and_is_idempotent() {
        let (mut catalog, source) = catalog_with_source();
        let first = catalog.import(source, &sample()).unwrap();
        assert_eq!(first.assets_created, 2);
        assert_eq!(first.resources_created, 3);

        let mut again = sample();
        again[0].thumbnail = None; // A rescan without thumbnails must not erase them.
        let second = catalog.import(source, &again).unwrap();
        assert_eq!(second.assets_created, 0);
        assert_eq!(second.assets_updated, 2);
        assert_eq!(second.resources_created, 0);
        assert_eq!(second.resources_updated, 3);

        let stats = catalog.stats().unwrap();
        assert_eq!((stats.assets, stats.live_photos, stats.videos), (2, 1, 1));
        assert_eq!(stats.with_location, 1);
        assert_eq!(stats.with_exact_time, 1);
        assert_eq!(
            stats.per_month,
            vec![("2025-07".to_string(), 1), ("2026-01".to_string(), 1)]
        );
        let thumbnail: Option<String> = catalog
            .conn
            .query_row(
                "SELECT thumbnail FROM assets WHERE kind = 'live'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(thumbnail.as_deref(), Some("thumbnails/a.jpg"));
        let local: String = catalog
            .conn
            .query_row(
                "SELECT local_time FROM assets WHERE kind = 'live'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(local, "2025-07-14T18:22:31");
    }

    #[test]
    fn reopening_a_catalog_keeps_data_and_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("catalog.sqlite");
        {
            let mut catalog = Catalog::open(&path).unwrap();
            let source = catalog
                .upsert_source(SourceKind::Iphone, "d", "Phone")
                .unwrap();
            catalog.import(source, &sample()).unwrap();
        }
        let catalog = Catalog::open(&path).unwrap();
        assert_eq!(catalog.stats().unwrap().assets, 2);
        let again = catalog
            .upsert_source(SourceKind::Iphone, "d", "Renamed")
            .unwrap();
        assert_eq!(again, SourceId(1));
    }
}
