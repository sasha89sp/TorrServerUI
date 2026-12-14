use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use asrx_p2p::storage::{
    build_index_zst_from_csv, build_index_zst_from_jacred_filedb, build_index_zst_from_xml,
    IndexBuildReport,
};
use asrx_p2p::updater::IndexSnapshotManifest;
use chrono::Utc;
use tracing::info;

struct CliArgs {
    format: String,
    input: PathBuf,
    output: PathBuf,
    pack_id: String,
    tracker: String,
    level: i32,
    manifest_out: Option<PathBuf>,
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("index_builder error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args = parse_args()?;
    info!(
        format = %args.format,
        input = %args.input.display(),
        output = %args.output.display(),
        pack = %args.pack_id,
        "Building AsrX offline torrent index snapshot"
    );

    let report: IndexBuildReport = match args.format.as_str() {
        "jacred" | "filedb" | "json" => build_index_zst_from_jacred_filedb(
            &args.input,
            &args.output,
            &args.pack_id,
            args.level,
        )?,
        "csv" | "tsv" => build_index_zst_from_csv(
            &args.input,
            &args.output,
            &args.tracker,
            &args.pack_id,
            args.level,
        )?,
        "xml" => build_index_zst_from_xml(
            &args.input,
            &args.output,
            &args.tracker,
            &args.pack_id,
            args.level,
        )?,
        other => bail!("unsupported --format '{other}' (expected: jacred | xml | csv)"),
    };

    info!(
        records = report.record_count,
        size_bytes = report.zst_size_bytes,
        blake3 = %report.blake3_hex,
        output = %report.output_path.display(),
        "Offline index snapshot created successfully"
    );

    if let Some(manifest_path) = args.manifest_out {
        let manifest = IndexSnapshotManifest {
            snapshot_id: format!("{}-{}", report.pack_id, Utc::now().format("%Y%m%d")),
            epoch: 1,
            pack_id: report.pack_id,
            zst_blake3: report.blake3_hex,
            zst_size_bytes: report.zst_size_bytes,
            record_count: report.record_count,
            mirrors: Vec::new(),
            p2p_blob_hash: None,
        };
        let json = serde_json::to_string_pretty(&manifest)?;
        std::fs::write(&manifest_path, json).with_context(|| {
            format!("failed to write manifest to {}", manifest_path.display())
        })?;
        info!(manifest = %manifest_path.display(), "Wrote IndexSnapshotManifest JSON");
    }
    Ok(())
}

fn parse_args() -> Result<CliArgs> {
    let mut format = String::new();
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut pack_id = "base".to_string();
    let mut tracker = "rutor".to_string();
    let mut level = 9i32;
    let mut manifest_out: Option<PathBuf> = None;

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--format" | "-f" => format = it.next().context("missing value for --format")?,
            "--input" | "-i" => input = Some(PathBuf::from(it.next().context("missing --input")?)),
            "--output" | "-o" => {
                output = Some(PathBuf::from(it.next().context("missing --output")?))
            }
            "--pack" => pack_id = it.next().context("missing value for --pack")?,
            "--tracker" => tracker = it.next().context("missing value for --tracker")?,
            "--level" => {
                level = it
                    .next()
                    .context("missing value for --level")?
                    .parse::<i32>()
                    .context("--level must be integer 1..19")?;
            }
            "--manifest" => {
                manifest_out = Some(PathBuf::from(it.next().context("missing --manifest")?))
            }
            "--help" | "-h" => {
                println!(
                    "AsrX index_builder — сборка torrents_index.db.zst\n\
                     Usage:\n  \
                     index_builder --format <jacred|xml|csv> --input <path> --output <torrents_index.db.zst> [--pack base] [--tracker rutor] [--level 9] [--manifest manifest.json]"
                );
                std::process::exit(0);
            }
            other => bail!("unknown argument: {other}"),
        }
    }

    if format.is_empty() {
        bail!("--format <jacred|xml|csv> is required");
    }
    let input = input.context("--input <path> is required")?;
    let output = output.context("--output <torrents_index.db.zst> is required")?;
    Ok(CliArgs {
        format: format.to_ascii_lowercase(),
        input,
        output,
        pack_id,
        tracker,
        level,
        manifest_out,
    })
}
