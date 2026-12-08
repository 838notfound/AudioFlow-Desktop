use crate::error::{AudioFlowError, Result};
use crate::models::{
    AppSettings, AudioFormat, AudioQuality, CollisionPolicy, DownloadItem, DownloadLogEntry,
    DownloadProfile, DownloadStatus, LyricsMode, UpdateChannel,
};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    default_output_dir: String,
}

const ITEM_COLUMNS: &str = "
    id, query, song_title, artist, video_id, source_url,
    duration_sec, duration_text, thumbnail_url, confidence, alternatives_json,
    status, progress, speed_text, eta_text, output_path, subfolder, file_size_bytes,
    audio_format, audio_quality, error_message, queue_order, profile_id,
    playlist_title, playlist_index, created_at, updated_at
";

impl Database {
    pub fn open(path: &Path, default_output_dir: String) -> Result<Self> {
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            default_output_dir,
        };
        db.init()?;
        Ok(db)
    }

    pub fn open_in_memory(default_output_dir: String) -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            default_output_dir,
        };
        db.init()?;
        Ok(db)
    }

    fn init(&self) -> Result<()> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;

            CREATE TABLE IF NOT EXISTS download_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                query TEXT NOT NULL,
                song_title TEXT NOT NULL,
                artist TEXT NOT NULL DEFAULT '',
                video_id TEXT NOT NULL DEFAULT '',
                source_url TEXT NOT NULL,
                duration_sec INTEGER NOT NULL DEFAULT 0,
                duration_text TEXT NOT NULL DEFAULT '',
                thumbnail_url TEXT NOT NULL DEFAULT '',
                confidence INTEGER NOT NULL DEFAULT 90,
                alternatives_json TEXT NOT NULL DEFAULT '[]',
                status TEXT NOT NULL DEFAULT 'queued',
                progress REAL NOT NULL DEFAULT 0.0,
                speed_text TEXT NOT NULL DEFAULT '',
                eta_text TEXT NOT NULL DEFAULT '',
                output_path TEXT,
                subfolder TEXT,
                file_size_bytes INTEGER NOT NULL DEFAULT 0,
                audio_format TEXT NOT NULL DEFAULT 'mp3',
                audio_quality TEXT NOT NULL DEFAULT '320k',
                error_message TEXT,
                queue_order INTEGER NOT NULL DEFAULT 0,
                profile_id TEXT,
                playlist_title TEXT,
                playlist_index INTEGER,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS download_profiles (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                audio_format TEXT NOT NULL,
                audio_quality TEXT NOT NULL,
                add_metadata INTEGER NOT NULL DEFAULT 1,
                embed_thumbnail INTEGER NOT NULL DEFAULT 1,
                output_dir TEXT,
                filename_template TEXT NOT NULL DEFAULT '{artist} - {title}',
                subfolder_template TEXT NOT NULL DEFAULT '',
                lyrics_mode TEXT NOT NULL DEFAULT 'none',
                is_builtin INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS download_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                item_id INTEGER NOT NULL,
                attempt INTEGER NOT NULL,
                command_line TEXT NOT NULL,
                stderr_tail TEXT NOT NULL,
                exit_code INTEGER,
                created_at INTEGER NOT NULL,
                FOREIGN KEY (item_id) REFERENCES download_items(id) ON DELETE CASCADE
            );
            ",
        )?;

        // Add Phase 2/3 columns before creating indexes that reference them.
        ensure_column(&conn, "download_items", "subfolder", "TEXT")?;
        ensure_column(
            &conn,
            "download_items",
            "queue_order",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        ensure_column(&conn, "download_items", "profile_id", "TEXT")?;
        ensure_column(&conn, "download_items", "playlist_title", "TEXT")?;
        ensure_column(&conn, "download_items", "playlist_index", "INTEGER")?;
        conn.execute(
            "UPDATE download_items SET queue_order = created_at WHERE queue_order = 0",
            [],
        )?;

        conn.execute_batch(
            "
            CREATE INDEX IF NOT EXISTS idx_download_items_status_order
                ON download_items(status, queue_order, created_at);

            CREATE INDEX IF NOT EXISTS idx_download_items_dup
                ON download_items(video_id, audio_format, status);

            CREATE INDEX IF NOT EXISTS idx_download_logs_item
                ON download_logs(item_id, created_at DESC);
            ",
        )?;

        seed_builtin_profiles(&conn)?;
        Ok(())
    }

    pub fn recover_stale_downloads(&self) -> Result<usize> {
        let now = Utc::now().timestamp_millis();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let changed = conn.execute(
            "UPDATE download_items
             SET status = 'queued', progress = 0.0, speed_text = '', eta_text = '', updated_at = ?1
             WHERE status IN ('downloading', 'extracting')",
            params![now],
        )?;
        Ok(changed)
    }

    pub fn insert_item(&self, item: &DownloadItem) -> Result<DownloadItem> {
        let now = Utc::now().timestamp_millis();
        let created = if item.created_at > 0 {
            item.created_at
        } else {
            now
        };
        let queue_order = if item.queue_order > 0 {
            item.queue_order
        } else {
            created
        };

        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            "INSERT INTO download_items (
                query, song_title, artist, video_id, source_url,
                duration_sec, duration_text, thumbnail_url, confidence, alternatives_json,
                status, progress, speed_text, eta_text, output_path, subfolder, file_size_bytes,
                audio_format, audio_quality, error_message, queue_order, profile_id,
                playlist_title, playlist_index, created_at, updated_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5,
                ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                ?18, ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26
            )",
            params![
                item.query,
                item.song_title,
                item.artist,
                item.video_id,
                item.source_url,
                item.duration_sec,
                item.duration_text,
                item.thumbnail_url,
                item.confidence,
                item.alternatives_json,
                item.status.as_str(),
                item.progress,
                item.speed_text,
                item.eta_text,
                item.output_path,
                item.subfolder,
                item.file_size_bytes as i64,
                item.audio_format.as_str(),
                item.audio_quality.as_str(),
                item.error_message,
                queue_order,
                item.profile_id,
                item.playlist_title,
                item.playlist_index,
                created,
                now,
            ],
        )?;
        let id = conn.last_insert_rowid();
        drop(conn);
        self.get_item(id)?
            .ok_or_else(|| AudioFlowError::Database(rusqlite::Error::QueryReturnedNoRows))
    }

    pub fn get_item(&self, id: i64) -> Result<Option<DownloadItem>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let sql = format!("SELECT {ITEM_COLUMNS} FROM download_items WHERE id = ?1");
        let item = conn
            .query_row(&sql, params![id], row_to_download_item)
            .optional()?;
        drop(conn);
        Ok(item.map(|i| self.enrich_single(i)))
    }

    pub fn list_items(&self) -> Result<Vec<DownloadItem>> {
        let (mut items, completed_map) = {
            let conn = self.conn.lock().expect("database mutex poisoned");
            let sql = format!(
                "SELECT {ITEM_COLUMNS} FROM download_items
                 ORDER BY
                   CASE status
                     WHEN 'downloading' THEN 0
                     WHEN 'extracting' THEN 0
                     WHEN 'queued' THEN 1
                     WHEN 'paused' THEN 2
                     WHEN 'staging' THEN 3
                     ELSE 4
                   END ASC,
                   CASE WHEN status = 'queued' THEN queue_order ELSE -created_at END ASC,
                   id DESC"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt
                .query_map([], row_to_download_item)?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let dup_map = load_completed_duplicate_map(&conn)?;
            (rows, dup_map)
        };

        for item in &mut items {
            if item.status == DownloadStatus::Staging && !item.video_id.is_empty() {
                item.duplicate_of_at = completed_map
                    .get(&(
                        item.video_id.clone(),
                        item.audio_format.as_str().to_string(),
                    ))
                    .copied();
            }
            if item.status == DownloadStatus::Completed {
                item.file_exists = item.output_path.as_deref().map(|p| Path::new(p).is_file());
            }
        }
        Ok(items)
    }

    fn enrich_single(&self, mut item: DownloadItem) -> DownloadItem {
        if item.status == DownloadStatus::Staging && !item.video_id.is_empty() {
            item.duplicate_of_at = self
                .find_completed_duplicate(&item.video_id, item.audio_format)
                .ok()
                .flatten();
        }
        if item.status == DownloadStatus::Completed {
            item.file_exists = item.output_path.as_deref().map(|p| Path::new(p).is_file());
        }
        item
    }

    pub fn completed_duplicate_map(&self) -> Result<HashMap<(String, String), i64>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        load_completed_duplicate_map(&conn)
    }

    pub fn find_completed_duplicate(
        &self,
        video_id: &str,
        audio_format: AudioFormat,
    ) -> Result<Option<i64>> {
        if video_id.trim().is_empty() {
            return Ok(None);
        }
        let conn = self.conn.lock().expect("database mutex poisoned");
        let ts = conn
            .query_row(
                "SELECT MAX(created_at) FROM download_items
                 WHERE status = 'completed' AND video_id = ?1 AND audio_format = ?2",
                params![video_id, audio_format.as_str()],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()?
            .flatten();
        Ok(ts)
    }

    pub fn next_queued_item(&self) -> Result<Option<DownloadItem>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let sql = format!(
            "SELECT {ITEM_COLUMNS} FROM download_items
             WHERE status = 'queued'
             ORDER BY queue_order ASC, created_at ASC, id ASC
             LIMIT 1"
        );
        let item = conn.query_row(&sql, [], row_to_download_item).optional()?;
        Ok(item)
    }

    pub fn update_item(&self, item: &DownloadItem) -> Result<DownloadItem> {
        let now = Utc::now().timestamp_millis();
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            "UPDATE download_items SET
                song_title = ?2,
                artist = ?3,
                video_id = ?4,
                source_url = ?5,
                duration_sec = ?6,
                duration_text = ?7,
                thumbnail_url = ?8,
                confidence = ?9,
                alternatives_json = ?10,
                status = ?11,
                progress = ?12,
                speed_text = ?13,
                eta_text = ?14,
                output_path = ?15,
                subfolder = ?16,
                file_size_bytes = ?17,
                audio_format = ?18,
                audio_quality = ?19,
                error_message = ?20,
                queue_order = ?21,
                profile_id = ?22,
                playlist_title = ?23,
                playlist_index = ?24,
                updated_at = ?25
             WHERE id = ?1",
            params![
                item.id,
                item.song_title,
                item.artist,
                item.video_id,
                item.source_url,
                item.duration_sec,
                item.duration_text,
                item.thumbnail_url,
                item.confidence,
                item.alternatives_json,
                item.status.as_str(),
                item.progress,
                item.speed_text,
                item.eta_text,
                item.output_path,
                item.subfolder,
                item.file_size_bytes as i64,
                item.audio_format.as_str(),
                item.audio_quality.as_str(),
                item.error_message,
                item.queue_order,
                item.profile_id,
                item.playlist_title,
                item.playlist_index,
                now,
            ],
        )?;
        drop(conn);
        self.get_item(item.id)?
            .ok_or_else(|| AudioFlowError::Database(rusqlite::Error::QueryReturnedNoRows))
    }

    pub fn update_progress(
        &self,
        id: i64,
        status: DownloadStatus,
        progress: f32,
        speed: &str,
        eta: &str,
    ) -> Result<Option<DownloadItem>> {
        let now = Utc::now().timestamp_millis();
        {
            let conn = self.conn.lock().expect("database mutex poisoned");
            conn.execute(
                "UPDATE download_items
                 SET status = ?2, progress = ?3, speed_text = ?4, eta_text = ?5, updated_at = ?6
                 WHERE id = ?1",
                params![id, status.as_str(), progress, speed, eta, now],
            )?;
        }
        self.get_item(id)
    }

    pub fn reorder_queued_item(&self, id: i64, target_index: usize) -> Result<()> {
        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;
        let mut ids: Vec<i64> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM download_items WHERE status = 'queued'
                 ORDER BY queue_order ASC, created_at ASC, id ASC",
            )?;
            let rows = stmt
                .query_map([], |r| r.get::<_, i64>(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows
        };

        let Some(pos) = ids.iter().position(|x| *x == id) else {
            return Ok(());
        };
        let moved = ids.remove(pos);
        let bounded = target_index.min(ids.len());
        ids.insert(bounded, moved);

        let now = Utc::now().timestamp_millis();
        {
            let mut stmt = tx.prepare(
                "UPDATE download_items SET queue_order = ?2, updated_at = ?3 WHERE id = ?1",
            )?;
            for (idx, item_id) in ids.iter().enumerate() {
                stmt.execute(params![item_id, (idx as i64 + 1) * 100, now])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn approve_all_staging(&self) -> Result<usize> {
        let now = Utc::now().timestamp_millis();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let rows = conn.execute(
            "UPDATE download_items
             SET status = 'queued', error_message = NULL, updated_at = ?1
             WHERE status = 'staging'",
            params![now],
        )?;
        Ok(rows)
    }

    pub fn approve_items(&self, ids: &[i64]) -> Result<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        let now = Utc::now().timestamp_millis();
        let placeholders = vec!["?"; ids.len()].join(", ");
        let sql = format!(
            "UPDATE download_items
             SET status = 'queued', error_message = NULL, updated_at = ?1
             WHERE status = 'staging' AND id IN ({placeholders})"
        );
        let mut bound: Vec<rusqlite::types::Value> = Vec::with_capacity(ids.len() + 1);
        bound.push(now.into());
        for id in ids {
            bound.push((*id).into());
        }
        let conn = self.conn.lock().expect("database mutex poisoned");
        let rows = conn.execute(&sql, rusqlite::params_from_iter(bound))?;
        Ok(rows)
    }

    pub fn retry_all_failed(&self) -> Result<usize> {
        let now = Utc::now().timestamp_millis();
        let conn = self.conn.lock().expect("database mutex poisoned");
        let rows = conn.execute(
            "UPDATE download_items
             SET status = 'queued', progress = 0.0, speed_text = '', eta_text = '',
                 error_message = NULL, updated_at = ?1
             WHERE status = 'failed'",
            params![now],
        )?;
        Ok(rows)
    }

    pub fn delete_item(&self, id: i64) -> Result<bool> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let rows = conn.execute("DELETE FROM download_items WHERE id = ?1", params![id])?;
        Ok(rows > 0)
    }

    pub fn delete_items(&self, ids: &[i64]) -> Result<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        let placeholders = vec!["?"; ids.len()].join(", ");
        let sql = format!("DELETE FROM download_items WHERE id IN ({placeholders})");
        let conn = self.conn.lock().expect("database mutex poisoned");
        let rows = conn.execute(&sql, rusqlite::params_from_iter(ids.iter().copied()))?;
        Ok(rows)
    }

    pub fn clear_by_status(&self, statuses: &[DownloadStatus]) -> Result<usize> {
        if statuses.is_empty() {
            return Ok(0);
        }
        let placeholders = vec!["?"; statuses.len()].join(", ");
        let sql = format!("DELETE FROM download_items WHERE status IN ({placeholders})");
        let conn = self.conn.lock().expect("database mutex poisoned");
        let params: Vec<&str> = statuses.iter().map(DownloadStatus::as_str).collect();
        let rows = conn.execute(&sql, rusqlite::params_from_iter(params))?;
        Ok(rows)
    }

    // --- Execution Logs ---

    pub fn insert_log(
        &self,
        item_id: i64,
        command_line: &str,
        stderr_tail: &str,
        exit_code: Option<i32>,
    ) -> Result<()> {
        let now = Utc::now().timestamp_millis();
        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;
        let next_attempt: i32 = tx
            .query_row(
                "SELECT COALESCE(MAX(attempt), 0) + 1 FROM download_logs WHERE item_id = ?1",
                params![item_id],
                |r| r.get(0),
            )
            .unwrap_or(1);

        tx.execute(
            "INSERT INTO download_logs (item_id, attempt, command_line, stderr_tail, exit_code, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![item_id, next_attempt, command_line, stderr_tail, exit_code, now],
        )?;

        tx.execute(
            "DELETE FROM download_logs WHERE item_id = ?1 AND id NOT IN (
                SELECT id FROM download_logs WHERE item_id = ?1 ORDER BY attempt DESC LIMIT 5
             )",
            params![item_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_logs(&self, item_id: i64) -> Result<Vec<DownloadLogEntry>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, item_id, attempt, command_line, stderr_tail, exit_code, created_at
             FROM download_logs
             WHERE item_id = ?1
             ORDER BY attempt DESC",
        )?;
        let rows = stmt.query_map(params![item_id], |row| {
            Ok(DownloadLogEntry {
                id: row.get(0)?,
                item_id: row.get(1)?,
                attempt: row.get(2)?,
                command_line: row.get(3)?,
                stderr_tail: row.get(4)?,
                exit_code: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    // --- Download Profiles ---

    pub fn list_profiles(&self) -> Result<Vec<DownloadProfile>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, name, audio_format, audio_quality, add_metadata, embed_thumbnail,
                    output_dir, filename_template, subfolder_template, lyrics_mode, is_builtin, created_at
             FROM download_profiles
             ORDER BY is_builtin DESC, created_at ASC",
        )?;
        let rows = stmt.query_map([], row_to_profile)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn get_profile(&self, id: &str) -> Result<Option<DownloadProfile>> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.query_row(
            "SELECT id, name, audio_format, audio_quality, add_metadata, embed_thumbnail,
                    output_dir, filename_template, subfolder_template, lyrics_mode, is_builtin, created_at
             FROM download_profiles WHERE id = ?1",
            params![id],
            row_to_profile,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn save_profile(&self, mut profile: DownloadProfile) -> Result<DownloadProfile> {
        let now = Utc::now().timestamp_millis();
        if profile.id.trim().is_empty() {
            profile.id = format!("custom-{now}");
        }
        if profile.created_at == 0 {
            profile.created_at = now;
        }
        let conn = self.conn.lock().expect("database mutex poisoned");
        conn.execute(
            "INSERT INTO download_profiles (
                id, name, audio_format, audio_quality, add_metadata, embed_thumbnail,
                output_dir, filename_template, subfolder_template, lyrics_mode, is_builtin, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                audio_format = excluded.audio_format,
                audio_quality = excluded.audio_quality,
                add_metadata = excluded.add_metadata,
                embed_thumbnail = excluded.embed_thumbnail,
                output_dir = excluded.output_dir,
                filename_template = excluded.filename_template,
                subfolder_template = excluded.subfolder_template,
                lyrics_mode = excluded.lyrics_mode",
            params![
                profile.id,
                profile.name,
                profile.audio_format.as_str(),
                profile.audio_quality.as_str(),
                profile.add_metadata as i32,
                profile.embed_thumbnail as i32,
                profile.output_dir,
                profile.filename_template,
                profile.subfolder_template,
                profile.lyrics_mode.as_str(),
                profile.is_builtin as i32,
                profile.created_at,
            ],
        )?;
        drop(conn);
        self.get_profile(&profile.id)?
            .ok_or_else(|| AudioFlowError::Database(rusqlite::Error::QueryReturnedNoRows))
    }

    pub fn delete_profile(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let rows = conn.execute(
            "DELETE FROM download_profiles WHERE id = ?1 AND is_builtin = 0",
            params![id],
        )?;
        Ok(rows > 0)
    }

    // --- Settings ---

    pub fn get_settings(&self) -> Result<AppSettings> {
        let conn = self.conn.lock().expect("database mutex poisoned");
        let mut settings = AppSettings::with_default_output_dir(self.default_output_dir.clone());

        let mut stmt = conn.prepare("SELECT key, value FROM app_settings")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;

        for row in rows {
            let (k, v) = row?;
            match k.as_str() {
                "audio_format" => {
                    if let Ok(fmt) = AudioFormat::from_str(&v) {
                        settings.audio_format = fmt;
                    }
                }
                "audio_quality" => {
                    if let Ok(q) = AudioQuality::from_str(&v) {
                        settings.audio_quality = q;
                    }
                }
                "output_dir" if !v.trim().is_empty() => settings.output_dir = v,
                "add_metadata" => settings.add_metadata = v == "true",
                "embed_thumbnail" => settings.embed_thumbnail = v == "true",
                "search_full_youtube" => settings.search_full_youtube = v == "true",
                "auto_approve" => settings.auto_approve = v == "true",
                "prefer_system_binaries" => settings.prefer_system_binaries = v == "true",
                "minimize_to_tray" => settings.minimize_to_tray = v == "true",
                "desktop_notifications" => settings.desktop_notifications = v == "true",
                "clipboard_watcher" => settings.clipboard_watcher = v == "true",
                "yt_dlp_channel" => {
                    if let Ok(ch) = UpdateChannel::from_str(&v) {
                        settings.yt_dlp_channel = ch;
                    }
                }
                "concurrent_downloads" => {
                    if let Ok(n) = v.parse::<u8>() {
                        settings.concurrent_downloads = n.clamp(1, 5);
                    }
                }
                "rate_limit_kbps" => {
                    if let Ok(n) = v.parse::<u32>() {
                        settings.rate_limit_kbps = n;
                    }
                }
                "use_aria2c" => settings.use_aria2c = v == "true",
                "active_profile_id" if !v.trim().is_empty() => settings.active_profile_id = v,
                "collision_policy" => {
                    if let Ok(p) = CollisionPolicy::from_str(&v) {
                        settings.collision_policy = p;
                    }
                }
                _ => {}
            }
        }
        Ok(settings)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<AppSettings> {
        let clamped_conc = settings.concurrent_downloads.clamp(1, 5);
        let pairs: [(&str, String); 17] = [
            ("audio_format", settings.audio_format.as_str().to_string()),
            ("audio_quality", settings.audio_quality.as_str().to_string()),
            ("output_dir", settings.output_dir.clone()),
            ("add_metadata", settings.add_metadata.to_string()),
            ("embed_thumbnail", settings.embed_thumbnail.to_string()),
            (
                "search_full_youtube",
                settings.search_full_youtube.to_string(),
            ),
            ("auto_approve", settings.auto_approve.to_string()),
            (
                "prefer_system_binaries",
                settings.prefer_system_binaries.to_string(),
            ),
            ("minimize_to_tray", settings.minimize_to_tray.to_string()),
            (
                "desktop_notifications",
                settings.desktop_notifications.to_string(),
            ),
            ("clipboard_watcher", settings.clipboard_watcher.to_string()),
            (
                "yt_dlp_channel",
                settings.yt_dlp_channel.as_str().to_string(),
            ),
            ("concurrent_downloads", clamped_conc.to_string()),
            ("rate_limit_kbps", settings.rate_limit_kbps.to_string()),
            ("use_aria2c", settings.use_aria2c.to_string()),
            ("active_profile_id", settings.active_profile_id.clone()),
            (
                "collision_policy",
                settings.collision_policy.as_str().to_string(),
            ),
        ];

        let mut conn = self.conn.lock().expect("database mutex poisoned");
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )?;
            for (k, v) in &pairs {
                stmt.execute(params![k, v])?;
            }
        }
        tx.commit()?;
        drop(conn);
        self.get_settings()
    }
}

fn load_completed_duplicate_map(conn: &Connection) -> Result<HashMap<(String, String), i64>> {
    let mut stmt = conn.prepare(
        "SELECT video_id, audio_format, MAX(created_at)
         FROM download_items
         WHERE status = 'completed' AND video_id != ''
         GROUP BY video_id, audio_format",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            (row.get::<_, String>(0)?, row.get::<_, String>(1)?),
            row.get::<_, i64>(2)?,
        ))
    })?;
    let mut map = HashMap::new();
    for row in rows {
        let (k, ts) = row?;
        map.insert(k, ts);
    }
    Ok(map)
}

fn seed_builtin_profiles(conn: &Connection) -> Result<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM download_profiles", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }
    let now = Utc::now().timestamp_millis();
    let builtins = [
        (
            "hq-mp3",
            "High-Quality MP3 320k",
            "mp3",
            "320k",
            1,
            1,
            "{artist} - {title}",
            "{playlist_title}",
        ),
        (
            "archival-flac",
            "Archival FLAC",
            "flac",
            "best",
            1,
            0,
            "{artist} - {title}",
            "{playlist_title}",
        ),
        (
            "compact-opus",
            "Compact Opus 128k",
            "opus",
            "128k",
            1,
            0,
            "{artist} - {title}",
            "{playlist_title}",
        ),
    ];

    for (id, name, fmt, qual, meta, thumb, fn_tpl, sub_tpl) in builtins {
        conn.execute(
            "INSERT INTO download_profiles (
                id, name, audio_format, audio_quality, add_metadata, embed_thumbnail,
                output_dir, filename_template, subfolder_template, lyrics_mode, is_builtin, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, 'none', 1, ?9)",
            params![id, name, fmt, qual, meta, thumb, fn_tpl, sub_tpl, now],
        )?;
    }
    Ok(())
}

fn ensure_column(conn: &Connection, table: &str, column: &str, col_def: &str) -> Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let existing: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if !existing.iter().any(|c| c == column) {
        conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} {col_def}"),
            [],
        )?;
    }
    Ok(())
}

fn row_to_download_item(row: &Row<'_>) -> rusqlite::Result<DownloadItem> {
    let status_raw: String = row.get(11)?;
    let fmt_raw: String = row.get(18)?;
    let qual_raw: String = row.get(19)?;
    let file_size_raw: i64 = row.get(17)?;

    Ok(DownloadItem {
        id: row.get(0)?,
        query: row.get(1)?,
        song_title: row.get(2)?,
        artist: row.get(3)?,
        video_id: row.get(4)?,
        source_url: row.get(5)?,
        duration_sec: row.get(6)?,
        duration_text: row.get(7)?,
        thumbnail_url: row.get(8)?,
        confidence: row.get(9)?,
        alternatives_json: row.get(10)?,
        status: DownloadStatus::from_str(&status_raw).unwrap_or(DownloadStatus::Failed),
        progress: row.get(12)?,
        speed_text: row.get(13)?,
        eta_text: row.get(14)?,
        output_path: row.get(15)?,
        subfolder: row.get(16)?,
        file_size_bytes: file_size_raw.max(0) as u64,
        audio_format: AudioFormat::from_str(&fmt_raw).unwrap_or(AudioFormat::Mp3),
        audio_quality: AudioQuality::from_str(&qual_raw).unwrap_or(AudioQuality::K320),
        error_message: row.get(20)?,
        queue_order: row.get(21)?,
        profile_id: row.get(22)?,
        playlist_title: row.get(23)?,
        playlist_index: row.get(24)?,
        duplicate_of_at: None,
        file_exists: None,
        created_at: row.get(25)?,
        updated_at: row.get(26)?,
    })
}

fn row_to_profile(row: &Row<'_>) -> rusqlite::Result<DownloadProfile> {
    let fmt_raw: String = row.get(2)?;
    let qual_raw: String = row.get(3)?;
    let lyrics_raw: String = row.get(9)?;
    Ok(DownloadProfile {
        id: row.get(0)?,
        name: row.get(1)?,
        audio_format: AudioFormat::from_str(&fmt_raw).unwrap_or(AudioFormat::Mp3),
        audio_quality: AudioQuality::from_str(&qual_raw).unwrap_or(AudioQuality::K320),
        add_metadata: row.get::<_, i32>(4)? != 0,
        embed_thumbnail: row.get::<_, i32>(5)? != 0,
        output_dir: row.get(6)?,
        filename_template: row.get(7)?,
        subfolder_template: row.get(8)?,
        lyrics_mode: LyricsMode::from_str(&lyrics_raw).unwrap_or(LyricsMode::None),
        is_builtin: row.get::<_, i32>(10)? != 0,
        created_at: row.get(11)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(status: DownloadStatus, order: i64) -> DownloadItem {
        DownloadItem {
            id: 0,
            query: "test query".into(),
            song_title: "Test Track".into(),
            artist: "Test Artist".into(),
            video_id: "dQw4w9WgXcQ".into(),
            source_url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            duration_sec: 213,
            duration_text: "3:33".into(),
            thumbnail_url: String::new(),
            confidence: 95,
            alternatives_json: "[]".into(),
            status,
            progress: 0.0,
            speed_text: String::new(),
            eta_text: String::new(),
            output_path: None,
            subfolder: Some("MyPlaylist".into()),
            file_size_bytes: 0,
            audio_format: AudioFormat::Mp3,
            audio_quality: AudioQuality::K320,
            error_message: None,
            queue_order: order,
            profile_id: Some("hq-mp3".into()),
            playlist_title: None,
            playlist_index: None,
            duplicate_of_at: None,
            file_exists: None,
            created_at: order,
            updated_at: order,
        }
    }

    #[test]
    fn seeds_profiles_reorders_queue_tracks_logs_and_duplicates() {
        let db = Database::open_in_memory("/tmp/AudioFlow".into()).unwrap();
        let profiles = db.list_profiles().unwrap();
        assert_eq!(profiles.len(), 3);

        let q1 = db
            .insert_item(&sample_item(DownloadStatus::Queued, 100))
            .unwrap();
        let q2 = db
            .insert_item(&sample_item(DownloadStatus::Queued, 200))
            .unwrap();
        db.reorder_queued_item(q2.id, 0).unwrap();
        assert_eq!(db.next_queued_item().unwrap().unwrap().id, q2.id);

        let completed = db
            .insert_item(&sample_item(DownloadStatus::Completed, 300))
            .unwrap();
        let staged = db
            .insert_item(&sample_item(DownloadStatus::Staging, 400))
            .unwrap();
        assert!(db
            .get_item(staged.id)
            .unwrap()
            .unwrap()
            .duplicate_of_at
            .is_some());
        assert!(db
            .find_completed_duplicate(&completed.video_id, AudioFormat::Mp3)
            .unwrap()
            .is_some());

        db.insert_log(q1.id, "yt-dlp ...", "stderr line", Some(1))
            .unwrap();
        let logs = db.list_logs(q1.id).unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].exit_code, Some(1));
    }

    #[test]
    fn upgrades_legacy_phase1_schema_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("legacy.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE download_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    query TEXT NOT NULL,
                    song_title TEXT NOT NULL,
                    artist TEXT NOT NULL DEFAULT '',
                    video_id TEXT NOT NULL DEFAULT '',
                    source_url TEXT NOT NULL,
                    duration_sec INTEGER NOT NULL DEFAULT 0,
                    duration_text TEXT NOT NULL DEFAULT '',
                    thumbnail_url TEXT NOT NULL DEFAULT '',
                    confidence INTEGER NOT NULL DEFAULT 90,
                    alternatives_json TEXT NOT NULL DEFAULT '[]',
                    status TEXT NOT NULL DEFAULT 'queued',
                    progress REAL NOT NULL DEFAULT 0.0,
                    speed_text TEXT NOT NULL DEFAULT '',
                    eta_text TEXT NOT NULL DEFAULT '',
                    output_path TEXT,
                    file_size_bytes INTEGER NOT NULL DEFAULT 0,
                    audio_format TEXT NOT NULL DEFAULT 'mp3',
                    audio_quality TEXT NOT NULL DEFAULT '320k',
                    error_message TEXT,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                INSERT INTO download_items (query, song_title, source_url, created_at, updated_at)
                VALUES ('q', 'Legacy Track', 'https://youtu.be/abc', 12345, 12345);
                ",
            )
            .unwrap();
        }

        let db = Database::open(&db_path, "/tmp/AudioFlow".into()).unwrap();
        let items = db.list_items().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].song_title, "Legacy Track");
        assert_eq!(items[0].queue_order, 12345);
    }
}
