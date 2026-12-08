use crate::error::{AudioFlowError, Result};
use directories::{ProjectDirs, UserDirs};
use std::path::{Path, PathBuf};
use tokio::process::{Child, Command};

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub bin_dir: PathBuf,
    pub staging_dir: PathBuf,
    pub log_dir: PathBuf,
    pub db_path: PathBuf,
    pub default_output_dir: PathBuf,
}

impl AppPaths {
    /// Resolves OS-appropriate application directories (XDG on Linux, Known Folders on Windows).
    pub fn resolve() -> Result<Self> {
        let project_dirs = ProjectDirs::from("com", "eightnf", "AudioFlow").ok_or_else(|| {
            AudioFlowError::InvalidInput("Unable to determine OS application directories".into())
        })?;
        let user_dirs = UserDirs::new();
        let default_output_dir = user_dirs
            .as_ref()
            .and_then(|u| u.audio_dir().map(Path::to_path_buf))
            .or_else(|| {
                user_dirs
                    .as_ref()
                    .and_then(|u| u.download_dir().map(Path::to_path_buf))
            })
            .or_else(|| user_dirs.as_ref().map(|u| u.home_dir().join("Music")))
            .unwrap_or_else(|| project_dirs.data_local_dir().join("Downloads"))
            .join("AudioFlow");

        Self::from_roots(
            project_dirs.config_dir().to_path_buf(),
            project_dirs.data_local_dir().to_path_buf(),
            default_output_dir,
        )
    }

    pub fn from_roots(
        config_dir: PathBuf,
        data_dir: PathBuf,
        default_output_dir: PathBuf,
    ) -> Result<Self> {
        let bin_dir = data_dir.join("bin");
        let staging_dir = data_dir.join("staging");
        let log_dir = data_dir.join("logs");
        let db_path = data_dir.join("audioflow.db");

        for dir in [&config_dir, &data_dir, &bin_dir, &staging_dir, &log_dir] {
            std::fs::create_dir_all(dir)?;
        }

        Ok(Self {
            config_dir,
            data_dir,
            bin_dir,
            staging_dir,
            log_dir,
            db_path,
            default_output_dir,
        })
    }
}

/// Sanitizes a filename stem so it is safe on both Windows and Linux filesystems.
pub fn sanitize_filename(input: &str) -> String {
    let mut cleaned: String = input
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();

    // Collapse repeated whitespace and strip Windows-disallowed trailing dots/spaces.
    cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    cleaned = cleaned.trim_end_matches(['.', ' ']).trim().to_string();

    if cleaned.is_empty() {
        return "audio_track".to_string();
    }

    // Prefix reserved Windows device stems (e.g. "CON", "NUL.mp3").
    let stem = cleaned.split('.').next().unwrap_or(&cleaned);
    if WINDOWS_RESERVED_NAMES
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
    {
        cleaned = format!("_{cleaned}");
    }

    // Clamp cleanly on a UTF-8 char boundary to stay well under Windows/Linux filename limits.
    const MAX_LEN: usize = 160;
    if cleaned.len() > MAX_LEN {
        let mut idx = MAX_LEN;
        while !cleaned.is_char_boundary(idx) {
            idx -= 1;
        }
        cleaned.truncate(idx);
        cleaned = cleaned.trim_end_matches(['.', ' ']).to_string();
    }

    if cleaned.is_empty() {
        "audio_track".to_string()
    } else {
        cleaned
    }
}

/// Returns a non-colliding path in `dir` for `<stem>.<ext>` (appending `(1)`, `(2)` if needed).
pub fn unique_output_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let safe_stem = sanitize_filename(stem);
    let safe_ext = ext.trim_start_matches('.').to_ascii_lowercase();
    let candidate = dir.join(format!("{safe_stem}.{safe_ext}"));
    if !candidate.exists() {
        return candidate;
    }

    for n in 1..=9999u32 {
        let alt = dir.join(format!("{safe_stem} ({n}).{safe_ext}"));
        if !alt.exists() {
            return alt;
        }
    }
    dir.join(format!(
        "{safe_stem}_{}.{safe_ext}",
        chrono::Utc::now().timestamp()
    ))
}

/// Searches the OS `PATH` for an executable binary.
pub fn find_on_path(binary_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let candidates: Vec<String> = if cfg!(windows) && !binary_name.ends_with(".exe") {
        vec![format!("{binary_name}.exe"), binary_name.to_string()]
    } else {
        vec![binary_name.to_string()]
    };

    for dir in std::env::split_paths(&path_var) {
        for name in &candidates {
            let full = dir.join(name);
            if is_executable_file(&full) {
                return Some(full);
            }
        }
    }
    None
}

pub fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn set_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(path, perms)?;
    }
    let _ = path;
    Ok(())
}

/// Applies platform-safe subprocess settings (no console flash on Windows, isolated PGID on Unix).
pub fn configure_command(cmd: &mut Command) {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        cmd.process_group(0);
    }
}

/// Spawns a subprocess wrapped in an OS process-tree guard for clean cancellation.
pub fn spawn_managed(cmd: &mut Command) -> Result<ManagedChild> {
    configure_command(cmd);
    let child = cmd.spawn()?;
    ManagedChild::new(child)
}

/// Owns a spawned subprocess and terminates its entire process tree on `terminate()` or drop.
pub struct ManagedChild {
    pub child: Child,
    #[cfg(windows)]
    job_handle: windows_sys::Win32::Foundation::HANDLE,
}

// SAFETY: The Windows Job handle is exclusively owned by `ManagedChild` and closed on drop.
#[cfg(windows)]
unsafe impl Send for ManagedChild {}
#[cfg(windows)]
unsafe impl Sync for ManagedChild {}

impl ManagedChild {
    fn new(child: Child) -> Result<Self> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            };
            use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_ALL_ACCESS};

            let mut job_handle: windows_sys::Win32::Foundation::HANDLE = std::ptr::null_mut();
            if let Some(pid) = child.id() {
                unsafe {
                    let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                    if !job.is_null() {
                        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                        SetInformationJobObject(
                            job,
                            JobObjectExtendedLimitInformation,
                            &info as *const _ as *const _,
                            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                        );
                        let proc_handle = OpenProcess(PROCESS_ALL_ACCESS, 0, pid);
                        if !proc_handle.is_null() {
                            AssignProcessToJobObject(job, proc_handle);
                            CloseHandle(proc_handle);
                        }
                        job_handle = job;
                    }
                }
            }
            Ok(Self { child, job_handle })
        }
        #[cfg(not(windows))]
        {
            Ok(Self { child })
        }
    }

    pub async fn terminate(&mut self) {
        #[cfg(unix)]
        {
            if let Some(pid) = self.child.id() {
                let pgid = -(pid as libc::pid_t);
                unsafe {
                    libc::kill(pgid, libc::SIGTERM);
                }
                tokio::select! {
                    _ = self.child.wait() => return,
                    _ = tokio::time::sleep(std::time::Duration::from_millis(600)) => {
                        unsafe {
                            libc::kill(pgid, libc::SIGKILL);
                        }
                    }
                }
            }
            let _ = self.child.kill().await;
            let _ = self.child.wait().await;
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::JobObjects::TerminateJobObject;
            if !self.job_handle.is_null() {
                unsafe {
                    TerminateJobObject(self.job_handle, 1);
                }
            }
            let _ = self.child.kill().await;
            let _ = self.child.wait().await;
        }
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            if let Some(pid) = self.child.id() {
                unsafe {
                    libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
                }
            }
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::JobObjects::TerminateJobObject;
            if !self.job_handle.is_null() {
                unsafe {
                    TerminateJobObject(self.job_handle, 1);
                    CloseHandle(self.job_handle);
                }
            }
        }
    }
}

/// Moves a file safely across partitions (`rename` first, `copy` + `remove` fallback).
pub fn move_file_cross_device(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            std::fs::copy(src, dst)?;
            let _ = std::fs::remove_file(src);
            Ok(())
        }
    }
}

/// Reveals a downloaded file or opens its containing folder in the OS file manager.
pub fn open_in_file_manager(path: &Path) -> Result<()> {
    let target_dir = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };

    if !target_dir.exists() {
        return Err(AudioFlowError::InvalidInput(format!(
            "Directory does not exist: {}",
            target_dir.display()
        )));
    }

    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("explorer.exe");
        if path.is_file() {
            cmd.arg(format!("/select,{}", path.display()));
        } else {
            cmd.arg(target_dir);
        }
        cmd.spawn()?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(target_dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if path.is_file() {
            cmd.arg("-R").arg(path);
        } else {
            cmd.arg(target_dir);
        }
        cmd.spawn()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn sanitizes_cross_platform_filenames() {
        assert_eq!(
            sanitize_filename(r#"Artist: "Song" <Official/Audio>?*"#),
            "Artist_ _Song_ _Official_Audio___"
        );
        assert_eq!(sanitize_filename("CON"), "_CON");
        assert_eq!(sanitize_filename("nul.mp3"), "_nul.mp3");
        assert_eq!(sanitize_filename("   ...   "), "audio_track");
        assert!(sanitize_filename(&"a".repeat(250)).len() <= 160);
    }

    #[test]
    fn unique_output_path_avoids_collisions() {
        let dir = tempdir().unwrap();
        let first = unique_output_path(dir.path(), "My Track", "mp3");
        assert_eq!(first.file_name().unwrap(), "My Track.mp3");
        std::fs::write(&first, b"test").unwrap();

        let second = unique_output_path(dir.path(), "My Track", "mp3");
        assert_eq!(second.file_name().unwrap(), "My Track (1).mp3");
    }
}
