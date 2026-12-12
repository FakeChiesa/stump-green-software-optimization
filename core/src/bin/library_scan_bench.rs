use std::{path::PathBuf, sync::Arc, time::Instant};

use globset::GlobSetBuilder;
use stump_core::{
	database::connect_at,
	filesystem::scanner::{walk_library, walk_series, ScanOptions, WalkerCtx},
};

const RUNS: usize = 2000;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let args: Vec<String> = std::env::args().collect();

	let library_path = args
		.get(1)
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("benchmark-library"));

	let db_path = args
		.get(2)
		.cloned()
		.unwrap_or_else(|| "sqlite://library_scan_bench.db?mode=rwc".to_string());

	let conn = Arc::new(connect_at(&db_path).await?);
	let ignore_rules = GlobSetBuilder::new().build()?;

	let start = Instant::now();

	let mut total_directories = 0u64;
	let mut ignored_directories = 0u64;
	let mut total_files = 0u64;
	let mut ignored_files = 0u64;
	let mut skipped_files = 0u64;
	let mut media_to_create = 0u64;
	let mut media_to_visit = 0u64;
	let mut missing_media = 0u64;
	let mut series_to_create = 0u64;
	let mut series_to_visit = 0u64;
	let mut missing_series = 0u64;

	for _ in 0..RUNS {
		let walked_library = walk_library(
			library_path.to_string_lossy().as_ref(),
			WalkerCtx {
				db: conn.clone(),
				ignore_rules: ignore_rules.clone(),
				max_depth: None,
				options: ScanOptions::default(),
			},
		)
		.await?;

		total_directories += walked_library.seen_directories;
		ignored_directories += walked_library.ignored_directories;
		series_to_create += walked_library.series_to_create.len() as u64;
		series_to_visit += walked_library.series_to_visit.len() as u64;
		missing_series += walked_library.missing_series.len() as u64;

		for series_path in walked_library
			.series_to_create
			.into_iter()
			.chain(walked_library.series_to_visit.into_iter())
		{
			let walked_series = walk_series(
				series_path.as_path(),
				WalkerCtx {
					db: conn.clone(),
					ignore_rules: ignore_rules.clone(),
					max_depth: Some(1),
					options: ScanOptions::default(),
				},
			)
			.await?;

			total_files += walked_series.seen_files;
			ignored_files += walked_series.ignored_files;
			skipped_files += walked_series.skipped_files;
			media_to_create += walked_series.media_to_create.len() as u64;
			media_to_visit += walked_series.media_to_visit.len() as u64;
			missing_media += walked_series.missing_media.len() as u64;
		}
	}

	println!("library_path: {}", library_path.display());
	println!("runs: {}", RUNS);
	println!("total_directories: {}", total_directories);
	println!("ignored_directories: {}", ignored_directories);
	println!("series_to_create: {}", series_to_create);
	println!("series_to_visit: {}", series_to_visit);
	println!("missing_series: {}", missing_series);
	println!("total_files: {}", total_files);
	println!("ignored_files: {}", ignored_files);
	println!("skipped_files: {}", skipped_files);
	println!("media_to_create: {}", media_to_create);
	println!("media_to_visit: {}", media_to_visit);
	println!("missing_media: {}", missing_media);
	println!("elapsed_ms: {}", start.elapsed().as_millis());

	Ok(())
}
