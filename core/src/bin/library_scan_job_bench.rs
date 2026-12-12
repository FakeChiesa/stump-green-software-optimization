use std::{path::PathBuf, sync::Arc, time::Instant};

use models::{
	entity::{job, library, library_config, library_scan_record, log, media, series},
	shared::enums::{
		FileStatus, JobStatus, LibraryPattern, LibraryViewMode, ReadingDirection,
		ReadingImageScaleFit, ReadingMode,
	},
};
use sea_orm::{prelude::*, ActiveModelTrait, Set};
use stump_core::{
	config::StumpConfig,
	database::connect_at,
	filesystem::scanner::LibraryScanJob,
	job::{Executor, JobControllerCommand, WorkerCommand, WorkerCtx, WorkerStatusEvent},
	CoreEvent,
};

const LIBRARY_ID: &str = "benchmark-library-id";
const RUNS: usize = 10;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let args: Vec<String> = std::env::args().collect();

	let library_path = args
		.get(1)
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("benchmark-library"));

	let db_file = args
		.get(2)
		.cloned()
		.unwrap_or_else(|| "library_scan_job_bench.db".to_string());

	let db_url = format!("sqlite://{db_file}?mode=rwc");
	let conn = Arc::new(connect_at(&db_url).await?);

	ensure_library_exists(conn.clone(), &library_path).await?;

	let config = Arc::new(StumpConfig::debug());

	let (core_event_tx, _core_event_rx) =
		tokio::sync::broadcast::channel::<CoreEvent>(1024);
	let (job_controller_tx, _job_controller_rx) =
		tokio::sync::mpsc::unbounded_channel::<JobControllerCommand>();
	let (status_tx, status_rx) = async_channel::unbounded::<WorkerStatusEvent>();

	tokio::spawn(async move {
		while let Ok(event) = status_rx.recv().await {
			match event {
				WorkerStatusEvent::StatusRequested(reply_tx) => {
					let _ = reply_tx.send(stump_core::job::WorkerStatus::Running);
				},
				WorkerStatusEvent::StatusChange(_) => {},
			}
		}
	});

	let mut total_elapsed_ms = 0u128;

	for run in 0..RUNS {
		reset_scan_results(conn.clone()).await?;

		let (_commands_tx, commands_rx) = async_channel::unbounded::<WorkerCommand>();

		let mut wrapped_job = LibraryScanJob::new(
			LIBRARY_ID.to_string(),
			library_path.to_string_lossy().to_string(),
			None,
		);

		let job_id = wrapped_job.id().to_string();

		job::ActiveModel {
			id: Set(job_id.clone()),
			name: Set(wrapped_job.name().to_string()),
			description: Set(wrapped_job.description()),
			status: Set(JobStatus::Queued),
			..Default::default()
		}
		.insert(conn.as_ref())
		.await?;

		let ctx = WorkerCtx {
			job_id,
			conn: conn.clone(),
			config: config.clone(),
			core_event_tx: core_event_tx.clone(),
			commands_rx,
			job_controller_tx: job_controller_tx.clone(),
			status_tx: status_tx.clone(),
		};

		let start = Instant::now();

		let output = tokio::time::timeout(
			std::time::Duration::from_secs(120),
			wrapped_job.execute(ctx.clone()),
		)
		.await??;

		let elapsed = start.elapsed();

		wrapped_job.persist_output(ctx, output, elapsed).await?;

		let elapsed_ms = elapsed.as_millis();
		total_elapsed_ms += elapsed_ms;

		println!("run: {}", run + 1);
		println!("elapsed_ms: {}", elapsed_ms);
	}

	println!("library_path: {}", library_path.display());
	println!("runs: {}", RUNS);
	println!("total_elapsed_ms: {}", total_elapsed_ms);
	println!("avg_elapsed_ms: {}", total_elapsed_ms as f64 / RUNS as f64);

	Ok(())
}

async fn reset_scan_results(
	conn: Arc<DatabaseConnection>,
) -> Result<(), Box<dyn std::error::Error>> {
	media::Entity::delete_many().exec(conn.as_ref()).await?;
	series::Entity::delete_many().exec(conn.as_ref()).await?;
	library_scan_record::Entity::delete_many()
		.exec(conn.as_ref())
		.await?;
	log::Entity::delete_many().exec(conn.as_ref()).await?;
	job::Entity::delete_many().exec(conn.as_ref()).await?;

	library::Entity::update_many()
		.col_expr(library::Column::LastScannedAt, Expr::value(None::<String>))
		.filter(library::Column::Id.eq(LIBRARY_ID.to_string()))
		.exec(conn.as_ref())
		.await?;

	Ok(())
}

async fn ensure_library_exists(
	conn: Arc<DatabaseConnection>,
	library_path: &PathBuf,
) -> Result<(), Box<dyn std::error::Error>> {
	let existing = library::Entity::find_by_id(LIBRARY_ID.to_string())
		.one(conn.as_ref())
		.await?;

	if existing.is_some() {
		return Ok(());
	}

	let config_insert = library_config::ActiveModel {
		convert_rar_to_zip: Set(false),
		hard_delete_conversions: Set(false),
		default_reading_dir: Set(ReadingDirection::default()),
		default_reading_mode: Set(ReadingMode::default()),
		default_reading_image_scale_fit: Set(ReadingImageScaleFit::default()),
		generate_file_hashes: Set(false),
		generate_koreader_hashes: Set(false),
		process_metadata: Set(false),
		watch: Set(false),
		library_pattern: Set(LibraryPattern::SeriesBased),
		default_library_view_mode: Set(LibraryViewMode::default()),
		hide_series_view: Set(false),
		skip_book_overview: Set(false),
		thumbnail_config: Set(None),
		process_thumbnail_colors_even_without_config: Set(false),
		ignore_rules: Set(None),
		library_id: Set(Some(LIBRARY_ID.to_string())),
		..Default::default()
	}
	.insert(conn.as_ref())
	.await?;

	library::ActiveModel {
		id: Set(LIBRARY_ID.to_string()),
		name: Set("Benchmark Library".to_string()),
		description: Set(None),
		path: Set(library_path.to_string_lossy().to_string()),
		status: Set(FileStatus::Ready),
		thumbnail_meta: Set(None),
		thumbnail_path: Set(None),
		emoji: Set(None),
		config_id: Set(config_insert.id),
		last_scanned_at: Set(None),
		..Default::default()
	}
	.insert(conn.as_ref())
	.await?;

	Ok(())
}
