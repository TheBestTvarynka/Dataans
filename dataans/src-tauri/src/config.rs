use std::fs::read_to_string;
use std::io::{Error as IoError, ErrorKind as IoErrorKind};
use std::path::{Path, PathBuf};

use common::error::CommandResult;
use common::{Config, Theme};
use tauri::{AppHandle, Runtime};

use super::{CONFIG_FILE_NAME, CONFIGS_DIR, FILES_DIR};

/// Reads the config file.
///
/// The provided path must be the absolute path in the file system.
pub fn read_config(path: impl AsRef<Path>) -> Result<Config, IoError> {
    let config_file_path = path.as_ref();
    let config_data = read_to_string(config_file_path)?;

    toml::from_str(&config_data).map_err(|err| IoError::new(IoErrorKind::InvalidInput, err))
}

/// Loads the config.
///
/// The [AppHandle] is needed to determine the config file location.
pub fn load_config_inner<R: Runtime>(app_handle: &AppHandle<R>) -> Result<Config, IoError> {
    let config_file_path = config_file_path_inner(app_handle);
    info!(?config_file_path, "Config file path");

    let mut config = read_config(config_file_path)?;

    if config.app.base_path.is_empty() {
        config.app.base_path = crate::app_data_dir(app_handle)
            .unwrap_or_default()
            .to_str()
            .expect("Bro, wtf, use UTF-8 paths")
            .to_owned();
    }

    Ok(config)
}

#[instrument(ret, skip(app_handle))]
#[tauri::command]
pub fn config<R: Runtime>(app_handle: AppHandle<R>) -> CommandResult<Config> {
    Ok(load_config_inner(&app_handle)?)
}

/// Loads the [Theme] object from the corresponding theme file.
///
/// The path to the theme file is taken from the user's config.
#[instrument(level = "trace", ret, skip(app_handle))]
#[tauri::command]
pub fn theme(app_handle: AppHandle, file_path: PathBuf) -> CommandResult<Theme> {
    let configs_dir = crate::app_data_dir(&app_handle).unwrap_or_default().join(CONFIGS_DIR);

    let theme_file_path = configs_dir.join(file_path);
    info!(?theme_file_path, "Theme file path");

    let theme_data = read_to_string(&theme_file_path)?;

    Ok(toml::from_str(&theme_data).map_err(|err| IoError::new(IoErrorKind::InvalidInput, err))?)
}

/// Returns the absolute path to the config file.
fn config_file_path_inner<R: Runtime>(app_handle: &AppHandle<R>) -> PathBuf {
    crate::app_data_dir(app_handle)
        .unwrap_or_default()
        .join(CONFIGS_DIR)
        .join(CONFIG_FILE_NAME)
}

/// Returns the absolute path to the config file.
#[tauri::command]
pub fn config_file_path(app_handle: AppHandle) -> PathBuf {
    config_file_path_inner(&app_handle)
}

#[tauri::command]
pub fn open_config_file(app_handle: AppHandle) {
    let config_file_path = config_file_path_inner(&app_handle);

    let open_config_file_result = opener::open(&config_file_path);
    info!(?open_config_file_result);
}

#[tauri::command]
pub fn open_theme_file(app_handle: AppHandle, file_path: PathBuf) {
    let configs_dir = crate::app_data_dir(&app_handle).unwrap_or_default().join(CONFIGS_DIR);

    let theme_file_path = configs_dir.join(file_path);

    let open_theme_file_result = opener::open(&theme_file_path);
    info!(?open_theme_file_result);
}

#[tauri::command]
pub fn open_config_file_folder(app_handle: AppHandle) {
    let config_file_path = config_file_path_inner(&app_handle);

    let open_config_file_folder_result = opener::reveal(&config_file_path);
    info!(?open_config_file_folder_result);
}

#[instrument]
#[tauri::command]
pub fn reveal(app_handle: AppHandle, path: PathBuf) {
    let files_dir = crate::app_data_dir(&app_handle).unwrap_or_default().join(FILES_DIR);
    let file = files_dir.join(path);

    let reveal_note_file_result = opener::reveal(&file);
    info!(?reveal_note_file_result);
}

#[instrument]
#[tauri::command]
pub fn open(app_handle: AppHandle, path: PathBuf) {
    let files_dir = crate::app_data_dir(&app_handle).unwrap_or_default().join(FILES_DIR);
    let file = files_dir.join(path);

    let open_note_file_result = opener::open(&file);
    info!(?open_note_file_result);
}

#[cfg(test)]
mod tests {
    use common::Config;

    const DEFAULT_CONFIG: &str = include_str!("../resources/configs/config.toml");
    const SYNC_SERVER_URL: &str = "sync-server-url = \"https://backup.dataans.com/\"\n";

    #[test]
    fn sync_server_url_is_optional() {
        let default_config: Config = toml::from_str(DEFAULT_CONFIG).unwrap();

        let old_config = DEFAULT_CONFIG.replace(SYNC_SERVER_URL, "");
        assert_ne!(old_config, DEFAULT_CONFIG);
        let old_config: Config = toml::from_str(&old_config).unwrap();

        assert_eq!(old_config, default_config);
    }

    #[test]
    fn sync_server_url_is_configurable() {
        let config = DEFAULT_CONFIG.replace(SYNC_SERVER_URL, "sync-server-url = \"https://sync.example.com\"\n");
        let config: Config = toml::from_str(&config).unwrap();

        assert_eq!(
            config.app.sync_server_url.as_ref().as_str(),
            "https://sync.example.com/"
        );
    }
}
