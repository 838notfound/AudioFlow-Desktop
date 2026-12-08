import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  AppSettings,
  AudioFormat,
  AudioQuality,
  BatchEnqueueResult,
  BinaryStatus,
  CoreEvent,
  DownloadItem,
  DownloadLogEntry,
  DownloadProfile,
  DownloadStatus,
  PlaylistPreview,
  SearchResultItem,
  UpdateCheckInfo,
} from "../types/ipc";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const api = {
  listDownloads: () => invoke<DownloadItem[]>("list_downloads"),
  enqueueSearch: (query: string, profileId?: string | null) =>
    invoke<DownloadItem>("enqueue_search", { query, profileId: profileId || null }),
  rematchSearch: (id: number, query: string) =>
    invoke<DownloadItem>("rematch_search", { id, query }),
  selectMatch: (id: number, selection: SearchResultItem) =>
    invoke<DownloadItem>("select_match", { id, selection }),
  setItemProfile: (id: number, profileId: string) =>
    invoke<DownloadItem>("set_item_profile", { id, profileId }),
  approveDownload: (id: number) => invoke<DownloadItem>("approve_download", { id }),
  approveItems: (ids: number[]) => invoke<number>("approve_items", { ids }),
  approveAllStaging: () => invoke<number>("approve_all_staging"),
  clearStaging: () => invoke<number>("clear_staging"),
  pauseDownload: (id: number) => invoke<void>("pause_download", { id }),
  resumeDownload: (id: number) => invoke<DownloadItem>("resume_download", { id }),
  reorderDownload: (id: number, targetIndex: number) =>
    invoke<void>("reorder_download", { id, targetIndex }),
  retryDownload: (id: number) => invoke<DownloadItem>("retry_download", { id }),
  retryAllFailed: () => invoke<number>("retry_all_failed"),
  redownloadItem: (
    id: number,
    audioFormat: AudioFormat,
    audioQuality: AudioQuality,
    profileId?: string | null
  ) =>
    invoke<DownloadItem>("redownload_item", {
      id,
      audioFormat,
      audioQuality,
      profileId: profileId || null,
    }),
  cancelOrDeleteDownload: (id: number) =>
    invoke<boolean>("cancel_or_delete_download", { id }),
  deleteDownloadAndFile: (id: number, deleteFile: boolean) =>
    invoke<boolean>("delete_download_and_file", { id, deleteFile }),
  deleteItems: (ids: number[]) => invoke<number>("delete_items", { ids }),
  clearCompleted: () => invoke<number>("clear_completed"),
  batchEnqueue: (
    queries: string[],
    subfolder?: string | null,
    profileId?: string | null
  ) =>
    invoke<BatchEnqueueResult>("batch_enqueue", {
      queries,
      subfolder: subfolder || null,
      profileId: profileId || null,
    }),
  isPlaylistUrl: (input: string) =>
    invoke<boolean>("is_playlist_url", { input }),
  expandPlaylist: (url: string) =>
    invoke<PlaylistPreview>("expand_playlist", { url }),
  enqueuePlaylistEntries: (
    entries: SearchResultItem[],
    subfolder: string | null,
    playlistTitle: string | null,
    profileId: string | null,
    queueImmediately: boolean
  ) =>
    invoke<number>("enqueue_playlist_entries", {
      entries,
      subfolder,
      playlistTitle,
      profileId,
      queueImmediately,
    }),
  setQueuePaused: (paused: boolean) =>
    invoke<boolean>("set_queue_paused", { paused }),
  getQueuePaused: () => invoke<boolean>("get_queue_paused"),
  openContainingFolder: (path: string) =>
    invoke<void>("open_containing_folder", { path }),
  listProfiles: () => invoke<DownloadProfile[]>("list_profiles"),
  saveProfile: (profile: DownloadProfile) =>
    invoke<DownloadProfile>("save_profile", { profile }),
  deleteProfile: (id: string) => invoke<boolean>("delete_profile", { id }),
  previewTemplate: (
    filenameTemplate: string,
    subfolderTemplate: string,
    outputDir: string | null,
    format: AudioFormat
  ) =>
    invoke<string>("preview_template", {
      filenameTemplate,
      subfolderTemplate,
      outputDir,
      format,
    }),
  listDownloadLogs: (itemId: number) =>
    invoke<DownloadLogEntry[]>("list_download_logs", { itemId }),
  exportItems: (path: string, format: "txt" | "json", statuses: DownloadStatus[]) =>
    invoke<number>("export_items", { path, format, statuses }),
  importQueueFile: (path: string) =>
    invoke<BatchEnqueueResult>("import_queue_file", { path }),
  getSettings: () => invoke<AppSettings>("get_settings"),
  updateSettings: (settings: AppSettings) =>
    invoke<AppSettings>("update_settings", { settings }),
  getBinaryStatus: () => invoke<BinaryStatus>("get_binary_status"),
  bootstrapBinaries: () => invoke<BinaryStatus>("bootstrap_binaries"),
  bootstrapAria2c: () => invoke<BinaryStatus>("bootstrap_aria2c"),
  checkYtDlpUpdate: () => invoke<UpdateCheckInfo>("check_yt_dlp_update"),
  updateYtDlp: () => invoke<BinaryStatus>("update_yt_dlp"),
  rollbackYtDlp: () => invoke<BinaryStatus>("rollback_yt_dlp"),
  readClipboardText: async (): Promise<string> => {
    try {
      return (await readText()) ?? "";
    } catch {
      return navigator.clipboard?.readText ? await navigator.clipboard.readText() : "";
    }
  },
  writeClipboardText: async (text: string): Promise<void> => {
    try {
      await writeText(text);
    } catch {
      await navigator.clipboard?.writeText?.(text);
    }
  },
  pickOutputFolder: async (defaultPath?: string): Promise<string | null> => {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath,
      title: "Select Download Output Folder",
    });
    return typeof selected === "string" ? selected : null;
  },
  pickImportFile: async (): Promise<string | null> => {
    const selected = await open({
      multiple: false,
      title: "Import Queue Backup",
      filters: [{ name: "Queue Backup", extensions: ["txt", "json"] }],
    });
    return typeof selected === "string" ? selected : null;
  },
  pickExportFile: async (defaultName: string): Promise<string | null> => {
    const selected = await save({
      defaultPath: defaultName,
      title: "Export Download Links",
      filters: [
        { name: "JSON Backup", extensions: ["json"] },
        { name: "Text Links", extensions: ["txt"] },
      ],
    });
    return selected ?? null;
  },
  subscribeCoreEvents: (
    handler: (event: CoreEvent) => void
  ): Promise<UnlistenFn> =>
    listen<CoreEvent>("audioflow://event", (msg) => handler(msg.payload)),
};
