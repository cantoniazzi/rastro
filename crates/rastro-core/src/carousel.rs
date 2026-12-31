//! Carousels in the catalog: the photos of one post, in order, each with its edit recipe, and
//! the originals an export needs.

use chrono::Utc;
use rusqlite::{OptionalExtension, params};

use crate::catalog::{Catalog, SourceId};
use crate::edit::Recipe;
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct CarouselSummary {
    pub id: i64,
    pub name: String,
    pub items: u64,
    /// Thumbnail of the first item, relative to the library root.
    pub cover: Option<String>,
    /// RFC 3339.
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CarouselItem {
    pub asset_id: i64,
    pub recipe: Recipe,
    pub kind: String,
    pub local_time: Option<String>,
    pub width: u32,
    pub height: u32,
    pub duration: Option<f64>,
    /// Relative to the library root.
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Carousel {
    pub id: i64,
    pub name: String,
    pub items: Vec<CarouselItem>,
}

/// The file behind an asset that an export renders from.
#[derive(Debug, Clone, PartialEq)]
pub struct Original {
    pub asset_id: i64,
    pub resource_id: i64,
    /// The source's identifier for the file, used to download it.
    pub source_item_id: String,
    /// `photo` or `video`.
    pub kind: String,
    pub file_name: String,
    /// Local copy, relative to the library root, once downloaded.
    pub original_path: Option<String>,
}

fn recipe_json(recipe: &Recipe) -> String {
    serde_json::to_string(&recipe.clamped()).unwrap_or_else(|_| "{}".into())
}

/// A recipe that no longer parses falls back to "no edits" rather than hiding the photo.
fn parse_recipe(json: &str) -> Recipe {
    serde_json::from_str::<Recipe>(json)
        .map(Recipe::clamped)
        .unwrap_or_default()
}

impl Catalog {
    /// Creates a carousel holding `asset_ids` in order, without edits. Duplicates are dropped.
    pub fn create_carousel(&mut self, name: &str, asset_ids: &[i64]) -> Result<i64> {
        let now = Utc::now().to_rfc3339();
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO carousels (name, created_at, updated_at) VALUES (?1, ?2, ?2)",
            params![name, now],
        )?;
        let id = tx.last_insert_rowid();
        let mut seen = std::collections::HashSet::new();
        let mut position = 0i64;
        for asset_id in asset_ids {
            if seen.insert(*asset_id) {
                tx.execute(
                    "INSERT INTO carousel_items (carousel_id, position, asset_id) VALUES (?1, ?2, ?3)",
                    params![id, position, asset_id],
                )?;
                position += 1;
            }
        }
        tx.commit()?;
        Ok(id)
    }

    /// Every carousel, most recently changed first.
    pub fn carousels(&self) -> Result<Vec<CarouselSummary>> {
        let mut statement = self.conn.prepare(
            "SELECT c.id, c.name, c.updated_at,
                    (SELECT count(*) FROM carousel_items i WHERE i.carousel_id = c.id),
                    (SELECT a.thumbnail FROM carousel_items i JOIN assets a ON a.id = i.asset_id
                     WHERE i.carousel_id = c.id ORDER BY i.position LIMIT 1)
             FROM carousels c ORDER BY c.updated_at DESC, c.id DESC",
        )?;
        let carousels = statement
            .query_map([], |row| {
                let items: i64 = row.get(3)?;
                Ok(CarouselSummary {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    updated_at: row.get(2)?,
                    items: items.unsigned_abs(),
                    cover: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(carousels)
    }

    pub fn carousel(&self, id: i64) -> Result<Option<Carousel>> {
        let Some(name) = self
            .conn
            .query_row("SELECT name FROM carousels WHERE id = ?1", [id], |row| {
                row.get::<_, String>(0)
            })
            .optional()?
        else {
            return Ok(None);
        };
        let mut statement = self.conn.prepare(
            "SELECT i.asset_id, i.recipe, a.kind, a.local_time, a.width, a.height, a.duration,
                    a.thumbnail
             FROM carousel_items i JOIN assets a ON a.id = i.asset_id
             WHERE i.carousel_id = ?1 ORDER BY i.position",
        )?;
        let items = statement
            .query_map([id], |row| {
                let recipe: String = row.get(1)?;
                Ok(CarouselItem {
                    asset_id: row.get(0)?,
                    recipe: parse_recipe(&recipe),
                    kind: row.get(2)?,
                    local_time: row.get(3)?,
                    width: row.get(4)?,
                    height: row.get(5)?,
                    duration: row.get(6)?,
                    thumbnail: row.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(Carousel { id, name, items }))
    }

    /// Replaces a carousel's name and items. The UI sends the whole carousel on every change,
    /// which keeps reordering, removing and editing one simple operation.
    pub fn save_carousel(&mut self, id: i64, name: &str, items: &[(i64, Recipe)]) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let tx = self.conn.transaction()?;
        let updated = tx.execute(
            "UPDATE carousels SET name = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, name, now],
        )?;
        if updated == 0 {
            return Err(Error::NotFound {
                what: "carousel",
                id,
            });
        }
        tx.execute("DELETE FROM carousel_items WHERE carousel_id = ?1", [id])?;
        let mut seen = std::collections::HashSet::new();
        let mut position = 0i64;
        for (asset_id, recipe) in items {
            if seen.insert(*asset_id) {
                tx.execute(
                    "INSERT INTO carousel_items (carousel_id, position, asset_id, recipe)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![id, position, asset_id, recipe_json(recipe)],
                )?;
                position += 1;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_carousel(&mut self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM carousels WHERE id = ?1", [id])?;
        Ok(())
    }

    /// The primary file of each asset: the still of a Live Photo, the file of a photo or a
    /// video. Assets without one are left out.
    pub fn originals(&self, asset_ids: &[i64]) -> Result<Vec<Original>> {
        let mut statement = self.conn.prepare(
            "SELECT asset_id, id, source_item_id, kind, file_name, original_path
             FROM resources WHERE asset_id = ?1 AND role = 'primary'
             ORDER BY id LIMIT 1",
        )?;
        let mut originals = Vec::with_capacity(asset_ids.len());
        for asset_id in asset_ids {
            let original = statement
                .query_row([asset_id], |row| {
                    Ok(Original {
                        asset_id: row.get(0)?,
                        resource_id: row.get(1)?,
                        source_item_id: row.get(2)?,
                        kind: row.get(3)?,
                        file_name: row.get(4)?,
                        original_path: row.get(5)?,
                    })
                })
                .optional()?;
            originals.extend(original);
        }
        Ok(originals)
    }

    /// The resource a source knows by `source_item_id`.
    pub fn resource_id(&self, source: SourceId, source_item_id: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM resources WHERE source_id = ?1 AND source_item_id = ?2",
                params![source.0, source_item_id],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Records where a downloaded original lives, relative to the library root.
    pub fn set_original_path(&self, resource_id: i64, path: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE resources SET original_path = ?2 WHERE id = ?1",
            params![resource_id, path],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::{catalog_with_source, sample};
    use crate::edit::Crop;

    fn imported() -> (Catalog, Vec<i64>) {
        let (mut catalog, source) = catalog_with_source();
        catalog.import(source, &sample()).unwrap();
        let mut statement = catalog
            .conn
            .prepare("SELECT id FROM assets ORDER BY id")
            .unwrap();
        let ids = statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<i64>>>()
            .unwrap();
        drop(statement);
        (catalog, ids)
    }

    #[test]
    fn create_edit_reorder_and_delete() {
        let (mut catalog, ids) = imported();
        assert_eq!(ids.len(), 2);
        let id = catalog
            .create_carousel("Trip", &[ids[0], ids[1], ids[0]])
            .unwrap();

        let carousel = catalog.carousel(id).unwrap().unwrap();
        assert_eq!(carousel.name, "Trip");
        let order: Vec<i64> = carousel.items.iter().map(|item| item.asset_id).collect();
        assert_eq!(order, vec![ids[0], ids[1]]);
        assert_eq!(carousel.items[0].recipe, Recipe::default());
        assert_eq!(
            carousel.items[0].thumbnail.as_deref(),
            Some("thumbnails/a.jpg")
        );

        let edited = Recipe {
            crop: Some(Crop {
                x: 0.1,
                y: 0.0,
                width: 0.8,
                height: 1.0,
            }),
            warmth: 0.4,
            ..Recipe::default()
        };
        catalog
            .save_carousel(
                id,
                "Trip, day 1",
                &[(ids[1], Recipe::default()), (ids[0], edited)],
            )
            .unwrap();
        let carousel = catalog.carousel(id).unwrap().unwrap();
        assert_eq!(carousel.name, "Trip, day 1");
        assert_eq!(carousel.items[0].asset_id, ids[1]);
        assert_eq!(carousel.items[1].recipe, edited);

        let listed = catalog.carousels().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].items, 2);
        assert_eq!(listed[0].cover, None, "the video has no thumbnail");

        assert!(matches!(
            catalog.save_carousel(id + 1, "x", &[]),
            Err(Error::NotFound { .. })
        ));
        catalog.delete_carousel(id).unwrap();
        assert_eq!(catalog.carousel(id).unwrap(), None);
    }

    #[test]
    fn broken_recipes_fall_back_to_no_edits() {
        let (mut catalog, ids) = imported();
        let id = catalog.create_carousel("Trip", &[ids[0]]).unwrap();
        catalog
            .conn
            .execute("UPDATE carousel_items SET recipe = 'not json'", [])
            .unwrap();
        let carousel = catalog.carousel(id).unwrap().unwrap();
        assert_eq!(carousel.items[0].recipe, Recipe::default());
    }

    #[test]
    fn originals_are_the_primary_files() {
        let (catalog, ids) = imported();
        let originals = catalog.originals(&ids).unwrap();
        assert_eq!(originals.len(), 2);
        let live = &originals[0];
        assert_eq!(live.kind, "photo", "a Live Photo renders from its still");
        assert!(live.file_name.ends_with("IMG_0001.HEIC"));
        assert_eq!(live.original_path, None);

        catalog
            .set_original_path(live.resource_id, "originals/1-IMG_0001.HEIC")
            .unwrap();
        let again = catalog.originals(&ids[..1]).unwrap();
        assert_eq!(
            again[0].original_path.as_deref(),
            Some("originals/1-IMG_0001.HEIC")
        );
    }
}
