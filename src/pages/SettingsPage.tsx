import { useState } from "react";
import {
  FolderOpen,
  Loader2,
  Pencil,
  Plus,
  RefreshCw,
  Trash2,
  Undo2,
} from "lucide-react";
import { api, isTauriRuntime } from "../lib/tauri";
import {
  AUDIO_FORMATS,
  AUDIO_QUALITIES,
  COLLISION_POLICIES,
  RATE_LIMIT_OPTIONS,
  type AppSettings,
  type AudioFormat,
  type AudioQuality,
  type BinaryStatus,
  type CollisionPolicy,
  type DownloadProfile,
  type UpdateChannel,
  type UpdateCheckInfo,
} from "../types/ipc";

interface SettingsPageProps {
  settings: AppSettings;
  profiles: DownloadProfile[];
  binaryStatus: BinaryStatus | null;
  bootstrapping: boolean;
  onUpdate: (next: AppSettings) => Promise<void>;
  onBootstrap: () => void;
  onBootstrapAria2c: () => Promise<void>;
  onUpdateYtDlp: () => Promise<void>;
  onRollbackYtDlp: () => Promise<void>;
  onOpenProfileModal: (profile: DownloadProfile | null) => void;
  onDeleteProfile: (id: string) => Promise<void>;
}

interface ToggleRowProps {
  label: string;
  description: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}

function ToggleRow({ label, description, checked, onChange }: ToggleRowProps) {
  return (
    <div className="flex items-center justify-between gap-6 py-3.5">
      <div className="min-w-0">
        <p className="text-sm font-medium text-[var(--text)]">{label}</p>
        <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
          {description}
        </p>
      </div>

      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label}
        onClick={() => onChange(!checked)}
        className="relative h-6 w-10 shrink-0 rounded-full transition-colors duration-200"
        style={{
          backgroundColor: checked ? "var(--accent)" : "var(--surface-muted)",
        }}
      >
        <span
          className="block h-4.5 w-4.5 rounded-full shadow-xs transition-transform duration-200 ease-[cubic-bezier(0.22,1,0.36,1)]"
          style={{
            backgroundColor: checked ? "var(--accent-text)" : "var(--surface)",
            transform: checked ? "translateX(19px)" : "translateX(3px)",
          }}
        />
      </button>
    </div>
  );
}

export function SettingsPage({
  settings,
  profiles,
  binaryStatus,
  bootstrapping,
  onUpdate,
  onBootstrap,
  onBootstrapAria2c,
  onUpdateYtDlp,
  onRollbackYtDlp,
  onOpenProfileModal,
  onDeleteProfile,
}: SettingsPageProps) {
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updatingYtDlp, setUpdatingYtDlp] = useState(false);
  const [installingAria, setInstallingAria] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckInfo | null>(null);
  const [binaryError, setBinaryError] = useState<string | null>(null);

  const patch = (partial: Partial<AppSettings>) => {
    void onUpdate({ ...settings, ...partial });
  };

  async function handleBrowseOutput() {
    if (!isTauriRuntime()) return;
    const chosen = await api.pickOutputFolder(settings.outputDir);
    if (chosen) {
      patch({ outputDir: chosen });
    }
  }

  async function handleCheckUpdates() {
    if (!isTauriRuntime() || checkingUpdate) return;
    setCheckingUpdate(true);
    setBinaryError(null);
    try {
      const info = await api.checkYtDlpUpdate();
      setUpdateInfo(info);
    } catch (err) {
      setBinaryError(err instanceof Error ? err.message : String(err));
    } finally {
      setCheckingUpdate(false);
    }
  }

  async function handleApplyUpdate() {
    if (!isTauriRuntime() || updatingYtDlp) return;
    setUpdatingYtDlp(true);
    setBinaryError(null);
    try {
      await onUpdateYtDlp();
      setUpdateInfo(null);
    } catch (err) {
      setBinaryError(err instanceof Error ? err.message : String(err));
    } finally {
      setUpdatingYtDlp(false);
    }
  }

  async function handleRollback() {
    if (!isTauriRuntime() || updatingYtDlp) return;
    setUpdatingYtDlp(true);
    setBinaryError(null);
    try {
      await onRollbackYtDlp();
      setUpdateInfo(null);
    } catch (err) {
      setBinaryError(err instanceof Error ? err.message : String(err));
    } finally {
      setUpdatingYtDlp(false);
    }
  }

  async function handleInstallAria2c() {
    if (!isTauriRuntime() || installingAria) return;
    setInstallingAria(true);
    setBinaryError(null);
    try {
      await onBootstrapAria2c();
    } catch (err) {
      setBinaryError(err instanceof Error ? err.message : String(err));
    } finally {
      setInstallingAria(false);
    }
  }

  return (
    <div className="animate-view space-y-6 pb-8">
      <section className="space-y-4 rounded-2xl bg-[var(--surface)] p-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-sm font-semibold text-[var(--text)]">
            Download Profiles
          </h2>
          <button
            type="button"
            onClick={() => onOpenProfileModal(null)}
            className="inline-flex items-center gap-1 rounded-xl bg-[var(--surface-muted)] px-3 py-1.5 text-xs font-medium text-[var(--text)] transition-colors hover:bg-[var(--surface-hover)]"
          >
            <Plus className="h-3.5 w-3.5" />
            New profile
          </button>
        </div>

        <div>
          <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
            Default active profile
          </label>
          <select
            value={settings.activeProfileId}
            onChange={(e) => patch({ activeProfileId: e.target.value })}
            className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] focus:outline-none"
          >
            {profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name} ({p.audioFormat.toUpperCase()} · {p.audioQuality})
              </option>
            ))}
          </select>
        </div>

        <div className="divide-y divide-[var(--hairline)]">
          {profiles.map((p) => (
            <div
              key={p.id}
              className="flex items-center justify-between gap-3 py-2.5 text-xs"
            >
              <div className="min-w-0">
                <p className="font-medium text-[var(--text)]">{p.name}</p>
                <p className="mt-0.5 truncate text-[11px] text-[var(--text-secondary)]">
                  {p.audioFormat.toUpperCase()} · {p.audioQuality} ·{" "}
                  {p.filenameTemplate}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  title="Edit profile"
                  onClick={() => onOpenProfileModal(p)}
                  className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
                >
                  <Pencil className="h-3.5 w-3.5" />
                </button>
                {!p.isBuiltin && (
                  <button
                    type="button"
                    title="Delete profile"
                    onClick={() => void onDeleteProfile(p.id)}
                    className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--surface-muted)] hover:text-[var(--err)]"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                )}
              </div>
            </div>
          ))}
        </div>
      </section>

      <section className="space-y-4 rounded-2xl bg-[var(--surface)] p-5">
        <h2 className="text-sm font-semibold text-[var(--text)]">
          Output & Fallback Encoding
        </h2>

        <div className="grid gap-4 sm:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Fallback format
            </label>
            <select
              value={settings.audioFormat}
              onChange={(e) => patch({ audioFormat: e.target.value as AudioFormat })}
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] transition-colors hover:bg-[var(--surface-hover)] focus:outline-none"
            >
              {AUDIO_FORMATS.map((f) => (
                <option key={f.value} value={f.value}>
                  {f.label}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Fallback bitrate / quality
            </label>
            <select
              value={settings.audioQuality}
              onChange={(e) =>
                patch({ audioQuality: e.target.value as AudioQuality })
              }
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] transition-colors hover:bg-[var(--surface-hover)] focus:outline-none"
            >
              {AUDIO_QUALITIES.map((q) => (
                <option key={q.value} value={q.value}>
                  {q.label}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div>
          <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
            Global save location
          </label>
          <div className="flex gap-2">
            <input
              type="text"
              value={settings.outputDir}
              onChange={(e) => patch({ outputDir: e.target.value })}
              className="flex-1 rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] transition-colors focus:bg-[var(--surface-hover)] focus:outline-none"
            />
            <button
              type="button"
              onClick={() => void handleBrowseOutput()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--surface-muted)] px-3.5 py-2 text-xs font-medium text-[var(--text)] transition-colors hover:bg-[var(--surface-hover)] active:scale-[0.98]"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              Browse
            </button>
          </div>
        </div>
      </section>

      <section className="space-y-4 rounded-2xl bg-[var(--surface)] p-5">
        <h2 className="text-sm font-semibold text-[var(--text)]">
          Queue & Performance
        </h2>

        <div className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <p className="text-sm font-medium text-[var(--text)]">
              Concurrent downloads
            </p>
            <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
              Maximum parallel track downloads running simultaneously.
            </p>
          </div>
          <div className="flex items-center gap-1 rounded-xl bg-[var(--surface-muted)] p-0.5 text-xs font-medium">
            {[1, 2, 3, 4, 5].map((n) => (
              <button
                key={n}
                type="button"
                onClick={() => patch({ concurrentDownloads: n })}
                className={`rounded-lg px-3 py-1 tabular-nums transition-colors ${
                  settings.concurrentDownloads === n
                    ? "bg-[var(--surface)] text-[var(--text)] shadow-xs"
                    : "text-[var(--text-secondary)] hover:text-[var(--text)]"
                }`}
              >
                {n}
              </button>
            ))}
          </div>
        </div>

        <div className="grid gap-4 sm:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Speed limit (per download)
            </label>
            <select
              value={settings.rateLimitKbps}
              onChange={(e) => patch({ rateLimitKbps: Number(e.target.value) })}
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] focus:outline-none"
            >
              {RATE_LIMIT_OPTIONS.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Duplicate & collision policy
            </label>
            <select
              value={settings.collisionPolicy}
              onChange={(e) =>
                patch({ collisionPolicy: e.target.value as CollisionPolicy })
              }
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] focus:outline-none"
            >
              {COLLISION_POLICIES.map((p) => (
                <option key={p.value} value={p.value}>
                  {p.label}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div className="divide-y divide-[var(--hairline)] pt-1">
          <ToggleRow
            label="Accelerate with aria2c"
            description="Use 4-connection segmented downloading via aria2c when available."
            checked={settings.useAria2c}
            onChange={(v) => patch({ useAria2c: v })}
          />
          <ToggleRow
            label="Auto-approve top match"
            description="Skip staging review and queue top search match immediately."
            checked={settings.autoApprove}
            onChange={(v) => patch({ autoApprove: v })}
          />
          <ToggleRow
            label="Search full YouTube"
            description="Include all YouTube videos instead of prioritizing YouTube Music."
            checked={settings.searchFullYoutube}
            onChange={(v) => patch({ searchFullYoutube: v })}
          />
        </div>
      </section>

      <section className="divide-y divide-[var(--hairline)] rounded-2xl bg-[var(--surface)] px-5 py-1.5">
        <ToggleRow
          label="Minimize to system tray"
          description="Keep downloads running in the background when closing the window."
          checked={settings.minimizeToTray}
          onChange={(v) => patch({ minimizeToTray: v })}
        />
        <ToggleRow
          label="Desktop notifications"
          description="Notify when queued downloads finish while the window is unfocused."
          checked={settings.desktopNotifications}
          onChange={(v) => patch({ desktopNotifications: v })}
        />
        <ToggleRow
          label="Watch clipboard for YouTube links"
          description="Offer to stage copied YouTube or YouTube Music URLs when returning to the app."
          checked={settings.clipboardWatcher}
          onChange={(v) => patch({ clipboardWatcher: v })}
        />
      </section>

      <section className="rounded-2xl bg-[var(--surface)] p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-sm font-semibold text-[var(--text)]">
              Extraction Binaries
            </h2>
            <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
              Verified yt-dlp, FFmpeg, and optional aria2c executables.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="yt-dlp release channel"
              value={settings.ytDlpChannel}
              onChange={(e) => {
                setUpdateInfo(null);
                patch({ ytDlpChannel: e.target.value as UpdateChannel });
              }}
              className="rounded-xl bg-[var(--surface-muted)] px-2.5 py-2 text-xs text-[var(--text)] focus:outline-none"
            >
              <option value="stable">Stable</option>
              <option value="nightly">Nightly</option>
            </select>

            <button
              type="button"
              disabled={checkingUpdate || updatingYtDlp}
              onClick={() => void handleCheckUpdates()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-xs font-medium text-[var(--text)] transition-colors hover:bg-[var(--surface-hover)] disabled:opacity-50"
            >
              {checkingUpdate && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              Check updates
            </button>

            <button
              type="button"
              disabled={bootstrapping || updatingYtDlp}
              onClick={onBootstrap}
              className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-xs font-medium text-[var(--text)] transition-colors hover:bg-[var(--surface-hover)] disabled:opacity-50"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${bootstrapping ? "animate-spin" : ""}`}
              />
              {bootstrapping ? "Installing..." : "Verify / Install"}
            </button>
          </div>
        </div>

        <div className="mt-3 pt-1">
          <ToggleRow
            label="Prefer system PATH binaries"
            description="Look for yt-dlp, ffmpeg, and aria2c on PATH before app-managed builds."
            checked={settings.preferSystemBinaries}
            onChange={(v) => patch({ preferSystemBinaries: v })}
          />
        </div>

        {updateInfo && (
          <div className="mt-3 flex flex-wrap items-center justify-between gap-3 rounded-xl bg-[var(--surface-muted)] px-3.5 py-2.5 text-xs">
            <span className="text-[var(--text)]">
              {updateInfo.updateAvailable
                ? `Update available (${updateInfo.channel}): ${updateInfo.latestVersion}`
                : `yt-dlp is up to date (${updateInfo.latestVersion})`}
            </span>
            {updateInfo.updateAvailable && (
              <button
                type="button"
                disabled={updatingYtDlp}
                onClick={() => void handleApplyUpdate()}
                className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 py-1 font-medium text-[var(--accent-text)] transition-opacity hover:opacity-90 disabled:opacity-50"
              >
                {updatingYtDlp && <Loader2 className="h-3 w-3 animate-spin" />}
                Update now
              </button>
            )}
          </div>
        )}

        {binaryError && (
          <p className="mt-2 text-xs" style={{ color: "var(--err)" }}>
            {binaryError}
          </p>
        )}

        <div className="mt-3 divide-y divide-[var(--hairline)]">
          {[
            { name: "yt-dlp", info: binaryStatus?.ytDlp },
            { name: "ffmpeg", info: binaryStatus?.ffmpeg },
            { name: "aria2c", info: binaryStatus?.aria2c },
          ].map(({ name, info }) => (
            <div
              key={name}
              className="flex items-center justify-between gap-4 py-2.5 text-xs"
            >
              <div className="min-w-0">
                <p className="font-medium text-[var(--text)]">{name}</p>
                <p
                  className="mt-0.5 truncate text-[11px] text-[var(--text-tertiary)]"
                  title={info?.path ?? undefined}
                >
                  {info?.path || "Not detected"}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-3 text-right">
                {name === "yt-dlp" && binaryStatus?.ytDlpRollbackAvailable && (
                  <button
                    type="button"
                    disabled={updatingYtDlp}
                    onClick={() => void handleRollback()}
                    className="inline-flex items-center gap-1 rounded-lg bg-[var(--surface-muted)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-hover)] hover:text-[var(--text)]"
                  >
                    <Undo2 className="h-3 w-3" />
                    Rollback
                  </button>
                )}
                {name === "aria2c" && !info?.available && (
                  <button
                    type="button"
                    disabled={installingAria}
                    onClick={() => void handleInstallAria2c()}
                    className="rounded-lg bg-[var(--surface-muted)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-hover)] hover:text-[var(--text)]"
                  >
                    {installingAria ? "Installing..." : "Setup"}
                  </button>
                )}
                <div>
                  <p
                    className="font-medium"
                    style={{
                      color: info?.available
                        ? "var(--ok)"
                        : name === "aria2c"
                          ? "var(--text-secondary)"
                          : "var(--warn)",
                    }}
                  >
                    {info?.available
                      ? info.source
                      : name === "aria2c"
                        ? "optional"
                        : "missing"}
                  </p>
                  {info?.version && (
                    <p className="mt-0.5 max-w-44 truncate text-[11px] text-[var(--text-secondary)]">
                      {info.version}
                    </p>
                  )}
                </div>
              </div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
