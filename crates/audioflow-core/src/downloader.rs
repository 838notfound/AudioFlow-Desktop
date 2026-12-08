use crate::binaries::{BinaryKind, BinaryManager};
use crate::db::Database;
use crate::error::{AudioFlowError, Result};
use crate::models::{
    AppSettings, AudioFormat, AudioQuality, BatchEnqueueFailure, BatchEnqueueResult, BinaryStatus,
    CollisionPolicy, CoreEvent, DownloadItem, DownloadStatus, EventSink, PlaylistPreview,
    QueueBackupEntry, SearchResultItem, UpdateChannel,
};
use crate::platform::{
    move_file_cross_device, sanitize_filename, spawn_managed, unique_output_path, AppPaths,
};
use crate::search::{derive_artist, SearchEngine};
use crate::templates::{render_target_path, TemplateContext};
use futures_util::stream::{self, StreamExt};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{Notify, Semaphore};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

struct ActiveJobControl {
    token: CancellationToken,
    pausing: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct DownloadManager {
    paths: AppPaths,
    db: Arc<Database>,
    binaries: Arc<BinaryManager>,
    search: Arc<SearchEngine>,
    sink: Arc<dyn EventSink>,
    wake_notify: Arc<Notify>,
    idle_notify: Arc<Notify>,
    paused: Arc<AtomicBool>,
    active_jobs: Arc<Mutex<HashMap<i64, ActiveJobControl>>>,
    batch_completed: Arc<AtomicUsize>,
    batch_failed: Arc<AtomicUsize>,
}

enum JobOutcome {
    Completed(PathBuf, u64),
    Paused,
    Cancelled,
}

impl DownloadManager {
    pub fn new(
        paths: AppPaths,
        db: Arc<Database>,
        binaries: Arc<BinaryManager>,
        search: Arc<SearchEngine>,
        sink: Arc<dyn EventSink>,
    ) -> Self {
        Self {
            paths,
            db,
            binaries,
            search,
            sink,
            wake_notify: Arc::new(Notify::new()),
            idle_notify: Arc::new(Notify::new()),
            paused: Arc::new(AtomicBool::new(false)),
            active_jobs: Arc::new(Mutex::new(HashMap::new())),
            batch_completed: Arc::new(AtomicUsize::new(0)),
            batch_failed: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    pub fn set_paused(&self, paused: bool) -> bool {
        let prev = self.paused.swap(paused, Ordering::AcqRel);
        if prev != paused {
            self.sink.emit(CoreEvent::QueuePausedChanged(paused));
        }
        if !paused {
            self.wake_notify.notify_one();
        }
        paused
    }

    pub fn notify_scheduler(&self) {
        self.wake_notify.notify_one();
    }

    async fn wait_until_idle(&self) {
        loop {
            let empty = self
                .active_jobs
                .lock()
                .expect("jobs mutex poisoned")
                .is_empty();
            if empty {
                return;
            }
            self.idle_notify.notified().await;
        }
    }

    /// Launches the configurable concurrent worker scheduler (`1..=5` parallel tasks).
    pub fn start_worker(&self) {
        let manager = self.clone();
        tokio::spawn(async move {
            loop {
                if manager.is_paused() {
                    manager.wake_notify.notified().await;
                    continue;
                }

                let max_concurrent = manager
                    .db
                    .get_settings()
                    .map(|s| s.concurrent_downloads.clamp(1, 5) as usize)
                    .unwrap_or(1);

                let active_count = manager
                    .active_jobs
                    .lock()
                    .expect("jobs mutex poisoned")
                    .len();

                if active_count >= max_concurrent {
                    manager.wake_notify.notified().await;
                    continue;
                }

                match manager.db.next_queued_item() {
                    Ok(Some(mut item)) => {
                        let settings = match manager.db.get_settings() {
                            Ok(s) => s,
                            Err(err) => {
                                manager.mark_failed(&mut item, err.to_string());
                                continue;
                            }
                        };

                        let token = CancellationToken::new();
                        let pausing = Arc::new(AtomicBool::new(false));
                        {
                            let mut jobs = manager.active_jobs.lock().expect("jobs mutex poisoned");
                            if jobs.contains_key(&item.id) {
                                continue;
                            }
                            jobs.insert(
                                item.id,
                                ActiveJobControl {
                                    token: token.clone(),
                                    pausing: pausing.clone(),
                                },
                            );
                        }

                        item.status = DownloadStatus::Downloading;
                        if item.progress < 2.0 {
                            item.progress = 2.0;
                        }
                        item.speed_text = "Connecting...".into();
                        item.eta_text.clear();
                        item.error_message = None;
                        if let Ok(updated) = manager.db.update_item(&item) {
                            item = updated;
                            manager.sink.emit(CoreEvent::DownloadUpdated(item.clone()));
                        }

                        let runner = manager.clone();
                        tokio::spawn(async move {
                            runner
                                .run_spawned_item(item, settings, token, pausing)
                                .await;
                        });
                    }
                    Ok(None) => {
                        manager.wake_notify.notified().await;
                    }
                    Err(err) => {
                        error!(error = %err, "Failed to poll download queue");
                        tokio::time::sleep(Duration::from_secs(2)).await;
                    }
                }
            }
        });
    }

    async fn run_spawned_item(
        &self,
        mut item: DownloadItem,
        settings: AppSettings,
        cancel_token: CancellationToken,
        pausing: Arc<AtomicBool>,
    ) {
        let outcome = self
            .run_yt_dlp(&item, &settings, &cancel_token, &pausing)
            .await;

        let remaining_active = {
            let mut jobs = self.active_jobs.lock().expect("jobs mutex poisoned");
            jobs.remove(&item.id);
            jobs.len()
        };
        self.idle_notify.notify_waiters();

        match outcome {
            Ok(JobOutcome::Completed(final_path, file_size)) => {
                item.status = DownloadStatus::Completed;
                item.progress = 100.0;
                item.speed_text.clear();
                item.eta_text.clear();
                item.output_path = Some(final_path.to_string_lossy().into_owned());
                item.file_size_bytes = file_size;
                item.error_message = None;
                if let Ok(saved) = self.db.update_item(&item) {
                    self.sink.emit(CoreEvent::DownloadUpdated(saved));
                }
                self.batch_completed.fetch_add(1, Ordering::Relaxed);
                info!(id = item.id, path = %final_path.display(), "Download completed");
            }
            Ok(JobOutcome::Paused) => {
                if let Ok(Some(mut existing)) = self.db.get_item(item.id) {
                    existing.status = DownloadStatus::Paused;
                    existing.speed_text = "Paused".into();
                    existing.eta_text.clear();
                    if let Ok(saved) = self.db.update_item(&existing) {
                        self.sink.emit(CoreEvent::DownloadUpdated(saved));
                    }
                }
            }
            Ok(JobOutcome::Cancelled) => {
                if let Ok(Some(mut existing)) = self.db.get_item(item.id) {
                    existing.status = DownloadStatus::Cancelled;
                    existing.speed_text.clear();
                    existing.eta_text.clear();
                    if let Ok(saved) = self.db.update_item(&existing) {
                        self.sink.emit(CoreEvent::DownloadUpdated(saved));
                    }
                }
            }
            Err(err) => {
                warn!(id = item.id, error = %err, "Download failed");
                self.mark_failed(&mut item, err.to_string());
                self.batch_failed.fetch_add(1, Ordering::Relaxed);
            }
        }

        self.wake_notify.notify_one();

        if remaining_active == 0 && !self.is_paused() {
            if let Ok(None) = self.db.next_queued_item() {
                let completed = self.batch_completed.swap(0, Ordering::AcqRel);
                let failed = self.batch_failed.swap(0, Ordering::AcqRel);
                if completed + failed > 0 {
                    self.sink
                        .emit(CoreEvent::QueueBatchIdle { completed, failed });
                }
            }
        }
    }

    pub async fn search_and_enqueue(
        &self,
        query: &str,
        profile_id: Option<String>,
    ) -> Result<DownloadItem> {
        let settings = self.db.get_settings()?;
        let results = self
            .search
            .search_tracks(
                query,
                8,
                settings.search_full_youtube,
                settings.prefer_system_binaries,
            )
            .await?;

        let (fmt, qual, resolved_profile) =
            self.resolve_format_spec(profile_id.as_deref(), &settings);
        self.insert_search_result(
            query.trim(),
            &results,
            None,
            None,
            None,
            fmt,
            qual,
            resolved_profile,
            &settings,
            false,
        )
    }

    /// Expands a playlist and annotates entries that were already downloaded in the active format.
    pub async fn expand_playlist_annotated(&self, url: &str) -> Result<PlaylistPreview> {
        let settings = self.db.get_settings()?;
        let mut preview = self
            .search
            .expand_playlist(url, settings.prefer_system_binaries)
            .await?;
        let (fmt, _, _) = self.resolve_format_spec(None, &settings);
        let dup_map = self.db.completed_duplicate_map()?;
        for entry in &mut preview.entries {
            if !entry.video_id.is_empty() {
                entry.duplicate_of_at = dup_map
                    .get(&(entry.video_id.clone(), fmt.as_str().to_string()))
                    .copied();
            }
        }
        Ok(preview)
    }

    pub async fn batch_search_and_enqueue(
        &self,
        queries: Vec<String>,
        subfolder: Option<String>,
        profile_id: Option<String>,
    ) -> Result<BatchEnqueueResult> {
        let settings = self.db.get_settings()?;
        let mut seen = HashSet::new();
        let unique: Vec<String> = queries
            .into_iter()
            .map(|q| q.trim().to_string())
            .filter(|q| !q.is_empty() && seen.insert(q.to_ascii_lowercase()))
            .collect();

        if unique.is_empty() {
            return Err(AudioFlowError::InvalidInput(
                "No valid track queries supplied".into(),
            ));
        }

        let clean_sub = clean_subfolder(subfolder);
        let (fmt, qual, resolved_profile) =
            self.resolve_format_spec(profile_id.as_deref(), &settings);
        let dup_map = self.db.completed_duplicate_map()?;
        let semaphore = Arc::new(Semaphore::new(6));
        let mut added = 0usize;
        let mut skipped_duplicates = 0usize;
        let mut failed = Vec::new();

        let outcomes = stream::iter(unique.into_iter().map(|query| {
            let sem = semaphore.clone();
            let search = self.search.clone();
            let full_yt = settings.search_full_youtube;
            let prefer_sys = settings.prefer_system_binaries;
            async move {
                let _permit = sem.acquire_owned().await.ok();
                let res = search.search_tracks(&query, 6, full_yt, prefer_sys).await;
                (query, res)
            }
        }))
        .buffer_unordered(6)
        .collect::<Vec<_>>()
        .await;

        for (query, res) in outcomes {
            match res {
                Ok(results) => {
                    if settings.collision_policy == CollisionPolicy::Skip {
                        if let Some(top) = results.first() {
                            if !top.video_id.is_empty()
                                && dup_map
                                    .contains_key(&(top.video_id.clone(), fmt.as_str().to_string()))
                            {
                                skipped_duplicates += 1;
                                continue;
                            }
                        }
                    }

                    match self.insert_search_result(
                        &query,
                        &results,
                        clean_sub.clone(),
                        None,
                        None,
                        fmt,
                        qual,
                        resolved_profile.clone(),
                        &settings,
                        false,
                    ) {
                        Ok(_) => added += 1,
                        Err(err) => failed.push(BatchEnqueueFailure {
                            query,
                            error: err.to_string(),
                        }),
                    }
                }
                Err(err) => failed.push(BatchEnqueueFailure {
                    query,
                    error: err.to_string(),
                }),
            }
        }

        Ok(BatchEnqueueResult {
            added,
            skipped_duplicates,
            failed,
        })
    }

    pub async fn enqueue_playlist_entries(
        &self,
        entries: Vec<SearchResultItem>,
        subfolder: Option<String>,
        playlist_title: Option<String>,
        profile_id: Option<String>,
        queue_immediately: bool,
    ) -> Result<usize> {
        if entries.is_empty() {
            return Ok(0);
        }
        let settings = self.db.get_settings()?;
        let clean_sub = clean_subfolder(subfolder);
        let (fmt, qual, resolved_profile) =
            self.resolve_format_spec(profile_id.as_deref(), &settings);
        let dup_map = self.db.completed_duplicate_map()?;
        let mut count = 0usize;

        for (idx, entry) in entries.into_iter().enumerate() {
            if settings.collision_policy == CollisionPolicy::Skip
                && !entry.video_id.is_empty()
                && dup_map.contains_key(&(entry.video_id.clone(), fmt.as_str().to_string()))
            {
                continue;
            }
            let slice = [entry.clone()];
            if self
                .insert_search_result(
                    &entry.title,
                    &slice,
                    clean_sub.clone(),
                    playlist_title.clone(),
                    Some((idx + 1) as u32),
                    fmt,
                    qual,
                    resolved_profile.clone(),
                    &settings,
                    queue_immediately,
                )
                .is_ok()
            {
                count += 1;
            }
        }
        Ok(count)
    }

    fn resolve_format_spec(
        &self,
        override_profile_id: Option<&str>,
        settings: &AppSettings,
    ) -> (AudioFormat, AudioQuality, Option<String>) {
        let target_id = override_profile_id.unwrap_or(&settings.active_profile_id);
        if let Ok(Some(profile)) = self.db.get_profile(target_id) {
            return (
                profile.audio_format,
                profile.audio_quality,
                Some(profile.id),
            );
        }
        (settings.audio_format, settings.audio_quality, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_search_result(
        &self,
        query: &str,
        results: &[SearchResultItem],
        subfolder: Option<String>,
        playlist_title: Option<String>,
        playlist_index: Option<u32>,
        audio_format: AudioFormat,
        audio_quality: AudioQuality,
        profile_id: Option<String>,
        settings: &AppSettings,
        force_queue: bool,
    ) -> Result<DownloadItem> {
        let top = results
            .first()
            .ok_or_else(|| AudioFlowError::Search(format!("No results for '{query}'")))?;
        let alternatives_json = serde_json::to_string(results)?;
        let artist = derive_artist(&top.title, &top.channel);
        let status = if force_queue || settings.auto_approve {
            DownloadStatus::Queued
        } else {
            DownloadStatus::Staging
        };

        let item = DownloadItem {
            id: 0,
            query: query.to_string(),
            song_title: top.title.clone(),
            artist,
            video_id: top.video_id.clone(),
            source_url: top.url.clone(),
            duration_sec: top.duration_seconds,
            duration_text: top.duration.clone(),
            thumbnail_url: top.thumbnail_url.clone(),
            confidence: top.confidence,
            alternatives_json,
            status,
            progress: 0.0,
            speed_text: String::new(),
            eta_text: String::new(),
            output_path: None,
            subfolder,
            file_size_bytes: 0,
            audio_format,
            audio_quality,
            error_message: None,
            queue_order: 0,
            profile_id,
            playlist_title,
            playlist_index,
            duplicate_of_at: None,
            file_exists: None,
            created_at: 0,
            updated_at: 0,
        };

        let saved = self.db.insert_item(&item)?;
        self.sink.emit(CoreEvent::DownloadUpdated(saved.clone()));
        self.sink.emit(CoreEvent::QueueChanged);

        if saved.status == DownloadStatus::Queued && !self.is_paused() {
            self.wake_notify.notify_one();
        }
        Ok(saved)
    }

    pub async fn rematch_search(&self, id: i64, custom_query: &str) -> Result<DownloadItem> {
        let settings = self.db.get_settings()?;
        let mut item = self
            .db
            .get_item(id)?
            .ok_or_else(|| AudioFlowError::InvalidInput(format!("Item {id} not found")))?;

        let results = self
            .search
            .search_tracks(
                custom_query,
                8,
                settings.search_full_youtube,
                settings.prefer_system_binaries,
            )
            .await?;

        item.alternatives_json = serde_json::to_string(&results)?;
        let saved = self.db.update_item(&item)?;
        self.sink.emit(CoreEvent::DownloadUpdated(saved.clone()));
        Ok(saved)
    }

    pub fn select_match(&self, id: i64, selected: SearchResultItem) -> Result<DownloadItem> {
        let mut item = self
            .db
            .get_item(id)?
            .ok_or_else(|| AudioFlowError::InvalidInput(format!("Item {id} not found")))?;

        item.video_id = selected.video_id;
        item.source_url = selected.url;
        item.song_title = selected.title.clone();
        item.artist = derive_artist(&selected.title, &selected.channel);
        item.duration_sec = selected.duration_seconds;
        item.duration_text = selected.duration;
        item.thumbnail_url = selected.thumbnail_url;
        item.confidence = selected.confidence;

        let saved = self.db.update_item(&item)?;
        self.sink.emit(CoreEvent::DownloadUpdated(saved.clone()));
        Ok(saved)
    }

    pub fn set_item_profile(&self, id: i64, profile_id: &str) -> Result<DownloadItem> {
        let profile = self.db.get_profile(profile_id)?.ok_or_else(|| {
            AudioFlowError::InvalidInput(format!("Profile {profile_id} not found"))
        })?;
        let mut item = self
            .db
            .get_item(id)?
            .ok_or_else(|| AudioFlowError::InvalidInput(format!("Item {id} not found")))?;
        item.profile_id = Some(profile.id);
        item.audio_format = profile.audio_format;
        item.audio_quality = profile.audio_quality;
        let saved = self.db.update_item(&item)?;
        self.sink.emit(CoreEvent::DownloadUpdated(saved.clone()));
        Ok(saved)
    }

    pub fn approve_item(&self, id: i64) -> Result<DownloadItem> {
        let mut item = self
            .db
            .get_item(id)?
            .ok_or_else(|| AudioFlowError::InvalidInput(format!("Item {id} not found")))?;
        item.status = DownloadStatus::Queued;
        item.error_message = None;
        let saved = self.db.update_item(&item)?;
        self.sink.emit(CoreEvent::DownloadUpdated(saved.clone()));
        if !self.is_paused() {
            self.wake_notify.notify_one();
        }
        Ok(saved)
    }

    pub fn approve_items(&self, ids: &[i64]) -> Result<usize> {
        let count = self.db.approve_items(ids)?;
        if count > 0 {
            self.sink.emit(CoreEvent::QueueChanged);
            if !self.is_paused() {
                self.wake_notify.notify_one();
            }
        }
        Ok(count)
    }

    pub fn approve_all_staging(&self) -> Result<usize> {
        let count = self.db.approve_all_staging()?;
        if count > 0 {
            self.sink.emit(CoreEvent::QueueChanged);
            if !self.is_paused() {
                self.wake_notify.notify_one();
            }
        }
        Ok(count)
    }

    pub fn clear_staging(&self) -> Result<usize> {
        let count = self.db.clear_by_status(&[DownloadStatus::Staging])?;
        if count > 0 {
            self.sink.emit(CoreEvent::QueueChanged);
        }
        Ok(count)
    }

    pub fn pause_item(&self, id: i64) -> Result<()> {
        let active = {
            let jobs = self.active_jobs.lock().expect("jobs mutex poisoned");
            jobs.get(&id).map(|ctrl| {
                ctrl.pausing.store(true, Ordering::Release);
                ctrl.token.clone()
            })
        };

        if let Some(token) = active {
            token.cancel();
            return Ok(());
        }

        if let Some(mut item) = self.db.get_item(id)? {
            if item.status == DownloadStatus::Queued {
                item.status = DownloadStatus::Paused;
                item.speed_text = "Paused".into();
                let saved = self.db.update_item(&item)?;
                self.sink.emit(CoreEvent::DownloadUpdated(saved));
            }
        }
        Ok(())
    }

    pub fn resume_item(&self, id: i64) -> Result<DownloadItem> {
        let mut item = self
            .db
            .get_item(id)?
            .ok_or_else(|| AudioFlowError::InvalidInput(format!("Item {id} not found")))?;
        if item.status == DownloadStatus::Paused {
            item.status = DownloadStatus::Queued;
            item.speed_text = "Resuming...".into();
            item.error_message = None;
            let saved = self.db.update_item(&item)?;
            self.sink.emit(CoreEvent::DownloadUpdated(saved.clone()));
            if !self.is_paused() {
                self.wake_notify.notify_one();
            }
            return Ok(saved);
        }
        Ok(item)
    }

    pub fn reorder_queued_item(&self, id: i64, target_index: usize) -> Result<()> {
        self.db.reorder_queued_item(id, target_index)?;
        self.sink.emit(CoreEvent::QueueChanged);
        Ok(())
    }

    pub fn retry_item(&self, id: i64) -> Result<DownloadItem> {
        let mut item = self
            .db
            .get_item(id)?
            .ok_or_else(|| AudioFlowError::InvalidInput(format!("Item {id} not found")))?;
        item.status = DownloadStatus::Queued;
        item.progress = 0.0;
        item.speed_text.clear();
        item.eta_text.clear();
        item.error_message = None;
        let saved = self.db.update_item(&item)?;
        self.sink.emit(CoreEvent::DownloadUpdated(saved.clone()));
        if !self.is_paused() {
            self.wake_notify.notify_one();
        }
        Ok(saved)
    }

    pub fn retry_all_failed(&self) -> Result<usize> {
        let count = self.db.retry_all_failed()?;
        if count > 0 {
            self.sink.emit(CoreEvent::QueueChanged);
            if !self.is_paused() {
                self.wake_notify.notify_one();
            }
        }
        Ok(count)
    }

    pub fn redownload_item(
        &self,
        id: i64,
        audio_format: AudioFormat,
        audio_quality: AudioQuality,
        profile_id: Option<String>,
    ) -> Result<DownloadItem> {
        let orig = self
            .db
            .get_item(id)?
            .ok_or_else(|| AudioFlowError::InvalidInput(format!("Item {id} not found")))?;

        let new_item = DownloadItem {
            id: 0,
            query: orig.query,
            song_title: orig.song_title,
            artist: orig.artist,
            video_id: orig.video_id,
            source_url: orig.source_url,
            duration_sec: orig.duration_sec,
            duration_text: orig.duration_text,
            thumbnail_url: orig.thumbnail_url,
            confidence: orig.confidence,
            alternatives_json: orig.alternatives_json,
            status: DownloadStatus::Queued,
            progress: 0.0,
            speed_text: String::new(),
            eta_text: String::new(),
            output_path: None,
            subfolder: orig.subfolder,
            file_size_bytes: 0,
            audio_format,
            audio_quality,
            error_message: None,
            queue_order: 0,
            profile_id: profile_id.or(orig.profile_id),
            playlist_title: orig.playlist_title,
            playlist_index: orig.playlist_index,
            duplicate_of_at: None,
            file_exists: None,
            created_at: 0,
            updated_at: 0,
        };

        let saved = self.db.insert_item(&new_item)?;
        self.sink.emit(CoreEvent::DownloadUpdated(saved.clone()));
        self.sink.emit(CoreEvent::QueueChanged);
        if !self.is_paused() {
            self.wake_notify.notify_one();
        }
        Ok(saved)
    }

    pub fn cancel_or_delete_item(&self, id: i64) -> Result<bool> {
        self.delete_item_and_file(id, false)
    }

    pub fn delete_item_and_file(&self, id: i64, delete_file: bool) -> Result<bool> {
        if let Some(ctrl) = self
            .active_jobs
            .lock()
            .expect("jobs mutex poisoned")
            .get(&id)
        {
            ctrl.pausing.store(false, Ordering::Release);
            ctrl.token.cancel();
        }

        if delete_file {
            if let Ok(Some(item)) = self.db.get_item(id) {
                if let Some(path) = item.output_path {
                    let p = PathBuf::from(path);
                    if p.is_file() {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
        }

        let _ = std::fs::remove_dir_all(self.paths.staging_dir.join(format!("job_{id}")));
        let deleted = self.db.delete_item(id)?;
        if deleted {
            self.sink.emit(CoreEvent::QueueChanged);
        }
        Ok(deleted)
    }

    pub fn delete_items(&self, ids: &[i64]) -> Result<usize> {
        {
            let jobs = self.active_jobs.lock().expect("jobs mutex poisoned");
            for id in ids {
                if let Some(ctrl) = jobs.get(id) {
                    ctrl.pausing.store(false, Ordering::Release);
                    ctrl.token.cancel();
                }
            }
        }
        for id in ids {
            let _ = std::fs::remove_dir_all(self.paths.staging_dir.join(format!("job_{id}")));
        }
        let deleted = self.db.delete_items(ids)?;
        if deleted > 0 {
            self.sink.emit(CoreEvent::QueueChanged);
        }
        Ok(deleted)
    }

    pub fn clear_completed(&self) -> Result<usize> {
        let count = self.db.clear_by_status(&[DownloadStatus::Completed])?;
        if count > 0 {
            self.sink.emit(CoreEvent::QueueChanged);
        }
        Ok(count)
    }

    pub fn export_items(
        &self,
        dest_path: &Path,
        format: &str,
        statuses: &[DownloadStatus],
    ) -> Result<usize> {
        let all = self.db.list_items()?;
        let filtered: Vec<&DownloadItem> = all
            .iter()
            .filter(|i| statuses.is_empty() || statuses.contains(&i.status))
            .collect();

        if format.eq_ignore_ascii_case("json") {
            let entries: Vec<QueueBackupEntry> = filtered
                .iter()
                .map(|i| QueueBackupEntry {
                    query: i.query.clone(),
                    song_title: i.song_title.clone(),
                    artist: i.artist.clone(),
                    source_url: i.source_url.clone(),
                    subfolder: i.subfolder.clone(),
                    profile_id: i.profile_id.clone(),
                })
                .collect();
            let text = serde_json::to_string_pretty(&entries)?;
            std::fs::write(dest_path, text)?;
        } else {
            let lines: Vec<String> = filtered
                .iter()
                .map(|i| {
                    if !i.source_url.is_empty() {
                        i.source_url.clone()
                    } else {
                        i.query.clone()
                    }
                })
                .collect();
            std::fs::write(dest_path, lines.join("\n"))?;
        }
        Ok(filtered.len())
    }

    pub async fn import_queue_file(&self, src_path: &Path) -> Result<BatchEnqueueResult> {
        let content = std::fs::read_to_string(src_path)?;
        let ext = src_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if ext == "json" {
            let entries: Vec<QueueBackupEntry> = serde_json::from_str(&content)?;
            let mut queries = Vec::with_capacity(entries.len());
            for entry in entries {
                let target = if !entry.source_url.trim().is_empty() {
                    entry.source_url
                } else {
                    entry.query
                };
                if !target.trim().is_empty() {
                    queries.push(target);
                }
            }
            return self.batch_search_and_enqueue(queries, None, None).await;
        }

        let lines: Vec<String> = content
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(ToOwned::to_owned)
            .collect();
        self.batch_search_and_enqueue(lines, None, None).await
    }

    /// Safely updates `yt-dlp` by staging & verifying first, then pausing queue until idle before swapping.
    pub async fn update_yt_dlp_safely(&self, channel: UpdateChannel) -> Result<BinaryStatus> {
        let settings = self.db.get_settings()?;
        let staged = self.binaries.stage_yt_dlp(channel, &self.sink).await?;

        let was_paused = self.is_paused();
        self.set_paused(true);
        self.wait_until_idle().await;

        let swap_res = self
            .binaries
            .activate_staged_yt_dlp(&staged, &self.sink)
            .await;

        if !was_paused {
            self.set_paused(false);
        }
        swap_res?;

        let status = self
            .binaries
            .inspect_status(settings.prefer_system_binaries)
            .await;
        self.sink
            .emit(CoreEvent::BinaryStatusUpdated(status.clone()));
        Ok(status)
    }

    pub async fn rollback_yt_dlp_safely(&self) -> Result<BinaryStatus> {
        let settings = self.db.get_settings()?;
        let was_paused = self.is_paused();
        self.set_paused(true);
        self.wait_until_idle().await;

        let rollback_res = self.binaries.rollback_yt_dlp();

        if !was_paused {
            self.set_paused(false);
        }
        rollback_res?;

        let status = self
            .binaries
            .inspect_status(settings.prefer_system_binaries)
            .await;
        self.sink
            .emit(CoreEvent::BinaryStatusUpdated(status.clone()));
        Ok(status)
    }

    fn mark_failed(&self, item: &mut DownloadItem, message: String) {
        item.status = DownloadStatus::Failed;
        item.speed_text.clear();
        item.eta_text.clear();
        item.error_message = Some(message);
        if let Ok(saved) = self.db.update_item(item) {
            self.sink.emit(CoreEvent::DownloadUpdated(saved));
        }
    }

    async fn run_yt_dlp(
        &self,
        item: &DownloadItem,
        settings: &AppSettings,
        cancel_token: &CancellationToken,
        pausing: &Arc<AtomicBool>,
    ) -> Result<JobOutcome> {
        let (yt_dlp_path, _) = self
            .binaries
            .resolve(BinaryKind::YtDlp, settings.prefer_system_binaries)
            .ok_or_else(|| AudioFlowError::BinaryMissing("yt-dlp".into()))?;
        let (ffmpeg_path, _) = self
            .binaries
            .resolve(BinaryKind::Ffmpeg, settings.prefer_system_binaries)
            .ok_or_else(|| AudioFlowError::BinaryMissing("ffmpeg".into()))?;

        let profile = item
            .profile_id
            .as_deref()
            .and_then(|pid| self.db.get_profile(pid).ok().flatten())
            .or_else(|| {
                self.db
                    .get_profile(&settings.active_profile_id)
                    .ok()
                    .flatten()
            });

        let target_fmt = item.audio_format;
        let target_qual = item.audio_quality;
        let add_metadata = profile
            .as_ref()
            .map(|p| p.add_metadata)
            .unwrap_or(settings.add_metadata);
        let embed_thumbnail = profile
            .as_ref()
            .map(|p| p.embed_thumbnail)
            .unwrap_or(settings.embed_thumbnail);
        let base_dir = profile
            .as_ref()
            .and_then(|p| p.output_dir.as_deref())
            .filter(|d| !d.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&settings.output_dir));
        let filename_tpl = profile
            .as_ref()
            .map(|p| p.filename_template.as_str())
            .unwrap_or("{artist} - {title}");
        let subfolder_tpl = profile
            .as_ref()
            .map(|p| p.subfolder_template.as_str())
            .unwrap_or("{playlist_title}");

        let tpl_ctx = TemplateContext {
            artist: item.artist.clone(),
            title: item.song_title.clone(),
            playlist_title: item.playlist_title.clone().unwrap_or_default(),
            playlist_index: item.playlist_index,
            format: target_fmt.as_str().to_string(),
            video_id: item.video_id.clone(),
            ..Default::default()
        };

        let desired_dest = render_target_path(
            &base_dir,
            subfolder_tpl,
            filename_tpl,
            item.subfolder.as_deref(),
            &tpl_ctx,
            target_fmt.as_str(),
        );

        if desired_dest.is_file() && settings.collision_policy == CollisionPolicy::Skip {
            let size = std::fs::metadata(&desired_dest)?.len();
            let _ = self.db.insert_log(
                item.id,
                "collision-guard: skipped existing destination",
                &format!("Existing file preserved: {}", desired_dest.display()),
                Some(0),
            );
            return Ok(JobOutcome::Completed(desired_dest, size));
        }

        let job_staging_dir = self.paths.staging_dir.join(format!("job_{}", item.id));
        std::fs::create_dir_all(&job_staging_dir)?;

        let output_template = job_staging_dir.join("%(id)s.%(ext)s");
        let target_url = if !item.source_url.is_empty() {
            item.source_url.clone()
        } else {
            format!("https://www.youtube.com/watch?v={}", item.video_id)
        };

        let mut args: Vec<String> = vec![
            "-f".into(),
            "bestaudio/best".into(),
            "-x".into(),
            "--audio-format".into(),
            target_fmt.as_str().into(),
            "--audio-quality".into(),
            target_qual.yt_dlp_arg().into(),
            "--ffmpeg-location".into(),
            ffmpeg_path.to_string_lossy().into_owned(),
            "--continue".into(),
            "--no-mtime".into(),
            "--no-playlist".into(),
            "--newline".into(),
            "--concurrent-fragments".into(),
            "4".into(),
            "--progress-template".into(),
            "download:AF|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s"
                .into(),
            "--print".into(),
            "after_move:AF_FINAL:%(filepath)s".into(),
            "-o".into(),
            output_template.to_string_lossy().into_owned(),
        ];

        if settings.rate_limit_kbps > 0 {
            args.push("--limit-rate".into());
            args.push(format!("{}K", settings.rate_limit_kbps));
        }

        if settings.use_aria2c {
            if let Some((aria_path, _)) = self
                .binaries
                .resolve(BinaryKind::Aria2c, settings.prefer_system_binaries)
            {
                args.push("--downloader".into());
                args.push(aria_path.to_string_lossy().into_owned());
                args.push("--downloader-args".into());
                args.push("aria2c:-j 4 -x 4 -s 4 -k 1M".into());
            }
        }

        if add_metadata {
            args.push("--add-metadata".into());
        }
        if embed_thumbnail && target_fmt.supports_thumbnail_embed() {
            args.push("--embed-thumbnail".into());
        }
        args.push(target_url);

        let command_display = format!("{} {}", yt_dlp_path.display(), args.join(" "));

        let mut cmd = Command::new(&yt_dlp_path);
        cmd.args(&args);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let mut managed = spawn_managed(&mut cmd)?;
        let stdout = managed
            .child
            .stdout
            .take()
            .ok_or_else(|| AudioFlowError::Download("Missing yt-dlp stdout pipe".into()))?;
        let stderr = managed
            .child
            .stderr
            .take()
            .ok_or_else(|| AudioFlowError::Download("Missing yt-dlp stderr pipe".into()))?;

        let stderr_task = tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            let mut tail = Vec::new();
            while let Ok(Some(line)) = lines.next_line().await {
                if tail.len() >= 120 {
                    tail.remove(0);
                }
                tail.push(line);
            }
            tail
        });

        let mut stdout_lines = BufReader::new(stdout).lines();
        let mut status = DownloadStatus::Downloading;
        let mut last_emit = Instant::now() - Duration::from_millis(300);
        let mut printed_final_path: Option<PathBuf> = None;

        loop {
            tokio::select! {
                _ = cancel_token.cancelled() => {
                    managed.terminate().await;
                    let tail = stderr_task.await.unwrap_or_default();
                    let is_pause = pausing.load(Ordering::Acquire);
                    let _ = self.db.insert_log(item.id, &command_display, &tail.join("\n"), None);
                    if !is_pause {
                        let _ = std::fs::remove_dir_all(&job_staging_dir);
                    }
                    return Ok(if is_pause { JobOutcome::Paused } else { JobOutcome::Cancelled });
                }
                next_line = stdout_lines.next_line() => {
                    match next_line {
                        Ok(Some(line)) => {
                            if let Some(final_str) = line.strip_prefix("AF_FINAL:") {
                                let candidate = PathBuf::from(final_str.trim());
                                if candidate.exists() {
                                    printed_final_path = Some(candidate);
                                }
                                continue;
                            }
                            if let Some(update) = parse_yt_dlp_line(&line, status) {
                                status = update.status;
                                let should_emit = update.status_changed
                                    || update.progress >= 99.0
                                    || last_emit.elapsed() >= Duration::from_millis(200);
                                if should_emit {
                                    last_emit = Instant::now();
                                    if let Ok(Some(saved)) = self.db.update_progress(
                                        item.id,
                                        status,
                                        update.progress,
                                        &update.speed,
                                        &update.eta,
                                    ) {
                                        self.sink.emit(CoreEvent::DownloadUpdated(saved));
                                    }
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(err) => {
                            let tail = stderr_task.await.unwrap_or_default();
                            let _ = self.db.insert_log(item.id, &command_display, &tail.join("\n"), None);
                            let _ = std::fs::remove_dir_all(&job_staging_dir);
                            return Err(AudioFlowError::Io(err));
                        }
                    }
                }
            }
        }

        let exit_status = tokio::select! {
            _ = cancel_token.cancelled() => {
                managed.terminate().await;
                let tail = stderr_task.await.unwrap_or_default();
                let is_pause = pausing.load(Ordering::Acquire);
                let _ = self.db.insert_log(item.id, &command_display, &tail.join("\n"), None);
                if !is_pause {
                    let _ = std::fs::remove_dir_all(&job_staging_dir);
                }
                return Ok(if is_pause { JobOutcome::Paused } else { JobOutcome::Cancelled });
            }
            res = managed.child.wait() => res?,
        };

        let stderr_tail = stderr_task.await.unwrap_or_default();
        let stderr_joined = stderr_tail.join("\n");
        let _ = self.db.insert_log(
            item.id,
            &command_display,
            &stderr_joined,
            exit_status.code(),
        );

        if !exit_status.success() {
            let _ = std::fs::remove_dir_all(&job_staging_dir);
            let reason = if stderr_tail.is_empty() {
                format!("yt-dlp exited with code {:?}", exit_status.code())
            } else {
                stderr_tail
                    .iter()
                    .rev()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join(" | ")
            };
            return Err(AudioFlowError::Download(reason));
        }

        let staged_file = printed_final_path
            .filter(|p| p.exists())
            .or_else(|| find_staged_audio(&job_staging_dir, target_fmt.as_str()))
            .ok_or_else(|| {
                AudioFlowError::Download("yt-dlp completed but output file was not found".into())
            })?;

        let final_parent = desired_dest.parent().unwrap_or(&base_dir);
        std::fs::create_dir_all(final_parent)?;
        let stem = desired_dest
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("audio_track");

        let final_dest = match settings.collision_policy {
            CollisionPolicy::Overwrite => desired_dest.clone(),
            CollisionPolicy::Skip if desired_dest.is_file() => {
                let _ = std::fs::remove_dir_all(&job_staging_dir);
                let size = std::fs::metadata(&desired_dest)?.len();
                return Ok(JobOutcome::Completed(desired_dest, size));
            }
            _ => unique_output_path(final_parent, stem, target_fmt.as_str()),
        };

        move_file_cross_device(&staged_file, &final_dest)?;
        let _ = std::fs::remove_dir_all(&job_staging_dir);

        let file_size = std::fs::metadata(&final_dest)?.len();
        Ok(JobOutcome::Completed(final_dest, file_size))
    }
}

fn clean_subfolder(subfolder: Option<String>) -> Option<String> {
    subfolder
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_filename(&s))
}

struct ParsedLine {
    status: DownloadStatus,
    status_changed: bool,
    progress: f32,
    speed: String,
    eta: String,
}

fn parse_yt_dlp_line(line: &str, current: DownloadStatus) -> Option<ParsedLine> {
    let trimmed = line.trim();

    if trimmed.contains("[ExtractAudio]")
        || trimmed.contains("[ffmpeg]")
        || trimmed.contains("[Metadata]")
        || trimmed.contains("[EmbedThumbnail]")
    {
        return Some(ParsedLine {
            status: DownloadStatus::Extracting,
            status_changed: current != DownloadStatus::Extracting,
            progress: 94.0,
            speed: "Converting audio...".into(),
            eta: String::new(),
        });
    }

    if let Some(rest) = trimmed.strip_prefix("AF|") {
        let parts: Vec<&str> = rest.split('|').collect();
        if parts.len() == 3 {
            let pct = parts[0]
                .trim()
                .trim_end_matches('%')
                .parse::<f32>()
                .unwrap_or(0.0)
                .clamp(0.0, 95.0);
            let speed = clean_metric(parts[1]);
            let eta = clean_metric(parts[2]);
            return Some(ParsedLine {
                status: DownloadStatus::Downloading,
                status_changed: current != DownloadStatus::Downloading,
                progress: pct,
                speed: if speed.is_empty() {
                    "Downloading...".into()
                } else {
                    speed
                },
                eta,
            });
        }
    }

    static FALLBACK_RE: OnceLock<Regex> = OnceLock::new();
    let re = FALLBACK_RE.get_or_init(|| {
        Regex::new(
            r"\[download\]\s+([0-9.]+)%.*?at\s+([0-9.]+\s*[kMGTP]?i?B/s)(?:.*?ETA\s+([0-9:]+))?",
        )
        .unwrap()
    });
    if let Some(cap) = re.captures(trimmed) {
        let pct = cap[1].parse::<f32>().unwrap_or(0.0).clamp(0.0, 95.0);
        let speed = cap[2].trim().to_string();
        let eta = cap
            .get(3)
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        return Some(ParsedLine {
            status: DownloadStatus::Downloading,
            status_changed: current != DownloadStatus::Downloading,
            progress: pct,
            speed,
            eta,
        });
    }

    None
}

fn clean_metric(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("N/A") || t.eq_ignore_ascii_case("Unknown") {
        String::new()
    } else {
        t.to_string()
    }
}

fn find_staged_audio(dir: &Path, expected_ext: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.is_file())
        .collect();

    files.sort_by_key(|p| {
        let is_expected = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case(expected_ext))
            .unwrap_or(false);
        std::cmp::Reverse(is_expected)
    });
    files.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_template_and_extraction_progress() {
        let dl = parse_yt_dlp_line("AF| 45.2%| 3.12MiB/s|00:14", DownloadStatus::Queued).unwrap();
        assert_eq!(dl.status, DownloadStatus::Downloading);
        assert!(dl.status_changed);
        assert!((dl.progress - 45.2).abs() < 0.01);
        assert_eq!(dl.speed, "3.12MiB/s");
        assert_eq!(dl.eta, "00:14");

        let ex = parse_yt_dlp_line(
            "[ExtractAudio] Destination: track.mp3",
            DownloadStatus::Downloading,
        )
        .unwrap();
        assert_eq!(ex.status, DownloadStatus::Extracting);
        assert!(ex.status_changed);
    }
}
