//! `rastro`: command-line interface for RASTRO, for development and scripting.

use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::NaiveDate;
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
}

#[derive(Subcommand)]
enum ImportSource {
    /// Import from an iPhone connected over USB (macOS only). Nothing on the phone changes.
    Iphone(IphoneArgs),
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
        Command::Stats => {}
    }
    print_stats(&library)
}

fn default_library() -> Result<PathBuf> {
    let home = std::env::home_dir().context("couldn't find your home folder; pass --library")?;
    Ok(home.join("Pictures").join("RASTRO"))
}

#[cfg(target_os = "macos")]
fn import_iphone(library: &mut Library, args: &IphoneArgs) -> Result<()> {
    use std::io::Write;
    use std::path::Path;

    use anyhow::bail;
    use rastro_core::SourceKind;
    use rastro_macos::{Helper, Record, ScanOptions};

    let helper = Helper::locate()?;
    let options = ScanOptions {
        from: args.from,
        to: args.to,
        thumbnails_dir: Some(library.thumbnails_dir()),
        limit: args.limit,
        concurrency: args.concurrency,
        ..ScanOptions::default()
    };
    let mut stream = helper.scan(&options)?;
    let mut source = None;
    let mut items = Vec::new();
    let (mut expected, mut skipped, mut thumb_errors, mut meta_errors) = (0, 0, 0, 0);
    let mut stderr = std::io::stderr();

    for record in &mut stream {
        match record? {
            Record::Status { message, .. } => eprintln!("{message}"),
            Record::Device {
                name, device_id, ..
            } => {
                let external_id = device_id.unwrap_or_else(|| name.clone());
                source = Some(library.catalog().upsert_source(
                    SourceKind::Iphone,
                    &external_id,
                    &name,
                )?);
                eprintln!("Connected to {name}");
            }
            Record::Catalog {
                total, selected, ..
            } => {
                expected = selected;
                eprintln!("{selected} of {total} items on the phone are in range");
            }
            Record::Item(item) => {
                thumb_errors += usize::from(item.thumb_error.is_some());
                meta_errors += usize::from(item.meta_error.is_some());
                let thumbnail = item
                    .thumb
                    .as_deref()
                    .and_then(|path| library.relative_path(Path::new(path)));
                match item.to_source_item(thumbnail) {
                    Some(source_item) => items.push(source_item),
                    None => skipped += 1,
                }
                let done = items.len() + skipped;
                if done % 25 == 0 || done as u64 == expected {
                    let _ = write!(stderr, "\rReading {done}/{expected}");
                    let _ = stderr.flush();
                }
            }
            Record::Error { message, .. } => bail!(message),
            _ => {}
        }
    }
    eprintln!();
    stream.finish()?;

    let source = source.context("the phone was never identified")?;
    let summary = library.catalog_mut().import(source, &items)?;
    eprintln!(
        "Imported {} files: {} new assets, {} updated{}",
        items.len(),
        summary.assets_created,
        summary.assets_updated,
        if skipped > 0 {
            format!(", {skipped} unsupported files skipped")
        } else {
            String::new()
        }
    );
    if thumb_errors + meta_errors > 0 {
        eprintln!(
            "{thumb_errors} thumbnails and {meta_errors} metadata reads failed; run the import again to retry"
        );
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn import_iphone(_library: &mut Library, _args: &IphoneArgs) -> Result<()> {
    anyhow::bail!("importing from an iPhone is only supported on macOS for now")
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
