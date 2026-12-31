//! `rastro`: command-line interface for RASTRO, for development and scripting.

use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use clap::{Args, Parser, Subcommand};
use rastro_core::Library;

#[derive(Parser)]
#[command(
    name = "rastro",
    version,
    about = "Rescue, sort and post your camera roll."
)]
struct Cli {
    /// Library folder. Defaults to ~/Pictures/RASTRO.
    #[arg(long, global = true, env = "RASTRO_LIBRARY")]
    library: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Import photos and videos into the library.
    Import {
        #[command(subcommand)]
        source: ImportSource,
    },
    /// Summarize what's in the library.
    Stats,
    /// Name places offline and find trips (needs scripts/fetch-geonames.sh once).
    Discover {
        /// Folder with GeoNames cities1000.txt and countryInfo.txt.
        #[arg(long, env = "RASTRO_GEODATA")]
        geodata: Option<PathBuf>,
    },
    /// List the trips found by `discover`.
    Trips(TripsArgs),
}

#[derive(Args)]
struct TripsArgs {
    /// Only trips that touched this continent (EU, SA, NA, AS, AF, OC).
    #[arg(long)]
    continent: Option<String>,
    /// Only trips that touched this country (ISO code, e.g. AR).
    #[arg(long)]
    country: Option<String>,
    /// Hide trips with fewer photos than this.
    #[arg(long, default_value_t = 10)]
    min_photos: u64,
}

#[derive(Subcommand)]
enum ImportSource {
    /// Import from an iPhone connected over USB (macOS only). Nothing on the phone changes.
    Iphone(IphoneArgs),
    /// Register files already inside the library, with the dates and places a manifest gives
    /// them. Used to build demo and test libraries; see scripts/demo-library.sh.
    Manifest {
        /// Tab-separated manifest (format in rastro_core::manifest).
        file: PathBuf,
    },
}

#[derive(Args)]
struct IphoneArgs {
    /// First capture date to import (YYYY-MM-DD).
    #[arg(long)]
    from: Option<NaiveDate>,
    /// Import captures before this date (YYYY-MM-DD, exclusive).
    #[arg(long)]
    to: Option<NaiveDate>,
    /// Import only a sample of this many items, spread across the range.
    #[arg(long)]
    limit: Option<u32>,
    /// Requests in flight against the phone.
    #[arg(long, default_value_t = 8)]
    concurrency: u32,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let root = match cli.library {
        Some(path) => path,
        None => default_library()?,
    };
    let mut library = Library::open(&root)
        .with_context(|| format!("couldn't open the library at {}", root.display()))?;
    match cli.command {
        Command::Import {
            source: ImportSource::Iphone(args),
        } => import_iphone(&mut library, &args)?,
        Command::Import {
            source: ImportSource::Manifest { file },
        } => import_manifest(&mut library, &file)?,
        Command::Stats => {}
        Command::Discover { geodata } => return discover(&mut library, geodata),
        Command::Trips(args) => return print_trips(&library, &args),
    }
    print_stats(&library)
}

fn discover(library: &mut Library, geodata: Option<PathBuf>) -> Result<()> {
    use rastro_core::discovery::{self, Params};
    use rastro_core::geo::Gazetteer;

    let dir = geodata.unwrap_or_else(|| {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/geonames"))
    });
    let gazetteer = Gazetteer::load(&dir).with_context(|| {
        format!(
            "GeoNames data not found in {}; run scripts/fetch-geonames.sh first",
            dir.display()
        )
    })?;
    eprintln!("Loaded {} places", gazetteer.len());
    let summary = discovery::run(library.catalog_mut(), &gazetteer, Params::default())?;
    eprintln!(
        "Named {} photos ({} too far from any town); found {} trips",
        summary.named, summary.unnamed, summary.trips
    );
    if !summary.home_found {
        eprintln!("No geotagged photos yet, so home and trips can't be found");
    }
    Ok(())
}

fn print_trips(library: &Library, args: &TripsArgs) -> Result<()> {
    let wanted = |codes: &[String], filter: &Option<String>| {
        filter
            .as_ref()
            .is_none_or(|code| codes.iter().any(|c| c.eq_ignore_ascii_case(code)))
    };
    let trips: Vec<_> = library
        .catalog()
        .trips()?
        .into_iter()
        .filter(|trip| trip.asset_count >= args.min_photos)
        .filter(|trip| wanted(&trip.continents, &args.continent))
        .filter(|trip| wanted(&trip.countries, &args.country))
        .collect();
    if trips.is_empty() {
        println!("No trips match. Run `rastro discover` after importing.");
    }
    for trip in &trips {
        let days = (trip.end - trip.start).num_days() + 1;
        println!(
            "#{:<3} {}  ·  {} – {}  ·  {} days, {} photos",
            trip.id,
            trip.name,
            trip.start.format(if trip.start.year() == trip.end.year() {
                "%b %-d"
            } else {
                "%b %-d, %Y"
            }),
            trip.end.format("%b %-d, %Y"),
            days,
            trip.asset_count
        );
        let stops: Vec<String> = trip
            .stops
            .iter()
            .take(8)
            .map(|stop| format!("{} {}", stop.city, stop.asset_count))
            .collect();
        let more = trip.stops.len().saturating_sub(8);
        println!(
            "     {}{}",
            stops.join(" · "),
            if more > 0 {
                format!(" · +{more} more")
            } else {
                String::new()
            }
        );
    }
    Ok(())
}

fn default_library() -> Result<PathBuf> {
    let home = std::env::home_dir().context("couldn't find your home folder; pass --library")?;
    Ok(home.join("Pictures").join("RASTRO"))
}

#[cfg(target_os = "macos")]
fn import_iphone(library: &mut Library, args: &IphoneArgs) -> Result<()> {
    use std::io::Write;

    use rastro_macos::{Helper, ScanEvent, ScanOptions, ingest, scan_iphone};

    let helper = Helper::locate()?;
    let options = ScanOptions {
        from: args.from,
        to: args.to,
        thumbnails_dir: Some(library.thumbnails_dir()),
        limit: args.limit,
        concurrency: args.concurrency,
        ..ScanOptions::default()
    };
    let scan = scan_iphone(&helper, &options, |event| match event {
        ScanEvent::Status { message, .. } => eprintln!("{message}"),
        ScanEvent::Device { name } => eprintln!("Connected to {name}"),
        ScanEvent::Catalog { selected, total } => {
            eprintln!("{selected} of {total} items on the phone are in range");
        }
        ScanEvent::Progress { done, total } => {
            let mut stderr = std::io::stderr();
            let _ = write!(stderr, "\rReading {done}/{total}");
            let _ = stderr.flush();
        }
    })?;
    eprintln!();

    let report = ingest(library, &scan)?;
    eprintln!(
        "Imported {} files: {} new assets, {} updated{}",
        report.files,
        report.summary.assets_created,
        report.summary.assets_updated,
        if report.skipped > 0 {
            format!(", {} unsupported files skipped", report.skipped)
        } else {
            String::new()
        }
    );
    if report.thumbnail_errors + report.metadata_errors > 0 {
        eprintln!(
            "{} thumbnails and {} metadata reads failed; run the import again to retry",
            report.thumbnail_errors, report.metadata_errors
        );
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn import_iphone(_library: &mut Library, _args: &IphoneArgs) -> Result<()> {
    anyhow::bail!("importing from an iPhone is only supported on macOS for now")
}

fn import_manifest(library: &mut Library, file: &std::path::Path) -> Result<()> {
    let text = std::fs::read_to_string(file)
        .with_context(|| format!("couldn't read {}", file.display()))?;
    let entries = rastro_core::manifest::parse(&text)?;
    let summary = rastro_core::manifest::import(library, &entries)?;
    println!(
        "Imported {} files: {} new assets, {} updated.",
        entries.len(),
        summary.assets_created,
        summary.assets_updated
    );
    Ok(())
}

fn print_stats(library: &Library) -> Result<()> {
    let stats = library.catalog().stats()?;
    let percent = |part: u64| (part * 100).checked_div(stats.assets).unwrap_or(0);
    println!("Library: {}", library.root().display());
    println!(
        "{} assets: {} photos, {} Live Photos, {} videos",
        stats.assets, stats.photos, stats.live_photos, stats.videos
    );
    println!(
        "{}% with location, {}% with exact local time",
        percent(stats.with_location),
        percent(stats.with_exact_time)
    );
    if !stats.per_month.is_empty() {
        println!();
        let max = stats
            .per_month
            .iter()
            .map(|(_, count)| *count)
            .max()
            .unwrap_or(1);
        for (month, count) in &stats.per_month {
            let bar = "█".repeat(((count * 40).div_ceil(max)) as usize);
            println!("{month}  {count:>5}  {bar}");
        }
    }
    Ok(())
}
