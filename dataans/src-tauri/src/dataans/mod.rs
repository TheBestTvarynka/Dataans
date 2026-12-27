use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::APP_PLUGIN_NAME;
use sqlx::sqlite::SqlitePoolOptions;
use tauri::async_runtime::block_on;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime};

use crate::dataans::db::OperationLogger;
use crate::dataans::db::sqlite::SqliteDb;
use crate::{BACKUPS_DIR, CONFIG_FILE_NAME, CONFIGS_DIR, FILES_DIR, PROFILE_DIR};

mod command;
mod db;
pub mod error;
mod keyring;
mod migration;
mod service;
mod sync;
#[cfg(test)]
mod tests;

use crate::dataans::error::DataansError;
use crate::dataans::keyring::Keyring;
use crate::dataans::migration::MigrationService;
use crate::dataans::service::file::FileService;
use crate::dataans::service::group::GroupService;
use crate::dataans::service::note::NoteService;
use crate::dataans::service::space::SpaceService;
use crate::dataans::service::sync::SyncService;
use crate::dataans::service::ui_state::UiStateService;
use crate::dataans::service::web::WebService;

pub struct State<D> {
    base_path: Arc<Path>,

    group_service: Arc<GroupService<D>>,
    space_service: Arc<SpaceService<D>>,
    note_service: Arc<NoteService<D>>,
    file_service: Arc<FileService<D>>,
    sync_service: Arc<SyncService<D>>,
    web_service: Arc<WebService>,
    ui_state_service: Arc<UiStateService>,
    migration_service: Arc<MigrationService>,
}

pub type DataansState = State<SqliteDb>;

impl DataansState {
    pub async fn init(db_dir: PathBuf, base_path: Arc<Path>) -> Self {
        // It's okay to panic in this function because the app is useless without a working db.

        let db_file = db_dir.join("dataans.sqlite");

        info!(?db_file, "Database file");

        if !db_file.exists() {
            std::fs::File::create(&db_file).expect("Can not create db file");
        }

        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .min_connections(1)
            .acquire_timeout(std::time::Duration::from_secs(5))
            .connect_lazy(&format!(
                "sqlite://{}",
                db_file.to_str().expect("Bro, wtf, use UTF-8 paths")
            ))
            .expect("can not connect to sqlite db");

        sqlx::migrate!().run(&pool).await.expect("Failed to run migrations");

        let keyring = Arc::new(Keyring::default());
        let operation_logger = Arc::new(OperationLogger::new(pool.clone(), Arc::clone(&keyring)));
        let sqlite = Arc::new(SqliteDb::new(Arc::clone(&operation_logger)));
        let files_path: Arc<Path> = base_path.join(FILES_DIR).into();

        let group_service = Arc::new(GroupService::new(
            Arc::clone(&sqlite),
            Arc::clone(&keyring),
            Arc::clone(&files_path),
        ));
        // All groups are loaded into memory on start.
        group_service
            .load_keys()
            .await
            .expect("can not load sync device groups");

        let space_service = Arc::new(SpaceService::new(Arc::clone(&sqlite), Arc::clone(&files_path)));
        let note_service = Arc::new(NoteService::new(
            Arc::clone(&sqlite),
            Arc::clone(&space_service),
            Arc::clone(&files_path),
        ));
        let file_service = Arc::new(FileService::new(Arc::clone(&sqlite), Arc::clone(&files_path)));
        let sync_service = Arc::new(SyncService::new(
            Arc::clone(&sqlite),
            Arc::clone(&operation_logger),
            Arc::clone(&keyring),
            Arc::clone(&files_path),
        ));
        let profile_path = base_path.join(PROFILE_DIR);
        let migration_service = Arc::new(MigrationService::new(
            pool,
            operation_logger,
            keyring,
            files_path,
            base_path.join(BACKUPS_DIR),
        ));
        // The key must be saved before the next sign-in, because the sign-in overwrites the profile.
        if let Err(error) = migration_service.save_legacy_key(&profile_path).await {
            error!(%error, "Failed to save the legacy encryption key");
        }
        let web_service = Arc::new(
            WebService::new(&profile_path)
                .await
                .expect("can not initiate web service"),
        );
        let ui_state_service = Arc::new(UiStateService::new(&profile_path));

        Self {
            base_path,

            group_service,
            space_service,
            note_service,
            file_service,
            sync_service,
            web_service,
            ui_state_service,
            migration_service,
        }
    }
}

/// Creates the `dataans` plugin builder with all plugin commands.
///
/// The plugin state ([DataansState]) must be managed by the plugin setup.
fn plugin_builder<R: Runtime>() -> Builder<R> {
    Builder::<R>::new(APP_PLUGIN_NAME).invoke_handler(tauri::generate_handler![
        command::group::list_groups,
        command::group::create_group,
        command::group::set_group_color,
        command::group::leave_group,
        command::group::delete_group,
        command::group::join_group,
        command::space::list_spaces,
        command::space::create_space,
        command::space::update_space,
        command::space::set_space_avatar,
        command::space::delete_space,
        command::space::purge_space,
        command::note::list_notes,
        command::note::list_deleted_notes,
        command::note::create_note,
        command::note::update_note,
        command::note::add_note_file,
        command::note::remove_note_file,
        command::note::delete_note,
        command::note::purge_note,
        command::note::note_history,
        command::note::search_notes_in_space,
        command::note::search_notes,
        command::file::pick_files,
        command::file::list_space_files,
        command::file::delete_file,
        command::file::purge_file,
        command::file::gen_random_avatar,
        command::file::pick_avatar,
        command::file::handle_clipboard_image,
        command::file::save_file_as,
        command::export::export_app_data,
        command::import::import_app_data,
        command::auth::profile,
        command::auth::sign_in,
        command::auth::sign_out,
        command::sync::set_sync_options,
        command::sync::full_sync,
        command::sync::sync_group,
        command::migration::migration_status,
        command::migration::set_legacy_space_actions,
        command::migration::migrate_legacy_data,
        command::ui_state::ui_state,
        command::ui_state::set_spaces_bar_state,
        command::ui_state::set_spaces_bar_width,
        command::ui_state::set_space_stats_state,
        command::ui_state::set_space_stats_width,
    ])
}

pub fn init_dataans_plugin<R: Runtime>() -> TauriPlugin<R> {
    debug!("init_dataans_plugin");

    plugin_builder::<R>()
        .setup(|app_handle, _api| {
            info!("Starting app setup...");

            let path_resolver = app_handle.path();

            // Configs always live in the app data directory.
            // Other app data (database, files, profile) lives in the `base_path` taken from the config.
            let app_data_dir = crate::app_data_dir(app_handle)?;
            let configs_dir = app_data_dir.join(CONFIGS_DIR);
            create_dir(&configs_dir);

            let config_file = configs_dir.join(CONFIG_FILE_NAME);
            if !config_file.exists() {
                let resource_dir = path_resolver.resource_dir()?.join("resources");
                let default_config = resource_dir.join("configs").join("config.toml");

                if let Err(err) = fs::copy(&default_config, &config_file) {
                    error!(
                        ?err,
                        ?default_config,
                        ?config_file,
                        "Cannot create the default config file"
                    );
                } else {
                    info!(?config_file, "Successfully created default config file");
                }
            }

            let config = crate::config::load_config_inner(app_handle).expect("config reading should not fail");

            let theme_file = configs_dir.join(&config.appearance.theme);
            if !theme_file.exists() {
                let resource_dir = path_resolver.resource_dir()?.join("resources");
                let default_theme = resource_dir.join("configs").join("theme_dark.toml");

                if let Err(err) = fs::copy(&default_theme, &theme_file) {
                    error!(
                        ?err,
                        ?default_theme,
                        ?theme_file,
                        "Cannot create the default theme file"
                    );
                } else {
                    info!(?theme_file, "Successfully created default theme file");
                }
            }

            let app_data = PathBuf::from(config.app.base_path);
            debug!(?app_data);

            let db_dir = app_data.join("db");
            create_dir(&db_dir);
            create_dir(&app_data.join(FILES_DIR));
            create_dir(&app_data.join(PROFILE_DIR));

            // The asset protocol scope (`tauri.conf.json`) covers only the default app data directory.
            // The app data directory can be overridden, so we allow it explicitly to be able to display images and avatars.
            if let Err(error) = app_handle.asset_protocol_scope().allow_directory(&app_data, true) {
                error!(%error, ?app_data, "Failed to allow the app data directory in the asset protocol scope");
            }

            let dataans_state = block_on(DataansState::init(db_dir, app_data.into()));
            app_handle.manage(dataans_state);

            Ok(())
        })
        .build()
}

/// Returns `true` if the app has the data created before sync device groups.
///
/// The plugin must be initialized.
pub fn is_migration_needed<R: Runtime>(app_handle: &AppHandle<R>) -> bool {
    let state = app_handle.state::<DataansState>();

    block_on(state.migration_service.is_needed()).unwrap_or_else(|error| {
        error!(%error, "Failed to check legacy data");

        false
    })
}

/// Creates the directory and all of its parents if it does not exist.
fn create_dir(dir: &Path) {
    if dir.exists() {
        return;
    }

    match fs::create_dir_all(dir) {
        Ok(()) => info!(?dir, "Successfully created directory"),
        Err(error) => error!(%error, ?dir, "Failed to create directory"),
    }
}
