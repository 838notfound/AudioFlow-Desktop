use crate::error::{AudioFlowError, Result};
use crate::models::{
    BinaryInfo, BinaryStatus, CoreEvent, EventSink, UpdateChannel, UpdateCheckInfo,
};
use crate::platform::{
    configure_command, find_on_path, is_executable_file, move_file_cross_device, set_executable,
    AppPaths,
};
use futures_util::StreamExt;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::process::Command;
use tracing::{info, warn};

const FFMPEG_RELEASE_BASE: &str =
    "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download";
const ARIA2_API_LATEST: &str = "https://api.github.com/repos/aria2/aria2/releases/latest";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryKind {
    YtDlp,
    Ffmpeg,
    Aria2c,
}

impl BinaryKind {
    fn executable_name(&self) -> &'static str {
        match (self, cfg!(windows)) {
            (Self::YtDlp, true) => "yt-dlp.exe",
            (Self::YtDlp, false) => "yt-dlp",
            (Self::Ffmpeg, true) => "ffmpeg.exe",
            (Self::Ffmpeg, false) => "ffmpeg",
            (Self::Aria2c, true) => "aria2c.exe",
            (Self::Aria2c, false) => "aria2c",
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "ffmpeg",
            Self::Aria2c => "aria2c",
        }
    }
}

#[derive(Clone)]
pub struct BinaryManager {
    paths: AppPaths,
    http: reqwest::Client,
}

impl BinaryManager {
    pub fn new(paths: AppPaths, http: reqwest::Client) -> Self {
        Self { paths, http }
    }

    pub fn managed_path(&self, kind: BinaryKind) -> PathBuf {
        self.paths.bin_dir.join(kind.executable_name())
    }

    pub fn backup_path(&self, kind: BinaryKind) -> PathBuf {
        self.paths
            .bin_dir
            .join(format!("{}.bak", kind.executable_name()))
    }

    pub fn has_rollback(&self, kind: BinaryKind) -> bool {
        is_executable_file(&self.backup_path(kind))
    }

    /// Resolves `(path, source_label)` preferring either managed binaries or OS `PATH`.
    pub fn resolve(
        &self,
        kind: BinaryKind,
        prefer_system: bool,
    ) -> Option<(PathBuf, &'static str)> {
        let managed = self.managed_path(kind);
        let managed_opt = is_executable_file(&managed).then_some((managed, "managed"));
        let system_opt = find_on_path(kind.label()).map(|p| (p, "system"));

        if prefer_system {
            system_opt.or(managed_opt)
        } else {
            managed_opt.or(system_opt)
        }
    }

    pub async fn inspect_status(&self, prefer_system: bool) -> BinaryStatus {
        let yt_dlp = self.inspect_one(BinaryKind::YtDlp, prefer_system).await;
        let ffmpeg = self.inspect_one(BinaryKind::Ffmpeg, prefer_system).await;
        let aria2c = self.inspect_one(BinaryKind::Aria2c, prefer_system).await;
        let ready = yt_dlp.available && ffmpeg.available;
        let yt_dlp_rollback_available = self.has_rollback(BinaryKind::YtDlp);
        BinaryStatus {
            yt_dlp,
            ffmpeg,
            aria2c,
            ready,
            yt_dlp_rollback_available,
        }
    }

    async fn inspect_one(&self, kind: BinaryKind, prefer_system: bool) -> BinaryInfo {
        let Some((path, source)) = self.resolve(kind, prefer_system) else {
            return BinaryInfo {
                available: false,
                path: None,
                version: None,
                source: "missing".into(),
            };
        };

        let version = read_binary_version(&path, kind).await;
        BinaryInfo {
            available: version.is_some(),
            path: Some(path.to_string_lossy().into_owned()),
            version,
            source: source.into(),
        }
    }

    /// Ensures required `yt-dlp` and `ffmpeg` are present, downloading missing ones into `bin_dir`.
    pub async fn ensure_binaries(
        &self,
        prefer_system: bool,
        channel: UpdateChannel,
        sink: &Arc<dyn EventSink>,
    ) -> Result<BinaryStatus> {
        if self.resolve(BinaryKind::YtDlp, prefer_system).is_none() {
            let staged = self.stage_yt_dlp(channel, sink).await?;
            self.activate_staged_yt_dlp(&staged, sink).await?;
        }
        if self.resolve(BinaryKind::Ffmpeg, prefer_system).is_none() {
            self.bootstrap_ffmpeg(sink).await?;
        }
        let status = self.inspect_status(prefer_system).await;
        sink.emit(CoreEvent::BinaryStatusUpdated(status.clone()));
        Ok(status)
    }

    /// Installs `aria2c` on Windows from official `aria2/aria2` releases; instructs Linux package manager.
    pub async fn bootstrap_aria2c(
        &self,
        prefer_system: bool,
        sink: &Arc<dyn EventSink>,
    ) -> Result<BinaryStatus> {
        if self.resolve(BinaryKind::Aria2c, prefer_system).is_none() {
            if !cfg!(windows) {
                return Err(AudioFlowError::InvalidInput(
                    "Install aria2 via your Linux package manager (e.g. `sudo pacman -S aria2` or `sudo apt install aria2`).".into(),
                ));
            }

            let release: Value = self
                .http
                .get(ARIA2_API_LATEST)
                .header("User-Agent", "AudioFlow-Desktop")
                .header("Accept", "application/vnd.github+json")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;

            let assets = release
                .get("assets")
                .and_then(Value::as_array)
                .ok_or_else(|| AudioFlowError::Download("No assets in aria2 release".into()))?;

            let (name, url) = assets
                .iter()
                .find_map(|a| {
                    let n = a.get("name")?.as_str()?;
                    let u = a.get("browser_download_url")?.as_str()?;
                    (n.contains("win-64bit") && n.ends_with(".zip"))
                        .then(|| (n.to_string(), u.to_string()))
                })
                .ok_or_else(|| {
                    AudioFlowError::Download("No win-64bit aria2 archive found".into())
                })?;

            let archive_path = self.paths.staging_dir.join(name);
            let _ = self
                .download_with_progress(
                    &url,
                    &archive_path,
                    "aria2c",
                    "Downloading aria2c...",
                    sink,
                )
                .await?;

            let bin_dir = self.paths.bin_dir.clone();
            let archive_clone = archive_path.clone();
            let extract_res = tokio::task::spawn_blocking(move || {
                extract_from_zip(&archive_clone, &bin_dir, &["aria2c.exe"])
            })
            .await
            .map_err(|e| AudioFlowError::Download(format!("aria2 extraction panicked: {e}")))?;
            let _ = std::fs::remove_file(&archive_path);
            extract_res?;
        }

        let status = self.inspect_status(prefer_system).await;
        sink.emit(CoreEvent::BinaryStatusUpdated(status.clone()));
        Ok(status)
    }

    /// Queries GitHub Releases API to see if a newer `yt-dlp` release exists on `channel`.
    pub async fn check_yt_dlp_update(
        &self,
        channel: UpdateChannel,
        prefer_system: bool,
    ) -> Result<UpdateCheckInfo> {
        let current_version = self
            .inspect_one(BinaryKind::YtDlp, prefer_system)
            .await
            .version;

        let release: Value = self
            .http
            .get(channel.release_api_latest())
            .header("User-Agent", "AudioFlow-Desktop")
            .header("Accept", "application/vnd.github+json")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let latest_version = release
            .get("tag_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();

        if latest_version.is_empty() {
            return Err(AudioFlowError::Verification(
                "Release response did not include tag_name".into(),
            ));
        }

        let update_available = match current_version.as_deref() {
            Some(cur) => normalize_version(cur) != normalize_version(&latest_version),
            None => true,
        };

        Ok(UpdateCheckInfo {
            channel,
            current_version,
            latest_version,
            update_available,
            rollback_available: self.has_rollback(BinaryKind::YtDlp),
        })
    }

    /// Downloads official `yt-dlp` binary + `SHA2-256SUMS` to staging and verifies SHA-256.
    pub async fn stage_yt_dlp(
        &self,
        channel: UpdateChannel,
        sink: &Arc<dyn EventSink>,
    ) -> Result<PathBuf> {
        let asset = ytdlp_asset_name()?;
        let base = channel.release_download_base();
        sink.emit(CoreEvent::BinaryBootstrapProgress {
            binary: "yt-dlp".into(),
            stage: "Fetching SHA-256 checksums...".into(),
            progress: 5.0,
        });

        let sums_text = self
            .http
            .get(format!("{base}/SHA2-256SUMS"))
            .header("User-Agent", "AudioFlow-Desktop")
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;

        let expected_hash = parse_sha256_for_asset(&sums_text, asset).ok_or_else(|| {
            AudioFlowError::Verification(format!("Missing checksum entry for {asset}"))
        })?;

        let tmp_path = self.paths.staging_dir.join(format!("{asset}.download"));
        let actual_hash = self
            .download_with_progress(
                &format!("{base}/{asset}"),
                &tmp_path,
                "yt-dlp",
                "Downloading yt-dlp...",
                sink,
            )
            .await?;

        if !actual_hash.eq_ignore_ascii_case(&expected_hash) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(AudioFlowError::Verification(format!(
                "SHA-256 mismatch for {asset}: expected {expected_hash}, got {actual_hash}"
            )));
        }

        set_executable(&tmp_path)?;
        Ok(tmp_path)
    }

    /// Atomically swaps a verified staged `yt-dlp` binary into `bin_dir`, backing up the previous binary.
    pub async fn activate_staged_yt_dlp(
        &self,
        staged_path: &Path,
        sink: &Arc<dyn EventSink>,
    ) -> Result<PathBuf> {
        let target = self.managed_path(BinaryKind::YtDlp);
        let backup = self.backup_path(BinaryKind::YtDlp);

        if target.exists() {
            let _ = std::fs::remove_file(&backup);
            move_file_cross_device(&target, &backup)?;
        }

        if let Err(err) = move_file_cross_device(staged_path, &target) {
            if backup.exists() && !target.exists() {
                let _ = move_file_cross_device(&backup, &target);
            }
            return Err(err);
        }

        if read_binary_version(&target, BinaryKind::YtDlp)
            .await
            .is_none()
        {
            let _ = std::fs::remove_file(&target);
            if backup.exists() {
                let _ = move_file_cross_device(&backup, &target);
            }
            return Err(AudioFlowError::Verification(
                "Updated yt-dlp failed execution check and was rolled back".into(),
            ));
        }

        info!(path = %target.display(), "Installed verified yt-dlp binary");
        sink.emit(CoreEvent::BinaryBootstrapProgress {
            binary: "yt-dlp".into(),
            stage: "Verified & installed".into(),
            progress: 100.0,
        });
        Ok(target)
    }

    /// Restores the `.bak` `yt-dlp` binary if available.
    pub fn rollback_yt_dlp(&self) -> Result<PathBuf> {
        let target = self.managed_path(BinaryKind::YtDlp);
        let backup = self.backup_path(BinaryKind::YtDlp);
        if !is_executable_file(&backup) {
            return Err(AudioFlowError::InvalidInput(
                "No previous yt-dlp backup available to restore".into(),
            ));
        }
        let temp_swap = self.paths.staging_dir.join("yt-dlp.rollback.tmp");
        let _ = std::fs::remove_file(&temp_swap);
        if target.exists() {
            move_file_cross_device(&target, &temp_swap)?;
        }
        match move_file_cross_device(&backup, &target) {
            Ok(()) => {
                if temp_swap.exists() {
                    let _ = move_file_cross_device(&temp_swap, &backup);
                }
                set_executable(&target)?;
                Ok(target)
            }
            Err(err) => {
                if temp_swap.exists() && !target.exists() {
                    let _ = move_file_cross_device(&temp_swap, &target);
                }
                Err(err)
            }
        }
    }

    /// Downloads static FFmpeg archive from `yt-dlp/FFmpeg-Builds` and extracts `ffmpeg` + `ffprobe`.
    pub async fn bootstrap_ffmpeg(&self, sink: &Arc<dyn EventSink>) -> Result<PathBuf> {
        let asset = ffmpeg_asset_name()?;
        let archive_path = self.paths.staging_dir.join(asset);
        let _ = self
            .download_with_progress(
                &format!("{FFMPEG_RELEASE_BASE}/{asset}"),
                &archive_path,
                "ffmpeg",
                "Downloading FFmpeg archive...",
                sink,
            )
            .await?;

        sink.emit(CoreEvent::BinaryBootstrapProgress {
            binary: "ffmpeg".into(),
            stage: "Extracting FFmpeg...".into(),
            progress: 92.0,
        });

        let bin_dir = self.paths.bin_dir.clone();
        let archive_clone = archive_path.clone();
        let extract_result =
            tokio::task::spawn_blocking(move || extract_ffmpeg(&archive_clone, &bin_dir))
                .await
                .map_err(|e| {
                    AudioFlowError::Download(format!("FFmpeg extraction panicked: {e}"))
                })?;

        let _ = std::fs::remove_file(&archive_path);
        extract_result?;

        let target = self.managed_path(BinaryKind::Ffmpeg);
        sink.emit(CoreEvent::BinaryBootstrapProgress {
            binary: "ffmpeg".into(),
            stage: "Installed".into(),
            progress: 100.0,
        });
        info!(path = %target.display(), "Installed FFmpeg binary");
        Ok(target)
    }

    async fn download_with_progress(
        &self,
        url: &str,
        dest: &Path,
        binary: &str,
        stage: &str,
        sink: &Arc<dyn EventSink>,
    ) -> Result<String> {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let response = self
            .http
            .get(url)
            .header("User-Agent", "AudioFlow-Desktop")
            .send()
            .await?
            .error_for_status()?;
        let total = response.content_length().unwrap_or(0);
        let mut stream = response.bytes_stream();

        let mut file = std::fs::File::create(dest)?;
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut last_pct: f32 = -10.0;

        while let Some(chunk) = stream.next().await {
            let bytes = chunk?;
            file.write_all(&bytes)?;
            hasher.update(&bytes);
            downloaded += bytes.len() as u64;

            let pct = if total > 0 {
                (downloaded as f32 / total as f32) * 90.0
            } else {
                50.0
            };
            if pct - last_pct >= 2.0 {
                last_pct = pct;
                sink.emit(CoreEvent::BinaryBootstrapProgress {
                    binary: binary.into(),
                    stage: stage.into(),
                    progress: pct,
                });
            }
        }
        file.flush()?;
        Ok(hex::encode(hasher.finalize()))
    }
}

fn normalize_version(raw: &str) -> String {
    raw.trim().trim_start_matches('v').to_ascii_lowercase()
}

async fn read_binary_version(path: &Path, kind: BinaryKind) -> Option<String> {
    let flag = match kind {
        BinaryKind::YtDlp | BinaryKind::Aria2c => "--version",
        BinaryKind::Ffmpeg => "-version",
    };
    let mut cmd = Command::new(path);
    cmd.arg(flag);
    configure_command(&mut cmd);

    let output = match cmd.output().await {
        Ok(out) if out.status.success() => out,
        Ok(out) => {
            warn!(?kind, code = ?out.status.code(), "Binary version check returned non-zero");
            return None;
        }
        Err(err) => {
            warn!(?kind, error = %err, "Failed to invoke binary for version check");
            return None;
        }
    };

    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .next()
        .map(|l| l.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn ytdlp_asset_name() -> Result<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("yt-dlp.exe"),
        ("windows", "x86") => Ok("yt-dlp_x86.exe"),
        ("linux", "x86_64") => Ok("yt-dlp_linux"),
        ("linux", "aarch64") => Ok("yt-dlp_linux_aarch64"),
        (os, arch) => Err(AudioFlowError::InvalidInput(format!(
            "Unsupported platform for yt-dlp bootstrap: {os}/{arch}"
        ))),
    }
}

fn ffmpeg_asset_name() -> Result<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("ffmpeg-master-latest-win64-gpl.zip"),
        ("linux", "x86_64") => Ok("ffmpeg-master-latest-linux64-gpl.tar.xz"),
        ("linux", "aarch64") => Ok("ffmpeg-master-latest-linuxarm64-gpl.tar.xz"),
        (os, arch) => Err(AudioFlowError::InvalidInput(format!(
            "Unsupported platform for FFmpeg bootstrap: {os}/{arch}"
        ))),
    }
}

pub fn parse_sha256_for_asset(sums_content: &str, asset_name: &str) -> Option<String> {
    for line in sums_content.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        let clean_name = name.trim_start_matches('*');
        if clean_name == asset_name && hash.len() == 64 {
            return Some(hash.to_string());
        }
    }
    None
}

fn extract_from_zip(archive_path: &Path, bin_dir: &Path, wanted: &[&str]) -> Result<()> {
    let file = std::fs::File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| AudioFlowError::Download(format!("Invalid zip archive: {e}")))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AudioFlowError::Download(format!("Zip entry error: {e}")))?;
        let Some(file_name) = Path::new(entry.name()).file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if wanted.contains(&file_name) {
            let dest = bin_dir.join(file_name);
            let mut out = std::fs::File::create(&dest)?;
            std::io::copy(&mut entry, &mut out)?;
            set_executable(&dest)?;
        }
    }
    Ok(())
}

fn extract_ffmpeg(archive_path: &Path, bin_dir: &Path) -> Result<()> {
    let wanted = if cfg!(windows) {
        ["ffmpeg.exe", "ffprobe.exe"]
    } else {
        ["ffmpeg", "ffprobe"]
    };
    let ext = archive_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");

    if ext.eq_ignore_ascii_case("zip") {
        return extract_from_zip(archive_path, bin_dir, &wanted);
    }

    let tar_path = archive_path.with_extension("tar");
    {
        let mut input = BufReader::new(std::fs::File::open(archive_path)?);
        let mut output = BufWriter::new(std::fs::File::create(&tar_path)?);
        lzma_rs::xz_decompress(&mut input, &mut output)
            .map_err(|e| AudioFlowError::Download(format!("XZ decompression failed: {e}")))?;
        output.flush()?;
    }

    let tar_file = std::fs::File::open(&tar_path)?;
    let mut tar = tar::Archive::new(tar_file);
    for entry_res in tar.entries()? {
        let mut entry = entry_res?;
        let path = entry.path()?;
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if wanted.contains(&file_name) {
            let dest = bin_dir.join(file_name);
            let mut out = std::fs::File::create(&dest)?;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = entry.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n])?;
            }
            set_executable(&dest)?;
        }
    }
    let _ = std::fs::remove_file(&tar_path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sha256sums_correctly() {
        let sums = "\
            0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  yt-dlp.exe\n\
            fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210  *yt-dlp_linux\n";
        assert_eq!(
            parse_sha256_for_asset(sums, "yt-dlp.exe").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            parse_sha256_for_asset(sums, "yt-dlp_linux").as_deref(),
            Some("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
        );
        assert!(parse_sha256_for_asset(sums, "missing").is_none());
    }
}
