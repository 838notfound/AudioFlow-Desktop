pub mod binaries;
pub mod db;
pub mod downloader;
pub mod error;
pub mod models;
pub mod platform;
pub mod search;
pub mod templates;

use binaries::BinaryManager;
use db::Database;
use downloader::DownloadManager;
use error::Result;
use models::EventSink;
use platform::AppPaths;
use search::SearchEngine;
use std::sync::Arc;
use std::time::Duration;

/// Aggregates all shared core services for `src-tauri` or headless runners.
#[derive(Clone)]
pub struct AudioFlowCore {
    pub paths: AppPaths,
    pub db: Arc<Database>,
    pub binaries: Arc<BinaryManager>,
    pub search: Arc<SearchEngine>,
    pub downloads: DownloadManager,
}

impl AudioFlowCore {
    pub fn initialize(sink: Arc<dyn EventSink>) -> Result<Self> {
        let paths = AppPaths::resolve()?;
        let db = Arc::new(Database::open(
            &paths.db_path,
            paths.default_output_dir.to_string_lossy().into_owned(),
        )?);
        let recovered = db.recover_stale_downloads()?;
        if recovered > 0 {
            tracing::info!(recovered, "Recovered interrupted downloads back to queue");
        }

        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(60))
            .build()?;

        let binaries = Arc::new(BinaryManager::new(paths.clone(), http.clone()));
        let search = Arc::new(SearchEngine::new(http, binaries.clone()));
        let downloads = DownloadManager::new(
            paths.clone(),
            db.clone(),
            binaries.clone(),
            search.clone(),
            sink,
        );
        downloads.start_worker();

        Ok(Self {
            paths,
            db,
            binaries,
            search,
            downloads,
        })
    }
}
