import { Pause, Play } from "lucide-react";
import type { BinaryStatus } from "../types/ipc";

export type AppTab = "queue" | "history" | "settings";

interface TopBarProps {
  activeTab: AppTab;
  onSelectTab: (tab: AppTab) => void;
  queueBadgeCount: number;
  activeCount: number;
  paused: boolean;
  onTogglePause: () => void;
  binaryStatus: BinaryStatus | null;
}

const TABS: { id: AppTab; label: string }[] = [
  { id: "queue", label: "Queue" },
  { id: "history", label: "History" },
  { id: "settings", label: "Settings" },
];

export function TopBar({
  activeTab,
  onSelectTab,
  queueBadgeCount,
  activeCount,
  paused,
  onTogglePause,
  binaryStatus,
}: TopBarProps) {
  const tabIndex = TABS.findIndex((t) => t.id === activeTab);
  const showPauseButton = paused || activeCount > 0;

  return (
    <header className="sticky top-0 z-10 bg-[var(--bg)]">
      <div className="mx-auto flex max-w-3xl items-center justify-between px-6 py-4">
        <div className="flex items-center gap-3">
          <span className="text-[15px] font-semibold tracking-tight text-[var(--text)]">
            AudioFlow
          </span>
          {binaryStatus && (
            <span
              className="inline-flex items-center gap-1.5 text-xs text-[var(--text-secondary)]"
              title={
                binaryStatus.ready
                  ? `yt-dlp ${binaryStatus.ytDlp.version ?? ""}`
                  : "Core binaries missing"
              }
            >
              <span
                className="h-1.5 w-1.5 rounded-full transition-colors duration-300"
                style={{
                  backgroundColor: !binaryStatus.ready
                    ? "var(--warn)"
                    : paused
                      ? "var(--warn)"
                      : "var(--ok)",
                }}
              />
              {!binaryStatus.ready ? "Setup" : paused ? "Paused" : "Ready"}
            </span>
          )}
          {showPauseButton && (
            <button
              type="button"
              onClick={onTogglePause}
              title={paused ? "Resume queue" : "Pause queue"}
              className="inline-flex items-center gap-1 rounded-lg bg-[var(--surface-muted)] px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-hover)] hover:text-[var(--text)]"
            >
              {paused ? (
                <Play className="h-3 w-3" />
              ) : (
                <Pause className="h-3 w-3" />
              )}
              {paused ? "Resume" : "Pause"}
            </button>
          )}
        </div>

        <nav
          aria-label="Primary navigation"
          className="relative grid grid-cols-3 rounded-lg bg-[var(--surface-muted)] p-0.5 text-xs font-medium"
        >
          <span
            aria-hidden="true"
            className="pointer-events-none absolute top-0.5 bottom-0.5 left-0.5 w-[calc(33.333%-1.5px)] rounded-md bg-[var(--surface)] shadow-xs transition-transform duration-200 ease-[cubic-bezier(0.22,1,0.36,1)]"
            style={{
              transform: `translateX(${tabIndex * 100}%)`,
            }}
          />
          {TABS.map((tab) => {
            const selected = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => onSelectTab(tab.id)}
                className={`relative z-10 flex items-center justify-center gap-1.5 rounded-md px-3.5 py-1.5 transition-colors duration-150 ${
                  selected
                    ? "text-[var(--text)]"
                    : "text-[var(--text-secondary)] hover:text-[var(--text)]"
                }`}
              >
                <span>{tab.label}</span>
                {tab.id === "queue" && queueBadgeCount > 0 && (
                  <span className="tabular-nums text-[11px] text-[var(--text-secondary)]">
                    {queueBadgeCount}
                  </span>
                )}
              </button>
            );
          })}
        </nav>
      </div>
    </header>
  );
}
