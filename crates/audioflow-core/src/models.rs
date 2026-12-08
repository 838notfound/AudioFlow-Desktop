use serde::{Deserialize, Serialize};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Staging,
    Queued,
    Downloading,
    Extracting,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Staging => "staging",
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Extracting => "extracting",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::Queued | Self::Downloading | Self::Extracting)
    }
}

impl FromStr for DownloadStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "staging" => Ok(Self::Staging),
            "queued" => Ok(Self::Queued),
            "downloading" => Ok(Self::Downloading),
            "extracting" => Ok(Self::Extracting),
            "paused" => Ok(Self::Paused),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            other => Err(format!("Unknown download status: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    Mp3,
    M4a,
    Opus,
    Flac,
    Wav,
}

impl AudioFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Opus => "opus",
            Self::Flac => "flac",
            Self::Wav => "wav",
        }
    }

    pub fn supports_thumbnail_embed(&self) -> bool {
        matches!(self, Self::Mp3 | Self::M4a)
    }
}

impl FromStr for AudioFormat {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mp3" => Ok(Self::Mp3),
            "m4a" => Ok(Self::M4a),
            "opus" => Ok(Self::Opus),
            "flac" => Ok(Self::Flac),
            "wav" => Ok(Self::Wav),
            other => Err(format!("Unsupported audio format: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioQuality {
    #[serde(rename = "best")]
    Best,
    #[serde(rename = "320k")]
    K320,
    #[serde(rename = "256k")]
    K256,
    #[serde(rename = "192k")]
    K192,
    #[serde(rename = "128k")]
    K128,
}

impl AudioQuality {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Best => "best",
            Self::K320 => "320k",
            Self::K256 => "256k",
            Self::K192 => "192k",
            Self::K128 => "128k",
        }
    }

    pub fn yt_dlp_arg(&self) -> &'static str {
        match self {
            Self::Best => "0",
            Self::K320 => "320K",
            Self::K256 => "256K",
            Self::K192 => "192K",
            Self::K128 => "128K",
        }
    }
}

impl FromStr for AudioQuality {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "best" | "0" => Ok(Self::Best),
            "320k" => Ok(Self::K320),
            "256k" => Ok(Self::K256),
            "192k" => Ok(Self::K192),
            "128k" => Ok(Self::K128),
            other => Err(format!("Unsupported audio quality: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    Stable,
    Nightly,
}

impl UpdateChannel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        }
    }

    pub fn release_download_base(&self) -> &'static str {
        match self {
            Self::Stable => "https://github.com/yt-dlp/yt-dlp/releases/latest/download",
            Self::Nightly => {
                "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/latest/download"
            }
        }
    }

    pub fn release_api_latest(&self) -> &'static str {
        match self {
            Self::Stable => "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest",
            Self::Nightly => {
                "https://api.github.com/repos/yt-dlp/yt-dlp-nightly-builds/releases/latest"
            }
        }
    }
}

impl FromStr for UpdateChannel {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "stable" => Ok(Self::Stable),
            "nightly" => Ok(Self::Nightly),
            other => Err(format!("Unknown update channel: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CollisionPolicy {
    Ask,
    Skip,
    Overwrite,
    Rename,
}

impl CollisionPolicy {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Skip => "skip",
            Self::Overwrite => "overwrite",
            Self::Rename => "rename",
        }
    }
}

impl FromStr for CollisionPolicy {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ask" => Ok(Self::Ask),
            "skip" => Ok(Self::Skip),
            "overwrite" => Ok(Self::Overwrite),
            "rename" => Ok(Self::Rename),
            other => Err(format!("Unknown collision policy: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LyricsMode {
    None,
    Embed,
    Sidecar,
    Both,
}

impl LyricsMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Embed => "embed",
            Self::Sidecar => "sidecar",
            Self::Both => "both",
        }
    }
}

impl FromStr for LyricsMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" => Ok(Self::None),
            "embed" => Ok(Self::Embed),
            "sidecar" => Ok(Self::Sidecar),
            "both" => Ok(Self::Both),
            other => Err(format!("Unknown lyrics mode: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProfile {
    pub id: String,
    pub name: String,
    pub audio_format: AudioFormat,
    pub audio_quality: AudioQuality,
    pub add_metadata: bool,
    pub embed_thumbnail: bool,
    pub output_dir: Option<String>,
    pub filename_template: String,
    pub subfolder_template: String,
    pub lyrics_mode: LyricsMode,
    pub is_builtin: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadLogEntry {
    pub id: i64,
    pub item_id: i64,
    pub attempt: i32,
    pub command_line: String,
    pub stderr_tail: String,
    pub exit_code: Option<i32>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultItem {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration: String,
    pub duration_seconds: u32,
    pub thumbnail_url: String,
    pub url: String,
    pub confidence: u8,
    #[serde(default)]
    pub duplicate_of_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistPreview {
    pub title: String,
    pub source_url: String,
    pub entries: Vec<SearchResultItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchEnqueueFailure {
    pub query: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchEnqueueResult {
    pub added: usize,
    pub skipped_duplicates: usize,
    pub failed: Vec<BatchEnqueueFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: i64,
    pub query: String,
    pub song_title: String,
    pub artist: String,
    pub video_id: String,
    pub source_url: String,
    pub duration_sec: u32,
    pub duration_text: String,
    pub thumbnail_url: String,
    pub confidence: u8,
    pub alternatives_json: String,
    pub status: DownloadStatus,
    pub progress: f32,
    pub speed_text: String,
    pub eta_text: String,
    pub output_path: Option<String>,
    pub subfolder: Option<String>,
    pub file_size_bytes: u64,
    pub audio_format: AudioFormat,
    pub audio_quality: AudioQuality,
    pub error_message: Option<String>,
    pub queue_order: i64,
    pub profile_id: Option<String>,
    pub playlist_title: Option<String>,
    pub playlist_index: Option<u32>,
    #[serde(default)]
    pub duplicate_of_at: Option<i64>,
    #[serde(default)]
    pub file_exists: Option<bool>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub audio_format: AudioFormat,
    pub audio_quality: AudioQuality,
    pub output_dir: String,
    pub add_metadata: bool,
    pub embed_thumbnail: bool,
    pub search_full_youtube: bool,
    pub auto_approve: bool,
    pub prefer_system_binaries: bool,
    pub minimize_to_tray: bool,
    pub desktop_notifications: bool,
    pub clipboard_watcher: bool,
    pub yt_dlp_channel: UpdateChannel,
    pub concurrent_downloads: u8,
    pub rate_limit_kbps: u32,
    pub use_aria2c: bool,
    pub active_profile_id: String,
    pub collision_policy: CollisionPolicy,
}

impl AppSettings {
    pub fn with_default_output_dir(output_dir: String) -> Self {
        Self {
            audio_format: AudioFormat::Mp3,
            audio_quality: AudioQuality::K320,
            output_dir,
            add_metadata: true,
            embed_thumbnail: true,
            search_full_youtube: false,
            auto_approve: false,
            prefer_system_binaries: false,
            minimize_to_tray: true,
            desktop_notifications: true,
            clipboard_watcher: false,
            yt_dlp_channel: UpdateChannel::Stable,
            concurrent_downloads: 2,
            rate_limit_kbps: 0,
            use_aria2c: false,
            active_profile_id: "hq-mp3".into(),
            collision_policy: CollisionPolicy::Ask,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinaryInfo {
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinaryStatus {
    pub yt_dlp: BinaryInfo,
    pub ffmpeg: BinaryInfo,
    pub aria2c: BinaryInfo,
    pub ready: bool,
    pub yt_dlp_rollback_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckInfo {
    pub channel: UpdateChannel,
    pub current_version: Option<String>,
    pub latest_version: String,
    pub update_available: bool,
    pub rollback_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueBackupEntry {
    pub query: String,
    pub song_title: String,
    pub artist: String,
    pub source_url: String,
    pub subfolder: Option<String>,
    pub profile_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "camelCase")]
pub enum CoreEvent {
    DownloadUpdated(DownloadItem),
    QueueChanged,
    QueuePausedChanged(bool),
    QueueBatchIdle {
        completed: usize,
        failed: usize,
    },
    BinaryBootstrapProgress {
        binary: String,
        stage: String,
        progress: f32,
    },
    BinaryStatusUpdated(BinaryStatus),
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: CoreEvent);
}

pub struct NoopEventSink;

impl EventSink for NoopEventSink {
    fn emit(&self, _event: CoreEvent) {}
}
