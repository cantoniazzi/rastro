-- Places media comes from: a phone, a drive, a folder.
CREATE TABLE sources (
    id           INTEGER PRIMARY KEY,
    kind         TEXT NOT NULL,
    external_id  TEXT NOT NULL,          -- stable identifier reported by the source
    name         TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    UNIQUE (kind, external_id)
);

-- One moment the user cares about: a photo, a video or a Live Photo.
CREATE TABLE assets (
    id             INTEGER PRIMARY KEY,
    kind           TEXT NOT NULL CHECK (kind IN ('photo', 'video', 'live')),
    local_time     TEXT,                 -- wall-clock capture time, ISO 8601 without offset
    utc_time       INTEGER,              -- best-estimate capture instant, Unix seconds
    utc_offset_min INTEGER,              -- UTC offset at capture, when known
    time_source    TEXT,                 -- exif_with_offset | exif_local | device
    lat            REAL,
    lon            REAL,
    alt            REAL,
    width          INTEGER NOT NULL,
    height         INTEGER NOT NULL,
    duration       REAL,
    camera_make    TEXT,
    camera_model   TEXT,
    lens           TEXT,
    thumbnail      TEXT,                 -- path relative to the library root
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
);
CREATE INDEX assets_local_time ON assets (local_time);

-- The files behind an asset, as each source knows them.
CREATE TABLE resources (
    id             INTEGER PRIMARY KEY,
    asset_id       INTEGER NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
    source_id      INTEGER NOT NULL REFERENCES sources (id),
    source_item_id TEXT NOT NULL,
    source_path    TEXT NOT NULL,
    group_key      TEXT NOT NULL,
    role           TEXT NOT NULL CHECK (role IN ('primary', 'motion', 'alternate')),
    kind           TEXT NOT NULL CHECK (kind IN ('photo', 'video')),
    file_name      TEXT NOT NULL,
    size           INTEGER NOT NULL,
    original_path  TEXT,                 -- local copy of the original, relative to the library root
    first_seen_at  TEXT NOT NULL,
    last_seen_at   TEXT NOT NULL,
    UNIQUE (source_id, source_item_id)
);
CREATE INDEX resources_asset ON resources (asset_id);
CREATE INDEX resources_group ON resources (source_id, group_key);
