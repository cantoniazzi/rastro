<div align="center">

# RASTRO

**Your camera roll: rescued, sorted and ready to post, without leaving your machine.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Status: pre-alpha](https://img.shields.io/badge/status-pre--alpha-orange.svg)
![Platform: macOS first](https://img.shields.io/badge/platform-macOS%20first-lightgrey.svg)
[![Conventional Commits](https://img.shields.io/badge/commits-conventional-fe5196.svg)](https://www.conventionalcommits.org)
[![PRs welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](CONTRIBUTING.md)

</div>

> **rastro** */ˈʁas.tɾu/* (Portuguese, noun): trail, trace; the marks something leaves behind as it passes.

## TL;DR

It's December 31st. My phone holds two years of my life: trips, food, friends, and 400 nearly
identical photos of the same sunset. It's also the only copy of all of it, and phones have a
habit of dying right when you need them.

So the plan was simple. Before the year ends, get everything off the phone, sort it, throw out
the junk, find the good ones, edit them and post a few "my year in photos" carousels.

Then I did the math. Thousands of photos and videos. Analyze, catalog, cull, figure out where
each one was taken, edit, write captions. By hand. On New Year's Eve.

So I did what any reasonable engineer would do: I spent New Year's Eve building a program so I
would never have to do that by hand again.

**RASTRO** pulls photos and videos straight off your phone, never touches the originals, works
out where you've been, picks the shots worth keeping and hands you carousels ready to post.
It runs on your computer, and your library stays there.

*Powered by industrial-grade laziness.* 🦥

## A quick look

**Your trips, found for you.** Filter them by year, continent or country.

![The trips grid, with year and place filters in the sidebar](docs/assets/screenshots/trips.jpg)

**Pick the keepers.** A trip shows its photos city by city. Click the circle on a photo to pick it.

![A trip split into Lisbon and Porto, with eight photos picked](docs/assets/screenshots/trip.jpg)

**Edit the carousel.** Reorder it, reframe each 4:5 crop, and pick a look or fine-tune the sliders.

![The carousel studio with the Warm look applied to a sunset over Porto](docs/assets/screenshots/studio.jpg)

**Export and post.** You get numbered 1080 × 1350 JPEGs with no location or camera data inside.

![The export dialog](docs/assets/screenshots/export.jpg)

The photos are public-domain shots from Wikimedia Commons, and the trips are made up. See
[Try it without a phone](#try-it-without-a-phone).

## What it does

> [!NOTE]
> RASTRO is **pre-alpha**. This is the plan; checked items have landed on `main`.

- [x] **Import straight from your phone.** Plug an iPhone in over USB and import directly. No
      iCloud, no Photos app, no "export unmodified originals" dance.
- [x] **Originals are sacred.** RASTRO never modifies or deletes an original. Edits are recipes
      stored next to the photo, never applied on top of it.
- [x] **Trips found for you.** It works out where "home" is, notices when you were away and
      groups those days into trips, then names them offline, with no geocoding API.
- [ ] **The good ones first.** Shots are ranked by sharpness, exposure and variety. Bursts and
      near-duplicates are folded together, so you review that sunset once, not 400 times.
- [x] **Carousel studio.** A 4:5 crop, a handful of sliders and presets. The preview and
      the export run the same color math, so what you see is what gets posted.
- [ ] **Captions, if you want them.** Optional AI-suggested captions. You opt in per request,
      and only a downscaled copy with metadata stripped ever leaves your machine.
- [ ] **Everywhere, eventually.** macOS first, then Linux and Windows. Android, cameras,
      external drives and cloud sources come after that.

## Principles

1. **Local-first.** Your library is a folder on your disk. No account, no server.
2. **Originals are read-only.** Anything that could change or delete a source file is explicit,
   opt-in and confirmed by you.
3. **Private by default.** Nothing leaves your machine unless you send it, and RASTRO shows you
   exactly what is going where before it does.
4. **Portable core, native edges.** Catalog, import, discovery and rendering live in a plain
   Rust core that runs anywhere. Each OS gets a thin adapter for the things only it can do.
5. **Boring storage, sharp UX.** SQLite and plain files underneath, a fast interface on top.

## Architecture

```text
┌─────────────────────────────────────────────────────────────┐
│  Desktop app: Tauri 2 + React / TypeScript                  │
├─────────────────────────────────────────────────────────────┤
│  rastro-core (Rust)                                         │
│  catalog (SQLite) · import · trip discovery · ranking ·     │
│  edit recipes · render / export · AI providers              │
├──────────────────────────────┬──────────────────────────────┤
│  Platform adapters           │  Sources                     │
│  macOS: ImageCaptureCore,    │  iPhone · folders · drives   │
│  ImageIO (Linux/Windows next)│  (later) Android · cloud     │
└──────────────────────────────┴──────────────────────────────┘
```

Significant decisions are recorded as Architecture Decision Records in `docs/adr/`.

## Getting started

There's no app to download yet, so you run it from source. The desktop app imports from your
iPhone, finds your trips and lets you pick the photos worth posting. A command-line tool does
the same from a terminal.

What you'll need:

- macOS 14 or later (Apple silicon or Intel)
- Xcode Command Line Tools
- [Rust](https://rustup.rs) (stable)
- [Node.js](https://nodejs.org) 20 or later (for the desktop app)

```sh
git clone https://github.com/cantoniazzi/rastro && cd rastro
scripts/fetch-geonames.sh          # once: ~30 MB of place names from GeoNames

cd apps/desktop
npm install
npm run tauri dev                  # builds everything, then opens the app
```

Plug in your iPhone, unlock it and click **Import from iPhone**. When the import finishes,
your trips show up, and you can filter them by year, continent or country. Open a trip to see
its photos city by city. Click the circle on a photo to pick it, or open it and press Space.

When you've picked enough, click **Make carousel**:

- Drag photos in the strip to reorder them.
- Drag a photo in the frame to reframe its 4:5 crop, and zoom in.
- Pick a look (Vivid, Warm, Mono…) or fine-tune exposure, contrast, saturation and warmth,
  then use it on every photo.

**Export** copies just those originals from the phone. It saves numbered 1080 × 1350 JPEGs to
`~/Pictures/RASTRO/exports/<carousel>/`, with no location or camera data inside. AirDrop them
to your phone and post.

Prefer the terminal?

```sh
cargo build --release              # also builds the Swift helper

# Plug in your iPhone, unlock it, then:
./target/release/rastro import iphone --from 2025-01-01
./target/release/rastro stats

# Name places offline and find your trips
./target/release/rastro discover
./target/release/rastro trips --continent EU
./target/release/rastro trips --country AR
```

The library lives in `~/Pictures/RASTRO`. To put it somewhere else, set `RASTRO_LIBRARY` (both
the app and the CLI read it) or pass `--library` to the CLI. Importing
reads thumbnails and metadata over the cable and changes nothing on the phone. Run it again
any time: it picks up new photos and updates the ones it already knows.

### Try it without a phone

`scripts/demo-library.sh` builds a demo library from about 40 public-domain photos with
made-up trips to Lisbon and Porto, Rome, and Buenos Aires and Bariloche. The screenshots above
come from it. It downloads the photos from Wikimedia Commons once (credits in
[scripts/demo/README.md](scripts/demo/README.md)), so it needs a network connection the first time.

```sh
scripts/demo-library.sh            # builds ~/Pictures/RASTRO-demo
cd apps/desktop
RASTRO_LIBRARY=~/Pictures/RASTRO-demo npm run tauri dev
```

Under the hood it writes a small manifest and runs `rastro import manifest`, which catalogs
files already in the library from a tab-separated list of names, times and coordinates.

## Roadmap

| Milestone | Scope | Status |
| --- | --- | --- |
| **M0 · Pilot** | iPhone import on macOS, catalog, trip discovery, carousel studio, export, opt-in captions | 🚧 In progress |
| **M1 · Library** | Folders and external drives as sources, managed store, search, map view | Planned |
| **M2 · On-device AI** | Local embeddings for semantic search and near-duplicates, smart crop | Planned |
| **M3 · Cross-platform** | Linux and Windows builds, Android import | Planned |

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow and
conventions, and please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

Found a security or privacy issue? Please don't open a public issue. See [SECURITY.md](SECURITY.md).

## Acknowledgements

Place names come from [GeoNames](https://www.geonames.org), licensed under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The data is downloaded by
`scripts/fetch-geonames.sh` and never leaves your machine; lookups happen offline.

## License

[MIT](LICENSE) © 2026 RASTRO contributors
