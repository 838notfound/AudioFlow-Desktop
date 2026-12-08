export type DownloadStatus =
  | "staging"
  | "queued"
  | "downloading"
  | "extracting"
  | "paused"
  | "completed"
  | "failed"
  | "cancelled";

export type AudioFormat = "mp3" | "m4a" | "opus" | "flac" | "wav";

export type AudioQuality = "best" | "320k" | "256k" | "192k" | "128k";

export type UpdateChannel = "stable" | "nightly";

export type CollisionPolicy = "ask" | "skip" | "overwrite" | "rename";

export type LyricsMode = "none" | "embed" | "sidecar" | "both";

export interface DownloadProfile {
  id: string;
  name: string;
  audioFormat: AudioFormat;
  audioQuality: AudioQuality;
  addMetadata: boolean;
  embedThumbnail: boolean;
  outputDir: string | null;
  filenameTemplate: string;
  subfolderTemplate: string;
  lyricsMode: LyricsMode;
  isBuiltin: boolean;
  createdAt: number;
}

export interface DownloadLogEntry {
  id: number;
  itemId: number;
  attempt: number;
  commandLine: string;
  stderrTail: string;
  exitCode: number | null;
  createdAt: number;
}

export interface SearchResultItem {
  videoId: string;
  title: string;
  channel: string;
  duration: string;
  durationSeconds: number;
  thumbnailUrl: string;
  url: string;
  confidence: number;
  duplicateOfAt?: number | null;
}

export interface PlaylistPreview {
  title: string;
  sourceUrl: string;
  entries: SearchResultItem[];
}

export interface BatchEnqueueFailure {
  query: string;
  error: string;
}

export interface BatchEnqueueResult {
  added: number;
  skippedDuplicates: number;
  failed: BatchEnqueueFailure[];
}

export interface DownloadItem {
  id: number;
  query: string;
  songTitle: string;
  artist: string;
  videoId: string;
  sourceUrl: string;
  durationSec: number;
  durationText: string;
  thumbnailUrl: string;
  confidence: number;
  alternativesJson: string;
  status: DownloadStatus;
  progress: number;
  speedText: string;
  etaText: string;
  outputPath: string | null;
  subfolder: string | null;
  fileSizeBytes: number;
  audioFormat: AudioFormat;
  audioQuality: AudioQuality;
  errorMessage: string | null;
  queueOrder: number;
  profileId: string | null;
  playlistTitle: string | null;
  playlistIndex: number | null;
  duplicateOfAt: number | null;
  fileExists: boolean | null;
  createdAt: number;
  updatedAt: number;
}

export interface AppSettings {
  audioFormat: AudioFormat;
  audioQuality: AudioQuality;
  outputDir: string;
  addMetadata: boolean;
  embedThumbnail: boolean;
  searchFullYoutube: boolean;
  autoApprove: boolean;
  preferSystemBinaries: boolean;
  minimizeToTray: boolean;
  desktopNotifications: boolean;
  clipboardWatcher: boolean;
  ytDlpChannel: UpdateChannel;
  concurrentDownloads: number;
  rateLimitKbps: number;
  useAria2c: boolean;
  activeProfileId: string;
  collisionPolicy: CollisionPolicy;
}

export interface BinaryInfo {
  available: boolean;
  path: string | null;
  version: string | null;
  source: string;
}

export interface BinaryStatus {
  ytDlp: BinaryInfo;
  ffmpeg: BinaryInfo;
  aria2c: BinaryInfo;
  ready: boolean;
  ytDlpRollbackAvailable: boolean;
}

export interface UpdateCheckInfo {
  channel: UpdateChannel;
  currentVersion: string | null;
  latestVersion: string;
  updateAvailable: boolean;
  rollbackAvailable: boolean;
}

export type CoreEvent =
  | { type: "downloadUpdated"; payload: DownloadItem }
  | { type: "queueChanged" }
  | { type: "queuePausedChanged"; payload: boolean }
  | {
      type: "queueBatchIdle";
      payload: { completed: number; failed: number };
    }
  | {
      type: "binaryBootstrapProgress";
      payload: { binary: string; stage: string; progress: number };
    }
  | { type: "binaryStatusUpdated"; payload: BinaryStatus };

export const AUDIO_FORMATS: { value: AudioFormat; label: string }[] = [
  { value: "mp3", label: "MP3" },
  { value: "m4a", label: "M4A (AAC)" },
  { value: "opus", label: "OPUS" },
  { value: "flac", label: "FLAC (Lossless)" },
  { value: "wav", label: "WAV (Uncompressed)" },
];

export const AUDIO_QUALITIES: { value: AudioQuality; label: string }[] = [
  { value: "320k", label: "320 kbps (High)" },
  { value: "256k", label: "256 kbps (Standard)" },
  { value: "192k", label: "192 kbps (Medium)" },
  { value: "128k", label: "128 kbps (Compact)" },
  { value: "best", label: "Best Available (VBR)" },
];

export const RATE_LIMIT_OPTIONS: { value: number; label: string }[] = [
  { value: 0, label: "Unlimited" },
  { value: 500, label: "500 KB/s" },
  { value: 1024, label: "1 MB/s" },
  { value: 2048, label: "2 MB/s" },
  { value: 5120, label: "5 MB/s" },
  { value: 10240, label: "10 MB/s" },
];

export const COLLISION_POLICIES: { value: CollisionPolicy; label: string }[] = [
  { value: "ask", label: "Flag duplicates in review" },
  { value: "skip", label: "Skip duplicates" },
  { value: "rename", label: "Auto-rename (1)" },
  { value: "overwrite", label: "Overwrite existing" },
];

export const TEMPLATE_TOKENS: string[] = [
  "{artist}",
  "{title}",
  "{album}",
  "{year}",
  "{track_number}",
  "{playlist_title}",
  "{playlist_index}",
  "{format}",
  "{video_id}",
];
