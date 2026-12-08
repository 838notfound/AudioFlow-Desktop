import { useCallback, useEffect, useRef, useState } from "react";
import { BatchModal } from "./components/BatchModal";
import { BinaryBanner } from "./components/BinaryBanner";
import { LogDrawer } from "./components/LogDrawer";
import { PlaylistModal } from "./components/PlaylistModal";
import { ProfileModal } from "./components/ProfileModal";
import { RematchModal } from "./components/RematchModal";
import { TopBar, type AppTab } from "./components/TopBar";
import { looksLikePlaylistUrl, looksLikeYouTubeUrl } from "./lib/batch";
import { isActiveStatus } from "./lib/format";
import { api, isTauriRuntime } from "./lib/tauri";
import { HistoryPage } from "./pages/HistoryPage";
import { QueuePage } from "./pages/QueuePage";
import { SettingsPage } from "./pages/SettingsPage";
import type {
  AppSettings,
  BinaryStatus,
  CoreEvent,
  DownloadItem,
  DownloadProfile,
  DownloadStatus,
  PlaylistPreview,
} from "./types/ipc";

const FALLBACK_SETTINGS: AppSettings = {
  audioFormat: "mp3",
  audioQuality: "320k",
  outputDir: "~/Music/AudioFlow",
  addMetadata: true,
  embedThumbnail: true,
  searchFullYoutube: false,
  autoApprove: false,
  preferSystemBinaries: false,
  minimizeToTray: true,
  desktopNotifications: true,
  clipboardWatcher: false,
  ytDlpChannel: "stable",
  concurrentDownloads: 2,
  rateLimitKbps: 0,
  useAria2c: false,
  activeProfileId: "hq-mp3",
  collisionPolicy: "ask",
};

function upsertDownload(list: DownloadItem[], next: DownloadItem): DownloadItem[] {
  const idx = list.findIndex((item) => item.id === next.id);
  if (idx === -1) {
    return [next, ...list];
  }
  const copy = [...list];
  copy[idx] = next;
  return copy;
}

export function App() {
  const [activeTab, setActiveTab] = useState<AppTab>("queue");
  const [downloads, setDownloads] = useState<DownloadItem[]>([]);
  const [profiles, setProfiles] = useState<DownloadProfile[]>([]);
  const [settings, setSettings] = useState<AppSettings>(FALLBACK_SETTINGS);
  const [binaryStatus, setBinaryStatus] = useState<BinaryStatus | null>(null);
  const [queuePaused, setQueuePaused] = useState(false);

  const [bootstrapping, setBootstrapping] = useState(false);
  const [bootstrapProgress, setBootstrapProgress] = useState<{
    binary: string;
    stage: string;
    progress: number;
  } | null>(null);
  const [bootstrapError, setBootstrapError] = useState<string | null>(null);

  const [rematchItem, setRematchItem] = useState<DownloadItem | null>(null);
  const [logItem, setLogItem] = useState<DownloadItem | null>(null);
  const [editingProfile, setEditingProfile] = useState<{
    open: boolean;
    profile: DownloadProfile | null;
  }>({ open: false, profile: null });
  const [showBatchModal, setShowBatchModal] = useState(false);
  const [playlistPreview, setPlaylistPreview] = useState<PlaylistPreview | null>(
    null
  );
  const [clipboardSuggestion, setClipboardSuggestion] = useState<string | null>(
    null
  );
  const lastSeenClipRef = useRef<string>("");

  const refreshQueue = useCallback(async () => {
    if (!isTauriRuntime()) return;
    const list = await api.listDownloads();
    setDownloads(list);
  }, []);

  const refreshProfiles = useCallback(async () => {
    if (!isTauriRuntime()) return;
    const list = await api.listProfiles();
    setProfiles(list);
  }, []);

  useEffect(() => {
    if (!isTauriRuntime()) return;

    void Promise.all([
      api.listDownloads().then(setDownloads),
      api.listProfiles().then(setProfiles),
      api.getSettings().then(setSettings),
      api.getBinaryStatus().then(setBinaryStatus),
      api.getQueuePaused().then(setQueuePaused),
    ]);

    const unlistenPromise = api.subscribeCoreEvents((event: CoreEvent) => {
      switch (event.type) {
        case "downloadUpdated":
          setDownloads((prev) => upsertDownload(prev, event.payload));
          setRematchItem((cur) =>
            cur && cur.id === event.payload.id ? event.payload : cur
          );
          break;
        case "queueChanged":
          void refreshQueue();
          break;
        case "queuePausedChanged":
          setQueuePaused(event.payload);
          break;
        case "binaryBootstrapProgress":
          setBootstrapProgress(event.payload);
          break;
        case "binaryStatusUpdated":
          setBinaryStatus(event.payload);
          break;
      }
    });

    return () => {
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, [refreshQueue]);

  useEffect(() => {
    if (!isTauriRuntime() || !settings.clipboardWatcher) {
      setClipboardSuggestion(null);
      return;
    }

    const inspectClipboard = async () => {
      const clip = (await api.readClipboardText()).trim();
      if (
        clip &&
        clip !== lastSeenClipRef.current &&
        looksLikeYouTubeUrl(clip)
      ) {
        lastSeenClipRef.current = clip;
        setClipboardSuggestion(clip);
      }
    };

    void inspectClipboard();
    window.addEventListener("focus", inspectClipboard);
    return () => window.removeEventListener("focus", inspectClipboard);
  }, [settings.clipboardWatcher]);

  async function handleBootstrap() {
    if (!isTauriRuntime() || bootstrapping) return;
    setBootstrapping(true);
    setBootstrapError(null);
    try {
      const status = await api.bootstrapBinaries();
      setBinaryStatus(status);
    } catch (err) {
      setBootstrapError(err instanceof Error ? err.message : String(err));
    } finally {
      setBootstrapping(false);
      setBootstrapProgress(null);
    }
  }

  async function handleUpdateSettings(next: AppSettings) {
    setSettings(next);
    if (!isTauriRuntime()) return;
    const saved = await api.updateSettings(next);
    setSettings(saved);
  }

  async function handleExpandPlaylist(url: string) {
    const preview = await api.expandPlaylist(url);
    setPlaylistPreview(preview);
  }

  async function handleExport(statuses: DownloadStatus[]) {
    if (!isTauriRuntime()) return;
    const dest = await api.pickExportFile("audioflow-queue.json");
    if (!dest) return;
    const fmt = dest.toLowerCase().endsWith(".txt") ? "txt" : "json";
    await api.exportItems(dest, fmt, statuses);
  }

  async function handleImport() {
    if (!isTauriRuntime()) return;
    const src = await api.pickImportFile();
    if (!src) return;
    await api.importQueueFile(src);
    await refreshQueue();
  }

  const activeCount = downloads.filter((d) => isActiveStatus(d.status)).length;
  const stagingCount = downloads.filter((d) => d.status === "staging").length;

  return (
    <div className="min-h-screen bg-[var(--bg)] text-[var(--text)]">
      <TopBar
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        queueBadgeCount={activeCount + stagingCount}
        activeCount={activeCount}
        paused={queuePaused}
        onTogglePause={() => {
          void api.setQueuePaused(!queuePaused).then(setQueuePaused);
        }}
        binaryStatus={binaryStatus}
      />

      <main className="mx-auto max-w-3xl px-6 pt-2 pb-12">
        {binaryStatus && (
          <BinaryBanner
            status={binaryStatus}
            bootstrapping={bootstrapping}
            progress={bootstrapProgress}
            error={bootstrapError}
            onBootstrap={() => void handleBootstrap()}
          />
        )}

        {activeTab === "queue" && (
          <QueuePage
            items={downloads}
            profiles={profiles}
            activeProfileId={settings.activeProfileId}
            ready={binaryStatus?.ready ?? false}
            clipboardSuggestion={clipboardSuggestion}
            onDismissClipboard={() => setClipboardSuggestion(null)}
            onAcceptClipboard={async (url) => {
              setClipboardSuggestion(null);
              if (looksLikePlaylistUrl(url)) {
                await handleExpandPlaylist(url);
              } else {
                const item = await api.enqueueSearch(
                  url,
                  settings.activeProfileId
                );
                setDownloads((prev) => upsertDownload(prev, item));
              }
            }}
            onEnqueue={async (query, profileId) => {
              const item = await api.enqueueSearch(query, profileId);
              setDownloads((prev) => upsertDownload(prev, item));
            }}
            onExpandPlaylist={handleExpandPlaylist}
            onOpenBatch={() => setShowBatchModal(true)}
            onOpenRematch={setRematchItem}
            onChangeItemProfile={(id, profileId) => {
              void api.setItemProfile(id, profileId).then((item) => {
                setDownloads((prev) => upsertDownload(prev, item));
              });
            }}
            onApprove={(id) => {
              void api.approveDownload(id).then((item) => {
                setDownloads((prev) => upsertDownload(prev, item));
              });
            }}
            onApproveSelected={(ids) => {
              void api.approveItems(ids).then(() => refreshQueue());
            }}
            onApproveAll={() => {
              void api.approveAllStaging().then(() => refreshQueue());
            }}
            onClearStaging={() => {
              void api.clearStaging().then(() => refreshQueue());
            }}
            onPause={(id) => {
              void api.pauseDownload(id).then(() => refreshQueue());
            }}
            onResume={(id) => {
              void api.resumeDownload(id).then((item) => {
                setDownloads((prev) => upsertDownload(prev, item));
              });
            }}
            onReorder={(id, targetIdx) => {
              void api.reorderDownload(id, targetIdx).then(() => refreshQueue());
            }}
            onDeleteSelected={(ids) => {
              void api.deleteItems(ids).then(() => refreshQueue());
            }}
            onRetry={(id) => {
              void api.retryDownload(id).then((item) => {
                setDownloads((prev) => upsertDownload(prev, item));
              });
            }}
            onRetryAllFailed={() => {
              void api.retryAllFailed().then(() => refreshQueue());
            }}
            onRemove={(id) => {
              void api.cancelOrDeleteDownload(id).then(() => refreshQueue());
            }}
            onOpenLogs={setLogItem}
            onImportQueue={() => void handleImport()}
            onExportQueue={() =>
              void handleExport(["staging", "queued", "paused", "failed"])
            }
            onOpenHistory={() => setActiveTab("history")}
            modalOpen={
              rematchItem !== null ||
              showBatchModal ||
              playlistPreview !== null ||
              logItem !== null ||
              editingProfile.open
            }
          />
        )}

        {activeTab === "history" && (
          <HistoryPage
            items={downloads}
            onRetry={(id) => {
              void api.retryDownload(id).then((item) => {
                setDownloads((prev) => upsertDownload(prev, item));
              });
            }}
            onRetryAllFailed={() => {
              void api.retryAllFailed().then(() => refreshQueue());
            }}
            onRedownload={(id, fmt, qual) => {
              void api.redownloadItem(id, fmt, qual).then((item) => {
                setDownloads((prev) => upsertDownload(prev, item));
                setActiveTab("queue");
              });
            }}
            onDelete={(id, deleteFile) => {
              void api
                .deleteDownloadAndFile(id, deleteFile)
                .then(() => refreshQueue());
            }}
            onClearCompleted={() => {
              void api.clearCompleted().then(() => refreshQueue());
            }}
            onOpenFolder={(path) => {
              void api.openContainingFolder(path);
            }}
            onOpenLogs={setLogItem}
            onExportHistory={(statuses) => void handleExport(statuses)}
          />
        )}

        {activeTab === "settings" && (
          <SettingsPage
            settings={settings}
            profiles={profiles}
            binaryStatus={binaryStatus}
            bootstrapping={bootstrapping}
            onUpdate={handleUpdateSettings}
            onBootstrap={() => void handleBootstrap()}
            onBootstrapAria2c={async () => {
              const status = await api.bootstrapAria2c();
              setBinaryStatus(status);
            }}
            onUpdateYtDlp={async () => {
              const status = await api.updateYtDlp();
              setBinaryStatus(status);
            }}
            onRollbackYtDlp={async () => {
              const status = await api.rollbackYtDlp();
              setBinaryStatus(status);
            }}
            onOpenProfileModal={(profile) =>
              setEditingProfile({ open: true, profile })
            }
            onDeleteProfile={async (id) => {
              await api.deleteProfile(id);
              await refreshProfiles();
            }}
          />
        )}
      </main>

      {rematchItem && (
        <RematchModal
          item={rematchItem}
          onSearchAgain={(id, query) => api.rematchSearch(id, query)}
          onSelect={async (id, choice) => {
            const updated = await api.selectMatch(id, choice);
            setDownloads((prev) => upsertDownload(prev, updated));
            setRematchItem(null);
          }}
          onClose={() => setRematchItem(null)}
        />
      )}

      {showBatchModal && (
        <BatchModal
          profiles={profiles}
          defaultProfileId={settings.activeProfileId}
          onSubmit={async (queries, subfolder, profileId) => {
            await api.batchEnqueue(queries, subfolder, profileId);
            await refreshQueue();
          }}
          onClose={() => setShowBatchModal(false)}
        />
      )}

      {playlistPreview && (
        <PlaylistModal
          preview={playlistPreview}
          profiles={profiles}
          defaultProfileId={settings.activeProfileId}
          onConfirm={async (
            entries,
            subfolder,
            profileId,
            queueImmediately
          ) => {
            await api.enqueuePlaylistEntries(
              entries,
              subfolder,
              playlistPreview.title,
              profileId,
              queueImmediately
            );
            await refreshQueue();
          }}
          onClose={() => setPlaylistPreview(null)}
        />
      )}

      {editingProfile.open && (
        <ProfileModal
          initial={editingProfile.profile}
          onSave={async (profile) => {
            await api.saveProfile(profile);
            await refreshProfiles();
          }}
          onClose={() => setEditingProfile({ open: false, profile: null })}
        />
      )}

      {logItem && (
        <LogDrawer item={logItem} onClose={() => setLogItem(null)} />
      )}
    </div>
  );
}
export default App;
