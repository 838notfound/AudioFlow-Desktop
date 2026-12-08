use crate::AppState;
use audioflow_core::models::{
    AppSettings, AudioFormat, AudioQuality, BatchEnqueueResult, BinaryStatus, DownloadItem,
    DownloadLogEntry, DownloadProfile, DownloadStatus, PlaylistPreview, SearchResultItem,
    UpdateCheckInfo,
};
use audioflow_core::platform::open_in_file_manager;
use audioflow_core::search::is_playlist_url as detect_playlist_url;
use audioflow_core::templates::{render_target_path, TemplateContext};
use std::path::{Path, PathBuf};
use tauri::State;

type CmdResult<T> = Result<T, String>;

fn map_err<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

#[tauri::command]
pub fn list_downloads(state: State<'_, AppState>) -> CmdResult<Vec<DownloadItem>> {
    state.core.db.list_items().map_err(map_err)
}

#[tauri::command]
pub async fn enqueue_search(
    state: State<'_, AppState>,
    query: String,
    profile_id: Option<String>,
) -> CmdResult<DownloadItem> {
    state
        .core
        .downloads
        .search_and_enqueue(&query, profile_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn rematch_search(
    state: State<'_, AppState>,
    id: i64,
    query: String,
) -> CmdResult<DownloadItem> {
    state
        .core
        .downloads
        .rematch_search(id, &query)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn select_match(
    state: State<'_, AppState>,
    id: i64,
    selection: SearchResultItem,
) -> CmdResult<DownloadItem> {
    state
        .core
        .downloads
        .select_match(id, selection)
        .map_err(map_err)
}

#[tauri::command]
pub fn set_item_profile(
    state: State<'_, AppState>,
    id: i64,
    profile_id: String,
) -> CmdResult<DownloadItem> {
    state
        .core
        .downloads
        .set_item_profile(id, &profile_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn approve_download(state: State<'_, AppState>, id: i64) -> CmdResult<DownloadItem> {
    state.core.downloads.approve_item(id).map_err(map_err)
}

#[tauri::command]
pub fn approve_items(state: State<'_, AppState>, ids: Vec<i64>) -> CmdResult<usize> {
    state.core.downloads.approve_items(&ids).map_err(map_err)
}

#[tauri::command]
pub fn approve_all_staging(state: State<'_, AppState>) -> CmdResult<usize> {
    state.core.downloads.approve_all_staging().map_err(map_err)
}

#[tauri::command]
pub fn clear_staging(state: State<'_, AppState>) -> CmdResult<usize> {
    state.core.downloads.clear_staging().map_err(map_err)
}

#[tauri::command]
pub fn pause_download(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    state.core.downloads.pause_item(id).map_err(map_err)
}

#[tauri::command]
pub fn resume_download(state: State<'_, AppState>, id: i64) -> CmdResult<DownloadItem> {
    state.core.downloads.resume_item(id).map_err(map_err)
}

#[tauri::command]
pub fn reorder_download(state: State<'_, AppState>, id: i64, target_index: usize) -> CmdResult<()> {
    state
        .core
        .downloads
        .reorder_queued_item(id, target_index)
        .map_err(map_err)
}

#[tauri::command]
pub fn retry_download(state: State<'_, AppState>, id: i64) -> CmdResult<DownloadItem> {
    state.core.downloads.retry_item(id).map_err(map_err)
}

#[tauri::command]
pub fn retry_all_failed(state: State<'_, AppState>) -> CmdResult<usize> {
    state.core.downloads.retry_all_failed().map_err(map_err)
}

#[tauri::command]
pub fn redownload_item(
    state: State<'_, AppState>,
    id: i64,
    audio_format: AudioFormat,
    audio_quality: AudioQuality,
    profile_id: Option<String>,
) -> CmdResult<DownloadItem> {
    state
        .core
        .downloads
        .redownload_item(id, audio_format, audio_quality, profile_id)
        .map_err(map_err)
}

#[tauri::command]
pub fn cancel_or_delete_download(state: State<'_, AppState>, id: i64) -> CmdResult<bool> {
    state
        .core
        .downloads
        .cancel_or_delete_item(id)
        .map_err(map_err)
}

#[tauri::command]
pub fn delete_download_and_file(
    state: State<'_, AppState>,
    id: i64,
    delete_file: bool,
) -> CmdResult<bool> {
    state
        .core
        .downloads
        .delete_item_and_file(id, delete_file)
        .map_err(map_err)
}

#[tauri::command]
pub fn delete_items(state: State<'_, AppState>, ids: Vec<i64>) -> CmdResult<usize> {
    state.core.downloads.delete_items(&ids).map_err(map_err)
}

#[tauri::command]
pub fn clear_completed(state: State<'_, AppState>) -> CmdResult<usize> {
    state.core.downloads.clear_completed().map_err(map_err)
}

#[tauri::command]
pub async fn batch_enqueue(
    state: State<'_, AppState>,
    queries: Vec<String>,
    subfolder: Option<String>,
    profile_id: Option<String>,
) -> CmdResult<BatchEnqueueResult> {
    state
        .core
        .downloads
        .batch_search_and_enqueue(queries, subfolder, profile_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn is_playlist_url(input: String) -> bool {
    detect_playlist_url(&input)
}

#[tauri::command]
pub async fn expand_playlist(
    state: State<'_, AppState>,
    url: String,
) -> CmdResult<PlaylistPreview> {
    state
        .core
        .downloads
        .expand_playlist_annotated(&url)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn enqueue_playlist_entries(
    state: State<'_, AppState>,
    entries: Vec<SearchResultItem>,
    subfolder: Option<String>,
    playlist_title: Option<String>,
    profile_id: Option<String>,
    queue_immediately: bool,
) -> CmdResult<usize> {
    state
        .core
        .downloads
        .enqueue_playlist_entries(
            entries,
            subfolder,
            playlist_title,
            profile_id,
            queue_immediately,
        )
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn set_queue_paused(state: State<'_, AppState>, paused: bool) -> bool {
    state.core.downloads.set_paused(paused)
}

#[tauri::command]
pub fn get_queue_paused(state: State<'_, AppState>) -> bool {
    state.core.downloads.is_paused()
}

#[tauri::command]
pub fn open_containing_folder(path: String) -> CmdResult<()> {
    open_in_file_manager(Path::new(&path)).map_err(map_err)
}

#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>) -> CmdResult<Vec<DownloadProfile>> {
    state.core.db.list_profiles().map_err(map_err)
}

#[tauri::command]
pub fn save_profile(
    state: State<'_, AppState>,
    profile: DownloadProfile,
) -> CmdResult<DownloadProfile> {
    state.core.db.save_profile(profile).map_err(map_err)
}

#[tauri::command]
pub fn delete_profile(state: State<'_, AppState>, id: String) -> CmdResult<bool> {
    state.core.db.delete_profile(&id).map_err(map_err)
}

#[tauri::command]
pub fn preview_template(
    state: State<'_, AppState>,
    filename_template: String,
    subfolder_template: String,
    output_dir: Option<String>,
    format: AudioFormat,
) -> CmdResult<String> {
    let settings = state.core.db.get_settings().map_err(map_err)?;
    let base = output_dir
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&settings.output_dir));
    let ctx = TemplateContext::sample(format.as_str());
    let path = render_target_path(
        &base,
        &subfolder_template,
        &filename_template,
        None,
        &ctx,
        format.as_str(),
    );
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn list_download_logs(
    state: State<'_, AppState>,
    item_id: i64,
) -> CmdResult<Vec<DownloadLogEntry>> {
    state.core.db.list_logs(item_id).map_err(map_err)
}

#[tauri::command]
pub fn export_items(
    state: State<'_, AppState>,
    path: String,
    format: String,
    statuses: Vec<DownloadStatus>,
) -> CmdResult<usize> {
    state
        .core
        .downloads
        .export_items(Path::new(&path), &format, &statuses)
        .map_err(map_err)
}

#[tauri::command]
pub async fn import_queue_file(
    state: State<'_, AppState>,
    path: String,
) -> CmdResult<BatchEnqueueResult> {
    state
        .core
        .downloads
        .import_queue_file(Path::new(&path))
        .await
        .map_err(map_err)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> CmdResult<AppSettings> {
    state.core.db.get_settings().map_err(map_err)
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> CmdResult<AppSettings> {
    let saved = state.core.db.save_settings(&settings).map_err(map_err)?;
    state.core.downloads.notify_scheduler();
    let status = state
        .core
        .binaries
        .inspect_status(saved.prefer_system_binaries)
        .await;
    state
        .sink
        .emit(audioflow_core::models::CoreEvent::BinaryStatusUpdated(
            status,
        ));
    Ok(saved)
}

#[tauri::command]
pub async fn get_binary_status(state: State<'_, AppState>) -> CmdResult<BinaryStatus> {
    let settings = state.core.db.get_settings().map_err(map_err)?;
    Ok(state
        .core
        .binaries
        .inspect_status(settings.prefer_system_binaries)
        .await)
}

#[tauri::command]
pub async fn bootstrap_binaries(state: State<'_, AppState>) -> CmdResult<BinaryStatus> {
    let settings = state.core.db.get_settings().map_err(map_err)?;
    state
        .core
        .binaries
        .ensure_binaries(
            settings.prefer_system_binaries,
            settings.yt_dlp_channel,
            &state.sink,
        )
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn bootstrap_aria2c(state: State<'_, AppState>) -> CmdResult<BinaryStatus> {
    let settings = state.core.db.get_settings().map_err(map_err)?;
    state
        .core
        .binaries
        .bootstrap_aria2c(settings.prefer_system_binaries, &state.sink)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn check_yt_dlp_update(state: State<'_, AppState>) -> CmdResult<UpdateCheckInfo> {
    let settings = state.core.db.get_settings().map_err(map_err)?;
    state
        .core
        .binaries
        .check_yt_dlp_update(settings.yt_dlp_channel, settings.prefer_system_binaries)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn update_yt_dlp(state: State<'_, AppState>) -> CmdResult<BinaryStatus> {
    let settings = state.core.db.get_settings().map_err(map_err)?;
    state
        .core
        .downloads
        .update_yt_dlp_safely(settings.yt_dlp_channel)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn rollback_yt_dlp(state: State<'_, AppState>) -> CmdResult<BinaryStatus> {
    state
        .core
        .downloads
        .rollback_yt_dlp_safely()
        .await
        .map_err(map_err)
}
