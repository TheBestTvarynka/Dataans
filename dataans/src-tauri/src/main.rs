// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
extern crate tracing;

mod code_block;
mod config;
mod dataans;
mod window;

use std::path::{Path, PathBuf};
use std::str::FromStr;

use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::{AppHandle, Manager, Result, RunEvent, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
// The plugin is registered only in debug builds.
// This import keeps Cargo from reporting the dependency as unused in release builds.
#[cfg(not(debug_assertions))]
use tauri_plugin_pilot as _;

const LOGGING_ENV_VAR_NAME: &str = "DATAANS_LOG";
/// Overrides the app data directory.
///
/// It allows running test app instances without touching the main app data (configs, logs, database, files, profile).
const APP_DATA_DIR_ENV_VAR_NAME: &str = "DATAANS_APP_DATA_DIR";
const DEFAULT_LOG_LEVEL: &str = "dataans=trace";

const MAIN_WINDOW_NAME: &str = "main";

const WINDOW_VISIBILITY_MENU_ITEM_ID: &str = "visibility";
const WINDOW_QUIT_MENU_ITEM_ID: &str = "quit";
const WINDOW_VISIBILITY_TITLE: &str = "Toggle";
const WINDOW_QUIT_TITLE: &str = "Quit";

const PROFILE_DIR: &str = "profile";
const FILES_DIR: &str = "files";
const CONFIGS_DIR: &str = "configs";
const CONFIG_FILE_NAME: &str = "config.toml";
const LOGS_DIR: &str = "logs";
const BACKUPS_DIR: &str = "backups";

fn toggle_app_visibility(app: &AppHandle) -> Result<()> {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_NAME) {
        let is_visible = window.is_visible();
        let is_focused = window.is_focused();
        debug!(?is_visible, ?is_focused);

        let is_visible = is_visible.unwrap_or(false);
        let is_focused = is_focused.unwrap_or(false);

        if is_visible && is_focused {
            debug!("Hide main window");
            window.hide()?;
        } else if is_visible && !is_focused {
            debug!("Focus main window");
            window.hide()?;
            window.show()?;
            window.set_focus()?;
        } else {
            debug!("Show main window");
            window.show()?;
        }
    } else {
        error!("{MAIN_WINDOW_NAME} window not found!");
    }

    Ok(())
}

/// Returns the app data directory.
///
/// The [APP_DATA_DIR_ENV_VAR_NAME] env var takes precedence over the platform-specific app data directory.
pub fn app_data_dir<R: Runtime>(app_handle: &AppHandle<R>) -> Result<PathBuf> {
    match std::env::var_os(APP_DATA_DIR_ENV_VAR_NAME) {
        Some(app_data_dir) if !app_data_dir.is_empty() => Ok(PathBuf::from(app_data_dir)),
        _ => app_handle.path().app_data_dir(),
    }
}

fn init_tracing(app_data: &Path) {
    use std::{fs, io};

    use tracing_appender::rolling::{Builder, Rotation};
    use tracing_subscriber::EnvFilter;
    use tracing_subscriber::prelude::*;

    let logging_filter: EnvFilter = EnvFilter::builder()
        .with_default_directive(DEFAULT_LOG_LEVEL.parse().expect("Default log level constant is bad."))
        .with_env_var(LOGGING_ENV_VAR_NAME)
        .from_env_lossy();

    // STDOUT layer
    let stdout_layer = tracing_subscriber::fmt::layer().pretty().with_writer(io::stdout);

    let registry = tracing_subscriber::registry().with(stdout_layer);

    // `dataans.log` layer
    if !app_data.exists() {
        match fs::create_dir_all(app_data) {
            Ok(()) => println!("Successfully created app data directory: {app_data:?}"),
            Err(err) => eprintln!("Filed to create app data directory: {err:?}. Path: {app_data:?}"),
        }
    }
    let logs_dir = app_data.join(LOGS_DIR);
    if !logs_dir.exists() {
        match fs::create_dir(&logs_dir) {
            Ok(()) => println!("Successfully created logs directory: {logs_dir:?}"),
            Err(err) => eprintln!("Filed to create logs directory: {err:?}. Path: {logs_dir:?}"),
        }
    }

    // Rotates weekly and keeps at most 2 log files (the active one plus one previous week),
    // deleting older ones automatically.
    match Builder::new()
        .rotation(Rotation::WEEKLY)
        .filename_prefix("dataans")
        .filename_suffix("log")
        .max_log_files(2)
        .build(&logs_dir)
    {
        Ok(file_appender) => {
            let log_file_layer = tracing_subscriber::fmt::layer().pretty().with_writer(file_appender);
            registry.with(log_file_layer).with(logging_filter).init();
        }
        Err(e) => {
            eprintln!("Couldn't init the rolling log file appender: {e}. Path: {logs_dir:?}.");
            registry.with(logging_filter).init();
        }
    }
}

/// Allows the CF-Auth window to sign in against a locally running sync server.
///
/// The `cf-auth` capability allows only the production sync server.
/// The local sync server (`web-server` built with the `dev` feature) is served over plain HTTP from localhost.
/// This capability is added only in debug builds.
fn allow_local_sync_server<R: Runtime>(app_handle: &AppHandle<R>) -> Result<()> {
    use tauri::ipc::CapabilityBuilder;

    app_handle.add_capability(
        CapabilityBuilder::new("cf-auth-local-capability")
            .window(window::CF_WINDOW_TITLE)
            .remote("http://localhost:*".to_owned())
            .remote("http://127.0.0.1:*".to_owned())
            .permission("dataans:allow-sign-in")
            .permission("core:event:allow-listen"),
    )
}

/// Allows the `tauri-pilot` CLI to inspect and drive the app windows.
///
/// The `tauri-plugin-pilot` plugin is registered only in debug builds, so this capability is added only in debug builds too.
#[cfg(debug_assertions)]
fn allow_pilot<R: Runtime>(app_handle: &AppHandle<R>) -> Result<()> {
    use tauri::ipc::CapabilityBuilder;

    app_handle.add_capability(
        CapabilityBuilder::new("pilot-capability")
            .window("main")
            .window(window::APP_INFO_WINDOW_TITLE)
            .window(window::MIGRATION_WINDOW_TITLE)
            .window(format!("{}*", window::NOTE_HISTORY_WINDOW_PREFIX))
            .permission("pilot:default"),
    )
}

fn main() {
    let builder = tauri::Builder::default();
    #[cfg(debug_assertions)]
    let builder = builder.plugin(tauri_plugin_pilot::init());

    builder
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(dataans::init_dataans_plugin())
        .setup(|app| {
            let app_data_dir = app_data_dir(app.handle())?;
            init_tracing(&app_data_dir);
            info!(?app_data_dir, "App data directory");

            allow_local_sync_server(app.handle())?;
            #[cfg(debug_assertions)]
            allow_pilot(app.handle())?;

            // Set up system tray
            let toggle_visibility =
                MenuItemBuilder::with_id(WINDOW_VISIBILITY_MENU_ITEM_ID, WINDOW_VISIBILITY_TITLE).build(app)?;
            let quit = MenuItemBuilder::with_id(WINDOW_QUIT_MENU_ITEM_ID, WINDOW_QUIT_TITLE).build(app)?;

            let menu = MenuBuilder::new(app).items(&[&toggle_visibility, &quit]).build()?;

            if let Some(tray_icon) = app.tray_by_id("main") {
                tray_icon.set_menu(Some(menu)).unwrap();
                tray_icon.on_menu_event(move |app, event| match event.id().as_ref() {
                    WINDOW_VISIBILITY_MENU_ITEM_ID => toggle_app_visibility(app).unwrap(),
                    WINDOW_QUIT_MENU_ITEM_ID => {
                        info!("Exiting the app...");

                        app.cleanup_before_exit();
                        std::process::exit(0);
                    }
                    event_id => warn!(?event_id, "Unknown tray event id"),
                });
            } else {
                warn!("Cannot find the 'main' try icon :(");
            }

            let config = crate::config::load_config_inner(app.handle()).expect("config reading should not fail");

            // Set up global shortcut
            let visibility_shortcut = Shortcut::from_str(&config.app.app_toggle).unwrap();
            debug!(?visibility_shortcut);

            app.handle().plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(move |app, shortcut, event| {
                        info!("Handle global shortcut.");
                        if *shortcut == visibility_shortcut {
                            match event.state() {
                                ShortcutState::Pressed => {
                                    debug!("Global visibility shortcut has been pressed.");
                                    toggle_app_visibility(app).unwrap();
                                }
                                ShortcutState::Released => {
                                    debug!("Global visibility shortcut has been released.");
                                }
                            }
                        }
                    })
                    .build(),
            )?;

            // A test app instance may run alongside the main one and the shortcut may already be taken.
            // The app is fully usable without the global shortcut, so it is not a fatal error.
            if let Err(error) = app.global_shortcut().register(visibility_shortcut) {
                error!(%error, ?visibility_shortcut, "Failed to register the global visibility shortcut");
            }

            if config.app.always_on_top {
                if let Some(window) = app.handle().get_webview_window(MAIN_WINDOW_NAME) {
                    window.set_always_on_top(true)?;
                } else {
                    error!("{MAIN_WINDOW_NAME} window not found! Cannot set 'always-on-top'.");
                }
            }

            if config.app.hide_window_decorations {
                if let Some(window) = app.handle().get_webview_window(MAIN_WINDOW_NAME) {
                    window.set_decorations(false)?;
                } else {
                    error!("{MAIN_WINDOW_NAME} window not found! Cannot set 'hide-window-decorations'.");
                }
            }

            if config.app.hide_taskbar_icon {
                if let Some(window) = app.handle().get_webview_window(MAIN_WINDOW_NAME) {
                    window.set_skip_taskbar(true)?;
                } else {
                    error!("{MAIN_WINDOW_NAME} window not found! Cannot set 'hide-taskbar-icon'.");
                }
            }

            // The app is usable without the migration, so it is not a fatal error.
            if dataans::is_migration_needed(app.handle())
                && let Err(error) = window::open_migration_window(app.handle())
            {
                error!(%error, "Failed to open the migration window");
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            // Every note has its own history window, so it is destroyed instead of being kept hidden.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && !window.label().starts_with(window::NOTE_HISTORY_WINDOW_PREFIX)
            {
                window.hide().unwrap();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            config::theme,
            config::config,
            config::open,
            config::reveal,
            config::config_file_path,
            config::open_config_file,
            config::open_config_file_folder,
            config::open_theme_file,
            code_block::parse_code,
            window::select_import_file,
            window::open_app_info_window,
            window::open_note_history_window,
            window::cf_auth,
        ])
        .build(
            {
                #![allow(deprecated)]
                tauri::generate_context!()
            },
        )
        .expect("error while building tauri application")
        .run(|_app_handle, event| {
            if let RunEvent::ExitRequested { api, .. } = event {
                api.prevent_exit();
            }
        })
}
