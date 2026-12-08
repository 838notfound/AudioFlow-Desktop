mod commands;

use audioflow_core::models::{CoreEvent, EventSink};
use audioflow_core::platform::AppPaths;
use audioflow_core::AudioFlowCore;
use std::sync::{Arc, OnceLock};
use tauri::menu::{MenuBuilder, MenuItem, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent, Wry};
use tauri_plugin_notification::NotificationExt;
use tracing_subscriber::EnvFilter;

pub struct AppState {
    pub core: AudioFlowCore,
    pub sink: Arc<dyn EventSink>,
}

struct TrayControls {
    tray: TrayIcon<Wry>,
    pause_item: MenuItem<Wry>,
}

struct TauriEventSink {
    app: AppHandle,
    tray: OnceLock<TrayControls>,
}

impl TauriEventSink {
    fn sync_tray(&self) {
        let Some(controls) = self.tray.get() else {
            return;
        };
        let Some(state) = self.app.try_state::<AppState>() else {
            return;
        };

        let paused = state.core.downloads.is_paused();
        let label = if paused {
            "Resume Queue"
        } else {
            "Pause Queue"
        };
        let _ = controls.pause_item.set_text(label);

        let active_count = state
            .core
            .db
            .list_items()
            .map(|items| items.iter().filter(|i| i.status.is_active()).count())
            .unwrap_or(0);

        let tooltip = if paused {
            "AudioFlow — Queue Paused".to_string()
        } else if active_count > 0 {
            format!("AudioFlow — {active_count} active")
        } else {
            "AudioFlow — Ready".to_string()
        };
        let _ = controls.tray.set_tooltip(Some(&tooltip));
    }

    fn maybe_notify_batch_idle(&self, completed: usize, failed: usize) {
        let Some(state) = self.app.try_state::<AppState>() else {
            return;
        };
        let notify_enabled = state
            .core
            .db
            .get_settings()
            .map(|s| s.desktop_notifications)
            .unwrap_or(false);
        if !notify_enabled {
            return;
        }

        let window_active = self
            .app
            .get_webview_window("main")
            .map(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
            .unwrap_or(false);
        if window_active {
            return;
        }

        let body = if failed > 0 {
            format!("{completed} completed, {failed} failed")
        } else {
            format!(
                "{completed} {} finished",
                if completed == 1 { "track" } else { "tracks" }
            )
        };

        let _ = self
            .app
            .notification()
            .builder()
            .title("AudioFlow")
            .body(body)
            .show();
    }
}

impl EventSink for TauriEventSink {
    fn emit(&self, event: CoreEvent) {
        match &event {
            CoreEvent::QueuePausedChanged(_)
            | CoreEvent::QueueChanged
            | CoreEvent::DownloadUpdated(_) => {
                self.sync_tray();
            }
            CoreEvent::QueueBatchIdle { completed, failed } => {
                self.sync_tray();
                self.maybe_notify_batch_idle(*completed, *failed);
            }
            _ => {}
        }
        let _ = self.app.emit("audioflow://event", event);
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn init_logging() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let paths = AppPaths::resolve().ok()?;
    let file_appender = tracing_appender::rolling::daily(&paths.log_dir, "audioflow.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("audioflow_core=info,audioflow_desktop=info"));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(non_blocking)
        .with_ansi(false)
        .try_init();

    Some(guard)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _log_guard = init_logging();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let tauri_sink = Arc::new(TauriEventSink {
                app: app.handle().clone(),
                tray: OnceLock::new(),
            });
            let sink: Arc<dyn EventSink> = tauri_sink.clone();
            let sink_clone = sink.clone();

            let core =
                tauri::async_runtime::block_on(
                    async move { AudioFlowCore::initialize(sink_clone) },
                )
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;

            app.manage(AppState { core, sink });

            let show_item = MenuItemBuilder::with_id("show", "Show AudioFlow").build(app)?;
            let pause_item = MenuItemBuilder::with_id("toggle_pause", "Pause Queue").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let menu = MenuBuilder::new(app)
                .items(&[&show_item, &pause_item, &quit_item])
                .build()?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("AudioFlow — Ready")
                .show_menu_on_left_click(false)
                .on_menu_event(|app_handle, event| match event.id().as_ref() {
                    "show" => show_main_window(app_handle),
                    "toggle_pause" => {
                        if let Some(state) = app_handle.try_state::<AppState>() {
                            let next = !state.core.downloads.is_paused();
                            state.core.downloads.set_paused(next);
                        }
                    }
                    "quit" => app_handle.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }

            let tray = tray_builder.build(app)?;
            let _ = tauri_sink.tray.set(TrayControls { tray, pause_item });
            tauri_sink.sync_tray();

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let minimize = window
                    .app_handle()
                    .try_state::<AppState>()
                    .and_then(|s| s.core.db.get_settings().ok())
                    .map(|cfg| cfg.minimize_to_tray)
                    .unwrap_or(false);

                if minimize {
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_downloads,
            commands::enqueue_search,
            commands::rematch_search,
            commands::select_match,
            commands::set_item_profile,
            commands::approve_download,
            commands::approve_items,
            commands::approve_all_staging,
            commands::clear_staging,
            commands::pause_download,
            commands::resume_download,
            commands::reorder_download,
            commands::retry_download,
            commands::retry_all_failed,
            commands::redownload_item,
            commands::cancel_or_delete_download,
            commands::delete_download_and_file,
            commands::delete_items,
            commands::clear_completed,
            commands::batch_enqueue,
            commands::is_playlist_url,
            commands::expand_playlist,
            commands::enqueue_playlist_entries,
            commands::set_queue_paused,
            commands::get_queue_paused,
            commands::open_containing_folder,
            commands::list_profiles,
            commands::save_profile,
            commands::delete_profile,
            commands::preview_template,
            commands::list_download_logs,
            commands::export_items,
            commands::import_queue_file,
            commands::get_settings,
            commands::update_settings,
            commands::get_binary_status,
            commands::bootstrap_binaries,
            commands::bootstrap_aria2c,
            commands::check_yt_dlp_update,
            commands::update_yt_dlp,
            commands::rollback_yt_dlp,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AudioFlow Desktop");
}
