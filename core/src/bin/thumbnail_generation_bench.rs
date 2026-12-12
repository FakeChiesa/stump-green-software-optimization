use std::{path::PathBuf, sync::Arc, time::Instant};

use futures::{stream::FuturesUnordered, StreamExt};
use models::{
	entity::{job, library, library_config, media},
	shared::{
		enums::{
			FileStatus, JobStatus, LibraryPattern, LibraryViewMode, ReadingDirection,
			ReadingImageScaleFit, ReadingMode,
		},
		image_processor_options::{ImageProcessorOptions, SupportedImageFormat},
	},
};
use sea_orm::{prelude::*, ActiveModelTrait, EntityTrait, QuerySelect, Set};
use stump_core::{
	config::StumpConfig,
	database::connect_at,
	filesystem::{
		image::{generate_book_thumbnail, GenerateThumbnailOptions},
		scanner::LibraryScanJob,
	},
	job::{Executor, JobControllerCommand, WorkerCommand, WorkerCtx, WorkerStatusEvent},
	CoreEvent,
};

const LIBRARY_ID: &str = "benchmark-library-id";
const RUNS: usize = 1;
const MAX_BOOKS: usize = 500;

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
		.unwrap_or_else(|| "thumbnail_generation_bench.db".to_string());

	let db_url = format!("sqlite://{db_file}?mode=rwc");
	let conn = Arc::new(connect_at(&db_url).await?);

	let mut config_value = StumpConfig::debug();
	let pdfium_path = args
		.get(3)
		.cloned()
		.unwrap_or_else(|| "pdfium/lib/libpdfium.dylib".to_string());

	let thumbnail_concurrency = args
		.get(4)
		.and_then(|value| value.parse::<usize>().ok())
		.unwrap_or(config_value.max_thumbnail_concurrency)
		.max(1);

	config_value.pdfium_path = Some(pdfium_path.clone());

	config_value.max_thumbnail_concurrency = thumbnail_concurrency;

	let config = Arc::new(config_value);

	println!("pdfium_path: {}", pdfium_path);

	println!("max_thumbnail_concurrency: {}", thumbnail_concurrency);

	ensure_library_exists(conn.clone(), &library_path).await?;
	run_library_scan_once(conn.clone(), config.clone(), &library_path).await?;

	let mut books = media::Entity::find()
		.select_only()
		.columns(media::MediaThumbSelect::columns())
		.into_model::<media::MediaThumbSelect>()
		.all(conn.as_ref())
		.await?;

	books.truncate(MAX_BOOKS);

	println!("library_path: {}", library_path.display());
	println!("books: {}", books.len());

	let mut total_elapsed_ms = 0u128;
	let mut total_generated = 0u64;
	let mut total_errors = 0u64;

	for run in 0..RUNS {
		reset_thumbnails(conn.clone(), config.clone()).await?;

		let start = Instant::now();

		let (generated, errors) =
			generate_all_thumbnails(&books, conn.clone(), config.as_ref().clone()).await;

		let elapsed = start.elapsed();
		let elapsed_ms = elapsed.as_millis();

		total_elapsed_ms += elapsed_ms;
		total_generated += generated;
		total_errors += errors;

		println!("run: {}", run + 1);
		println!("generated_thumbnails: {}", generated);
		println!("errors: {}", errors);
		println!("elapsed_ms: {}", elapsed_ms);
	}

	println!("runs: {}", RUNS);
	println!("total_elapsed_ms: {}", total_elapsed_ms);
	println!("avg_elapsed_ms: {}", total_elapsed_ms as f64 / RUNS as f64);
	println!("total_generated_thumbnails: {}", total_generated);
	println!("total_errors: {}", total_errors);

	Ok(())
}

async fn run_library_scan_once(
	conn: Arc<DatabaseConnection>,
	config: Arc<StumpConfig>,
	library_path: &PathBuf,
) -> Result<(), Box<dyn std::error::Error>> {
	let already_scanned = media::Entity::find()
		.limit(1)
		.one(conn.as_ref())
		.await?
		.is_some();

	if already_scanned {
		return Ok(());
	}

	let (core_event_tx, _core_event_rx) =
		tokio::sync::broadcast::channel::<CoreEvent>(1024);
	let (job_controller_tx, _job_controller_rx) =
		tokio::sync::mpsc::unbounded_channel::<JobControllerCommand>();
	let (_commands_tx, commands_rx) = async_channel::unbounded::<WorkerCommand>();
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
		config,
		core_event_tx,
		commands_rx,
		job_controller_tx,
		status_tx,
	};

	println!("Running setup library scan...");

	let start = Instant::now();
	let output = tokio::time::timeout(
		std::time::Duration::from_secs(120),
		wrapped_job.execute(ctx.clone()),
	)
	.await??;
	let elapsed = start.elapsed();

	wrapped_job.persist_output(ctx, output, elapsed).await?;

	println!("Setup library scan finished in {} ms", elapsed.as_millis());

	Ok(())
}

async fn generate_all_thumbnails(
	books: &[media::MediaThumbSelect],
	conn: Arc<DatabaseConnection>,
	config: StumpConfig,
) -> (u64, u64) {
	let max_concurrency = config.max_thumbnail_concurrency.max(1);
	let mut generated = 0u64;
	let mut errors = 0u64;

	for chunk in books.chunks(max_concurrency) {
		let mut futures = FuturesUnordered::new();

		for book in chunk {
			let options = GenerateThumbnailOptions {
				image_options: ImageProcessorOptions {
					format: SupportedImageFormat::Jpeg,
					page: Some(1),
					..Default::default()
				},
				core_config: config.clone(),
				force_regen: true,
				filename: None,
			};

			futures.push(generate_book_thumbnail(book, conn.as_ref(), options));
		}

		while let Some(result) = futures.next().await {
			match result {
				Ok((_thumbnail, _path, did_generate)) => {
					if did_generate {
						generated += 1;
					}
				},
				Err(error) => {
					errors += 1;
					tracing::debug!(?error, "Thumbnail generation failed");
				},
			}
		}
	}

	(generated, errors)
}

async fn reset_thumbnails(
	conn: Arc<DatabaseConnection>,
	config: Arc<StumpConfig>,
) -> Result<(), Box<dyn std::error::Error>> {
	let thumbnails_dir = config.get_thumbnails_dir();

	if thumbnails_dir.exists() {
		tokio::fs::remove_dir_all(&thumbnails_dir).await?;
	}

	tokio::fs::create_dir_all(&thumbnails_dir).await?;

	media::Entity::update_many()
		.col_expr(media::Column::ThumbnailPath, Expr::value(None::<String>))
		.col_expr(
			media::Column::ThumbnailMeta,
			Expr::value(None::<models::shared::image::ImageMetadata>),
		)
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
