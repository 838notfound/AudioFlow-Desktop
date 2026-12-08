# AudioFlow Desktop — Cross-Platform Architecture & 4-Phase Build Plan

## 1. Vision & Scope Boundaries

**AudioFlow Desktop** is a cross-platform (**Windows & Linux**) desktop audio downloader and download manager built on the same `yt-dlp` + `FFmpeg` core as [838notfound/audioflow](https://github.com/838notfound/audioflow), upgraded for desktop workflows and complete download lifecycle management.

### What AudioFlow Desktop IS
- A fast, privacy-first, offline-first **audio extraction & download manager** powered by `yt-dlp`, `FFmpeg`, and optional `aria2c`.
- A **staged matching & verification tool** (search/URL/batch/playlist -> review & rematch -> queue -> download -> verify -> tag).
- A **download management hub** with concurrency control, presets, duplicate detection, history/audit logs, failure diagnostics, and post-download automated tagging.

### What AudioFlow Desktop IS NOT (Explicit Anti-Scope)
- **Not a music player or local song/library manager.** There will be no built-in audio playback engine/player queue, equalizer, smart playlists, folder library scanner, play counts, or karaoke/synced-lyrics viewer.
- Completed downloads remain accessible through **Download History** for download-centric actions only (verify file on disk, open containing folder, re-download in another format, retry, inspect logs, or clear history).

---

## 2. Reference Analysis: `838notfound/audioflow` (Android Baseline)

Inspecting the existing Android repository reveals a strong core workflow that we will preserve and adapt for desktop:

| Subsystem | Android Implementation (`838notfound/audioflow`) | Desktop Adaptation Strategy |
| :--- | :--- | :--- |
| **Extraction Core** | `youtubedl-android` (`yt-dlp`, `ffmpeg`, `aria2c`) | Native OS binaries (`yt-dlp`, `ffmpeg`, `aria2c` + JS runtime if needed) managed as subprocesses |
| **Search & Resolution** | Multi-tier in `YoutubeDownloadEngine.kt`: YT Music InnerTube (`WEB_REMIX`) → `yt-dlp ytmusicsearch` → YT InnerTube (`WEB`) → HTML `ytInitialData` scrape → `yt-dlp ytsearch`; direct URL/ID via `oEmbed`; LRU cache (100 entries) & confidence scoring | Port multi-tier search + confidence scoring directly; expand direct URL support to playlists/albums via `--flat-playlist --dump-single-json` |
| **Staging & Rematch** | `STAGING` → `QUEUED` → `DOWNLOADING` → `EXTRACTING_AUDIO` → `COMPLETED` / `FAILED`; `StagingMatchCard` & `RematchBottomSheet` with alternative matches | Retain `STAGING` pipeline; upgrade to a keyboard-friendly desktop table/split-pane with bulk select, batch actions, and instant rematch |
| **Batch Processing** | `BatchInputDialog` (newline/comma-separated queries, `Semaphore(6)` parallel search) | Support multi-line text, `.txt`/`.csv` file import, and full playlist/album URL expansion |
| **Queue Worker** | `DownloadService.kt` (sequential loop; `concurrentDownloads` setting exists in `SettingsDataStore` but is unused) | True configurable worker pool (`1..5` concurrent downloads), pause/resume, priority ordering, bandwidth throttling |
| **Formats & Quality** | `MP3`, `M4A`, `OPUS`, `FLAC`, `WAV` (`320k`, `256k`, `192k`, `128k`, `best`) | Same formats + named **Download Profiles** & filename templates |
| **Tagging** | Basic `yt-dlp --add-metadata` and `--embed-thumbnail` (MP3/M4A only) | Upgrade in Phase 4 to title normalization, external metadata lookup, square cover art, native container tagging, and Lyricify-inspired lyrics enrichment |
| **Binary Updates** | In-app OTA updater (`YoutubeDL.updateYoutubeDL`) | Cross-platform atomic binary updater (`yt-dlp` + `ffmpeg`) with SHA-256 checksum verification |

---

## 3. Recommended Cross-Platform Stack (Windows & Linux)

### Primary Stack: **Tauri v2 (Rust Backend + React / TypeScript Frontend)**

Why Tauri v2 fits AudioFlow Desktop best:
1. **Cross-Platform Parity (Windows 10/11 & Linux x86_64/arm64):** Single codebase compiling native binaries (`.msi`/`.exe` NSIS on Windows; `.AppImage`, `.deb`, `.rpm`, and portable `.tar.gz` on Linux) using WebView2 (Windows) and WebKitGTK (Linux).
2. **Low Footprint & High Concurrency:** ~15 MB installer footprint (unlike 120+ MB Electron/JVM bundles), native async `tokio` runtime for managing multiple `yt-dlp`/`ffmpeg`/`aria2c` subprocesses simultaneously without blocking UI.
3. **First-Class Subprocess & OS Integration:**
   - **Windows:** `CREATE_NO_WINDOW` (`0x08000000`) process creation flags so `yt-dlp.exe`/`ffmpeg.exe` never flash console windows; Windows Job Objects for clean process-tree termination on cancel/exit.
   - **Linux:** POSIX process groups (`setsid` / `SIGTERM` → `SIGKILL`) and XDG Base Directory compliance (`~/.config`, `~/.local/share`, `~/Music`).
   - Native system tray, desktop notifications, clipboard access, and file-explorer reveal (`explorer /select,` on Windows, `xdg-open` / D-Bus `FileManager1` on Linux).
4. **Pure-Rust Audio Tagging (`lofty`):** For Phase 4, Rust's `lofty` crate reads/writes ID3v2.3/v2.4 (MP3), MP4 atoms (M4A), and Vorbis Comments + `METADATA_BLOCK_PICTURE` (FLAC/Opus) natively on Windows and Linux without bundling C++ TagLib build toolchains.
5. **Local Persistence (`SQLite` via `sqlx` or `rusqlite`):** Transactional ACID storage for queue state, batch groups, download history, profiles, and execution logs.

*(Alternative considered: Compose Multiplatform Desktop would allow sharing Kotlin logic with Android, but requires bundling a ~80–100 MB JVM runtime and lacks a mature pure-JVM TagLib/process-group ecosystem without JNI wrappers. Tauri v2 + Rust is leaner and more reliable for native desktop process management.)*

### High-Level Architecture

```text
┌──────────────────────────────────────────────────────────────────────┐
│                    Frontend (React + TypeScript)                     │
│  [Queue & Staging View]  [History & Logs View]  [Profiles/Settings]  │
│                 ▲                            │                       │
│     Tauri Events│(progress, speed, status)   │ IPC Commands          │
└─────────────────┼────────────────────────────┼───────────────────────┘
                  │                            ▼
┌──────────────────────────────────────────────────────────────────────┐
│                       Rust Core (Tauri v2 Backend)                   │
│                                                                      │
│  ┌──────────────────┐  ┌───────────────────┐  ┌───────────────────┐  │
│  │ Search & Resolve │  │  Download Manager │  │  Post-Processor   │  │
│  │ - YT Music IT    │  │  - Worker Pool    │  │  - Title Cleaner  │  │
│  │ - YT InnerTube   │  │  - Pause/Resume   │  │  - Metadata API   │  │
│  │ - Playlist Exp.  │  │  - Rate Limiting  │  │  - Square Art     │  │
│  │ - Confidence/LRU │  │  - Duplicate Guard│  │  - Lofty Tagger   │  │
│  └────────┬─────────┘  └─────────┬─────────┘  │  - Lyrics (.lrc)  │  │
│           │                      │            └─────────┬─────────┘  │
│           ▼                      ▼                      ▼            │
│  ┌────────────────────────────────────────────────────────────────┐  │
│  │   Platform & Binary Abstraction (Windows / Linux)              │  │
│  │   - Managed yt-dlp, ffmpeg, aria2c (+ atomic OTA updater)      │  │
│  │   - Process tree lifecycle & stdout/stderr streaming           │  │
│  │   - Cross-platform path/filename sanitizer & SQLite store      │  │
│  └────────────────────────────────────────────────────────────────┘  │
└──────────────────────────────────────────────────────────────────────┘
```

### Proposed Repository Layout
```text
AudioFlow-Desktop/
├── src/                        # React + TypeScript UI
│   ├── components/             # StagingRow, DownloadRow, RematchModal, LogDrawer, BatchModal
│   ├── pages/                  # QueuePage, HistoryPage, ProfilesPage, SettingsPage
│   ├── stores/                 # Zustand / TanStack Query IPC state
│   └── hooks/                  # Keyboard shortcuts, Tauri event listeners
├── src-tauri/
│   ├── src/
│   │   ├── main.rs / lib.rs    # Tauri setup, tray, IPC command registry
│   │   ├── db/                 # SQLite migrations, models, DAOs
│   │   ├── engine/
│   │   │   ├── search.rs       # InnerTube + oEmbed + yt-dlp fallback + LRU cache
│   │   │   ├── downloader.rs   # Worker pool, yt-dlp/aria2c runner, progress parser
│   │   │   ├── binaries.rs     # Binary discovery, bootstrap, SHA256 OTA updater
│   │   │   └── platform.rs     # Windows/Linux process kill, paths, filename sanitizer
│   │   ├── tagging/            # (Phase 4) Metadata lookup, square art, lofty, lyrics
│   │   └── commands/           # Tauri IPC handlers
│   └── Cargo.toml
└── .github/workflows/          # Cross-platform CI (ubuntu-latest + windows-latest)
```

---

## 4. Phased Development Plan (4 Phases)

---

### Phase 1: Core Foundation & Minimum Viable Downloader (From Scratch)
**Goal:** Stand up a clean, compiling cross-platform desktop shell on **Windows & Linux** capable of searching/resolving a track, downloading it via `yt-dlp` + `FFmpeg`, persisting state in SQLite, and reporting live progress.

#### 1.1 Project Scaffolding & CI
- Initialize Tauri v2 + Vite + React + TypeScript + Tailwind/UI component library.
- Configure GitHub Actions build matrix (`windows-latest`, `ubuntu-latest`) early so cross-platform issues are caught on every commit.
- Configure structured logging (`tracing` + rotating log file in OS app-data dir).

#### 1.2 Cross-Platform OS & Binary Foundation
- **OS Directories (`platform.rs`):**
  - Linux: `$XDG_CONFIG_HOME/audioflow`, `$XDG_DATA_HOME/audioflow`, default output `~/Music/AudioFlow`.
  - Windows: `%APPDATA%\AudioFlow`, `%LOCALAPPDATA%\AudioFlow`, default output `%USERPROFILE%\Music\AudioFlow`.
- **Cross-Platform Filename Sanitizer:** Strip/replace `<>:"/\|?*`, Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1..9`, `LPT1..9`), trailing dots/spaces, and enforce safe path length limits.
- **Process Runner:**
  - Windows: Spawn with `CREATE_NO_WINDOW` and attach to a Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) so cancelling or quitting never leaves orphaned `yt-dlp.exe` / `ffmpeg.exe` processes.
  - Linux: Spawn in a dedicated process group (`setsid`), terminate cleanly via `SIGTERM` then `SIGKILL`.
- **Binary Bootstrapper (`binaries.rs`):**
  - Locate managed `yt-dlp` (`yt-dlp.exe` / `yt-dlp`) and `ffmpeg` (`ffmpeg.exe` / `ffmpeg`) in app data directory (with optional toggle to use system `PATH` binaries on Linux).
  - First-run setup flow if binaries are missing: download official release binaries, verify SHA-256, `chmod +x` on Linux.

#### 1.3 SQLite Persistence & Core Models
- Tables for Phase 1:
  - `download_items`: `id`, `query`, `song_title`, `artist`, `video_id`, `source_url`, `duration_sec`, `thumbnail_url`, `confidence`, `alternatives_json`, `status` (`STAGING`, `QUEUED`, `DOWNLOADING`, `EXTRACTING`, `PAUSED`, `COMPLETED`, `FAILED`, `CANCELLED`), `progress`, `speed_text`, `eta_text`, `output_path`, `file_size_bytes`, `audio_format`, `audio_quality`, `error_message`, `created_at`, `updated_at`.
  - `app_settings`: key-value or typed settings table (`audio_format`, `audio_quality`, `output_dir`, `add_metadata`, `embed_thumbnail`, `search_full_youtube`, `auto_approve`).
- Crash-recovery rule on app launch: any row left in `DOWNLOADING` or `EXTRACTING` from an unclean exit resets to `QUEUED` (or `FAILED` with one-click retry).

#### 1.4 Search & Extraction Engine (Porting AudioFlow Core)
- Port `YoutubeDownloadEngine.kt` multi-tier search into `engine/search.rs`:
  1. Direct YouTube URL / 11-char Video ID detection → `oEmbed` + metadata check.
  2. Tier 1 (Music mode): YouTube Music InnerTube (`music.youtube.com/youtubei/v1/search`, `WEB_REMIX`).
  3. Tier 2 (Music mode): `yt-dlp ytmusicsearch{n}:{query} --dump-single-json --flat-playlist`.
  4. Tier 3 (Full YT): YouTube InnerTube (`WEB`) → lightweight HTML `ytInitialData` fallback → `yt-dlp ytsearch{n}:{query}`.
- In-memory LRU search cache (100 entries) and word-overlap + rank confidence calculation.
- **Sequential Download Pipeline (Phase 1 Baseline):**
  - `yt-dlp -f bestaudio/best -x --audio-format <mp3|m4a|opus|flac|wav> --audio-quality <320k|256k|192k|128k|0> --newline --progress-template ...`
  - Optional `--add-metadata` and `--embed-thumbnail` (for supported containers).
  - Parse `[download]` percentages/speed/ETA and `[ExtractAudio]`/`[ffmpeg]` post-processing transitions, emitting Tauri events throttled at ~200ms to keep UI smooth.

#### 1.5 Minimal Desktop UI (Phase 1)
- Clean sidebar navigation: **Queue**, **Settings**.
- Single search/URL bar → instant enqueue or basic list row showing progress bar, speed, ETA, and status badge.
- Minimal Settings page: Output folder picker (native OS folder dialog), Format (`MP3`, `M4A`, `OPUS`, `FLAC`, `WAV`), Quality/Bitrate, Basic Metadata/Thumbnail toggles.

**Phase 1 Exit Criteria:** User can launch the app on both Windows and Linux, paste a YouTube URL or search query, and download a properly converted audio file to their chosen folder with live progress and persistent state across restarts.

---

### Phase 2: Staging Workflow, Batch & Playlist Ingestion, and Desktop Shell
**Goal:** Bring full feature parity with Android AudioFlow's staging/rematch model, expand ingestion to playlists and bulk inputs, add desktop-native ergonomics, and implement the OTA binary updater.

#### 2.1 Staging & Match Verification Workflow
- Implement the full `STAGING` review section above the active queue (mirroring `QueueScreen.kt`):
  - Confidence indicator badge (e.g., High >= 85%, Medium 65–84%, Low < 65%).
  - **Rematch Modal / Drawer (`RematchBottomSheet` equivalent):** Lists the top 5–10 alternatives (thumbnail, title, channel/artist, duration, confidence) plus a "Search again with edited query" box.
  - Bulk actions: **Approve Selected**, **Approve All**, **Clear Staging**.
  - Respect `auto_approve` setting to bypass `STAGING` straight to `QUEUED` when desired.

#### 2.2 Batch & Playlist / Album Ingestion
- **Batch Input Dialog:**
  - Multi-line / comma-separated track list input, `.txt`/`.csv` drag-and-drop or file picker, and clipboard paste.
  - Bounded parallel resolution (`tokio::sync::Semaphore` with 6 concurrent permits) matching Android's `batchSearchAndEnqueue` behavior while streaming results into Staging as they resolve.
- **Playlist & Album Expansion (Desktop Upgrade):**
  - Detect YouTube / YouTube Music playlist & album URLs (`list=...`).
  - Run `yt-dlp --flat-playlist --dump-single-json` to expand entries rapidly without downloading streams.
  - Present a **Playlist Preview Checklist** (select/deselect tracks, assign a batch tag/subfolder, then send selected tracks to `STAGING` or `QUEUED`).

#### 2.3 Desktop Shell & Ergonomics
- **System Tray & Background Execution:** Minimize to tray option; tray tooltip shows active download count/progress; tray menu (`Show Window`, `Pause/Resume Queue`, `Quit`).
- **Native Desktop Notifications:** Alert on batch completion or download errors when window is minimized/unfocused.
- **Clipboard URL Watcher (Opt-In):** Toggleable listener that detects copied YouTube / YT Music URLs and offers a non-intrusive toast/banner to stage or queue them.
- **Keyboard Shortcuts & OS Integration:**
  - `Ctrl+V` (global focus on Queue) to paste/search, `Ctrl+B` to open Batch Import, `Ctrl+Enter` to Approve All Staging, `Delete` to remove selected.
  - "Open Containing Folder" (highlights exact file on Windows Explorer / Linux file managers).

#### 2.4 In-App OTA Binary Updater
- Check GitHub Releases API for latest `yt-dlp` (Stable / Nightly channel toggle) and `ffmpeg` builds.
- Download to staging temp file → verify SHA-256 → wait for active `yt-dlp` jobs to pause/finish (critical on Windows due to executable file locks) → atomic swap → update displayed version.
- Keep previous binary as `.bak` for instant one-click rollback if a new `yt-dlp` release breaks extraction.

**Phase 2 Exit Criteria:** User can bulk-import text lists or full playlists, review and rematch candidates in Staging, run background downloads from the system tray, and update `yt-dlp` safely inside the app on Windows and Linux.

---

### Phase 3: Feature-Rich Download Management (Queue Control, Presets, Deduplication & Audit)
**Goal:** Transform the app from a simple queue runner into a rock-solid **download manager**—strictly focused on managing downloads, never song/library playback.

#### 3.1 Concurrent Worker Pool & Queue Control
- **Configurable Concurrency (`1..5` parallel workers):** Fix the unused `concurrentDownloads` concept from Android by running a bounded worker pool driven by a `tokio::sync::Notify` scheduler.
- **Granular Job Controls:**
  - **Pause / Resume** individual items or entire queue (leveraging `yt-dlp --continue` / `.part` files; cleanly stops active subprocess and preserves partial file state until resumed or cancelled).
  - **Priority Reordering:** Drag-and-drop or "Move to Top" / "Move Up/Down" on `QUEUED` items (`queue_order` column).
  - **Bandwidth Throttling:** Global speed limit setting (e.g., `Unlimited`, `500 KB/s`, `2 MB/s`, `5 MB/s`) mapped to `yt-dlp --limit-rate`.
  - **Aria2c Acceleration:** Optional toggle for `aria2c` segmented downloading (`-j 4 -x 4 -s 4 -k 1M`) with managed `aria2c` binary support on Windows & Linux.

#### 3.2 Download Profiles & Output Path Templates
- **Named Download Profiles (`download_profiles` table):**
  - Built-in defaults (e.g., *Archival FLAC*, *High-Quality MP3 320k*, *Compact Opus 128k*) plus user-created custom profiles.
  - Each profile specifies: format, bitrate/quality, embed art/metadata flags, lyrics preference (used in Phase 4), base folder, and filename/folder template.
  - Allow overriding profile per-batch or per-staged-item before queueing.
- **Tokenized Filename & Subfolder Templates:**
  - Tokens: `{artist}`, `{title}`, `{album}`, `{year}`, `{track_number}`, `{playlist_title}`, `{playlist_index}`, `{format}`, `{video_id}`.
  - Live filename preview in Settings/Profile editor showing exact cross-platform sanitized path.

#### 3.3 Duplicate & Collision Guard
- **Pre-Enqueue & Pre-Download Check:**
  - Check SQLite history for matching `(video_id, audio_format)` and check target filesystem path for existing files.
  - Configurable collision policy: **Skip Duplicate**, **Ask / Flag in Staging**, **Overwrite**, or **Auto-Rename (`(1)`, `(2)`)**.
  - Surface a clear `"Already downloaded on <date>"` badge in Staging/Playlist Preview so users don't waste bandwidth re-downloading tracks.

#### 3.4 Download History, Diagnostics & Portability
- **Download History View** (purposefully scoped as *download management*, replacing Android's "Library" label):
  - Search & filter by **Status** (`Completed`, `Failed`, `Cancelled`), **Format**, **Batch/Playlist Group**, and **Date Range**.
  - **File Integrity Indicator:** On view/refresh, verify `output_path` still exists on disk; show `"Moved / Missing"` badge if the user moved or deleted the file externally (with option to remove record or re-download).
  - **Download-focused actions:** `Open Folder`, `Re-download in Different Format`, `Retry Failed` (single or bulk), `Copy Source URL`, `Remove Record` vs `Delete File from Disk` (explicitly confirmed).
- **Per-Item Execution Log Drawer:**
  - Store bounded stdout/stderr output (`download_logs` table or ring buffer) per download attempt, showing exact `yt-dlp` / `ffmpeg` command arguments and failure trace so users can diagnose HTTP 403/429, geo-blocks, or cookie/age-gate issues.
- **Queue & Link Export/Import:**
  - Export failed or queued URLs/queries as `.txt` or `.json` backup; import saved queues.

**Phase 3 Exit Criteria:** User has full control over parallel downloads, bandwidth, presets, filename templates, duplicate prevention, download history auditing, and failure diagnostics.

---

### Phase 4: Automatic Tagging & Metadata/Lyrics Enrichment (Lyricify-Inspired Pipeline)
**Goal:** Eliminate messy YouTube metadata (`"Song Name (Official Audio) ft. X"`, channel names like `"Artist - Topic"`, 16:9 letterboxed thumbnails) by running an automated post-download tagging & enrichment pipeline—without adding a music player or local library organizer.

#### 4.1 Title & Artist Normalization Pre-Processor
- Before metadata lookup and tagging, clean raw YouTube titles/channels:
  - Strip noise tokens (`(Official Video)`, `[Official Audio]`, `(Lyrics)`, `(HD/4K)`, `[Visualizer]`, `VEVO`, ` - Topic`).
  - Split `Artist - Title` patterns when channel is generic or an aggregator.
  - Preserve user-edited title/artist if modified during `STAGING` review.

#### 4.2 External Metadata & Square Artwork Enrichment
- **Metadata Providers (Configurable Priority & Offline Fallback):**
  - Query public music metadata APIs (e.g., **MusicBrainz** + **Cover Art Archive**, **iTunes Search API**, or **Deezer API**) using cleaned `(artist, title)` and track duration tolerance (e.g., `±5s` guard against live/remix mismatches).
  - Fetch structured fields: canonical `Title`, `Artist`, `Album`, `Album Artist`, `Track Number`, `Disc Number`, `Release Date / Year`, `Genre`, `Composer`, `ISRC`.
- **High-Resolution Square Artwork Pipeline:**
  - Prefer square album artwork from the matched metadata release (e.g., `600x600`–`1200x1200` JPEG/PNG).
  - Fallback to YouTube thumbnail (`maxresdefault` / `hqdefault`) with optional automatic **1:1 center-crop** to remove 16:9 black bars.

#### 4.3 Native Cross-Platform Container Tagging (`lofty`)
- Run after `FFmpeg` extraction completes (`TAGGING` sub-state):
  - **MP3:** ID3v2.4 / ID3v2.3 (`TIT2`, `TPE1`, `TALB`, `TPE2`, `TRCK`, `TPOS`, `TDRC`, `TCON`, `TSRC`, `APIC` cover art, `USLT` / `SYLT` lyrics).
  - **M4A (AAC/ALAC):** MP4 iTunes-style atoms (`©nam`, `©ART`, `©alb`, `aART`, `trkn`, `disk`, `©day`, `©gen`, `covr`, `©lyr`).
  - **FLAC & Opus:** Vorbis Comments (`TITLE`, `ARTIST`, `ALBUM`, `ALBUMARTIST`, `TRACKNUMBER`, `DISCNUMBER`, `DATE`, `GENRE`, `ISRC`, `LYRICS`) + `METADATA_BLOCK_PICTURE` cover art (fixing Android AudioFlow's limitation where `--embed-thumbnail` only worked for MP3/M4A).

#### 4.4 Lyrics & Rich Tagging Architecture — Reference: [AmanRajAryan/Lyricify](https://github.com/AmanRajAryan/Lyricify/)
For the automated lyrics and rich metadata enrichment stage, we explicitly design Phase 4 around the patterns proven in **[AmanRajAryan/Lyricify](https://github.com/AmanRajAryan/Lyricify/)** (adapted strictly for *post-download automatic tagging*, excluding Lyricify's playback/synced-lyrics viewer UI and local library browser):

- **What we adopt from Lyricify's design:**
  1. **Structured Metadata & Lyrics Pipeline (`SearchRepository` → `LyricsRepository` pattern):**
     - Lyricify separates track identification from rich metadata + lyrics retrieval (`LyricsResponse` holding `ttml`, `plain`, `lrc`, `elrc`, `artworkUrl`, `genreNames`, `releaseDate`, `isrc`, `trackNumber`, `discNumber`, `composerName`, `songwriters`).
     - AudioFlow Desktop will mirror this two-step enrichment model: match the downloaded track ID/canonical metadata, then optionally fetch lyrics + extended tags in one pass.
  2. **Multi-Format Lyrics Parsing & Conversion (`TtmlParser` → `LyricsConverter` pattern):**
     - When TTML or synced lyrics are fetched (e.g., from LRCLIB or Lyricify-compatible TTML/LRC providers), convert deterministically into:
       - **Plain text** (for universal `USLT` / `©lyr` / `LYRICS` embedded tags),
       - **Standard `.lrc`** (line-synced timestamps `[mm:ss.xx]`),
       - **Enhanced `.elrc`** (word-level `<mm:ss.xx>` timestamps when available).
  3. **Dual Output Strategy (`EmbeddingManager` + `LrcSaver` pattern):**
     - Mirrors Lyricify's TagLib embedding + sidecar saver options, configurable per Download Profile:
       - *Embed lyrics directly inside the audio file tags* (`USLT` / `©lyr` / `LYRICS`), and/or
       - *Save `.lrc` (or `.ttml`) sidecar file* next to the downloaded audio file using the exact same sanitized basename.
- **Pre-Download Tag Override in Staging (Download-Focused UX):**
  - Allow users to preview or edit the resolved `Title`, `Artist`, `Album`, `Year`, and `Auto-Tag / Fetch Lyrics` toggle right inside the **Staging / Rematch** panel *before* downloading—keeping the workflow 100% download-centric rather than turning AudioFlow into an offline tag-management library app.
- **Interoperability:** Files downloaded by AudioFlow Desktop emerge fully tagged with square artwork and embedded/sidecar `.lrc` lyrics, ready for immediate consumption by **Lyricify** on mobile or any external desktop music player.

**Phase 4 Exit Criteria:** Newly downloaded tracks automatically receive normalized, canonical metadata tags, square album art across MP3/M4A/FLAC/Opus, and optional embedded/sidecar synced lyrics inspired by Lyricify's tagging & conversion architecture.

---

## 5. Cross-Platform Risk Matrix & Mitigations

| Risk | Windows / Linux Impact | Mitigation |
| :--- | :--- | :--- |
| **YouTube extraction breakage / JS n-sig challenges** | Downloads fail with 403 or slow throttling | In-app atomic `yt-dlp` OTA updater with `.bak` rollback + optional managed JS runtime (`deno`) + detailed stderr log drawer |
| **Executable file lock during update** | Windows refuses to overwrite running `.exe` | Drain/pause active queue before swapping binaries; replace `.exe` only when zero child processes hold handles |
| **Orphaned subprocesses on cancel/exit** | Background `ffmpeg`/`yt-dlp` continues writing | Windows Job Objects (`KILL_ON_JOB_CLOSE`); Linux process-group `SIGTERM` → `SIGKILL`; clean up `.part` files on cancel |
| **WebView differences** | CSS/scrollbars behave differently in WebKitGTK (Linux) vs WebView2 (Windows) | Avoid experimental CSS backdrop filters; test UI in both Linux WebKitGTK and Windows WebView2 via CI artifacts |
| **False metadata/lyrics matches** | Wrong album art or mismatched lyrics tagged onto remixes/covers | Enforce duration delta threshold (`±5s`), show match confidence in Staging, and keep original YouTube title fallback toggleable |

---

## 6. Summary Roadmap

| Phase | Core Theme | Key Deliverables |
| :--- | :--- | :--- |
| **Phase 1** | **Base Scratch App** | Tauri v2 + Rust + React scaffold, Windows/Linux process & path layer, `yt-dlp`/`ffmpeg` bootstrapper, multi-tier search, SQLite queue, basic sequential downloader & settings |
| **Phase 2** | **Staging, Batch & Desktop Shell** | `STAGING` review & Rematch modal, parallel Batch Input, Playlist/Album expansion, System Tray, OS notifications, Clipboard watcher, OTA binary updater |
| **Phase 3** | **Download Management** | `1..5` concurrent worker pool, pause/resume, queue priority, speed limit, `aria2c`, Download Profiles & filename templates, duplicate guard, Download History & stderr log viewer |
| **Phase 4** | **Auto-Tagging & Enrichment** | Title cleaner, MusicBrainz/iTunes/Deezer metadata & square cover art, native `lofty` container tagging (MP3/M4A/FLAC/Opus), Lyricify-inspired TTML/LRC/ELRC lyrics embedding & `.lrc` sidecars |
