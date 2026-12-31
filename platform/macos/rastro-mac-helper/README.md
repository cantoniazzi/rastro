# rastro-mac-helper

The macOS platform adapter for RASTRO: a small Swift CLI that wraps the Apple frameworks the
Rust core can't reach comfortably.

- **ImageCaptureCore** reads an iPhone over USB (PTP) directly. It doesn't need iCloud,
  Photos.app or a copy of the library on the Mac.
- **ImageIO** decodes HEIC, RAW and JPEG into upright sRGB JPEG derivatives with no metadata.
- **Core Image** renders edited posts: crop, color matrix and exact output size.

The helper is **read-only towards the device**. It never deletes, renames or modifies anything on
the phone, and it never overwrites an existing file on the Mac.

## Build and test

```sh
./build.sh        # writes .build/rastro-mac-helper
tests/run.sh      # device-free tests built on a synthetic fixture
```

Requires macOS 14+ and the Xcode Command Line Tools. The scripts call `swiftc` directly (no
SwiftPM), through `scripts/swiftc.sh`, which works around a known Command Line Tools defect: a
stale `usr/include/swift/module.modulemap` that breaks every Swift build with
`redefinition of module 'SwiftBridging'`.

## Commands

| Command | What it does |
| --- | --- |
| `iphone-scan` | Lists the media on the connected iPhone, optionally with thumbnails and metadata |
| `iphone-download` | Copies originals to a folder, by ID |
| `decode` | Converts an image into an upright sRGB JPEG without metadata |
| `render` | Renders an edited post (crop, color matrix, exact size) as an sRGB JPEG without metadata |
| `inspect` | Prints the metadata ImageIO sees in a local image |

```sh
# Everything captured in 2025 and 2026, with 512 px thumbnails and GPS/EXIF metadata
rastro-mac-helper iphone-scan --from 2025-01-01 --to 2027-01-01 \
  --thumbs ~/Pictures/RASTRO/.thumbs --metadata

# Originals by ID: one per line, optionally followed by a tab and the file name to save as
rastro-mac-helper iphone-download --ids selection.tsv --dest ~/Pictures/RASTRO/Originals

# A 2048 px derivative, safe to share
rastro-mac-helper decode --in IMG_0001.HEIC --out share.jpg --max 2048

# A 1080 x 1350 post: a crop of the upright image (fractions from the top-left corner) and a
# color matrix (red, green and blue rows: three coefficients and an offset)
rastro-mac-helper render --in IMG_0001.HEIC --out 01.jpg --size 1080x1350 \
  --crop 0.2,0,0.6,1 --matrix 1.1,0,0,-0.02,0,1.05,0,-0.02,0,0,0.95,-0.02
```

`render` applies the matrix to sRGB-encoded values, the way SVG's `feColorMatrix` does with
`color-interpolation-filters="sRGB"`, so the app's preview matches the file. The core computes
the crop and the matrix from an edit recipe; the helper only applies them.

Run `rastro-mac-helper help` for every option.

## Output protocol

Every command writes one JSON object per line to stdout, with a `type` field. Diagnostics go to
stderr. The exit code is `0` on success and `1` after an `error` record.

| `type` | Fields |
| --- | --- |
| `status` | `stage` (`searching`, `opening`, `locked`, `cataloging`, `downloading`), `message` |
| `device` | `name`, `product_kind`, `device_id` (stable per device), `transport` |
| `progress` | `stage`, plus `percent`/`items` while cataloging or `done`/`total` while scanning |
| `catalog` | `total`, `selected`, `undated`, `per_month` (`{"2026-01": 2496}`), `icloud_photos` |
| `item` | See below |
| `downloaded` | `id`, `path`, `size`, `skipped` (already present with the same size) |
| `missing` / `download_error` | `id`, `message` |
| `decoded` / `rendered` / `inspected` | Output dimensions; `inspect` adds `has_gps`, `exif_keys`, `meta` |
| `done` | Counts and `seconds` |
| `error` | `code` (`no_device`, `session_failed`, `device_removed`, `bad_argument`, `io`, `decode_failed`, `render_failed`), `message` |

An `item` record:

```json
{
  "type": "item",
  "id": "DCIM/100APPLE/IMG_1234.HEIC|1532118",
  "name": "IMG_1234.HEIC",
  "path": "DCIM/100APPLE/IMG_1234.HEIC",
  "kind": "photo",
  "uti": "public.image",
  "size": 1532118,
  "width": 3024,
  "height": 4032,
  "captured_at": "2026-01-03T18:22:31-03:00",
  "asset_id": "…",
  "group_uuid": "…",
  "sidecars": 1,
  "thumb": "/…/.thumbs/3f2a9c….jpg",
  "meta": {
    "lat": 48.8584, "lon": 2.2945, "alt": 35.2,
    "exif_datetime_original": "2026:01:03 22:22:31", "exif_offset": "+01:00",
    "orientation": 6, "make": "Apple", "model": "iPhone 15 Pro", "lens": "…"
  }
}
```

- `id` is `<device path>|<size>`. It stays stable across sessions as long as the file stays on
  the device, and it's what `iphone-download` takes.
- `captured_at` comes from the device and is expressed in the Mac's time zone. When
  `meta.exif_datetime_original` and `meta.exif_offset` are present, they are the source of
  truth for local capture time.
- `width` and `height` are upright dimensions. Thumbnails are written upright.
  `meta.orientation` describes the original's pixels and only matters when decoding the
  original itself.
- `group_uuid` and `asset_id` link the parts of a Live Photo (HEIC + MOV) and edited variants.
  Grouping them is the core's job.

## What we learned from real devices

These came out of probing a real iPhone with iCloud Photos enabled:

- `ICCameraFile.gpsString` is always empty. GPS comes from the metadata dictionary.
- `ICCameraFile.orientation` reads `1` until metadata has loaded, while thumbnails already
  arrive upright. Rotating them by the EXIF orientation turns them sideways.
- UTIs are generic (`public.image`, `public.movie`). Use the file extension for the format.
- A locked iPhone refuses the session with "Please unlock". The helper keeps retrying for two
  minutes and emits a `locked` status, so the UI can ask the user to unlock and tap Trust.
- With iCloud Photos and "Optimize iPhone Storage" on, expect only items stored on the phone
  to be listed (not verified yet).
- Throughput over USB in a small sample: about 15 items per second for thumbnails plus
  metadata, and about 30 MB/s for originals.
