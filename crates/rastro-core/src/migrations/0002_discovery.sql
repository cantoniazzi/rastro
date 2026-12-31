-- Key/value settings of a library, such as the detected home location.
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- Where each geotagged asset was taken, named offline from GeoNames.
CREATE TABLE asset_places (
    asset_id     INTEGER PRIMARY KEY REFERENCES assets (id) ON DELETE CASCADE,
    geoname_id   INTEGER NOT NULL,
    city         TEXT NOT NULL,
    country_code TEXT NOT NULL,
    country      TEXT NOT NULL,
    continent    TEXT NOT NULL,
    distance_km  REAL NOT NULL
);
CREATE INDEX asset_places_country ON asset_places (country_code);

-- Trips are derived data: discovery rebuilds these tables from scratch.
CREATE TABLE trips (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    start_date  TEXT NOT NULL,
    end_date    TEXT NOT NULL,
    countries   TEXT NOT NULL,           -- ISO codes, most photographed first, comma-separated
    continents  TEXT NOT NULL,           -- GeoNames continent codes, same order
    asset_count INTEGER NOT NULL
);

CREATE TABLE trip_stops (
    trip_id      INTEGER NOT NULL REFERENCES trips (id) ON DELETE CASCADE,
    position     INTEGER NOT NULL,
    city         TEXT NOT NULL,
    country_code TEXT NOT NULL,
    country      TEXT NOT NULL,
    start_date   TEXT NOT NULL,
    end_date     TEXT NOT NULL,
    asset_count  INTEGER NOT NULL,
    PRIMARY KEY (trip_id, position)
);

CREATE TABLE trip_assets (
    trip_id  INTEGER NOT NULL REFERENCES trips (id) ON DELETE CASCADE,
    asset_id INTEGER NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,           -- capture order within the trip
    stop     INTEGER,                    -- trip_stops.position, NULL when unknown
    PRIMARY KEY (trip_id, asset_id)
);
