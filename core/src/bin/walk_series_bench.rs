use std::{path::PathBuf, sync::Arc, time::Instant};

use globset::GlobSetBuilder;
use stump_core::{
	config::StumpConfig,
	database::connect_at,
	filesystem::scanner::{walk_series, ScanOptions, WalkerCtx},
};

const RUNS: usize = 2000;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let args: Vec<String> = std::env::args().collect();

	let path = args
		.get(1)
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("benchmark-library/series1"));

	let db_path = args
		.get(2)
		.cloned()
		.unwrap_or_else(|| "sqlite://walk_series_bench.db?mode=rwc".to_string());

	let conn = Arc::new(connect_at(&db_path).await?);

	let ignore_rules = GlobSetBuilder::new().build()?;
	let config = StumpConfig::debug();

	let start = Instant::now();

	let mut total_seen_files = 0;
	let mut total_ignored_files = 0;
	let mut total_skipped_files = 0;
	let mut total_create = 0;
	let mut total_visit = 0;
	let mut total_missing = 0;

	for _ in 0..RUNS {
		let result = walk_series(
			path.as_path(),
			WalkerCtx {
				db: conn.clone(),
				ignore_rules: ignore_rules.clone(),
				max_depth: None,
				options: ScanOptions::default(),
			},
		)
		.await?;

		total_seen_files += result.seen_files;
		total_ignored_files += result.ignored_files;
		total_skipped_files += result.skipped_files;
		total_create += result.media_to_create.len() as u64;
		total_visit += result.media_to_visit.len() as u64;
		total_missing += result.missing_media.len() as u64;
	}

	println!("path: {}", path.display());
	println!("runs: {}", RUNS);
	println!("seen_files: {}", total_seen_files);
	println!("ignored_files: {}", total_ignored_files);
	println!("skipped_files: {}", total_skipped_files);
	println!("media_to_create: {}", total_create);
	println!("media_to_visit: {}", total_visit);
	println!("missing_media: {}", total_missing);
	println!("elapsed_ms: {}", start.elapsed().as_millis());

	drop(config);

	Ok(())
}
