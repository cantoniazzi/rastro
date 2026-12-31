-- Carousels: the photos and videos of one post, in order, each with its edit recipe.
CREATE TABLE carousels (
    id         INTEGER PRIMARY KEY,
    name       TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE carousel_items (
    carousel_id INTEGER NOT NULL REFERENCES carousels (id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    asset_id    INTEGER NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
    recipe      TEXT NOT NULL DEFAULT '{}',  -- JSON, see rastro_core::edit::Recipe
    PRIMARY KEY (carousel_id, position),
    UNIQUE (carousel_id, asset_id)
);
CREATE INDEX carousel_items_asset ON carousel_items (asset_id);
