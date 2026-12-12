use std::path::PathBuf;
use std::time::Instant;

use stump_core::filesystem::PathUtils;
use walkdir::WalkDir;

const RUNS: usize = 2000;

fn main() {
	let args: Vec<String> = std::env::args().collect();

	let path = args
		.get(1)
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("benchmark-library"));

	let start = Instant::now();

	let mut supported_files = 0usize;
	let mut seen_files = 0usize;

	for _ in 0..RUNS {
		for entry in WalkDir::new(&path).into_iter().filter_map(Result::ok) {
			let entry_path = entry.path();

			if entry_path.is_file() {
				seen_files += 1;

				if entry_path.is_supported() {
					supported_files += 1;
				}
			}
		}
	}

	println!("path: {}", path.display());
	println!("runs: {}", RUNS);
	println!("seen_files: {}", seen_files);
	println!("supported_files: {}", supported_files);
	println!("elapsed_ms: {}", start.elapsed().as_millis());
}
